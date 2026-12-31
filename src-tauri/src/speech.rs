use crate::models::{unpack, Cache};
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
use tauri::{
    ipc::{InvokeBody, Request},
    Manager,
};
use tinyasr::{Event, Files, Models, Options, Session, Transcription, Word};
use tokio::sync::{oneshot, Mutex};

const SAMPLES: usize = 5 * tinyasr::SAMPLE_RATE as usize;

struct Chunk {
    audio: Vec<f32>,
    last: bool,
    reply: oneshot::Sender<Value>,
}

#[derive(Default)]
pub struct Decoder(Mutex<Option<mpsc::SyncSender<Chunk>>>);

fn decode(bytes: &[u8]) -> Result<Vec<f32>, String> {
    let (samples, tail) = bytes.as_chunks::<4>();
    if !tail.is_empty() || samples.is_empty() || samples.len() > SAMPLES {
        return Err("Invalid audio chunk length".into());
    }
    let audio: Vec<_> = samples.iter().copied().map(f32::from_le_bytes).collect();
    if audio.iter().any(|sample| !sample.is_finite()) {
        return Err("Non-finite audio".into());
    }
    Ok(audio)
}

// Keep the borrowing decoder on one background thread for the entire recording.
fn recognize(dir: &Path, chunks: mpsc::Receiver<Chunk>, live: bool) -> Result<(), String> {
    static CACHE: Cache<Models> = Cache::new();
    CACHE.run(
        dir,
        || {
            let read = |name| unpack(dir, name).map_err(|e| e.to_string());
            let mut models = Models::load(Files {
                asr: &read("fa.tzf.gz")?,
                vad: &read("silero_vad.onnx.gz")?,
            })?;
            models.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
            Ok(models)
        },
        |models| {
            if live {
                return stream(models, chunks);
            }
            let mut file = Transcription::new(models, "fa", 1)?;
            let mut decoded = vec![];
            // Release the session if the page reloads or stops sending audio.
            while let Ok(chunk) = chunks.recv_timeout(Duration::from_secs(60)) {
                file.push(&chunk.audio);
                decoded.extend(file.by_ref().flatten());
                if chunk.last {
                    file.finish();
                    decoded.extend(file.flatten());
                    let _ = chunk.reply.send(transcript(decoded));
                    break;
                }
                if chunk.reply.send(Value::Null).is_err() {
                    break;
                }
            }
            Ok(())
        },
    )
}

fn append(text: &mut String, words: &[Word]) {
    for word in words {
        if !text.is_empty() && !word.join {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
}

fn transcript(words: Vec<Word>) -> Value {
    let mut text = String::new();
    append(&mut text, &words);
    let words: Vec<_> = words
        .into_iter()
        .map(|word| json!({"text":word.text, "start":word.start, "end":word.end, "join":word.join}))
        .collect();
    json!({"text":text.trim(), "words":words})
}

fn stream(models: &Models, chunks: mpsc::Receiver<Chunk>) -> Result<(), String> {
    let start = std::time::Instant::now();
    let mut session = Session::new(
        models,
        "fa",
        Options {
            beam: 1,
            clock: Some(Box::new(move || start.elapsed().as_secs_f64())),
            ..Default::default()
        },
    )?;
    let mut words = vec![];
    let mut committed = String::new();
    while let Ok(chunk) = chunks.recv_timeout(Duration::from_secs(60)) {
        let events = if chunk.last {
            session.finish()
        } else {
            session.push(&chunk.audio)
        };
        let mut update = Value::Null;
        for event in events {
            match event {
                Event::Partial { open, tail } => {
                    let mut draft = committed.clone();
                    append(&mut draft, &open);
                    append(&mut draft, &tail);
                    update = json!({"text":draft.trim()});
                }
                Event::Replace(new) => {
                    committed.clear();
                    append(&mut committed, &new);
                    words = new;
                    update = json!({"text":committed.trim()});
                }
                Event::Commit(new) => {
                    append(&mut committed, &new);
                    words.extend(new);
                    update = json!({"text":committed.trim()});
                }
                Event::Eou { .. } => {}
            }
        }
        if chunk.last {
            let _ = chunk.reply.send(transcript(words));
            break;
        }
        if chunk.reply.send(update).is_err() {
            break;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn transcribe_chunk(
    app: tauri::AppHandle,
    request: Request<'_>,
) -> Result<Value, String> {
    if !app.state::<AtomicBool>().load(Ordering::Acquire) {
        return Err("Models not ready".into());
    }
    let position = request
        .headers()
        .get("x-chunk")
        .and_then(|v| v.to_str().ok());
    let decoder = app.state::<Decoder>();
    let mut sender = decoder.0.lock().await;
    let (first, last, live) = match position {
        Some("only") => (true, true, false),
        Some("first") => (true, false, false),
        Some("next") => (false, false, false),
        Some("last") => (false, true, false),
        Some("live-first") => (true, false, true),
        Some("live-next") => (false, false, true),
        Some("live-end") => (false, true, true),
        Some("live-cancel") => {
            *sender = None;
            return Ok(Value::Null);
        }
        _ => return Err("Invalid chunk position".into()),
    };
    let audio = if live && last {
        Vec::new()
    } else {
        let InvokeBody::Raw(bytes) = request.body() else {
            return Err("Expected binary audio".into());
        };
        decode(bytes)?
    };
    if first {
        let dir = app
            .path()
            .resource_dir()
            .map_err(|e| e.to_string())?
            .join("models");
        let (tx, rx) = mpsc::sync_channel(1);
        *sender = Some(tx);
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(e) = recognize(&dir, rx, live) {
                eprintln!("Speech recognition: {e}");
            }
        });
    }
    let (reply, result) = oneshot::channel();
    sender
        .as_ref()
        .ok_or("Missing decoder")?
        .try_send(Chunk { audio, last, reply })
        .map_err(|_| "Decoder unavailable")?;
    if last {
        *sender = None;
    }
    result
        .await
        .map_err(|_| "Speech recognition failed".to_string())
}

#[test]
fn validate_pcm() {
    assert_eq!(decode(&0.25f32.to_le_bytes()).unwrap(), [0.25]);
    for invalid in [
        &[][..],
        &[0; 3],
        &f32::NAN.to_le_bytes(),
        &vec![0; SAMPLES * 4 + 4],
    ] {
        assert!(decode(invalid).is_err());
    }
}

#[test]
#[ignore = "requires installed models and the public sample from benchmarks/prepare.py"]
fn persian_upload() {
    let audio = std::fs::read("target/phase3/real.f32").unwrap();
    let (sender, receiver) = mpsc::sync_channel(1);
    let worker = std::thread::spawn(move || recognize(Path::new("../models"), receiver, false));
    let mut chunks = audio.chunks(SAMPLES * 4).peekable();
    while let Some(bytes) = chunks.next() {
        let last = chunks.peek().is_none();
        let (reply, result) = oneshot::channel();
        sender
            .send(Chunk {
                audio: decode(bytes).unwrap(),
                last,
                reply,
            })
            .unwrap();
        let data = result.blocking_recv().unwrap();
        if last {
            let words = data["words"].as_array().unwrap();
            assert_eq!(words.len(), 16);
            assert!(data["text"].as_str().unwrap().starts_with("این کمیسیون"));
            assert!((words[0]["start"].as_f64().unwrap() - 1.28).abs() < 0.005);
            assert!((words[15]["end"].as_f64().unwrap() - 8.68).abs() < 0.005);
        } else {
            assert!(data.is_null());
        }
    }
    drop(sender);
    worker.join().unwrap().unwrap();
}

#[test]
#[ignore = "requires installed models and the public sample from benchmarks/prepare.py"]
fn persian_live() {
    let audio = std::fs::read("target/phase3/real.f32").unwrap();
    let (sender, receiver) = mpsc::sync_channel(1);
    let worker = std::thread::spawn(move || recognize(Path::new("../models"), receiver, true));
    let mut partial = false;
    for bytes in audio.chunks(2048 * 4).chain([&[][..]]) {
        let last = bytes.is_empty();
        let audio = if last { vec![] } else { decode(bytes).unwrap() };
        let (reply, result) = oneshot::channel();
        sender.send(Chunk { audio, last, reply }).unwrap();
        let data = result.blocking_recv().unwrap();
        if last {
            assert!(partial);
            assert!(data["text"].as_str().unwrap().starts_with("این کمیسیون"));
            let words = data["words"].as_array().unwrap();
            assert!(words.len() >= 12);
            assert!((words[0]["start"].as_f64().unwrap() - 1.28).abs() < 0.1);
        } else if data["text"].as_str().is_some_and(|s| !s.is_empty()) {
            partial = true;
        }
    }
    worker.join().unwrap().unwrap();
}

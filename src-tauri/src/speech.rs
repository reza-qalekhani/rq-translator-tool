use crate::models::unpack;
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
use tinyasr::{Files, Models, Transcription};
use tokio::sync::{oneshot, Mutex};

const SAMPLES: usize = 5 * tinyasr::SAMPLE_RATE as usize;

struct Chunk {
    audio: Vec<f32>,
    last: bool,
    reply: oneshot::Sender<Value>,
}

#[derive(Default)]
pub struct Upload(Mutex<Option<mpsc::SyncSender<Chunk>>>);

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
fn recognize(dir: &Path, chunks: mpsc::Receiver<Chunk>) -> Result<(), String> {
    let read = |name| unpack(dir, name).map_err(|e| e.to_string());
    let mut models = Models::load(Files {
        asr: &read("fa.tzf.gz")?,
        vad: &read("silero_vad.onnx.gz")?,
    })?;
    models.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
    let mut file = Transcription::new(&models, "fa", 1)?;
    let mut decoded = vec![];
    // Release the models if the page reloads or stops sending audio.
    while let Ok(chunk) = chunks.recv_timeout(Duration::from_secs(60)) {
        file.push(&chunk.audio);
        decoded.extend(file.by_ref().flatten());
        if chunk.last {
            file.finish();
            decoded.extend(file.flatten());
            let mut text = String::new();
            let mut words = Vec::with_capacity(decoded.len());
            for word in decoded {
                if !text.is_empty() && !word.join {
                    text.push(' ');
                }
                text.push_str(&word.text);
                words.push(
                    json!({"text":word.text, "start":word.start, "end":word.end, "join":word.join}),
                );
            }
            let _ = chunk.reply.send(json!({"text":text.trim(), "words":words}));
            break;
        }
        if chunk.reply.send(Value::Null).is_err() {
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
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected binary audio".into());
    };
    let audio = decode(bytes)?;
    let position = request
        .headers()
        .get("x-chunk")
        .and_then(|v| v.to_str().ok());
    let (first, last) = match position {
        Some("only") => (true, true),
        Some("first") => (true, false),
        Some("next") => (false, false),
        Some("last") => (false, true),
        _ => return Err("Invalid chunk position".into()),
    };
    let upload = app.state::<Upload>();
    let mut sender = upload.0.lock().await;
    if first {
        let dir = app
            .path()
            .resource_dir()
            .map_err(|e| e.to_string())?
            .join("models");
        let (tx, rx) = mpsc::sync_channel(1);
        *sender = Some(tx);
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(e) = recognize(&dir, rx) {
                eprintln!("File transcription: {e}");
            }
        });
    }
    let (reply, result) = oneshot::channel();
    sender
        .as_ref()
        .ok_or("Missing upload")?
        .try_send(Chunk { audio, last, reply })
        .map_err(|_| "Decoder unavailable")?;
    if last {
        *sender = None;
    }
    result
        .await
        .map_err(|_| "File transcription failed".to_string())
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
    let worker = std::thread::spawn(move || recognize(Path::new("../models"), receiver));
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

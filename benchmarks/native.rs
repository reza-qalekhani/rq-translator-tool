use serde_json::json;
use std::{fs, io::Read, time::Instant};
use tinyasr::{Event, Files, Models, Options, Session, Transcription, Word};
use tinytranslate::{TranslateOptions, Translator};

fn load(name: &str) -> Vec<u8> {
    let path = format!("../../../models/{name}.gz");
    let mut bytes = vec![];
    flate2::read::GzDecoder::new(fs::File::open(path).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    bytes
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    let threads = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "1".into())
        .parse()
        .unwrap();
    let paced = std::env::args().nth(2).as_deref() == Some("real");
    let bytes = fs::read(if paced { "real.f32" } else { "speech.f32" }).unwrap();
    let (samples, tail) = bytes.as_chunks::<4>();
    assert!(tail.is_empty() && !samples.is_empty());
    let audio: Vec<f32> = samples.iter().copied().map(f32::from_le_bytes).collect();
    let inputs = fs::read_to_string("inputs.txt").unwrap();
    for round in 0..if paced { 1 } else { 6 } {
        for (i, text) in inputs.lines().filter(|_| !paced).enumerate() {
            let start = Instant::now();
            let mut tr = Translator::from_bytes(
                &load("core.ttpack"),
                &load("fa.ttpack"),
                &load("fa_in.ttpack"),
                &load("en.ttpack"),
                &load("en_out.ttpack"),
            )
            .unwrap();
            tr.set_threads(threads);
            let init = ms(start);
            let mut stream = tr.start_stream(
                text,
                TranslateOptions {
                    is_html: true,
                    beam: 4,
                    ..Default::default()
                },
            );
            let mut result = String::new();
            while let Some(step) = stream.next_step() {
                result = step;
            }
            let total = ms(start);
            println!(
                "{}",
                json!({"round":round,"case":format!("text{i}"),"init":init,"total":total,"text":result.trim()})
            );
        }
        for case in ["file", "live"] {
            let start = Instant::now();
            let mut m = Models::load(Files {
                asr: &load("fa.tzf"),
                vad: &load("silero_vad.onnx"),
            })
            .unwrap();
            m.set_threads(threads);
            let mut words: Vec<Word> = vec![];
            let init;
            let mut partials = 0;
            if case == "file" {
                let mut file = Transcription::new(&m, "fa", 1).unwrap();
                init = ms(start);
                for chunk in audio.chunks(80000) {
                    file.push(chunk);
                    words.extend(file.by_ref().flatten());
                }
                file.finish();
                words.extend(file.flatten());
            } else {
                let mut session = Session::new(
                    &m,
                    "fa",
                    Options {
                        beam: 1,
                        clock: Some(Box::new(move || start.elapsed().as_secs_f64())),
                        ..Default::default()
                    },
                )
                .unwrap();
                init = ms(start);
                let mut samples = 0;
                for chunk in audio.chunks(2048).map(Some).chain([None]) {
                    if paced && let Some(x) = chunk {
                        samples += x.len();
                        let due = init + samples as f64 / 16.0;
                        std::thread::sleep(std::time::Duration::from_secs_f64(
                            (due - ms(start)).max(0.0) / 1000.0,
                        ));
                    }
                    let events = match chunk {
                        Some(x) => session.push(x),
                        None => session.finish(),
                    };
                    for event in events {
                        match event {
                            Event::Commit(w) => words.extend(w),
                            Event::Replace(w) => words = w,
                            Event::Partial { .. } => partials += 1,
                            Event::Eou { .. } => (),
                        }
                    }
                }
            }
            let total = ms(start);
            let words: Vec<_> = words
                .iter()
                .map(|w| json!([w.text, w.start, w.end, w.join]))
                .collect();
            println!(
                "{}",
                json!({"round":round,"case":case,"init":init,"total":total,"words":words,"partials":partials})
            );
        }
    }
}

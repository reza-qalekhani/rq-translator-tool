use crate::models::{unpack, Cache};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use tauri::Manager;
use tinytranslate::{SharedCore, TranslateOptions, Translator};

fn english(dir: &Path, text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Missing Persian text".into());
    }
    static CACHE: Cache<Translator> = Cache::new();
    CACHE.run(
        dir,
        || {
            let read = |name| unpack(dir, name).map_err(|e| e.to_string());
            let core = SharedCore::from_bytes(&read("core.ttpack.gz")?)?;
            let mut translator = Translator::from_shared_and_bytes(
                core.into(),
                &read("fa.ttpack.gz")?,
                &read("fa_in.ttpack.gz")?,
                &read("en.ttpack.gz")?,
                &read("en_out.ttpack.gz")?,
            )?;
            translator
                .set_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
            Ok(translator)
        },
        |translator| {
            // Match the worker's decoding settings. Each step replaces the previous draft.
            let mut stream = translator.start_stream(
                text,
                TranslateOptions {
                    is_html: true,
                    beam: 4,
                    ctrl_mask: 0,
                    ..Default::default()
                },
            );
            let mut result = String::new();
            while let Some(step) = stream.next_step() {
                result = step;
            }
            Ok(result.trim().to_owned())
        },
    )
}

#[tauri::command]
pub async fn translate(app: tauri::AppHandle, text: String) -> Result<String, String> {
    if !app.state::<AtomicBool>().load(Ordering::Acquire) {
        return Err("Models not ready".into());
    }
    let dir = app
        .path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("models");
    tauri::async_runtime::spawn_blocking(move || english(&dir, &text))
        .await
        .map_err(|_| "Translation failed".to_string())?
}

#[test]
fn invalid_input_and_missing_models() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        english(dir.path(), "  \n").unwrap_err(),
        "Missing Persian text"
    );
    assert!(english(dir.path(), "سلام").is_err());
}

#[test]
#[ignore = "requires installed translation models"]
fn persian_translation() {
    let dir = Path::new("../models");
    let result = english(dir, " سلام، حال شما چطور است؟ ").unwrap();
    assert_eq!(result, "Hello, how are you?");
    let multiline = english(dir, include_str!("../../benchmarks/inputs.txt")).unwrap();
    assert!(multiline.contains("Shiraz") && multiline.contains("report"));
}

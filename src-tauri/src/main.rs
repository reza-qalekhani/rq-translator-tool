#![windows_subsystem = "windows"]

mod models;
mod speech;
mod translation;

use models::{is_model, Setup};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Manager, WebviewWindowBuilder};
use tokio::sync::Mutex;

#[tauri::command]
async fn model_setup(app: tauri::AppHandle, route: String) -> Result<serde_json::Value, String> {
    let state = app.state::<Mutex<Option<Setup>>>();
    let mut slot = state.lock().await;
    if slot.is_none() {
        let root = app.path().resource_dir().map_err(|e| e.to_string())?;
        *slot = Some(
            tauri::async_runtime::spawn_blocking(move || Setup::scan(&root))
                .await
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?,
        );
    }
    let data = slot.as_mut().unwrap().request(&route).await?;
    if data["state"] == "ready" {
        app.state::<AtomicBool>().store(true, Ordering::Release);
    }
    Ok(data)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .manage(speech::Decoder::default())
        .invoke_handler(tauri::generate_handler![
            model_setup,
            speech::transcribe_chunk,
            translation::translate
        ])
        .setup(|app| {
            let root = app.path().resource_dir()?;
            app.manage(Mutex::new(None::<Setup>));
            app.manage(AtomicBool::new(false));
            let handle = app.handle().clone();
            WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
                .on_web_resource_request(move |req, response| {
                    let Some(name) = req.uri().path().strip_prefix("/models/") else {
                        return;
                    };
                    if handle.state::<AtomicBool>().load(Ordering::Acquire) && is_model(name) {
                        if let Ok(bytes) = std::fs::read(root.join("models").join(name)) {
                            *response.body_mut() = bytes.into();
                            response
                                .headers_mut()
                                .insert("cache-control", "no-store".parse().unwrap());
                            return;
                        }
                    }
                    *response.status_mut() = tauri::http::StatusCode::NOT_FOUND;
                })
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Could not start RQ Translator");
}

#[test]
fn models_are_manifest_only() {
    assert!(is_model("tinyasr.wasm"));
    for name in ["../VERSION", ".download-consent", "name", "fa.tzf.gz.part"] {
        assert!(!is_model(name));
    }
}

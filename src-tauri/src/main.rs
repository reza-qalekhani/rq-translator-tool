#![windows_subsystem = "windows"]

use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};
use tauri::{Manager, WebviewWindowBuilder};

struct Setup {
    helper: Mutex<Child>,
    ready: AtomicBool,
}

#[tauri::command]
async fn model_setup(app: tauri::AppHandle, route: String) -> Result<Value, String> {
    if !matches!(
        route.as_str(),
        "/session" | "/approve" | "/restart" | "/cancel"
    ) {
        return Err("Invalid setup request".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let setup = app.state::<Setup>();
        let mut child = setup.helper.lock().map_err(|e| e.to_string())?;
        if setup.ready.load(Ordering::Acquire) {
            return Ok(serde_json::json!({"state": "ready"}));
        }
        writeln!(child.stdin.as_mut().unwrap(), "{route}").map_err(|e| e.to_string())?;
        let mut line = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        let data: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        if data.is_null() {
            return Err("Action unavailable".to_string());
        }
        if data["state"] == "ready" {
            setup.ready.store(true, Ordering::Release);
            child.wait().map_err(|e| e.to_string())?;
        }
        Ok(data)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn is_model(name: &str) -> bool {
    include_str!("../../tools/models.csv")
        .lines()
        .skip(1)
        .any(|row| row.split('"').nth(1) == Some(name))
}

fn setup_script(root: &std::path::Path) -> std::path::PathBuf {
    // Windows PowerShell's FileInfo rejects verbatim paths when checking partial downloads.
    dunce::simplified(root).join("tools/setup.ps1")
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .invoke_handler(tauri::generate_handler![model_setup])
        .setup(|app| {
            let root = app.path().resource_dir()?;
            let helper = Command::new(
                std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
                    .join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
            )
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(setup_script(&root))
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
            app.manage(Setup {
                helper: Mutex::new(helper),
                ready: AtomicBool::new(false),
            });
            let handle = app.handle().clone();
            WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
                .on_web_resource_request(move |req, response| {
                    let Some(name) = req.uri().path().strip_prefix("/models/") else {
                        return;
                    };
                    if handle.state::<Setup>().ready.load(Ordering::Acquire) && is_model(name) {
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
fn setup_uses_a_windows_powershell_compatible_path() {
    let root = std::path::Path::new(r"\\?\D:\Apps\RQ Translator");
    assert_eq!(
        setup_script(root),
        std::path::Path::new(r"D:\Apps\RQ Translator\tools\setup.ps1")
    );
}

#[test]
fn models_are_manifest_only() {
    assert!(is_model("tinyasr.wasm"));
    for name in ["../VERSION", ".download-consent", "name", "fa.tzf.gz.part"] {
        assert!(!is_model(name));
    }
}

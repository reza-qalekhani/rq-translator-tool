use reqwest::{header, Client, StatusCode};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    ffi::CStr,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tokio::{sync::Mutex, task::JoinHandle};

const MANIFEST: &str = include_str!("../../tools/models.csv");
const RECEIPT: &str = ".download-consent";

#[derive(Clone, Copy)]
struct Model {
    name: &'static str,
    bytes: u64,
    hash: &'static str,
    url: &'static str,
}

fn manifest() -> impl Iterator<Item = Model> {
    MANIFEST.lines().skip(1).map(|row| {
        let fields: Vec<_> = row.trim_matches('"').split("\",\"").collect();
        Model {
            name: fields[0],
            bytes: fields[2].parse().unwrap(),
            hash: fields[3],
            url: fields[4],
        }
    })
}

pub fn is_model(name: &str) -> bool {
    manifest().any(|m| m.name == name)
}

const IDLE: Duration = Duration::from_secs(30);

// Only called on blocking workers. Keep one verified engine per type, never a session.
pub struct Cache<T>(Mutex<Option<(PathBuf, Instant, T)>>);

impl<T: Send + 'static> Cache<T> {
    pub const fn new() -> Self {
        Self(Mutex::const_new(None))
    }

    pub fn run<R>(
        &'static self,
        dir: &Path,
        load: impl FnOnce() -> Result<T, String>,
        process: impl FnOnce(&T) -> Result<R, String>,
    ) -> Result<R, String> {
        let mut slot = self.0.blocking_lock();
        let model = match slot.take() {
            Some((path, used, model)) if path == dir && used.elapsed() < IDLE => model,
            _ => load()?,
        };
        let result = process(&model)?;
        *slot = Some((dir.to_owned(), Instant::now(), model));
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(IDLE).await;
            // A busy engine schedules its own expiry on completion.
            if let Ok(mut slot) = self.0.try_lock() {
                if slot
                    .as_ref()
                    .is_some_and(|(_, used, _)| used.elapsed() >= IDLE)
                {
                    slot.take();
                }
            }
        });
        Ok(result)
    }
}

pub fn unpack(dir: &Path, name: &str) -> io::Result<Vec<u8>> {
    let model = manifest()
        .find(|m| m.name == name)
        .ok_or_else(|| io::Error::other("Unknown model"))?;
    let mut file = File::options()
        .read(true)
        .share_mode(1)
        .open(dir.join(name))?;
    if !model.matches(&mut file)? {
        return Err(io::Error::other("Invalid model"));
    }
    // Read the gzip size only after verifying the complete file against the manifest.
    file.seek(io::SeekFrom::End(-4))?;
    let mut size = [0; 4];
    file.read_exact(&mut size)?;
    file.rewind()?;
    let mut bytes = Vec::with_capacity(u32::from_le_bytes(size) as usize + 1);
    flate2::read::GzDecoder::new(file).read_to_end(&mut bytes)?;
    Ok(bytes)
}

impl Model {
    fn part(self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.part", self.name))
    }

    fn valid(self, path: &Path) -> io::Result<bool> {
        self.matches(&mut File::open(path)?)
    }

    fn matches(self, file: &mut File) -> io::Result<bool> {
        if file.metadata()?.len() != self.bytes {
            return Ok(false);
        }
        let mut hash = Sha256::new();
        let mut buf = [0; 65536];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        Ok(hex::encode_upper(hash.finalize()) == self.hash)
    }
}

// Keep the same Windows account identity as the browser's consent receipt.
fn user_sid() -> io::Result<String> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, LocalFree},
        Security::{
            Authorization::ConvertSidToStringSidA, GetTokenInformation, TokenUser, TOKEN_QUERY,
            TOKEN_USER,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    let mut token = std::ptr::null_mut();
    let mut size = 0;
    let mut sid = std::ptr::null_mut();
    // Aligned storage for TOKEN_USER and its variable-length SID.
    let mut buffer = [0usize; 32];
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let ptr = buffer.as_mut_ptr();
        let ok = GetTokenInformation(
            token,
            TokenUser,
            ptr.cast(),
            size_of_val(&buffer) as u32,
            &mut size,
        );
        let error = io::Error::last_os_error();
        CloseHandle(token);
        if ok == 0 {
            return Err(error);
        }
        if ConvertSidToStringSidA((*ptr.cast::<TOKEN_USER>()).User.Sid, &mut sid) == 0 {
            return Err(io::Error::last_os_error());
        }
        let text = CStr::from_ptr(sid.cast()).to_string_lossy().into_owned();
        LocalFree(sid.cast());
        Ok(text)
    }
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

pub struct Setup {
    dir: PathBuf,
    pending: Vec<Model>,
    scope: String,
    index: usize,
    state: &'static str,
    lock: Option<File>,
    transfer: Option<JoinHandle<io::Result<&'static str>>>,
}

impl Setup {
    pub fn scan(root: &Path) -> io::Result<Self> {
        let dir = root.join("models");
        let mut setup = Self {
            dir,
            pending: vec![],
            scope: String::new(),
            index: 0,
            state: "ready",
            lock: None,
            transfer: None,
        };
        for model in manifest() {
            let path = setup.dir.join(model.name);
            if !path.try_exists()? {
                setup.pending.push(model);
            } else if !model.valid(&path)? {
                setup.pending = vec![model];
                setup.state = "invalid";
                return Ok(setup);
            }
        }
        let receipt = setup.dir.join(RECEIPT);
        if setup.pending.is_empty() {
            remove(&receipt)?;
        } else {
            setup.scope = format!(
                "{}|{}|{}",
                user_sid()?,
                dunce::simplified(root).display(),
                hex::encode_upper(Sha256::digest(MANIFEST))
            );
            setup.state = "consent";
            if let Ok(text) = fs::read_to_string(receipt) {
                let mut lines = text.lines();
                if lines.next() == Some(&setup.scope)
                    && setup
                        .pending
                        .iter()
                        .all(|m| lines.clone().any(|n| n == m.name))
                {
                    setup.state = "running";
                }
            }
        }
        Ok(setup)
    }

    fn acquire(&mut self) -> io::Result<()> {
        if self.lock.is_none() {
            fs::create_dir_all(&self.dir)?;
            self.lock = Some(
                OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .share_mode(0)
                    .open(self.dir.join(".download.lock"))?,
            );
        }
        Ok(())
    }

    async fn advance(&mut self, route: &str) -> io::Result<()> {
        let receipt = self.dir.join(RECEIPT);
        let Some(&model) = self.pending.get(self.index) else {
            return Ok(());
        };
        let part = model.part(&self.dir);
        if route == "/cancel" {
            if let Some(task) = self.transfer.take() {
                task.abort();
                let _ = task.await;
            }
            self.acquire()?;
            remove(&receipt)?;
            self.lock = None;
            self.state = "cancelled";
            return Ok(());
        }
        if route == "/approve" || route == "/restart" {
            self.acquire()?;
            if route == "/restart" {
                remove(&part)?;
            }
            let mut text = self.scope.clone();
            for item in &self.pending[self.index..] {
                text.push_str("\r\n");
                text.push_str(item.name);
            }
            fs::write(&receipt, text)?;
            self.state = "running";
        }
        if self.state == "running" {
            self.acquire()?;
            if let Some(task) = &self.transfer {
                if !task.is_finished() {
                    return Ok(());
                }
                self.state = self.transfer.take().unwrap().await??;
            } else if part.metadata().is_ok_and(|m| m.len() >= model.bytes) {
                self.state = "verifying";
            } else {
                self.transfer = Some(tokio::spawn(download(model, part)));
            }
        } else if self.state == "verifying" {
            if model.valid(&part)? {
                let destination = self.dir.join(model.name);
                if destination.try_exists()? {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        "Model appeared during download",
                    ));
                }
                fs::rename(part, destination)?;
                self.index += 1;
                self.state = if self.index == self.pending.len() {
                    "ready"
                } else {
                    "running"
                };
            } else {
                self.state = "restart";
            }
        }
        if self.lock.is_some() && matches!(self.state, "restart" | "ready") {
            remove(&receipt)?;
            self.lock = None;
        }
        Ok(())
    }

    pub async fn request(&mut self, route: &str) -> Result<Value, String> {
        match (route, self.state) {
            ("/session", _)
            | ("/approve", "consent" | "failed" | "cancelled")
            | ("/restart", "restart")
            | ("/cancel", "running" | "verifying" | "failed") => (),
            _ => return Err("Invalid setup action".into()),
        }
        if let Err(e) = self.advance(route).await {
            eprintln!("Model setup: {e}");
            self.lock = None;
            if self.index == self.pending.len() {
                return Err(e.to_string());
            }
            self.state = "failed";
        }
        if self.state == "ready" {
            return Ok(json!({"state":"ready"}));
        }
        let items: Vec<_> = self
            .pending
            .iter()
            .map(|m| {
                let saved = m
                    .part(&self.dir)
                    .metadata()
                    .map_or(0, |f| f.len().min(m.bytes));
                json!({"name":m.name, "bytes":m.bytes, "saved":saved})
            })
            .collect();
        Ok(json!({
            "state":self.state, "index":self.index, "count":items.len(),
            "file":self.pending[self.index].name, "received":items[self.index]["saved"],
            "completed":self.pending[..self.index].iter().map(|m| m.bytes).sum::<u64>(),
            "total":self.pending.iter().map(|m| m.bytes).sum::<u64>(), "items":items
        }))
    }
}

async fn download(model: Model, part: PathBuf) -> io::Result<&'static str> {
    let client = Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(45))
        .build()
        .map_err(io::Error::other)?;
    let file = OpenOptions::new()
        .append(true)
        .create(true)
        .share_mode(1)
        .open(part)?;
    let received = file.metadata()?.len();
    let mut request = client
        .get(model.url)
        .header(header::ACCEPT_ENCODING, "identity");
    if received > 0 {
        request = request.header(header::RANGE, format!("bytes={received}-"));
    }
    let response = request.send().await.map_err(io::Error::other)?;
    save_response(response, file, received, model.bytes).await
}

async fn save_response(
    mut response: reqwest::Response,
    mut file: File,
    mut received: u64,
    bytes: u64,
) -> io::Result<&'static str> {
    if received > 0
        && matches!(
            response.status(),
            StatusCode::OK | StatusCode::RANGE_NOT_SATISFIABLE
        )
    {
        return Ok("restart");
    }
    response.error_for_status_ref().map_err(io::Error::other)?;
    if response.status() == StatusCode::PARTIAL_CONTENT {
        let expected = format!("bytes {received}-{}/{}", bytes - 1, bytes);
        if response
            .headers()
            .get(header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            != Some(&expected)
        {
            return Ok("restart");
        }
    } else if response.status() != StatusCode::OK || received != 0 {
        return Err(io::Error::other("Unexpected download response"));
    }
    while let Some(chunk) = response.chunk().await.map_err(io::Error::other)? {
        received += chunk.len() as u64;
        if received > bytes {
            return Ok("restart");
        }
        file.write_all(&chunk)?;
    }
    if received < bytes {
        return Err(io::Error::other("Incomplete download"));
    }
    Ok("verifying")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::http::Response;

    #[test]
    fn cache_reuses_only_successful_unexpired_models_from_the_same_directory() {
        static CACHE: Cache<u8> = Cache::new();
        let dir = Path::new("models");
        let read = |v: &u8| Ok(*v);
        assert!(CACHE.run(dir, || Err("missing".into()), read).is_err());
        assert_eq!(CACHE.run(dir, || Ok(1), read), Ok(1));
        assert_eq!(CACHE.run(dir, || panic!("unexpected reload"), read), Ok(1));
        CACHE.0.blocking_lock().as_mut().unwrap().1 -= IDLE;
        assert_eq!(CACHE.run(dir, || Ok(2), read), Ok(2));
        assert_eq!(CACHE.run(Path::new("other"), || Ok(3), read), Ok(3));
        assert!(CACHE
            .run(dir, || Ok(4), |_| Err::<(), _>("failed".into()))
            .is_err());
        assert!(CACHE.0.blocking_lock().is_none());
    }

    #[test]
    #[ignore = "downloads the pinned translation runtime over HTTPS"]
    fn live_download() {
        tauri::async_runtime::block_on(async {
            let root = tempfile::tempdir().unwrap();
            let model = manifest().find(|m| m.name == "tinytranslate.wasm").unwrap();
            let part = model.part(root.path());
            assert_eq!(download(model, part.clone()).await.unwrap(), "verifying");
            assert!(model.valid(&part).unwrap());
            File::options()
                .write(true)
                .open(&part)
                .unwrap()
                .set_len(1024)
                .unwrap();
            match download(model, part.clone()).await.unwrap() {
                "verifying" => assert!(model.valid(&part).unwrap()),
                "restart" => assert_eq!(part.metadata().unwrap().len(), 1024),
                state => panic!("Unexpected state {state}"),
            }
        });
    }

    #[test]
    fn consent_cancel_resume_and_corrupt_partial() {
        tauri::async_runtime::block_on(async {
            let root = tempfile::tempdir().unwrap();
            let root = root.path().canonicalize().unwrap();
            let mut setup = Setup::scan(&root).unwrap();
            let dir = setup.dir.clone();
            let receipt = dir.join(RECEIPT);
            assert_eq!(setup.request("/session").await.unwrap()["count"], 9);
            assert_eq!(setup.state, "consent");
            assert!(setup.request("/restart").await.is_err());
            assert!(!dir.exists());
            fs::create_dir(&dir).unwrap();
            let file = setup.pending[0];
            let part = file.part(&dir);
            File::create(&part).unwrap().set_len(file.bytes).unwrap();
            setup.request("/approve").await.unwrap();
            assert_eq!(setup.state, "verifying");
            assert!(receipt.exists());
            assert!(Setup::scan(&root).unwrap().acquire().is_err());
            setup.request("/cancel").await.unwrap();
            assert!(!receipt.exists());
            assert!(part.exists());
            setup.request("/approve").await.unwrap();
            drop(setup);
            let mut setup = Setup::scan(&root).unwrap();
            assert_eq!(setup.state, "running");
            setup.request("/session").await.unwrap();
            setup.request("/session").await.unwrap();
            assert_eq!(setup.state, "restart");
            assert!(!receipt.exists());
            assert!(part.exists());
            assert!(setup.request("/approve").await.is_err());
            fs::write(&receipt, format!("wrong-user\r\n{}", file.name)).unwrap();
            assert_eq!(Setup::scan(&root).unwrap().state, "consent");
            fs::write(dir.join(file.name), b"invalid").unwrap();
            assert_eq!(Setup::scan(&root).unwrap().state, "invalid");
        });
    }

    #[test]
    fn resume_requires_matching_range_and_verifies_before_installing() {
        tauri::async_runtime::block_on(async {
            let root = tempfile::tempdir().unwrap();
            let mut setup = Setup::scan(root.path()).unwrap();
            let model = Model {
                name: "fixture",
                bytes: 3,
                hash: "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD",
                url: "",
            };
            setup.pending = vec![model];
            fs::create_dir(&setup.dir).unwrap();
            let part = model.part(&setup.dir);
            fs::write(&part, b"a").unwrap();
            for (status, range, expected) in [
                (200, "", "restart"),
                (206, "bytes 0-1/3", "restart"),
                (206, "bytes 1-2/3", "verifying"),
            ] {
                let response = Response::builder()
                    .status(status)
                    .header(header::CONTENT_RANGE, range)
                    .body("bc")
                    .unwrap();
                let file = OpenOptions::new().append(true).open(&part).unwrap();
                assert_eq!(
                    save_response(response.into(), file, 1, 3).await.unwrap(),
                    expected
                );
            }
            setup.request("/approve").await.unwrap();
            assert_eq!(setup.state, "verifying");
            let path = setup.dir.join(model.name);
            assert!(!path.exists());
            setup.request("/session").await.unwrap();
            assert_eq!(setup.state, "ready");
            assert_eq!(fs::read(path).unwrap(), b"abc");
            assert!(!setup.dir.join(RECEIPT).exists());
        });
    }
}

# RQ Translator

[راهنمای فارسی](README.md)

Turn Persian speech into editable Persian text, then translate it into English when you are ready. Record through your microphone or open an audio file. Processing runs on your computer once the models are installed.

![RQ Translator desktop window with recording controls, a Persian editor and English translation](rq-translator-screenshot.webp)

## Install on Windows

Choose a package from [Releases](https://github.com/reza-qalekhani/rq-translator-tool/releases) for Windows 10 or 11 x64. All packages require WebView2 Runtime. You can run the app without Rust or Node.js.

| Filename ending | Use |
| --- | --- |
| `Windows-x64-Setup.exe` | Install for the current user. Approve the model download on first launch. |
| `Windows-x64-Portable.zip` | Run without installing. Approve the model download on first launch. |
| `Windows-x64-Portable-With-Models.zip` | Start offline with all nine models on a PC with WebView2 installed. |

Extract the entire portable ZIP into a writable folder and run `rq-translator.exe`. To reuse existing models, put your `models/` folder beside the executable. Launching again focuses the existing window and preserves your edits. Compare the output of `Get-FileHash` against the release's `SHA256SUMS.txt` file to verify a download.

## Build from source

Build from the repository root with Rust (MSVC), C++ Build Tools, Windows SDK, Node.js and WebView2 installed.

```powershell
npm.cmd exec --yes --package=@tauri-apps/cli@2.13.1 -- tauri build -- --locked
```

The installer is in `src-tauri/target/release/bundle/nsis/`. Choose a writable installation folder. To reuse verified models offline, copy the nine files listed in `tools/models.csv` into `models/` beside the executable before launch. Otherwise review the download prompt. The installer may need internet access if WebView2 is missing.

The desktop app uses WebView2. Rust reads the model list embedded at build time, verifies file sizes and SHA-256 hashes, and downloads missing files over HTTPS after approval. Keep the existing `models/` directory when upgrading. The app can resume approved `.part` files for the same Windows account, installation path and manifest. If the server cannot resume, the app asks before discarding the partial file. Cancelling keeps saved bytes and revokes approval.

PowerShell prepares the WebView2 interface during the build. The finished app runs directly from the executable.

Desktop file uploads use native [TinyASR](https://github.com/dkaraush/tinyasr/tree/c2e03f26442ab2e4b9e14c3919a85eede2f86d84) on up to four CPU threads. WebView2 decodes the audio locally and sends five-second blocks to Rust. If native recognition fails or returns no words, the app retries locally with WebAssembly. For live recording, WebView2 captures microphone audio and sends 128 ms blocks to native TinyASR. If recognition fails or finishes with no text, the local WebAssembly worker replays the recording from the beginning. On long recordings it may take time to catch up. Keep all nine model files. Wording and timestamps may differ between engines, so check the transcript before translating.

On desktop, click **ترجمه به انگلیسی** to translate the current Persian text locally with [TinyTranslate](https://github.com/dkaraush/tinytranslate/tree/7a5531ca12c0712394664dd7dc9f94d888c9a6c5) in Rust. Editing clears the previous English result. Click again to translate your changes. If native translation fails or returns no text, the app automatically retries the same text through the local WebAssembly worker. English wording can vary between engines.

The desktop app loads each engine on first use. File and microphone recognition share the speech model. Translation has its own cache. Each engine is released after 30 seconds of inactivity. The cache holds model weights only, and each request starts a fresh session. Restart the app after replacing model files to verify them immediately.

## Performance and accuracy

With the speech model already loaded, **2.0.0 transcribed 15 Persian recordings 7.73× as fast as 1.0.0**. Processing 216.9 seconds of audio took 38.48 seconds less. Both versions returned identical Persian text for every file.

| Task | 1.0.0 | 2.0.0 |
|---|---:|---:|
| First transcription of a 16.98 s file | 3,291 ms | 600 ms |
| Same file again, median of five repeats | 3,350 ms | 362 ms |
| Total for 15 files with the model loaded | 44.20 s | 5.72 s |
| Short greeting translation, median of five repeats | 458 ms | 119 ms |
| Stop to editable text, median of three simulated recordings | 367 ms | 140 ms |

Both versions had an **8.96% word error rate** and a **1.63% character error rate** against the reference transcripts. Word timestamps differed by up to 160 ms between versions.

These results cover one Windows PC with an Intel Core Ultra 5 245K and a small sample of Persian read speech. [See the test setup, resource usage and limitations](benchmarks/README.md#release-comparison).

![Persian chart comparing file transcription, translation and recording finalization times in versions 1 and 2](rq-benchmark.webp)

## What you can do

- See Persian transcription live while speaking.
- Review and edit the transcript before requesting English translation.
- Listen to the original audio, follow the highlighted word, and click words to seek.
- Read long transcripts and translations in expanding text fields.
- Use a Persian interface with RTL layout and the locally stored Vazirmatn font.
- Download models with your permission and resume interrupted downloads.

Word timestamps come from speech recognition. Timings for inserted or replaced words are estimates. Check both the transcript and translation before using the results.

## First-time setup

If models are missing, a setup page lists their names, sizes and purposes before downloading.

- Choose **موافقم، دانلود شود** to approve, or **فعلاً نه** to postpone.
- Watch the current file, downloaded size and progress in the app.
- If the connection drops or you close the app, relaunch rq-translator.exe to resume the approved download from the saved position.
- Choose **توقف دانلود** to stop and withdraw approval. Partial files remain available. Confirm again to resume.
- If a partial file cannot be resumed or fails verification, setup asks before downloading that file again from the beginning.

Files are stored in models/. Existing verified models are reused without downloading. Download approval applies to the current Windows user, installation folder and approved model versions.

## Record from your microphone

1. Click **ضبط صدا** and allow microphone access.
2. Wait for recording to begin, then speak in Persian. The Persian text updates as you speak.
3. Click **توقف ضبط** and review the final transcript.
4. Edit any mistakes, then click **ترجمه به انگلیسی**.
5. Click **کپی ترجمه** to copy the English result.

English translation starts only when you request it. Editing Persian clears the previous English result. Click the translation button again to update it.

## Transcribe an audio file

1. Select an audio file and click **تبدیل به متن**.
2. Review and edit the Persian transcript.
3. Click **ترجمه به انگلیسی** when ready.

WAV and MP3 are useful choices. Other formats depend on WebView2 support. Split very long recordings into smaller files because audio is processed in memory.

## Listen while editing

The player appears when you select a file or finish recording. Use it to play, pause or seek while editing. The current Persian word is highlighted during playback. Click a word to jump to its position. If the player is paused, clicking a word keeps it paused.

Copy any results you want to keep before closing the app or starting another recording. There is no saved transcript history. Selecting a different file or starting a new recording replaces the previous audio.

## Privacy and offline use

Audio and text are processed locally on your PC. The app downloads model files from GitHub and Hugging Face only when needed and approved. Once installed, the models are loaded directly from models/ and the app works offline.

To move an installed copy to another computer, copy the entire portable folder, including models/.

## If something goes wrong

| Problem | What to try |
| --- | --- |
| Microphone access is denied | Allow microphone access in Windows privacy settings, check the selected input device, or upload a file. |
| An audio file cannot be read | Try WAV or MP3, or convert the file to a WebView2-supported format. |
| A download stops | Check your connection and free disk space, then confirm resume or relaunch rq-translator.exe. |
| Setup says an installed model is invalid | Move the named file out of models/ and relaunch. Setup will ask to download a verified copy. |
| Nothing opens | Extract the whole ZIP, use a writable directory and check that WebView2 Runtime is installed. |
| Recognition or translation contains mistakes | Use clearer audio and correct the Persian text before translating. |

## Project layout and credits

| Folder | Contents |
| --- | --- |
| src/ | WebView2 interface, setup page, microphone capture, transcription and translation |
| src-tauri/ | Windows desktop app and native model manager |
| tools/ | Model manifest and checksums |
| models/ | Downloaded models, partial downloads and local approval state, excluded from Git |
| assets/ | Vazirmatn font |
| licenses/ | Third-party license texts |

The interface uses [Vazirmatn](https://github.com/rastikerdar/vazirmatn), under the [SIL Open Font License](licenses/Vazirmatn-OFL.txt). Speech recognition uses [TinyASR](https://github.com/dkaraush/tinyasr) and its [model files](https://huggingface.co/TelegramMessenger/TinyASR). Translation uses [TinyTranslate](https://github.com/dkaraush/tinytranslate). Both projects use the [Apache License 2.0](licenses/Apache-2.0.txt).

Push a matching `vMAJOR.MINOR.PATCH` tag to create a GitHub release with generated notes. Publishing a release or manually running the workflow for an existing desktop release refreshes its assets. The workflow builds the tagged source, runs Rust tests and verifies the model sizes, SHA-256 hashes and ZIP contents before uploading. For a local build, run `pwsh -File .github/package.ps1 -OutputDirectory src-tauri/target/packages` after building the installer. Use a new output directory and keep all nine verified files in the repository's `models/` folder.

## License

Copyright (c) 2026 Reza Qalekhani.

The project's original code and documentation are licensed under the [GNU General Public License, version 3 only (GPL-3.0-only)](LICENSE). You may use, modify and distribute them, including commercially. When distributing the application or a modified version, comply with GPLv3, including its requirements for corresponding source code, license notices and licensing covered modifications under GPLv3. Private modifications do not have to be published. The software is provided without warranty.

Copies previously released under MIT retain their existing permissions.

Third-party fonts, runtimes and models retain their upstream licenses. The project license does not replace those terms.

## Versions

The version appears in the application and setup page. Keep VERSION, the package version in src-tauri/Cargo.toml and its Cargo.lock entry in sync. Use MAJOR.MINOR.PATCH and publish the matching GitHub tag, such as v2.0.1. Increase PATCH for fixes, MINOR for compatible features and MAJOR for breaking changes. Both ZIP filenames include the version. Versioning does not automatically install updates.

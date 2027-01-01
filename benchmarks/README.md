# RQ Translator benchmarks

## Release comparison

On Windows x64 with an Intel Core Ultra 5 245K, 2.0.0 took **87.1% less time** to transcribe a batch of 15 Persian WAV files after model loading. Both versions used the same nine verified model assets. The [1.0.0 source](https://github.com/reza-qalekhani/rq-translator-tool/tree/v1.0.0) ran its original UI and worker in headless Chrome 159 through a test HTTP server replacing the launcher. The [2.0.0 portable release](https://github.com/reza-qalekhani/rq-translator-tool/releases/tag/v2.0.0) ran in WebView2 159 with native inference. No fallback worker started in these 2.0.0 trials.

| Measurement | 1.0.0 | 2.0.0 |
|---|---:|---:|
| First upload, 16.98 s WAV | 3,291 ms | 600 ms |
| Same upload, median of five repeats | 3,350 ms | 362 ms |
| 15 distinct files, 216.9 s of audio, model already loaded | 44.20 s | 5.72 s |
| Median per file in that batch | 2,843 ms | 359 ms |
| First greeting translation | 546 ms | 305 ms |
| Greeting, repeated | 458 ms | 119 ms |
| Travel instructions, repeated | 648 ms | 299 ms |
| Meeting instructions, repeated | 737 ms | 365 ms |
| Simulated recording, Stop to editable text | 367 ms | 140 ms |

Timing began at the button click and ended when editing resumed. It includes decoding and inference but excludes launch, model downloads, file selection and final painting. First requests are single observations. The fifth repeat of the first file also starts the batch, followed by 14 other files. Repeated translations are medians of five cycles through the [three prompts](inputs.txt). The 30-second model cache in 2.0.0 benefits closely spaced requests. The batch speedup does not predict first-use latency.

The sample used the first 15 WAVs with matching references in the [Google FLEURS Persian test archive](https://huggingface.co/datasets/google/fleurs/tree/main/data/fa_ir). Both versions returned identical text on every file. Across the sample, both required 30 word edits per 335 reference words (8.96% WER) and 22 character edits per 1,349 reference characters (1.63% CER). Scoring used column four of test.tsv, Unicode NFKC, Persian kaf and yeh, punctuation as boundaries and removal of other marks including zero-width non-joiners. Word scoring split on whitespace. Character scoring omitted spaces. Both rates pool Levenshtein edits across files. Word boundaries in time differed by up to 160 ms between engines. No reference timings were available to judge alignment.

Two English translations matched exactly. The meeting prompt yielded “the report from last week” versus “last week's report”. Three prompts cannot establish a translation quality trend. For live input, three paced replays per version of 10051486205118679596.wav (11.22 s, 2,048-sample blocks at 16 kHz) produced the same final text. This bypassed physical microphone latency.

In a separate pass with three uploads of the same file and one translation per prompt, sampled peak process-tree private memory was 511 vs 416 MiB. After about 34 seconds idle it was 281 vs 276 MiB. CPU time grew by about 13.6 vs 5.8 CPU-seconds. Sampling roughly every 0.2 s can miss peaks and exited processes. Chrome and WebView2 have different overhead. These estimates exclude the launcher, test server and controller. Private bytes measure committed memory, not resident RAM.

This small read-speech sample does not cover long meetings, noise or other hardware. The scripts and CSV below document earlier engineering tests and do not reproduce the release comparison.

![Persian chart summarizing transcription, translation and simulated recording results](../rq-benchmark.webp)

## Phase 3 • Native inference evaluation

The desktop app uses native TinyASR for file and live transcription and native TinyTranslate for manual translation. Both retain the WebAssembly worker as a fallback. The measurements below are from the preceding standalone comparison. The standalone benchmark never edits the app or model folder.

## Repeated results

Intel Core Ultra 5 245K, Windows x64, Rust 1.101.0 release profile. The WebView2 baseline ran the actual 1.2.0 desktop worker. Its worker, model manifest and Rust runtime are unchanged in 1.2.1. Each cell below is the median of five fresh model loads after one warm-up, in milliseconds. See [individual trials](timings.csv). Round 0 is the warm-up for synthetic runs.

| Workload | WebView2 WASM | Rust 1 thread | Rust 4 threads |
|---|---:|---:|---:|
| Short Persian greeting | 754 | 299 | 252 |
| Travel and train times | 943 | 598 | 377 |
| Meeting instructions | 1,020 | 737 | 439 |
| File transcription, 19.45 s | 4,321 | 1,129 | 681 |
| Streaming session ready | 589 | 239 | 227 |
| Streaming replay, unpaced, including setup | 19,781 | 13,150 | 6,596 |

The worker receives prepared PCM or text, loads compressed assets, runs inference and returns results. Rust reads the same compressed assets directly, without desktop IPC or UI rendering. Timings include model setup and exclude audio decoding, process startup and microphone capture. Native results estimate the opportunity for integration. An integrated app will incur additional costs. Runs were sequential, with warm filesystem caches. Memory, energy, other CPUs and very long inputs remain unmeasured.

Both native configurations produced identical English across runs. Two of three translations matched WASM exactly. The third used “last week's report” where WASM used “the report from last week”. File transcripts from synthetic speech differed across engines in every measured round. Both struggled with pronunciation. Live results also varied across repeated runs. Unpaced replay measures processing throughput. It does not measure microphone response time.

## Human speech check

The [Google FLEURS](https://huggingface.co/datasets/google/fleurs) Persian test recording 10051486205118679596.wav (ID 1966, 11.22 s) is used locally with no audio redistributed. In the first trial all three engines returned the same 16 words, join flags and timestamps within 5 ms in both modes. This establishes agreement on one recording, not general accuracy.

| Single playback | WebView2 WASM | Rust 1 thread | Rust 4 threads |
|---|---:|---:|---:|
| File transcription (ms) | 2,569 | 689 | 474 |
| Streaming ready (ms) | 594 | 243 | 241 |
| Final result after scheduled end (ms) | 593 | 347 | 133 |

The second playback used the 1.2.1 desktop build. The same 16 words and timings matched again. File processing took 2,550 / 671 / 468 ms and final lag was 708 / 345 / 135 ms respectively. The CSV labels these FLEURS trials 0 and 1.

The live check feeds 2,048-sample blocks at 16 kHz after session initialization. Final lag subtracts setup and clip duration from elapsed time, so it includes scheduling delays and outstanding computation. Both engines emitted partial updates. Native counts engine events while the worker reports changed text, so counts are not comparable.

## Decision criteria

For broader live speech validation, compare more Persian speakers, accents, pauses and noise on representative hardware. Review transcript errors against references, word boundaries and translation meaning. Measure desktop IPC, peak memory, cancellation and sustained latency. Test the WebAssembly fallback. Verify live partials, commit and replacement events, editable timed words, synchronized playback, upload, microphone capture and manual translation in the integrated app.

## Reproduce

Use Windows x64 with PowerShell 7.4+, Python 3, Node 26, WebView2 and Rust MSVC. Build the release executable per the project README, install the nine verified files in the repository models folder and close RQ Translator. From the repository root run these commands in a fresh shell.

```powershell
python -m pip install --target src-tauri/target/phase3/voice espeakng-loader==0.2.4
$env:PYTHONPATH = (Resolve-Path src-tauri/target/phase3/voice).Path
python benchmarks/prepare.py
pwsh -NoProfile -File benchmarks/run.ps1
```

Preparation checks local SHA-256 values and fetches source files from [TinyASR](https://github.com/dkaraush/tinyasr/tree/c2e03f26442ab2e4b9e14c3919a85eede2f86d84) and [TinyTranslate](https://github.com/dkaraush/tinytranslate/tree/7a5531ca12c0712394664dd7dc9f94d888c9a6c5) at the revisions in tools/models.csv. It also checks the public test WAV against a pinned digest. The initial Rust build may download crates. All inference is local. The runner temporarily uses local WebView2 debugging on port 39721 for an isolated executable copy. Generated files and per-run JSONL output stay under src-tauri/target/phase3. The included CSV is a snapshot.

The synthetic clip uses the three [inputs](inputs.txt) synthesized by eSpeak NG and resampled to mono 16 kHz float32. Both engines use ASR beam 1, file blocks of 80,000 samples, translation beam 4, HTML mode and control mask 0. No application dependencies or runtime settings change.

## Phase 3A integration check

After preparing the public sample above, run `cargo test --manifest-path src-tauri/Cargo.toml --release --features custom-protocol --locked persian_upload -- --ignored` from the repository root. This checks the production decoder across three blocks. The desktop source is pinned in `src-tauri/vendor/tinyasr` to the [benchmarked revision](https://github.com/dkaraush/tinyasr/tree/c2e03f26442ab2e4b9e14c3919a85eede2f86d84). Only its Rust source, Cargo manifest, README and Apache license are included. Keep this revision aligned with the file worker in `tools/models.csv`.

On the same PC, uploading the 11.22 s FLEURS sample as WAV through WebView2 took 515, 509, 514 and 506 ms from starting recognition to the editor becoming available. Forcing a native failure took 2,574 ms including the WebAssembly retry. The native runs used no worker and returned all 16 words with start and end times within 5 ms of the worker output. These measurements cover a single speaker and file.

## Phase 3B integration check

The Rust command uses the [benchmarked TinyTranslate revision](https://github.com/dkaraush/tinytranslate/tree/7a5531ca12c0712394664dd7dc9f94d888c9a6c5) in `src-tauri/vendor/tinytranslate`. With the five translation packs in the repository models folder, run `cargo test --manifest-path src-tauri/Cargo.toml --release --features custom-protocol --locked persian_translation -- --ignored`.

On the same PC, median times from clicking Translate to the controls becoming available were 280, 383 and 421 ms across three runs per input. The three English results matched the standalone native benchmark. A simulated native error and an empty native response each triggered one WebAssembly retry with the edited text. The longer input took 1,040 and 1,031 ms respectively through that fallback.

## Phase 3C integration check

Run `cargo test --manifest-path src-tauri/Cargo.toml --release --features custom-protocol --locked persian_live -- --ignored` with the same fixture as Phase 3A. This replays 2,048-sample blocks and checks interim text and final timed words.

In WebView2, a simulated microphone played the 11.22 s Persian sample in real time. Native recognition displayed interim text and returned 16 timed words 142 ms after Stop. Forcing an error on the 40th request started one WebAssembly worker. It recovered all 16 words from the buffered recording and finished 3,226 ms after Stop. Both runs left the transcript editable and English blank until manual translation. These are individual runs with one speaker, excluding physical device latency.

## Phase 3D cache and memory check

On the same PC, start the release executable with all nine models installed. Upload the 11.22 s FLEURS WAV five times, then manually translate the first line of `inputs.txt` five times. Measure from click to controls enabled. Wait 34 seconds and repeat each operation once. Check all 16 timed words and the English result on every run. No WebAssembly worker started during this test.

| Operation | First | Median of next four | After idle |
| --- | ---: | ---: | ---: |
| File transcription | 504 ms | 239 ms | 483 ms |
| Short translation | 258 ms | 76 ms | 254 ms |

In the 1.5.0 baseline run, the first upload took 530 ms and the first translation took 282 ms. Repeated requests loaded the models again. Caching trades additional short-term memory for faster repeat requests. Windows private bytes for the native process were about 5 MiB before inference, 114 MiB with both engines warm and 11 MiB after idle expiry. Peak working set for the first five uploads and translations increased from 142 to 157 MiB. These measurements exclude WebView2 child processes. Mono uploads now use the decoded channel directly, avoiding a second full-length mono render. Stereo still uses the original downmix.

Run `cargo test --manifest-path src-tauri/Cargo.toml --release --features custom-protocol --locked cache_reuses` to check reuse, expiry, directory changes and failure recovery without downloading models.

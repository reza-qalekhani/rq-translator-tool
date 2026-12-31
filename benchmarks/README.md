# Phase 3 • Native inference evaluation

Keep WebAssembly as the production engine for now. Four-thread native TinyASR is the strongest candidate for a desktop trial. Test file transcription first because it has the largest measured gain and avoids changing the live recording loop. The standalone benchmark never edits the app, model folder or browser launcher.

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

Before switching, compare more Persian speakers, accents, pauses and noise on representative hardware. Review transcript errors against references, word boundaries and translation meaning. Measure desktop IPC, peak memory, cancellation and sustained latency. Keep the existing browser worker and a tested desktop fallback. Verify live partials, commit and replacement events, editable timed words, synchronized playback, upload, microphone capture and manual translation in the integrated app.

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

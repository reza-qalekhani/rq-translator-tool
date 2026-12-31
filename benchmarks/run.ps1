# Run from a fresh PowerShell 7.4+ process after preparing the fixtures.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location "$PSScriptRoot/../src-tauri/target/phase3"
if (Get-Process rq-translator -ErrorAction SilentlyContinue) { throw 'Close RQ Translator before running.' }
if (Get-NetTCPConnection -LocalPort 39721 -State Listen -ErrorAction SilentlyContinue) { throw 'Benchmark port in use.' }
$env:CARGO_TARGET_DIR = "$PWD/build"
cargo build --locked --release --manifest-path "$PSScriptRoot/Cargo.toml"
$exe = "$PWD/build/release/rq-engine-bench.exe"
$desktop = "$PWD/desktop-$PID"
New-Item "$desktop/models" -ItemType Directory | Out-Null
Copy-Item ../release/rq-translator.exe $desktop
Import-Csv ../../../tools/models.csv | ForEach-Object { Copy-Item "../../../models/$($_.name)" "$desktop/models" }
Copy-Item "$PSScriptRoot/inputs.txt" .
python "$PSScriptRoot/speech.py"
function Measure-WebWorker([string]$mode, [string]$output) {
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=39721'
    $env:WEBVIEW2_USER_DATA_FOLDER = "$desktop/profile"
    $app = Start-Process "$desktop/rq-translator.exe" -WindowStyle Hidden -PassThru
    try {
        node "$PSScriptRoot/wasm.mjs" $mode > $output
    } finally {
        if (!$app.HasExited) { [void]$app.CloseMainWindow(); [void]$app.WaitForExit(5000) }
        if (!$app.HasExited) { throw 'Benchmark window is still running.' }
    }
}
& $exe 1 > native.jsonl
Measure-WebWorker batch wasm.jsonl
& $exe 4 > native4.jsonl
Measure-WebWorker real real-wasm.jsonl
& $exe 1 real > real-1.jsonl
& $exe 4 real > real-4.jsonl
python -X utf8 "$PSScriptRoot/compare.py"

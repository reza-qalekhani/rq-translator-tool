# Run in the source checkout after building the Windows x64 NSIS bundle.
#requires -Version 7.2
param(
    [Parameter(Mandatory)][string]$OutputDirectory,
    [switch]$DownloadModels
)
$ErrorActionPreference = 'Stop'
$root = (Get-Location).Path
$version = (Get-Content -LiteralPath VERSION -Raw).Trim()
if ($version -notmatch '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$') { throw 'Invalid VERSION' }
$prefix = "RQ-Translator-$version"
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'src-tauri/target' }
$exe = (Resolve-Path -LiteralPath "$target/release/rq-translator.exe").Path
$installer = "$target/release/bundle/nsis/RQ Translator_${version}_x64-setup.exe"
foreach ($path in $exe, $installer) {
    if ((Get-Item -LiteralPath $path).VersionInfo.ProductVersion -cne $version) {
        throw "Version mismatch in $path"
    }
}
if (Test-Path -LiteralPath $OutputDirectory) { throw 'Choose a new output directory' }
$manifest = @(Import-Csv -LiteralPath tools/models.csv)
if (!$manifest.Count) { throw 'Empty model manifest' }
$models = @{}
foreach ($model in $manifest) {
    if ($model.name -notmatch '^[a-z0-9_-]+(\.[a-z0-9_-]+)+$') { throw 'Invalid model filename' }
    $path = Join-Path $root "models/$($model.name)"
    if ($DownloadModels) {
        $path = Join-Path $env:RUNNER_TEMP ("rq-" + $model.name)
        curl.exe --disable --fail --location --proto '=https' --retry 3 --connect-timeout 30 --output $path $model.url
        if ($LASTEXITCODE) { throw "Download failed for $($model.name)" }
    }
    if ((Get-Item -LiteralPath $path).Length -ne [long]$model.bytes -or
        (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $model.sha256) {
        throw "Invalid model: $($model.name)"
    }
    $models.Add("models/$($model.name)", $path)
}

$output = (New-Item -ItemType Directory -Path $OutputDirectory).FullName
function Write-Package([string]$Name, [hashtable]$Files) {
    $path = Join-Path $output "$prefix-$Name.zip"
    $zip = [IO.Compression.ZipFile]::Open($path, 'Create')
    try {
        foreach ($entry in $Files.Keys | Sort-Object) {
            $level = if ($entry.StartsWith('models/')) { 'NoCompression' } else { 'Optimal' }
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $Files[$entry], $entry, $level)
        }
    } finally { $zip.Dispose() }

    $zip = [IO.Compression.ZipFile]::OpenRead($path)
    try {
        if ($zip.Entries.Count -ne $Files.Count) { throw "Unexpected entries in $Name" }
        foreach ($entry in $Files.Keys) {
            $stream = $zip.GetEntry($entry).Open()
            try {
                $actual = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash
                $expected = if ($entry.StartsWith('models/')) {
                    ($manifest | Where-Object { "models/$($_.name)" -eq $entry }).sha256
                } else { (Get-FileHash -LiteralPath $Files[$entry] -Algorithm SHA256).Hash }
                if ($actual -ne $expected) { throw "Invalid $entry in $Name" }
            } finally { $stream.Dispose() }
        }
    } finally { $zip.Dispose() }
}

# Select files explicitly so local caches, partial downloads and consent never ship.
$common = @{}
foreach ($file in 'README.md','README.en.md','LICENSE','VERSION','rq-translator-screenshot.webp','rq-benchmark.webp',
                  'licenses/Apache-2.0.txt','licenses/Vazirmatn-OFL.txt') {
    $common[$file] = Join-Path $root $file
}
$portable = $common + @{'rq-translator.exe' = $exe}
Write-Package 'Windows-x64-Portable' $portable
Write-Package 'Windows-x64-Portable-With-Models' ($portable + $models)
Copy-Item -LiteralPath $installer -Destination "$output/$prefix-Windows-x64-Setup.exe"
Get-ChildItem -LiteralPath $output -File | Sort-Object Name | ForEach-Object {
    "$((Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant())  $($_.Name)"
} | Set-Content -LiteralPath "$output/$prefix-SHA256SUMS.txt" -Encoding ascii

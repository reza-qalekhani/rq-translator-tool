$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
New-Item frontend/models -ItemType Directory -Force | Out-Null
Copy-Item ../src/*, ../assets/Vazirmatn.woff2, ../VERSION frontend
foreach ($page in 'frontend/index.html','frontend/setup.html') {
    $html = [IO.File]::ReadAllText((Join-Path $PSScriptRoot $page))
    $html = $html.Replace('<html ', '<html class="desktop" ')
    $html.Replace("connect-src 'self'", "connect-src 'self' ipc: http://ipc.localhost https://ipc.localhost") | Set-Content $page -Encoding UTF8
}
# The webview replaces these placeholders with verified local files at request time.
foreach ($model in Import-Csv ../tools/models.csv) {
    [IO.File]::WriteAllBytes("$PSScriptRoot/frontend/models/$($model.name)", @())
}

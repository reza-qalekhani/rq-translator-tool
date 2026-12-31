$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
New-Item frontend/models -ItemType Directory -Force | Out-Null
Copy-Item ../src/*, ../assets/Vazirmatn.woff2, ../VERSION frontend
# The webview replaces these placeholders with verified local files at request time.
foreach ($model in Import-Csv ../tools/models.csv) {
    [IO.File]::WriteAllBytes("$PSScriptRoot/frontend/models/$($model.name)", @())
}

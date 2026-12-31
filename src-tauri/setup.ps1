$ErrorActionPreference = 'Stop'
$WarningPreference = 'SilentlyContinue'
. "$PSScriptRoot\prepare.ps1"
. "$PSScriptRoot\download.ps1"
try {
    while ($null -ne ($route = [Console]::ReadLine())) {
        if ($route -ne '/session' -and !(Set-DownloadState $route)) {
            [Console]::WriteLine('null')
            continue
        }
        if ($setup.state -in 'running','verifying') { Update-Transfer }
        [Console]::WriteLine((ConvertTo-Json $setup -Depth 4 -Compress))
        if ($setup.state -eq 'ready') { break }
    }
} finally {
    Stop-Transfer
    Unlock-Downloads
}

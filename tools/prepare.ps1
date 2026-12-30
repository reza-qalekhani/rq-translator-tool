$ErrorActionPreference = 'Stop'
Import-Module "$PSHOME\Modules\Microsoft.PowerShell.Utility"
Set-Location -LiteralPath (Split-Path $PSScriptRoot -Parent)
$root = (Get-Location).Path
$folder = Join-Path $root 'models'
$manifest = "$PSScriptRoot\models.csv"
$models = Import-Csv -LiteralPath $manifest
$setup = @{ state = 'ready'; index = 0; completed = 0L; received = 0L }
$missing = @(foreach ($model in $models) {
    $path = Join-Path $folder $model.name
    if (Test-Path -LiteralPath $path -PathType Leaf) {
        if ((Get-FileHash -LiteralPath $path).Hash -ne $model.sha256) {
            $setup.state = 'invalid'
            $setup.file = $model.name
            break
        }
    } else { $model }
})

# Approval covers only this user's pending files in this installation and manifest.
$receipt = Join-Path $folder '.download-consent'
if ($missing.Count -and $setup.state -eq 'ready') {
    $setup.state = 'consent'
    $setup.count = $missing.Count
    $setup.total = ($missing | Measure-Object -Property bytes -Sum).Sum
    $setup.items = @(foreach ($model in $missing) {
        $part = [IO.FileInfo]::new((Join-Path $folder "$($model.name).part"))
        $saved = if ($part.Exists -and $part.Length -le [long]$model.bytes) { $part.Length } else { 0L }
        @{ name = $model.name; bytes = [long]$model.bytes; saved = $saved }
    })
    $setup.received = $setup.items[0].saved
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    $scope = "$identity|$root|$((Get-FileHash -LiteralPath $manifest).Hash)"
    if ([IO.File]::Exists($receipt)) {
        $approved = [IO.File]::ReadAllLines($receipt)
        if ($approved[0] -eq $scope -and !($missing.name | Where-Object { $_ -notin $approved })) {
            $setup.state = 'running'
        }
    }
} elseif ($setup.state -eq 'ready' -and [IO.File]::Exists($receipt)) {
    [IO.File]::Delete($receipt)
}

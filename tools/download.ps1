# Advance one download at a time without blocking HTTP requests or tab disconnects.
$transfer = @{}
function Lock-Downloads {
    if (!$script:downloadLock) {
        $script:downloadLock = [IO.FileStream]::new("$folder\.download.lock", 'OpenOrCreate', 'ReadWrite', 'None', 4096, 'DeleteOnClose')
    }
}

function Unlock-Downloads {
    if ($script:downloadLock) {
        $script:downloadLock.Dispose()
        $script:downloadLock = $null
    }
}

function Stop-Transfer {
    if ($transfer.process) {
        if (!$transfer.process.HasExited) {
            $transfer.process.Kill()
            $transfer.process.WaitForExit()
        }
        $transfer.process.Dispose()
    }
    if ($transfer.temp) {
        $part = [IO.FileInfo]::new($transfer.temp)
        $setup.received = if ($part.Exists) { $part.Length } else { 0L }
    }
    $transfer.Clear()
}

function Update-Transfer {
    $model = $missing[$setup.index]
    $setup.file = $model.name
    $path = Join-Path $folder $model.name
    try {
        if (!$transfer.temp) {
            Lock-Downloads
            $transfer.temp = "$path.part"
            $part = [IO.FileInfo]::new($transfer.temp)
            if ($part.Exists -and $part.Length -ge [long]$model.bytes) {
                $setup.state = 'verifying'
                $setup.received = [long]$model.bytes
                return
            }
            $info = [Diagnostics.ProcessStartInfo]::new("$env:SystemRoot\System32\curl.exe")
            $info.UseShellExecute = $false
            $info.CreateNoWindow = $true
            $info.Arguments = '--disable --silent --fail --location --proto =https --continue-at - --connect-timeout 20 --speed-limit 1 --speed-time 45 --output "{0}" "{1}"' -f $transfer.temp, $model.url
            $transfer.process = [Diagnostics.Process]::Start($info)
            return
        }
        if ($setup.state -ne 'verifying') {
            $part = [IO.FileInfo]::new($transfer.temp)
            if ($part.Exists) { $setup.received = [Math]::Min($part.Length, [long]$model.bytes) }
            if (!$transfer.process.HasExited) { return }
            if ($transfer.process.ExitCode -eq 33) {
                $setup.state = 'restart'
                [IO.File]::Delete($receipt)
                Stop-Transfer
                return
            }
            if ($transfer.process.ExitCode -ne 0) { throw 'Download failed' }
            $setup.state = 'verifying'
            return
        }
        if ((Get-FileHash -LiteralPath $transfer.temp).Hash -ne $model.sha256) {
            $setup.state = 'restart'
            [IO.File]::Delete($receipt)
            Stop-Transfer
            return
        }
        [IO.File]::Move($transfer.temp, $path)
        Stop-Transfer
        $setup.completed += [long]$model.bytes
        $setup.index++
        if ($setup.index -eq $missing.Count) {
            [IO.File]::Delete($receipt)
            $setup.state = 'ready'
            Unlock-Downloads
        } else {
            $setup.file = $missing[$setup.index].name
            $setup.received = $setup.items[$setup.index].saved
            $setup.state = 'running'
        }
    } catch {
        Write-Warning $_.Exception.Message
        $setup.state = 'failed'
        Stop-Transfer
    }
}

function Set-DownloadState($route) {
    if ($route -eq '/cancel' -and $setup.state -in 'running','verifying','failed') {
        Stop-Transfer
        [IO.File]::Delete($receipt)
        Unlock-Downloads
        $setup.state = 'cancelled'
    } elseif (($route -eq '/approve' -and $setup.state -in 'consent','failed','cancelled') -or
              ($route -eq '/restart' -and $setup.state -eq 'restart')) {
        try {
            [IO.Directory]::CreateDirectory($folder) | Out-Null
            Lock-Downloads
            if ($route -eq '/restart') {
                [IO.File]::Delete((Join-Path $folder "$($setup.file).part"))
                $setup.received = 0L
            }
            [IO.File]::WriteAllLines($receipt, [string[]](@($scope) + $missing.name))
            $setup.state = 'running'
        } catch {
            $setup.state = 'failed'
        }
    } else {
        return $false
    }
    return $true
}

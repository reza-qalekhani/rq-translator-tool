param([switch]$NoBrowser)
$ErrorActionPreference = 'Stop'
# The server owns the mutex until shutdown, including model checks and setup.
$instance = [Threading.Mutex]::new($false, 'Local\RQTranslator')
try {
    if (!$instance.WaitOne(0)) {
        if ($NoBrowser) { return }
        . "$PSScriptRoot\focus.ps1"
        # A second launch may arrive while the browser is starting or the last tab is closing.
        for ($attempt = 0; $attempt -lt 6; $attempt++) {
            if (Show-TranslatorTab) { return }
            if ($instance.WaitOne(1000)) { break }
        }
        if ($attempt -eq 6) { return }
    }
} catch [Threading.AbandonedMutexException] {
    # Windows transferred ownership after an unexpected exit.
}
. "$PSScriptRoot\prepare.ps1"
. "$PSScriptRoot\download.ps1"

$files = @{
    '/' = 'src/index.html'
    '/VERSION' = 'VERSION'
    '/Vazirmatn.woff2' = 'assets/Vazirmatn.woff2'
}
foreach ($name in 'version.js','setup.js','app.js','sync.js','worker.js','microphone.js') {
    $files["/$name"] = "src/$name"
}
foreach ($model in $models) {
    $files["/models/$($model.name)"] = "models/$($model.name)"
}
$types = @{
    '.html' = 'text/html; charset=utf-8'
    '.js' = 'text/javascript; charset=utf-8'
    '.woff2' = 'font/woff2'
    '.wasm' = 'application/wasm'
    '.gz' = 'application/gzip'
}
try {
    for ($attempt = 1; $attempt -le 5; $attempt++) {
        $listener = [Net.HttpListener]::new()
        $url = "http://localhost:$(Get-Random -Minimum 49152 -Maximum 65536)/"
        $listener.Prefixes.Add($url)
        try {
            $listener.Start()
            break
        } catch {
            $listener.Close()
            if ($attempt -eq 5) { throw }
        }
    }
    Write-Host $url
    if (!$NoBrowser) { Start-Process $url }
    $tabs = [Collections.Generic.List[Net.HttpListenerResponse]]::new()
    $deadline = [DateTime]::UtcNow.AddSeconds(90)
    $pending = $listener.GetContextAsync()
    while ($listener.IsListening) {
        $active = $setup.state -in 'running','verifying'
        $delay = if ($active) { 150 } else { 1000 }
        if (!$pending.Wait($delay)) {
            if ($tabs.Count -and $active) { Update-Transfer }
            $json = ConvertTo-Json $setup -Depth 4 -Compress
            $ping = [Text.Encoding]::UTF8.GetBytes("data: $json`n`n")
            # A closed tab or crashed browser stops accepting event-stream writes.
            foreach ($tab in $tabs.ToArray()) {
                try {
                    $tab.OutputStream.Write($ping, 0, $ping.Length)
                    $tab.OutputStream.Flush()
                } catch {
                    $tab.Abort()
                    [void]$tabs.Remove($tab)
                    $deadline = [DateTime]::UtcNow.AddSeconds(3)
                }
            }
            if (!$tabs.Count -and $transfer.temp) {
                Stop-Transfer
                Unlock-Downloads
                $setup.state = 'running'
            }
            if (!$tabs.Count -and [DateTime]::UtcNow -ge $deadline) { break }
            continue
        }
        $context = $pending.Result
        $pending = $listener.GetContextAsync()
        $request = $context.Request
        $response = $context.Response
        try {
            $route = $request.Url.AbsolutePath
            if ($request.IsLocal -and $request.HttpMethod -eq 'POST' -and
                $request.Headers['Origin'] -eq $url.TrimEnd('/') -and $route -in '/cancel','/approve','/restart') {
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
                    $response.StatusCode = 409
                    continue
                }
                $response.StatusCode = 204
                continue
            }
            if (!$request.IsLocal -or $request.HttpMethod -ne 'GET') {
                $response.StatusCode = 403
                continue
            }
            $response.Headers['Cache-Control'] = 'no-store'
            $response.Headers['Cross-Origin-Resource-Policy'] = 'same-origin'
            if ($route -eq '/session') {
                if ($request.Headers['Accept'] -ne 'text/event-stream' -or
                    ($request.Headers['Origin'] -and $request.Headers['Origin'] -ne $url.TrimEnd('/'))) {
                    $response.StatusCode = 403
                    continue
                }
                $response.ContentType = 'text/event-stream'
                $response.SendChunked = $true
                $tabs.Add($response)
                continue
            }
            $file = $files[$route]
            if ($setup.state -ne 'ready') {
                if ($route -eq '/') { $file = 'src/setup.html' }
                if ($route -like '/models/*') { $file = $null }
            }
            if (!$file) {
                $response.StatusCode = 404
                continue
            }
            $response.Headers['X-Frame-Options'] = 'DENY'
            $response.ContentType = if ($file -eq 'VERSION') { 'text/plain; charset=utf-8' } else { $types[[IO.Path]::GetExtension($file)] }
            $source = [IO.File]::OpenRead((Join-Path $root $file))
            try {
                $response.ContentLength64 = $source.Length
                $source.CopyTo($response.OutputStream)
            } finally {
                $source.Dispose()
            }
        } catch {
            Write-Warning $_.Exception.Message
        } finally {
            if (!$tabs.Contains($response)) { $response.Close() }
        }
    }
} finally {
    $listener.Close()
    Stop-Transfer
    Unlock-Downloads
    $instance.ReleaseMutex()
    $instance.Dispose()
}

$script:SlowMs = 30000
function Read-Shared([string]$Path) {
    if (-not $Path) { return "" }
    try {
        $fs = [IO.File]::Open($Path, "Open", "Read", "ReadWrite, Delete")
        try { (New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd() } finally { $fs.Dispose() }
    } catch { "" }
}
function Shared-Lines([string]$Path) { @((Read-Shared $Path) -split "`r?`n" | Where-Object { $_ }) }

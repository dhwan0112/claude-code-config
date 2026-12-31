$script:SlowMs = 30000
function Try-ReadShared([string]$Path, [ref]$Why) {
    if (-not $Path) { $Why.Value = "empty path"; return $null }
    try {
        $fs = [IO.File]::Open($Path, "Open", "Read", "ReadWrite, Delete")
        try { (New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd() } finally { $fs.Dispose() }
    } catch {
        $Why.Value = $_.Exception.Message
        $null
    }
}
function Read-Shared([string]$Path) {
    $why = ""
    $t = Try-ReadShared $Path ([ref]$why)
    if ($null -eq $t) { "" } else { $t }
}
function Shared-Lines([string]$Path) { @((Read-Shared $Path) -split "`r?`n" | Where-Object { $_ }) }

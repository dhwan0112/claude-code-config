$HeavyLabel = ""; $HeavyCmd = @($args)
if ($HeavyCmd.Count -ge 2 -and $HeavyCmd[0] -eq '-Label') { $HeavyLabel = $HeavyCmd[1]; $HeavyCmd = @($HeavyCmd | Select-Object -Skip 2) }

function Get-HaettyHeavySh {
    if ($env:HAETTY_HEAVY_SH -match '^([^:]+):(/.+)$') { return @($Matches[1], $Matches[2]) }
    $p = (Resolve-Path -LiteralPath $PSScriptRoot -ErrorAction SilentlyContinue).ProviderPath
    if ($p -match '^\\\\wsl(?:\.localhost|\$)\\([^\\]+)(\\.*)$') {
        $sh = ($Matches[2] -replace '\\', '/') + "/heavy.sh"
        return @($Matches[1], $sh)
    }
    throw "heavy.ps1: tools/heavy.sh not found (run from the WSL checkout, or set HAETTY_HEAVY_SH=<distro>:<path>)"
}

function Test-HaettyHeavyWsl {
    try { [void](Get-HaettyHeavySh); $true } catch { $false }
}

function Get-HaettyHeavyWinDir {
    if ($env:HAETTY_HEAVY_WINDIR) { return $env:HAETTY_HEAVY_WINDIR }
    Join-Path $env:PUBLIC "haetty-heavy"
}

function Get-HaettyHeavyCount {
    if ($env:HAETTY_HEAVY_SLOTS -match '^\d+$' -and [int]$env:HAETTY_HEAVY_SLOTS -gt 0) { return [int]$env:HAETTY_HEAVY_SLOTS }
    2
}

function Start-HaettyHeavyHold([string]$Text) {
    $d, $sh = Get-HaettyHeavySh
    $psi = New-Object System.Diagnostics.ProcessStartInfo "wsl.exe"
    $t = $Text -replace '["\\`]', ''
    $psi.Arguments = "-d $d --exec bash `"$sh`" --hold `"windows: $t`""
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true
    $w = @(($env:WSLENV -split ':') | Where-Object { $_ })
    foreach ($v in "HAETTY_HEAVY_DIR", "HAETTY_HEAVY_SLOTS") { if ((Test-Path "env:$v") -and $w -notcontains $v) { $w += $v } }
    $psi.Environment["WSLENV"] = $w -join ':'
    $p = [System.Diagnostics.Process]::Start($psi)
    $line = $p.StandardOutput.ReadLine()
    if ($line -notmatch '^SLOT (\d+) WAITED (\d+)$') { throw "heavy.ps1: no slot from heavy.sh ($line)" }
    if ([int]$Matches[2] -gt 0) { Write-Host "heavy: slot $($Matches[1]) after $($Matches[2]) s: $Text" }
    $p | Add-Member -NotePropertyName Slot -NotePropertyValue $Matches[1] -PassThru
}

function Add-HaettyHeavyLog([string]$Dir, [string]$Line) {
    for ($i = 0; $i -lt 20; $i++) {
        try { [System.IO.File]::AppendAllText((Join-Path $Dir "heavy.log"), "$Line`n"); return } catch { Start-Sleep -Milliseconds 50 }
    }
}

function Open-HaettyHeavyFile([string]$Path) {
    try { [System.IO.File]::Open($Path, 'OpenOrCreate', 'ReadWrite', 'Read') } catch { $null }
}

function Start-HaettyHeavyFile([string]$Text) {
    $dir = Get-HaettyHeavyWinDir
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $n = Get-HaettyHeavyCount
    $t0 = Get-Date; $told = $false
    while ($true) {
        for ($i = 1; $i -le $n; $i++) {
            $fs = Open-HaettyHeavyFile (Join-Path $dir "slot-$i.lock")
            if (-not $fs) { continue }
            $waited = [int]((Get-Date) - $t0).TotalSeconds
            $now = (Get-Date).ToString('s')
            $bytes = [System.Text.Encoding]::UTF8.GetBytes("$PID`t$now`t$Text`n")
            $fs.SetLength(0); $fs.Write($bytes, 0, $bytes.Length); $fs.Flush()
            Add-HaettyHeavyLog $dir "$now`tstart`tslot $i`tpid $PID`twaited $waited s`t$Text"
            if ($waited -gt 0) { Write-Host "heavy: slot $i after $waited s: $Text" }
            return [pscustomobject]@{ Slot = "$i"; Stream = $fs; Dir = $dir; Text = $Text }
        }
        if (-not $told) { Write-Host "heavy: all $n slots in use, waiting: $Text"; $told = $true }
        Start-Sleep -Milliseconds 500
    }
}

function Get-HaettyHeavyStatus {
    $dir = Get-HaettyHeavyWinDir
    $busy = 0
    for ($i = 1; $i -le (Get-HaettyHeavyCount); $i++) {
        $f = Join-Path $dir "slot-$i.lock"
        if (-not (Test-Path -LiteralPath $f)) { continue }
        $fs = Open-HaettyHeavyFile $f
        if ($fs) { $fs.Dispose(); continue }
        $busy++
        $who = try {
            $r = [System.IO.File]::Open($f, 'Open', 'Read', 'ReadWrite')
            try { (New-Object System.IO.StreamReader($r)).ReadToEnd().Trim() } finally { $r.Dispose() }
        } catch { "?" }
        "slot ${i}: $who"
    }
    $script:HaettyHeavyBusy = $busy
}

function Get-HaettyClaimFile {
    try {
        for ($d = $PSScriptRoot; $d; $d = [System.IO.Path]::GetDirectoryName($d)) {
            $g = Join-Path $d ".git"
            if ([System.IO.Directory]::Exists($g)) { return (Join-Path $g "haetty-claim") }
            if ([System.IO.File]::Exists($g)) {
                if ("$([System.IO.File]::ReadAllLines($g) | Select-Object -First 1)" -notmatch '^gitdir: (.+)$') { return $null }
                $p = $Matches[1].Trim()
                if (-not [System.IO.Path]::IsPathRooted($p)) { $p = Join-Path $d $p }
                return (Join-Path $p "haetty-claim")
            }
        }
    } catch { }
    $null
}

function Assert-HaettyClaim {
    $f = Get-HaettyClaimFile
    if (-not $f -or -not [System.IO.File]::Exists($f)) { return }
    $name = $null; $since = $null
    try {
        $r = [System.IO.File]::Open($f, 'Open', 'Read', 'ReadWrite, Delete')
        try { $name, $since = ("" + (New-Object System.IO.StreamReader($r)).ReadLine()).Split("`t")[0, 1] } finally { $r.Dispose() }
    } catch { }
    if ($name -and $env:HAETTY_CLAIM -ceq $name) {
        try { [System.IO.File]::SetLastWriteTime($f, (Get-Date)) } catch { }
        return
    }
    $why = if ($env:HAETTY_CLAIM) { "this command's name '$env:HAETTY_CLAIM' is not the holder's" } else { "this command gave no name (HAETTY_CLAIM is not set)" }
    $m = try { [int][Math]::Floor(((Get-Date) - [System.IO.File]::GetLastWriteTime($f)).TotalMinutes) } catch { $null }
    $limit = if ("$env:HAETTY_CLAIM_STALE_MIN" -match '^\d{1,9}$') { [int]$env:HAETTY_CLAIM_STALE_MIN } else { 120 }
    $seen = if ($null -eq $m) { "?" } elseif ($m -ge $limit) { "$m min ago (stale: over $limit min, the holder may have been cut off)" } else { "$m min ago" }
    if (-not $since) { $since = "?" }
    try { [System.IO.File]::AppendAllText("$f.log", "$((Get-Date).ToString('s'))`trefused`t$env:HAETTY_CLAIM`t$why`n") } catch { }
    throw "heavy: refused: $why. $(Split-Path -Parent $f) is claimed since $since, last seen $seen. Only the start that was given the holder's name in its start prompt passes, with HAETTY_CLAIM set to that name; anyone else stops here and works in another worktree. Taking it over is decided by the session that started the helpers or by the person, never by a helper: tools\worktree-claim.ps1 take-over NEWNAME REASON."
}

function Enter-HaettyHeavy([string]$Text) {
    if ($env:HAETTY_HEAVY_SLOT) { return }
    Assert-HaettyClaim
    if (Test-HaettyHeavyWsl) {
        $p = Start-HaettyHeavyHold $Text
        if (($env:WSLENV -split ':') -notcontains "HAETTY_HEAVY_SLOT") { $env:WSLENV = (@(($env:WSLENV -split ':') | Where-Object { $_ }) + "HAETTY_HEAVY_SLOT") -join ':' }
    } else {
        $p = Start-HaettyHeavyFile $Text
    }
    $env:HAETTY_HEAVY_SLOT = $p.Slot
    $global:HaettyHeavyHold = $p
}

function Exit-HaettyHeavy {
    $h = $global:HaettyHeavyHold
    if (-not $h) { return }
    if ($h -is [System.Diagnostics.Process]) {
        $h.StandardInput.Close(); [void]$h.WaitForExit(15000)
    } else {
        $h.Stream.Dispose()
        Add-HaettyHeavyLog $h.Dir "$((Get-Date).ToString('s'))`tend`tslot $($h.Slot)`tpid $PID`t`t$($h.Text)"
    }
    $global:HaettyHeavyHold = $null; Remove-Item env:HAETTY_HEAVY_SLOT -ErrorAction SilentlyContinue
}

if ($MyInvocation.InvocationName -ne '.') {
    $c = @($HeavyCmd); if ($c.Count -and $c[0] -eq '--') { $c = @($c | Select-Object -Skip 1) }
    if ($c.Count -eq 1 -and $c[0] -eq '-Status') {
        if (Test-HaettyHeavyWsl) {
            $d, $sh = Get-HaettyHeavySh; & wsl.exe -d $d --exec bash $sh --status; exit $LASTEXITCODE
        }
        Get-HaettyHeavyStatus; exit $script:HaettyHeavyBusy
    }
    if ($c.Count -eq 0) { Write-Host "usage: heavy.ps1 -Label TEXT -- CMD [ARGS] | heavy.ps1 -Status"; exit 2 }
    if (-not $HeavyLabel) { $HeavyLabel = $c -join ' ' }
    Enter-HaettyHeavy $HeavyLabel
    $rc = 1
    try { & $c[0] @($c | Select-Object -Skip 1); $rc = $LASTEXITCODE } finally { Exit-HaettyHeavy }
    exit $rc
}

# The verdict of a Windows soak series (soak.ps1). The Linux twin is scripts/e2e/soak-verdict.py: the same rule and
# numbers; scripts/e2e/soak-cases holds synthetic series that both must judge alike (test-soak-verdict.ps1 here).
#
# Rule (F0, 2026-11-08; the libghostty band, 2026-12-06):
# - threads last <= threads at 5 min + 3 (Windows' own pool threads); handles last <= handles at 5 min + 20;
#   descendants and sessions: the last sample equals the first; task worktrees 0 at the end.
# - Full, per session: a session is full from the first sample from which its scrollback rows no longer grow by
#   more than max(100 rows, 1 %) over the sample it is at (samples where it is alive). A session that never grew
#   by more than 100 rows does not count. Baseline = the latest full time over the sessions that grew. A session
#   still growing at the last sample: no baseline (FAIL).
# - Engine ghostty: libghostty keeps whole pages, so a full session's rows go up and down by a page (a sawtooth) and
#   never settle. Such a session is judged by a band instead of by growth: it FAILS only when a sample, the extra end
#   sample included, lies more than max(100 rows, 1 %) above the band's top; it is full from the first sample that
#   reaches the band's bottom (or from which it no longer grows, as above). The band comes from the engine and the
#   scrollback setting (-Limit bytes, the sessions' -Grid COLSxROWS; Get-GhosttyBand) when this pin of libghostty-vt
#   has the numbers for them; otherwise from the run's first half: per session, after its first drop of more than
#   100 rows, its lowest sample up to its highest sample plus the largest drop seen there. A session with no such
#   drop in the first half is judged by growth. Every other engine (native, or none given) is judged by growth alone.
# - From the baseline on, the window must be at least half the run, at most 1800 s (P1c: 300 s for a 600 s run), and the GUI's and the daemon's private working set at
#   the last sample at most 4 MB above their values at the baseline sample.
# - Operations: the counts of the run are done (200/50/20/10 at 3600 s, scaled as soak.ps1 scales them); the window
#   and the daemon are alive at the end.
# A series without the sessions_rows column predates this rule: not judged, FAIL.

$script:SoakTolRows = 100
$script:SoakTolFrac = 0.01
$script:SoakWindowMaxS = 1800
$script:SoakBarKb = 4096
$script:SoakOps = @(@("tabs_done", 200), @("detach_done", 50), @("tasks_done", 20), @("themes_done", 10))
# libghostty-vt 0.2.2, measured with crates/haetty-core/examples/mem.rs (2026-12-06; soak-verdict.py has the same
# numbers): a standard page is 401 408 bytes and holds 387 rows at 120 columns; a row costs 8 bytes plus 8 per
# column, so the page's bytes for rows and cells lie in SoakGhosttyGrid.
$script:SoakGhosttyPin = "0.2.2"
$script:SoakGhosttyPage = 401408
$script:SoakGhosttyGrid = @((387 * 968), (388 * 968 - 1))
$script:SoakCargoToml = Join-Path $PSScriptRoot "..\..\..\Cargo.toml"

function Get-SoakTol([double]$V) { return [Math]::Max($script:SoakTolRows, $script:SoakTolFrac * $V) }

# { Band = @(bottom, top) or $null; Note }: the scrollback rows libghostty holds once full.
function Get-GhosttyBand([long]$Limit, [string]$Grid) {
    $pin = $null
    if (Test-Path -LiteralPath $script:SoakCargoToml) {
        $m = Select-String -LiteralPath $script:SoakCargoToml -Pattern '^libghostty-vt = "=([^"]+)"' | Select-Object -First 1
        if ($m) { $pin = $m.Matches[0].Groups[1].Value }
    }
    if ($pin -ne $script:SoakGhosttyPin) { return @{ Band = $null; Note = "libghostty-vt pin $pin, the page numbers are for $($script:SoakGhosttyPin)" } }
    if ($Limit -le 0 -or $Grid -notmatch '^(\d+)x(\d+)$') { return @{ Band = $null; Note = "no scrollback limit or grid given" } }
    $cols = [long]$Matches[1]; $rows = [long]$Matches[2]
    $perRow = 8 + 8 * $cols
    $r = [Math]::Floor($script:SoakGhosttyGrid[0] / $perRow)
    if ($r -ne [Math]::Floor($script:SoakGhosttyGrid[1] / $perRow) -or $r -eq 0) { return @{ Band = $null; Note = "rows per page at $cols columns not known" } }
    $need = if ($r -ge $rows) { 1 } else { [Math]::Ceiling($rows / $r) }
    $pages = [Math]::Floor([Math]::Max($Limit, $script:SoakGhosttyPage * ($need + 1)) / $script:SoakGhosttyPage)
    $bottom = ($pages - 1) * $r + 1 - $rows
    $top = $pages * $r - $rows
    return @{ Band = @([long]$bottom, [long]$top); Note = "libghostty-vt $pin, $Limit bytes, ${cols}x${rows}: $pages pages of $r rows, $bottom..$top rows" }
}

# @(bottom, top) from the first half's samples of a session, or $null when they show no drop.
function Get-SoakEarlyBand($Rows, $Idx, $Vals, [int]$Dur) {
    $early = @()
    for ($k = 0; $k -lt $Idx.Count; $k++) { if ($Rows[$Idx[$k]].t_s -le [Math]::Floor($Dur / 2)) { $early += $Vals[$k] } }
    $first = -1; $maxDrop = 0
    for ($k = 1; $k -lt $early.Count; $k++) {
        $d = $early[$k - 1] - $early[$k]
        if ($d -gt $script:SoakTolRows) {
            if ($first -lt 0) { $first = $k }
            $maxDrop = [Math]::Max($maxDrop, $d)
        }
    }
    if ($first -lt 0) { return $null }
    $after = @($early[$first..($early.Count - 1)])
    return @([long]($after | Measure-Object -Minimum).Minimum, [long](($early | Measure-Object -Maximum).Maximum + $maxDrop))
}

# The rows of a series: numbers as ints, sessions_rows as a hashtable id -> rows; Cols: the header's names.
function Read-SoakSeries([string]$Path) {
    $raw = @(Import-Csv -LiteralPath $Path)
    $cols = if ($raw.Count) { @($raw[0].PSObject.Properties.Name) } else { @() }
    $rows = foreach ($r in $raw) {
        $o = @{}
        foreach ($p in $r.PSObject.Properties) {
            if ($p.Name -eq "sessions_rows") {
                $m = [ordered]@{}
                foreach ($part in @($p.Value -split ';' | Where-Object { $_ })) {
                    $i = $part.LastIndexOf(':')
                    $m[$part.Substring(0, $i)] = [int]$part.Substring($i + 1)
                }
                $o[$p.Name] = $m
            } else {
                $o[$p.Name] = [int]$p.Value
            }
        }
        $o
    }
    return @{ Cols = $cols; Rows = @($rows) }
}

# { Tb = baseline seconds, or $null when a session is still growing at the last sample or lies above its band;
#   Notes }
function Get-SoakBaseline($Rows, [string]$Engine = "", [long]$Limit = 0, [string]$Grid = "", [int]$Dur = 3600) {
    $ids = New-Object System.Collections.Generic.List[string]
    foreach ($r in $Rows) {
        foreach ($k in $r.sessions_rows.Keys) { if (-not $ids.Contains($k)) { $ids.Add($k) } }
    }
    $band = $null
    $notes = @()
    if ($Engine -eq "ghostty") {
        $g = Get-GhosttyBand $Limit $Grid
        $band = $g.Band
        $notes += "band: " + $g.Note
    }
    $tb = 0
    $anyFull = $false
    foreach ($sid in $ids) {
        $idx = @()
        for ($i = 0; $i -lt $Rows.Count; $i++) { if ($Rows[$i].sessions_rows.Contains($sid)) { $idx += $i } }
        $vals = @($idx | ForEach-Object { [int]$Rows[$_].sessions_rows[$sid] })
        $grew = ($vals | Measure-Object -Maximum).Maximum - $vals[0]
        if ($grew -le $script:SoakTolRows) { continue }
        $b = $band
        if ($Engine -eq "ghostty" -and $null -eq $b) {
            $b = Get-SoakEarlyBand $Rows $idx $vals $Dur
            if ($null -ne $b) { $notes += "$sid band from the first half: $($b[0])..$($b[1]) rows" }
        }
        if ($null -ne $b) {
            $limitTop = $b[1] + (Get-SoakTol $b[1])
            for ($k = 0; $k -lt $vals.Count; $k++) {
                if ($vals[$k] -gt $limitTop) {
                    $t = [int]$Rows[$idx[$k]].t_s
                    return @{ Tb = $null; Notes = @($notes + "$sid above its band at $t s ($($vals[$k]) rows > $($b[1]) + $([Math]::Round((Get-SoakTol $b[1]), [MidpointRounding]::ToEven)))") }
                }
            }
        }
        $fill = -1
        for ($k = 0; $k -lt $idx.Count; $k++) {
            if (($null -ne $b) -and ($vals[$k] -ge $b[0])) { $fill = $k; break }
            $tol = Get-SoakTol $vals[$k]
            $allBelow = $true
            for ($j = $k; $j -lt $vals.Count; $j++) {
                if ($vals[$j] -gt $vals[$k] + $tol) { $allBelow = $false; break }
            }
            if ($allBelow) { $fill = $k; break }
        }
        if (($fill -eq ($idx.Count - 1)) -and ($idx.Count -gt 1) -and (($null -eq $b) -or ($vals[-1] -lt $b[0]))) {
            return @{ Tb = $null; Notes = @($notes + "$sid still growing at the last sample ($($vals[-1]) rows)") }
        }
        $tf = [int]$Rows[$idx[$fill]].t_s
        $notes += "$sid full at $tf s ($($vals[-1]) rows)"
        $anyFull = $true
        $tb = [Math]::Max($tb, $tf)
    }
    if (-not $anyFull) { $notes += "no session grew by more than 100 rows" }
    return @{ Tb = $tb; Notes = @($notes) }
}

function Get-SoakVerdict($Series, [int]$Dur, [string]$Alive, [string]$Engine = "", [long]$Limit = 0, [string]$Grid = "") {
    $lines = New-Object System.Collections.Generic.List[string]
    $script:SoakOk = $true
    function Add-SoakCheck([string]$Name, [bool]$Cond, [string]$Detail) {
        $script:SoakOk = $script:SoakOk -and $Cond
        $tag = if ($Cond) { "PASS " } else { "FAIL " }
        $lines.Add($tag + $Name + ": " + $Detail)
    }
    $rows = $Series.Rows
    if ($rows.Count -eq 0) {
        Add-SoakCheck "series" $false "no samples"
    } elseif (-not ($Series.Cols -contains "sessions_rows")) {
        Add-SoakCheck "scrollback" $false "no sessions_rows column: this series predates the rule, not judged"
    } else {
        $first = $rows[0]
        $last = $rows[-1]
        $at5 = @($rows | Sort-Object { [Math]::Abs($_.t_s - 300) })[0]
        if ($rows.Count -lt 3) { $at5 = $first }
        Add-SoakCheck "gui_threads" ($last.gui_threads -le $at5.gui_threads + 3) "$($at5.gui_threads) at $($at5.t_s) s -> $($last.gui_threads)"
        Add-SoakCheck "daemon_threads" ($last.daemon_threads -le $at5.daemon_threads + 3) "$($at5.daemon_threads) at $($at5.t_s) s -> $($last.daemon_threads)"
        Add-SoakCheck "gui_handles" ($last.gui_handles -le $at5.gui_handles + 20) "$($at5.gui_handles) at $($at5.t_s) s -> $($last.gui_handles)"
        Add-SoakCheck "daemon_handles" ($last.daemon_handles -le $at5.daemon_handles + 20) "$($at5.daemon_handles) at $($at5.t_s) s -> $($last.daemon_handles)"
        Add-SoakCheck "daemon_descendants" ($last.daemon_descendants -eq $first.daemon_descendants) "$($first.daemon_descendants) -> $($last.daemon_descendants)"
        Add-SoakCheck "sessions" ($last.sessions -eq $first.sessions) "$($first.sessions) -> $($last.sessions)"
        Add-SoakCheck "worktrees" ($last.worktrees -eq 0) "$($last.worktrees)"
        $f = [Math]::Min(1.0, $Dur / 3600)
        foreach ($o in $script:SoakOps) {
            $want = [Math]::Max(1, [int][Math]::Round($o[1] * $f, [MidpointRounding]::ToEven))
            Add-SoakCheck $o[0] ($last.($o[0]) -eq $want) "$($last.($o[0])) of $want"
        }
        Add-SoakCheck "alive" ($Alive -eq "yes") "alive at the end: $Alive"
        $b = Get-SoakBaseline $rows $Engine $Limit $Grid $Dur
        if ($null -eq $b.Tb) {
            for ($k = 0; $k -lt $b.Notes.Count - 1; $k++) { $lines.Add("INFO " + $b.Notes[$k]) }
            Add-SoakCheck "scrollback_full" $false $b.Notes[-1]
        } else {
            $window = $last.t_s - $b.Tb
            $lines.Add("INFO baseline: " + ($b.Notes -join "; ") + "; baseline $($b.Tb) s")
            $need = [Math]::Min($script:SoakWindowMaxS, [Math]::Floor($Dur / 2))
            Add-SoakCheck "window" ($window -ge $need) "$window s after the baseline (need $need)"
            $base = @($rows | Where-Object { $_.t_s -eq $b.Tb })[0]
            Add-SoakCheck "gui_private_ws" ($last.gui_private_ws_kb -le $base.gui_private_ws_kb + $script:SoakBarKb) "$($base.gui_private_ws_kb) kB at $($b.Tb) s -> $($last.gui_private_ws_kb) kB"
            Add-SoakCheck "daemon_private_ws" ($last.daemon_private_ws_kb -le $base.daemon_private_ws_kb + $script:SoakBarKb) "$($base.daemon_private_ws_kb) kB at $($b.Tb) s -> $($last.daemon_private_ws_kb) kB"
        }
    }
    return @{ Lines = @($lines); Ok = $script:SoakOk }
}

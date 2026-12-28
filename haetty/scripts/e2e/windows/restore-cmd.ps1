param([Parameter(Mandatory = $true)][string]$Exe)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$W = New-HaettyRun "restorecmd"
if (-not $W) { throw "restore-cmd.ps1: no run folder (lib.ps1 failed)" }
$env:PATH = "$W\bin;$env:PATH"
$sys = Join-Path $env:SystemRoot "System32"
$cmd = Join-Path $sys "cmd.exe"
$ids = @{ A = "aaaaaaaa-0000-4000-8000-0000000000a1"; B = "bbbbbbbb-0000-4000-8000-0000000000b2"; C = "cccccccc-0000-4000-8000-0000000000c3" }
$dirs = @{ A = "$W\proj a"; B = "$W\proj-b"; C = "$W\proj-c" }
foreach ($k in $dirs.Keys) { New-Item -ItemType Directory -Force $dirs[$k] | Out-Null }
New-Item -ItemType Directory -Force "$W\plain" | Out-Null
function Write-Transcript([string]$Id, [string]$Folder) {
    $key = Join-Path "$W\claude\projects" ($Folder -replace '[^A-Za-z0-9]', '-')
    New-Item -ItemType Directory -Force $key | Out-Null
    $cwd = $Folder.Replace('\', '\\')
    $lines = @('{"type":"summary","summary":"t"}', "{`"type`":`"user`",`"cwd`":`"$cwd`",`"sessionId`":`"$Id`"}")
    [IO.File]::WriteAllText("$key\$Id.jsonl", ($lines -join "`n") + "`n", (New-Object Text.UTF8Encoding $false))
}
Write-Transcript $ids.A $dirs.A
Write-Transcript $ids.B $dirs.B
Write-Transcript $ids.C $dirs.C
Remove-Item -LiteralPath $dirs.C -Recurse -Force
function Tsv-Field([string]$S) { $S.Replace('\', '\\') }
function Tab-Line([string]$Name, [string]$Folder, [string]$Id, [string]$Active) {
    @($Name, (Tsv-Field $Folder), (Tsv-Field $cmd), "", $Id, $Active, "1", "", "", "", "") -join "`t"
}
$set = @(
    "# t",
    (Tab-Line "claude elsewhere" $sys $ids.A "1"),
    (Tab-Line "claude here" $dirs.B $ids.B "0"),
    (Tab-Line "plain cmd" "$W\plain" "" "0"),
    (Tab-Line "claude folder gone" $sys $ids.C "0")
)
function Write-Set { [IO.File]::WriteAllText("$W\state\tabs\last.tsv", ($set -join "`n") + "`n", (New-Object Text.UTF8Encoding $false)) }
$script:StartsFrom = 0
function All-Starts { @(Get-Content "$W\claude-starts.log" -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object { $_ }) }
function Starts { @(All-Starts | Select-Object -Skip $script:StartsFrom) }
function Started([string]$Id) {
    foreach ($l in Starts) {
        $f = $l -split '\|', 3
        if ($f.Count -eq 3 -and $f[2].Contains("[--resume][$Id]")) { return $f[1] }
    }
    $null
}
function Show-Tab([string]$Folder) {
    foreach ($s in @((Status).sessions | Where-Object { Same-Folder $_.cwd $Folder })) {
        $kids = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($s.pid)" | ForEach-Object {
            $k = $_; $grand = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($k.ProcessId)" | ForEach-Object { $_.Name })
            "$($k.Name)$(if ($grand.Count) { ' > ' + ($grand -join ', ') })"
        })
        Write-Host "DIAG the tab in that folder: session $($s.id), cmd pid $($s.pid), its children: $(if ($kids.Count) { $kids -join '; ' } else { 'none' })"
        $screen = @(((Run-Haetty @("status", "--screen", $s.id)) -split "`r?`n") | Where-Object { $_.Trim() } | Select-Object -Last 4)
        Write-Host "DIAG its screen, last lines: $(($screen | ForEach-Object { $_.Replace($W, '<run>').Trim() }) -join ' | ')"
    }
}
function Same-Folder([string]$A, [string]$B) { $A -and $B -and ($A.TrimEnd('\') -ieq $B.TrimEnd('\')) }
function Check-Round([string]$Round) {
    [void](Wait-Until { (Started $ids.A) -and (Started $ids.B) } 30000)
    Start-Sleep 2
    $a = Started $ids.A
    if (-not (Same-Folder $a $dirs.A)) { Show-Tab $dirs.A }
    if (Same-Folder $a $dirs.A) { Ok "${Round}: a cmd tab saved in System32 whose claude ran elsewhere resumes its conversation in claude's folder" } else { Bad "${Round}: claude elsewhere" "resumed in '$(if ($a) { if (Same-Folder $a $sys) { 'System32' } else { 'another folder' } } else { 'nowhere' })'; starts: $((Starts).Count)" }
    $b = Started $ids.B
    if (Same-Folder $b $dirs.B) { Ok "${Round}: a cmd tab saved in claude's own folder resumes there" } else { Bad "${Round}: claude here" "resumed in '$(if ($b) { 'another folder' } else { 'nowhere' })'" }
    if (-not (Started $ids.C)) { Ok "${Round}: a tab whose claude folder is gone runs no claude" } else { Bad "${Round}: folder gone" "claude was resumed" }
    $starts = @(Starts).Count
    if ($starts -eq 2) { Ok "${Round}: claude started twice, once per conversation, the plain cmd tab none" } else { Bad "${Round}: starts" "$starts claude starts" }
    $n = @((Status).sessions).Count
    if ($n -eq 4) { Ok "${Round}: four tabs, one per saved tab" } else { Bad "${Round}: tabs" "$n sessions" }
    $plain = @((Status).sessions | Where-Object { Same-Folder $_.cwd "$W\plain" }).Count
    if ($plain -eq 1) { Ok "${Round}: the plain cmd tab opened in its saved folder" } else { Bad "${Round}: plain" "$plain sessions in its folder" }
    $names = (Last | ForEach-Object { ($_ -split "`t")[0] }) -join "|"
    if ($names -ceq "claude elsewhere|claude here|plain cmd|claude folder gone") { Ok "${Round}: the names and the order came back" } else { Bad "${Round}: names" $names }
}

try {
    Write-Set
    Open-Gui 100 24 "" @() $sys -Restore
    Check-Round "first start"
    $saved = @(Last | Where-Object { ($_ -split "`t")[0] -ceq "claude elsewhere" } | ForEach-Object { ($_ -split "`t")[1].Replace('\\', '\') })
    foreach ($k in "A", "B") {
        $t = Join-Path (Join-Path "$W\claude\projects" ($dirs[$k] -replace '[^A-Za-z0-9]', '-')) "$($ids[$k]).jsonl"
        foreach ($s in @((Status).sessions | Where-Object { Same-Folder $_.cwd $dirs[$k] })) {
            Report $s.id statusline "{`"session_id`":`"$($ids[$k])`",`"transcript_path`":`"$($t.Replace('\', '\\'))`"}"
        }
    }
    Start-Sleep 2
    Write-Host "INFO the first tab is saved again with $(if ($saved.Count -and (Same-Folder $saved[0] $dirs.A)) { "claude's folder" } elseif ($saved.Count -and (Same-Folder $saved[0] $sys)) { 'System32' } else { 'another folder' }) as its folder"
    $d = $null; try { $d = (Status).daemon_pid } catch {}
    Stop-Gui
    if ($d) { try { [void](Get-Process -Id $d -ErrorAction Stop).WaitForExit(20000) } catch {} }
    if ($d -and -not (Get-Process -Id $d -ErrorAction SilentlyContinue)) { Ok "the window and its daemon ended" } else { Bad "daemon" "pid $d still runs" }
    Copy-Item -LiteralPath "$W\gui.log" "$W\gui-first-start.log" -ErrorAction SilentlyContinue
    $script:StartsFrom = @(All-Starts).Count
    Open-Gui 100 24 "" @() $sys -Restore
    Check-Round "after the daemon ended"
} catch { Script-Error $_ } finally { Stop-All }
Total "restore-cmd (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)

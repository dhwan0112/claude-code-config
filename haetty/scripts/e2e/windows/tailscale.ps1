<#
  Tailscale on the Hosts screen on Windows (stage T1, design/14 §14.11; the counterpart of scripts/e2e/tailscale.sh)
  and, with -Window, OSC 7501 marks (P-R1). No real tailscale.exe is ever run: the tailscale of the run is a fake
  console program in the run folder, and the script stops (exit 3) before any haetty call when the tailscale.exe
  haetty would find lies outside the run folder.

    $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"
    pwsh -NoProfile -File scripts\e2e\windows\tailscale.ps1 -Exe <haetty.exe> [-Window]

  The fake is a tailscale.exe (a C# console program built with Windows PowerShell 5.1's Add-Type), not a
  tailscale.cmd: tailnet::command() looks only for a file named tailscale.exe, on PATH and in
  %ProgramFiles%\Tailscale. It writes one line per call to <run>\ts\state\calls.txt (who called: haetty, or the
  script for the fake's own checks; its own path; its arguments) and answers from files in that folder: `status
  --json` from `backend` and `exit-node` (two peers: far, online, an exit-node option with Tailscale SSH; old,
  offline, last seen 2026-11-30); `ping -c 1 -- HOST` with a `pong from` line; `up`, `down`, `set --exit-node=NAME`
  by rewriting those files, or "Access denied: prefs write access denied" on stderr and exit 1 while
  `access-denied` exists; while `service-stopped` exists every call does what Tailscale's CLI does when the
  Windows service is stopped (v1.106.4: cmd/tailscale/tailscale.go, cli/status.go, cli/diag.go): "failed to connect
  to local tailscaled process; is the Tailscale service running?" on stderr, nothing on stdout, exit 1. Any other
  call: exit 2.

  Without -Window (no window, no key, no daemon; about half a minute): in tailscale.sh's order where it applies,
    1. finding the command, through `haetty ssh --list --json` with an empty SSH config, so every row is a
       tailscale device: the fake on PATH; not on PATH but in <ProgramFiles>\Tailscale\tailscale.exe; in neither
       (no row, no call); a relative PATH entry that leads to the fake from haetty's folder (skipped: no row, no
       call). The calls say which file ran.
    2. the list over the fake's states: Running with and without an exit node, Stopped, NeedsLogin (the devices
       in all four, as text and as JSON), and the service stopped (no device; the list is the SSH config's alone).
       The CLI prints no state line: the line for each state, the service-stopped one among them, is the unit
       test hosts::tests::the_state_line_from_the_command_in_each_state_and_with_its_service_stopped.
    3. the fake's own answers, called by the script (what the -Window half relies on): ping, down, up refused and
       allowed, set --exit-node, the service stopped, a call haetty never makes.
    4. haetty called nothing but `status --json`, and no call outside status, ping, up, down, set --exit-node.
  -Window adds (lib.ps1's rules: an idle desktop, else SKIP and exit 77; it stops, exit 2, the moment the window is
  not in front or somebody uses the computer; about two more minutes) tailscale.sh's window part: the state line
  in the log; u arms `tailscale down` and nothing runs before Enter; Enter runs it in one new tab; the tab's end
  and status read again (Stopped); x, Down, Enter: set --exit-node=far; p: the ping's answer and its arguments;
  then Stopped: u, Enter with the fake refusing: the tab's end says "not done: its tab says why (no sudo on
  Windows; haetty elevates nothing)", the next change is shown as `tailscale up` (no sudo), Esc runs nothing.
  Then OSC 7501: a tab whose program is `ssh` (a fake ssh.exe that sends the probe and DA1, records the answer
  it reads with its console in VT input mode, then reports `blocked`): with program-status = on the probe is
  answered before DA1 and the tab gets the ? mark (the record's msg not in the log); off: DA1 only, no record.
  A release haetty.exe without hosts::without_console_window (PW5 lane b, item E12) starts tailscale.exe with a
  console window of its own: the window half then sees a console window at each status read, which can take the
  foreground and stop the run.

  The windowless half refuses a haetty.exe of the Windows GUI subsystem (a release build) for that reason, whether
  or not it has that fix: the script cannot tell, and a console window must not appear on a desk in use. Give it
  the debug haetty.exe (a console program: its children share its console, which has no window here).

  Isolation: test-guard.ps1's run folder; a dev instance with a pipe of its own; USERPROFILE, HOME, LOCALAPPDATA,
  APPDATA, ProgramFiles, ProgramW6432 and ProgramFiles(x86) in the run folder (a new 64-bit process takes its
  ProgramFiles from ProgramW6432: the script asks a cmd.exe started with each call's environment what it got);
  PATH made here of the run folder's bin and Windows' own folders; HAETTY_SSH_CONFIG an empty file of the run.
  Every haetty call is refused unless every tailscale.exe it could find (each PATH entry, a relative one taken from
  the call's folder, and ProgramFiles as that cmd.exe saw it, which must be the run folder's) lies in the run
  folder; a PATH with an entry in quotes is refused too. -WithoutIsolation inherit|remove is the refusal's own
  check: no fake is built, and ProgramFiles, ProgramW6432 and ProgramFiles(x86) are not set by the script
  (inherit) or removed (remove); the script must stop with exit 3 before it calls haetty. Exit code: the number of failed checks (3: refused before running; with
  -Window also 77 and 2).
#>
param([Parameter(Mandatory = $true)][string]$Exe, [switch]$Window, [ValidateSet("", "inherit", "remove")][string]$WithoutIsolation = "")
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
if ($Window) {
    . (Join-Path $PSScriptRoot "lib.ps1")
    . (Join-Path $PSScriptRoot "kit.ps1")
    Require-Idle
} else {
    foreach ($h in (Join-Path $PSScriptRoot "..\..\..\tools\heavy.ps1"), (Join-Path $PSScriptRoot "heavy.ps1")) { if (Test-Path $h) { . $h; break } }
    if (-not (Get-Command Enter-HaettyHeavy -ErrorAction SilentlyContinue)) { Write-Host "tailscale.ps1: tools\heavy.ps1 not found"; exit 2 }
    Enter-HaettyHeavy "tailscale.ps1"
}
. (Join-Path $PSScriptRoot "count.ps1")
$script:RealNames = @($env:USERNAME, $env:COMPUTERNAME)
function Plain([string]$Text) {
    $t = $Text -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%'
    foreach ($n in $script:RealNames) { if ($n) { $t = $t -replace "(?i)\b$([regex]::Escape($n))\b", '<name>' } }
    $t
}
function Short([string]$Text) { Plain (($Text -split "`r?`n" | Where-Object { $_.Trim() } | Select-Object -Last 3) -join ' | ') }
function Get-Subsystem([string]$File) {
    $bytes = [IO.File]::ReadAllBytes($File)
    $pe = [BitConverter]::ToInt32($bytes, 0x3C)
    [BitConverter]::ToUInt16($bytes, $pe + 0x5C)
}

$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$subsystem = Get-Subsystem $Exe
$me = [Security.Principal.WindowsIdentity]::GetCurrent()
$elevated = ([Security.Principal.WindowsPrincipal]$me).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
Write-Host "INFO run as: $(if ($elevated) { 'an administrator (elevated)' } else { 'not elevated' }), pwsh $($PSVersionTable.PSVersion); haetty.exe: $(if ($subsystem -eq 2) { 'Windows GUI subsystem (a release build)' } elseif ($subsystem -eq 3) { 'console subsystem (a debug build)' } else { "subsystem $subsystem" })$(if ($Window) { '; with the window half' })"
if ($subsystem -eq 2 -and -not $Window) {
    Write-Host "tailscale.ps1: refusing: a release haetty.exe gives every tailscale.exe it starts a console window of its own; give the windowless half the debug haetty.exe"; exit 3
}
if ($subsystem -eq 2) { Write-Host "INFO a release haetty.exe: without hosts::without_console_window (PW5 E12) each status read shows a console window for tailscale.exe" }

$sys = Join-Path $env:SystemRoot "System32"
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$W = Join-Path $run "ts"; Assert-HaettyPath $W
$S = "$W\state"
foreach ($d in $W, $S, "$W\hstate\tabs", "$W\cfg", "$W\bin", "$W\home\local", "$W\home\roaming", "$W\claude", "$W\pf", "$W\pf-ts\Tailscale", "$W\nobin") { New-Item -ItemType Directory -Force $d | Out-Null }
foreach ($v in @(Get-ChildItem env: | Where-Object { $_.Name -match '^(CLAUDE_CODE_.*|CLAUDECODE|CLAUDE_.*SESSION.*|HAETTY_SESSION_ID|HAETTY_PROXY_DIR|HAETTY_PROXIED|HAETTY_DUMP_FRAME|SSH_AUTH_SOCK|SSH_AGENT_PID|HAETTY_TEST_TS_BY)$' })) { Remove-Item -LiteralPath "env:$($v.Name)" }
$env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-ts-test-$PID"
$env:HAETTY_STATE_DIR = "$W\hstate"; $env:HAETTY_CONFIG_DIR = "$W\cfg"; $env:HAETTY_LOG = "debug"; $env:HAETTY_LOG_FILE = "$W\gui.log"
$env:CLAUDE_CONFIG_DIR = "$W\claude"; $env:USERPROFILE = "$W\home"; $env:HOME = "$W\home"
$env:LOCALAPPDATA = "$W\home\local"; $env:APPDATA = "$W\home\roaming"
$env:GIT_CONFIG_NOSYSTEM = "1"; $env:GIT_CONFIG_GLOBAL = "NUL"
$env:HAETTY_SSH_CONFIG = "$W\ssh_config"
[IO.File]::WriteAllText("$W\ssh_config", "")
$base = @($sys, $env:SystemRoot, "$sys\Wbem", "$sys\WindowsPowerShell\v1.0")
$env:PATH = (@("$W\bin") + $base) -join ';'
if ($WithoutIsolation -eq "remove") {
    Write-Host "INFO -WithoutIsolation remove: no fake tailscale.exe; ProgramFiles, ProgramW6432 and ProgramFiles(x86) removed from the environment"
    foreach ($n in "ProgramFiles", "ProgramW6432", "ProgramFiles(x86)") { [Environment]::SetEnvironmentVariable($n, $null, "Process") }
} elseif ($WithoutIsolation -eq "inherit") {
    Write-Host "INFO -WithoutIsolation inherit: no fake tailscale.exe; ProgramFiles, ProgramW6432 and ProgramFiles(x86) not set by the script"
} else {
    foreach ($n in "ProgramFiles", "ProgramW6432", "ProgramFiles(x86)") { [Environment]::SetEnvironmentVariable($n, "$W\pf", "Process") }
}
Set-HaettyClaudeGuard

function Invoke-Tool([string]$File, [string[]]$Arguments, [hashtable]$Environment = @{}, [string]$Cwd = $W, [int]$TimeoutMs = 60000) {
    $psi = [System.Diagnostics.ProcessStartInfo]::new($File)
    foreach ($a in $Arguments) { [void]$psi.ArgumentList.Add($a) }
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true; $psi.WorkingDirectory = $Cwd
    $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8; $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    foreach ($k in $Environment.Keys) { if ($null -eq $Environment[$k]) { [void]$psi.Environment.Remove($k) } else { $psi.Environment[$k] = [string]$Environment[$k] } }
    $proc = [System.Diagnostics.Process]::Start($psi)
    $proc.StandardInput.Close()
    $out = $proc.StandardOutput.ReadToEndAsync(); $err = $proc.StandardError.ReadToEndAsync()
    $ended = $proc.WaitForExit($TimeoutMs)
    if (-not $ended) { try { $proc.Kill() } catch {}; [void]$proc.WaitForExit(5000) }
    try { [void][System.Threading.Tasks.Task]::WaitAll(@($out, $err), 10000) } catch {}
    [pscustomobject]@{
        Rc = $(if ($ended) { $proc.ExitCode } else { $null }); TimedOut = -not $ended
        Out = $(if ($out.Status -eq 'RanToCompletion') { $out.Result } else { "" })
        Err = $(if ($err.Status -eq 'RanToCompletion') { $err.Result } else { "" })
    }
}
function Files-Env([string]$Dir) { @{ ProgramFiles = $Dir; ProgramW6432 = $Dir; "ProgramFiles(x86)" = $Dir } }
$script:SeenFiles = @{}
function Get-ChildProgramFiles([hashtable]$Environment, [string]$Cwd) {
    $key = (@("ProgramFiles", "ProgramW6432", "ProgramFiles(x86)") | ForEach-Object { if ($Environment.ContainsKey($_)) { "$($Environment[$_])" } else { "<inherited>" } }) -join '|'
    if (-not $script:SeenFiles.ContainsKey($key)) {
        $asked = Invoke-Tool (Join-Path $sys "cmd.exe") @("/d", "/c", "echo %ProgramFiles%") $Environment $Cwd 20000
        $script:SeenFiles[$key] = $(if ($asked.Rc -eq 0) { $asked.Out.Trim() } else { "" })
    }
    $script:SeenFiles[$key]
}
function Get-TailscaleCandidates([hashtable]$Environment, [string]$Cwd) {
    $pathValue = if ($Environment.ContainsKey("PATH")) { $Environment["PATH"] } else { $env:PATH }
    if ("$pathValue".Contains('"')) { "<a PATH entry in quotes: haetty takes the quotes off, this check does not>"; return }
    foreach ($d in ($pathValue -split ';')) {
        if (-not $d) { continue }
        $full = [IO.Path]::GetFullPath((Join-Path $d "tailscale.exe"), $Cwd)
        if (Test-Path -LiteralPath $full -PathType Leaf) { $full }
    }
    $files = Get-ChildProgramFiles $Environment $Cwd
    if (-not $files -or $files -match '%ProgramFiles%') { "<ProgramFiles unknown to a started program>" }
    elseif (-not (Test-HaettyInside $files $W)) { "<ProgramFiles outside the run folder: $(Plain $files)>" }
    else {
        $inFiles = Join-Path $files "Tailscale\tailscale.exe"
        if (Test-Path -LiteralPath $inFiles -PathType Leaf) { $inFiles }
    }
}
function Assert-Isolated([hashtable]$Environment, [string]$Cwd) {
    foreach ($c in @(Get-TailscaleCandidates $Environment $Cwd)) {
        if ($c.StartsWith("<") -or -not (Test-HaettyInside $c $W)) {
            Write-Host "tailscale.ps1: refusing: with this call's environment haetty could run a tailscale outside the run folder: $(Plain $c)"
            Write-Host "TOTAL tailscale.ps1: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"
            exit 3
        }
    }
}
function Invoke-Haetty([string[]]$Arguments, [hashtable]$Environment = @{}, [string]$Cwd = $W) {
    $with = @{}
    foreach ($k in $Environment.Keys) { $with[$k] = $Environment[$k] }
    Assert-Isolated $with $Cwd
    $with["HAETTY_LOG"] = "warn"; $with["HAETTY_LOG_FILE"] = $null
    Invoke-Tool $Exe $Arguments $with $Cwd 60000
}

if (-not $WithoutIsolation) {
    $fakeSource = @'
using System; using System.IO; using System.Text; using System.Threading; using System.Diagnostics;
public static class TailscaleFake {
  const string D = @"__STATE__";
  static readonly Encoding Utf8 = new UTF8Encoding(false);
  static bool Has(string name) { return File.Exists(Path.Combine(D, name)); }
  static string Read(string name, string otherwise) { return Has(name) ? File.ReadAllText(Path.Combine(D, name), Utf8).Trim() : otherwise; }
  static void Write(string name, string text) { File.WriteAllText(Path.Combine(D, name), text, Utf8); }
  static string Status() {
    string exit = Read("exit-node", "");
    return "{\"BackendState\":\"" + Read("backend", "Running") + "\",\"Self\":{\"HostName\":\"here\"},\"Peer\":{" +
      "\"k1\":{\"HostName\":\"far\",\"DNSName\":\"far.t.ts.net.\",\"TailscaleIPs\":[\"100.64.0.9\"],\"Online\":true," +
      "\"ExitNodeOption\":true,\"ExitNode\":" + (exit == "far" ? "true" : "false") + ",\"sshHostKeys\":[\"x\"]}," +
      "\"k2\":{\"HostName\":\"old\",\"DNSName\":\"old.t.ts.net.\",\"TailscaleIPs\":[\"100.64.0.8\"],\"Online\":false," +
      "\"LastSeen\":\"2026-11-30T09:00:00Z\"}}}\n";
  }
  public static int Main(string[] a) {
    string self = Process.GetCurrentProcess().MainModule.FileName;
    string by = Environment.GetEnvironmentVariable("HAETTY_TEST_TS_BY");
    File.AppendAllText(Path.Combine(D, "calls.txt"), (string.IsNullOrEmpty(by) ? "haetty" : by) + "|" + self + "|" + string.Join(" ", a) + "\n", Utf8);
    string cmd = a.Length > 0 ? a[0] : "";
    bool known = (cmd == "status" && a.Length == 2 && a[1] == "--json")
      || (cmd == "ping" && a.Length == 5 && a[1] == "-c" && a[2] == "1" && a[3] == "--")
      || ((cmd == "up" || cmd == "down") && a.Length == 1)
      || (cmd == "set" && a.Length == 2 && a[1].StartsWith("--exit-node="));
    if (!known) { Console.Error.WriteLine("fake tailscale: not a call haetty makes"); return 2; }
    if (Has("service-stopped")) { Console.Error.WriteLine("failed to connect to local tailscaled process; is the Tailscale service running?"); return 1; }
    if (cmd == "status") { Console.Out.Write(Status()); return 0; }
    if (cmd == "ping") { Console.Out.WriteLine("pong from far (100.64.0.9) via DERP(sin) in 45ms"); return 0; }
    if (Has("access-denied")) { Console.Error.WriteLine("Access denied: prefs write access denied"); Thread.Sleep(1000); return 1; }
    if (cmd == "up") Write("backend", "Running");
    else if (cmd == "down") Write("backend", "Stopped");
    else Write("exit-node", a[1].Substring("--exit-node=".Length));
    Console.Out.WriteLine("done: " + cmd);
    Thread.Sleep(1000);
    return 0;
  }
}
'@
    [IO.File]::WriteAllText("$W\fake-tailscale.cs", $fakeSource.Replace("__STATE__", $S))
    $ps5 = Join-Path $sys "WindowsPowerShell\v1.0\powershell.exe"
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\fake-tailscale.cs')) -OutputAssembly '$W\bin\tailscale.exe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path -LiteralPath "$W\bin\tailscale.exe")) { Write-Host "tailscale.ps1: the fake tailscale.exe was not built"; exit 2 }
    Copy-Item -LiteralPath "$W\bin\tailscale.exe" "$W\pf-ts\Tailscale\tailscale.exe"
}
foreach ($d in $base) {
    if ((Test-HaettyClaudeIn $d) -or (Test-Path -LiteralPath (Join-Path $d "tailscale.exe"))) { Write-Host "tailscale.ps1: refusing: $(Plain $d), a folder of this run's PATH outside the run folder, holds a claude or a tailscale.exe"; exit 3 }
}
Assert-Isolated @{} $W
Assert-Isolated (Files-Env "$W\pf-ts") $W
Write-Host "INFO PATH: the run folder's bin, then $(($base | ForEach-Object { $_ -replace [regex]::Escape($env:SystemRoot), '%SystemRoot%' }) -join ', '); ProgramFiles as a started program sees it: $(Plain (Get-ChildProgramFiles @{} $W)) (the run folder's pf, empty)"

function Calls { @(Get-Content -LiteralPath "$S\calls.txt" -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object { $_ } | ForEach-Object { $one = $_ -split '\|', 3; [pscustomobject]@{ By = $one[0]; Self = $one[1]; Args = $one[2] } }) }
function Set-State([string]$Backend, [string]$ExitNode = "", [switch]$Stopped, [switch]$Denied) {
    [IO.File]::WriteAllText("$S\backend", $Backend); [IO.File]::WriteAllText("$S\exit-node", $ExitNode)
    foreach ($pair in @(@("service-stopped", $Stopped), @("access-denied", $Denied))) {
        $file = Join-Path $S $pair[0]
        if ($pair[1]) { [IO.File]::WriteAllText($file, "") } elseif (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
}
function Rows([string]$Json) { try { @($Json | ConvertFrom-Json) } catch { @() } }
function Rows-Text($List) { (@($List) | ForEach-Object { "$($_.name) [$($_.source); online $($_.online); ssh $($_.tailscale_ssh)]" }) -join ', ' }
$twoDevices = "far.t.ts.net [tailscale; online True; ssh True], old.t.ts.net [tailscale; online False; ssh False]"

# 1. Finding the command.
Set-State "Running"
$n0 = (Calls).Count
$r = Invoke-Haetty @("ssh", "--list", "--json")
$new = @(Calls | Select-Object -Skip $n0)
if ($r.Rc -eq 0 -and (Rows-Text (Rows $r.Out)) -eq $twoDevices -and $new.Count -eq 1 -and $new[0].Self -eq "$W\bin\tailscale.exe") { Ok "lookup: the tailscale.exe on PATH ran (status --json) and gave the two devices" } else { Bad "lookup on PATH" "exit $($r.Rc); rows $(Rows-Text (Rows $r.Out)); calls $(Plain (($new | ForEach-Object { "$($_.Self) $($_.Args)" }) -join ' | ')); $(Short $r.Err)" }

$n0 = (Calls).Count
$noBin = (@("$W\nobin") + $base) -join ';'
$r = Invoke-Haetty @("ssh", "--list", "--json") (@{ PATH = $noBin } + (Files-Env "$W\pf-ts"))
$new = @(Calls | Select-Object -Skip $n0)
if ($r.Rc -eq 0 -and (Rows-Text (Rows $r.Out)) -eq $twoDevices -and $new.Count -eq 1 -and $new[0].Self -eq "$W\pf-ts\Tailscale\tailscale.exe") { Ok "lookup: not on PATH, the one in %ProgramFiles%\Tailscale ran" } else { Bad "lookup in ProgramFiles" "exit $($r.Rc); rows $(Rows-Text (Rows $r.Out)); calls $(Plain (($new | ForEach-Object { "$($_.Self) $($_.Args)" }) -join ' | ')); $(Short $r.Err)" }

$n0 = (Calls).Count
$r = Invoke-Haetty @("ssh", "--list", "--json") (@{ PATH = $noBin } + (Files-Env "$W\pf"))
$new = @(Calls | Select-Object -Skip $n0)
if ($r.Rc -eq 0 -and @(Rows $r.Out).Count -eq 0 -and $new.Count -eq 0) { Ok "lookup: in neither place: no tailscale row and no call (the list is the SSH config's, empty here)" } else { Bad "lookup in neither" "exit $($r.Rc); out $(Short $r.Out); calls $($new.Count)" }
$r = Invoke-Haetty @("ssh", "--list") (@{ PATH = $noBin } + (Files-Env "$W\pf"))
if ($r.Rc -eq 0 -and $r.Out.Trim() -eq "no hosts") { Ok "lookup: in neither place the text list says no hosts" } else { Bad "lookup in neither (text)" "exit $($r.Rc); $(Short $r.Out)" }

$n0 = (Calls).Count
$relative = "bin"
if (Test-Path -LiteralPath (Join-Path $W "$relative\tailscale.exe") -PathType Leaf) { Ok "lookup: the relative PATH entry 'bin' does lead to the fake from haetty's folder" } else { Bad "relative entry" "no $relative\tailscale.exe in the run folder" }
$r = Invoke-Haetty @("ssh", "--list", "--json") @{ PATH = ((@($relative) + $base) -join ';') }
$new = @(Calls | Select-Object -Skip $n0)
if ($r.Rc -eq 0 -and @(Rows $r.Out).Count -eq 0 -and $new.Count -eq 0) { Ok "lookup: a relative PATH entry is skipped (no row, no call)" } else { Bad "relative entry skipped" "exit $($r.Rc); rows $(Rows-Text (Rows $r.Out)); calls $(Plain (($new | ForEach-Object { "$($_.Self) $($_.Args)" }) -join ' | '))" }

# 2. The list over the fake's states.
foreach ($case in @(@("Running", "far"), @("Running", ""), @("Stopped", ""), @("NeedsLogin", ""))) {
    Set-State $case[0] $case[1]
    $what = "$($case[0])$(if ($case[1]) { ' with exit node far' } elseif ($case[0] -eq 'Running') { ' without an exit node' })"
    $r = Invoke-Haetty @("ssh", "--list", "--json")
    if ($r.Rc -eq 0 -and (Rows-Text (Rows $r.Out)) -eq $twoDevices) { Ok "list, ${what}: far online with Tailscale SSH, old offline" } else { Bad "list $what" "exit $($r.Rc); $(Rows-Text (Rows $r.Out)); $(Short $r.Err)" }
    $t = Invoke-Haetty @("ssh", "--list")
    $lines = @($t.Out -split "`r?`n" | Where-Object { $_.Trim() })
    if ($t.Rc -eq 0 -and $lines.Count -eq 2 -and $lines[0] -match '^far\.t\.ts\.net\s+online\s+tailscale$' -and $lines[1] -match '^old\.t\.ts\.net\s+offline\s+tailscale$') { Ok "list text, ${what}: two device rows" } else { Bad "list text $what" "exit $($t.Rc); $(Short $t.Out)" }
}
Set-State "Running" -Stopped
$n0 = (Calls).Count
$r = Invoke-Haetty @("ssh", "--list", "--json")
$new = @(Calls | Select-Object -Skip $n0)
if ($r.Rc -eq 0 -and @(Rows $r.Out).Count -eq 0 -and $new.Count -eq 1 -and $new[0].Args -eq "status --json") { Ok "list, the service stopped (status --json exit 1, text on stderr): no device, the list is the SSH config's" } else { Bad "list, service stopped" "exit $($r.Rc); out $(Short $r.Out); calls $($new.Count)" }
Write-Host "INFO the state line (Running · exit node far, Running · no exit node, Stopped, NeedsLogin, the service not running) is not printed by the CLI: hosts::tests::the_state_line_from_the_command_in_each_state_and_with_its_service_stopped holds it"

# 3. The fake's own answers.
$fake = "$W\bin\tailscale.exe"
function Invoke-Fake([string[]]$Arguments) { Invoke-Tool $fake $Arguments @{ HAETTY_TEST_TS_BY = "script" } $W 20000 }
Set-State "Running"
$r = Invoke-Fake @("ping", "-c", "1", "--", "far.t.ts.net")
if ($r.Rc -eq 0 -and $r.Out -match '^pong from far \(100\.64\.0\.9\) via DERP\(sin\) in 45ms') { Ok "fake: ping -c 1 -- far.t.ts.net answers with a pong line" } else { Bad "fake ping" "exit $($r.Rc); $(Short $r.Out)" }
$r = Invoke-Fake @("down")
$st = (Invoke-Fake @("status", "--json")).Out | ConvertFrom-Json
if ($r.Rc -eq 0 -and $st.BackendState -eq "Stopped") { Ok "fake: down leaves it Stopped" } else { Bad "fake down" "exit $($r.Rc); $($st.BackendState)" }
Set-State "Stopped" -Denied
$r = Invoke-Fake @("up")
$st = (Invoke-Fake @("status", "--json")).Out | ConvertFrom-Json
if ($r.Rc -eq 1 -and $r.Err -match 'Access denied' -and $st.BackendState -eq "Stopped") { Ok "fake: up while refusing: Access denied on stderr, exit 1, still Stopped" } else { Bad "fake up denied" "exit $($r.Rc); $(Short $r.Err); $($st.BackendState)" }
Set-State "Stopped"
$r = Invoke-Fake @("up")
$st = (Invoke-Fake @("status", "--json")).Out | ConvertFrom-Json
if ($r.Rc -eq 0 -and $st.BackendState -eq "Running") { Ok "fake: up leaves it Running" } else { Bad "fake up" "exit $($r.Rc); $($st.BackendState)" }
$r = Invoke-Fake @("set", "--exit-node=far")
$st = (Invoke-Fake @("status", "--json")).Out | ConvertFrom-Json
if ($r.Rc -eq 0 -and $st.Peer.k1.ExitNode -eq $true) { Ok "fake: set --exit-node=far makes far the exit node" } else { Bad "fake set" "exit $($r.Rc); $(Short (($st | ConvertTo-Json -Compress -Depth 5)))" }
Set-State "Running" -Stopped
$r = Invoke-Fake @("status", "--json")
if ($r.Rc -eq 1 -and -not $r.Out -and $r.Err -match 'is the Tailscale service running\?') { Ok "fake: the service stopped: exit 1, nothing on stdout, the CLI's text on stderr" } else { Bad "fake service stopped" "exit $($r.Rc); out $(Short $r.Out); err $(Short $r.Err)" }
Set-State "Running"
$r = Invoke-Fake @("logout")
if ($r.Rc -eq 2) { Ok "fake: a call haetty never makes ends with 2" } else { Bad "fake other" "exit $($r.Rc)" }

function Check-Calls([string]$When) {
    $all = @(Calls)
    $fromHaetty = @($all | Where-Object { $_.By -eq "haetty" })
    $allowed = '^(status --json|ping -c 1 -- [a-z0-9.]+|up|down|set --exit-node=[a-z0-9.]*)$'
    $other = @($fromHaetty | Where-Object { $_.Args -notmatch $allowed })
    if (-not $other.Count) { Ok "${When}: haetty called tailscale with nothing but status, ping, up, down, set --exit-node ($($fromHaetty.Count) calls)" } else { Bad "${When}: other subcommands" (Plain (($other | ForEach-Object { $_.Args }) -join ' | ')) }
    $outside = @($all | Where-Object { -not (Test-HaettyInside $_.Self $W) })
    if (-not $outside.Count) { Ok "${When}: every tailscale that ran is a fake of the run folder ($($all.Count) calls)" } else { Bad "${When}: a tailscale outside" (Plain (($outside | ForEach-Object { $_.Self }) -join ' | ')) }
}
# 4. What haetty called.
$fromHaetty = @(Calls | Where-Object { $_.By -eq "haetty" })
if ($fromHaetty.Count -ge 1 -and -not @($fromHaetty | Where-Object { $_.Args -ne "status --json" }).Count) { Ok "windowless: haetty called nothing but status --json ($($fromHaetty.Count) calls)" } else { Bad "windowless calls" (Plain (($fromHaetty | ForEach-Object { $_.Args }) -join ' | ')) }
Check-Calls "windowless"
$left = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object { $_.ExecutablePath -and (Test-HaettyInside $_.ExecutablePath $W) })
if (-not $left.Count) { Ok "windowless: no process of the run folder left" } else { Bad "windowless: left" (($left | ForEach-Object { "$($_.ProcessId) $(Split-Path -Leaf $_.ExecutablePath)" }) -join ', ') }

function Invoke-WindowHalf {
    $log = { param([string]$Pattern) Plain ((@(Select-String -Path "$W\gui.log" -Pattern $Pattern -ErrorAction SilentlyContinue | Select-Object -Last 2 | ForEach-Object { $_.Line }) -join ' | ')) }
    $waitLog = { param([string]$Pattern, [int]$Count = 1) Wait-Until { (Log-Count $Pattern) -ge $Count } 20000 }
    $haettyCalls = { param([string]$Text) @(Calls | Where-Object { $_.By -eq "haetty" -and $_.Args -eq $Text }).Count }
    try {
        Assert-Isolated @{} $W
        Set-State "Running"
        Open-Gui 120 30 "cmd.exe" @("/k") $W
        Palette "SSH: connect"
        if (& $waitLog 'hosts: tailscale: Running · no exit node') { Ok "window: the Tailscale line from status --json" } else { Bad "window: state" (& $log 'hosts:') }
        Keys "u"
        if (& $waitLog 'hosts: armed `tailscale down`') { Ok "window: u arms tailscale down" } else { Bad "window: arm" (& $log 'hosts:') }
        Start-Sleep 1
        if ((& $haettyCalls "down") -eq 0) { Ok "window: nothing run before Enter" } else { Bad "window: ran early" "down ran" }
        $n0 = @(Sessions).Count; $s0 = & $haettyCalls "status --json"
        Keys "{ENTER}"
        if (& $waitLog 'hosts: ran `tailscale down` in a new tab') { Ok "window: Enter: the change in a new tab" } else { Bad "window: run" (& $log 'hosts:') }
        if (@(Sessions).Count -eq $n0 + 1) { Ok "window: one new tab" } else { Bad "window: tab" "$(@(Sessions).Count) sessions, $n0 before" }
        if (& $waitLog 'hosts: the tailscale change ended \(exit 0\)') { Ok "window: the change's tab ended" } else { Bad "window: end" (& $log 'hosts:') }
        if (& $waitLog 'hosts: tailscale status read again \(tailscale: Stopped\)') { Ok "window: status read again after the tab ended: Stopped" } else { Bad "window: reread" (& $log 'hosts:') }
        if ((& $haettyCalls "status --json") -gt $s0) { Ok "window: status --json called again" } else { Bad "window: status calls" "$s0 before" }
        if ((& $haettyCalls "down") -eq 1) { Ok "window: tailscale down ran once" } else { Bad "window: down" "$(& $haettyCalls 'down') times" }
        $ran = @(Calls | Where-Object { $_.By -eq "haetty" -and $_.Args -eq "down" } | Select-Object -Last 1)
        if ($ran.Count -and $ran[0].Self -eq "$W\bin\tailscale.exe") { Ok "window: the tab ran the tailscale.exe haetty found (the run's bin)" } else { Bad "window: tab program" (Plain "$($ran.Self)") }

        Set-State "Running"
        Palette "SSH: connect"; [void](& $waitLog 'hosts: tailscale: Running' 2)
        Keys "x"; Keys "{DOWN}"
        if (& $waitLog 'hosts: armed `tailscale set --exit-node=far`') { Ok "window: x: far picked, its command shown" } else { Bad "window: exit" (& $log 'hosts:') }
        Keys "{ENTER}"
        if (& $waitLog 'hosts: ran `tailscale set --exit-node=far`') { Ok "window: Enter: set --exit-node=far in a new tab" } else { Bad "window: exit run" (& $log 'hosts:') }
        [void](& $waitLog 'hosts: the tailscale change ended \(exit 0\)' 2)
        if ((& $haettyCalls "set --exit-node=far") -eq 1) { Ok "window: tailscale got set --exit-node=far" } else { Bad "window: exit args" "$(& $haettyCalls 'set --exit-node=far') calls" }
        Palette "SSH: connect"; [void](& $waitLog 'hosts: tailscale: Running' 3)
        Keys "p"
        if (& $waitLog 'hosts: ping: relayed \(DERP sin\) 45ms') { Ok "window: p: the ping's answer" } else { Bad "window: ping" (& $log 'hosts:') }
        if ((& $haettyCalls "ping -c 1 -- far.t.ts.net") -eq 1) { Ok "window: tailscale ping -c 1 -- far.t.ts.net" } else { Bad "window: ping args" "$(& $haettyCalls 'ping -c 1 -- far.t.ts.net') calls" }
        Keys "{ESC}"

        Set-State "Stopped" -Denied
        Palette "SSH: connect"; [void](& $waitLog 'hosts: tailscale: Stopped')
        Keys "u"; Keys "{ENTER}"
        if (& $waitLog 'hosts: the tailscale change ended \(exit 1\); not done: its tab says why \(no sudo on Windows; haetty elevates nothing\)') { Ok "window: the refusal: the log names the tab and that nothing is elevated" } else { Bad "window: denied" (& $log 'hosts:') }
        if (-not (Log-Count 'needs root')) { Ok "window: no 'needs root' on Windows" } else { Bad "window: needs root" (& $log 'needs root') }
        Palette "SSH: connect"; [void](& $waitLog 'hosts: tailscale: Stopped' 2)
        Keys "u"
        if (& $waitLog 'hosts: armed `tailscale up`' 2) { Ok "window: the next change is shown as tailscale up (no sudo on Windows)" } else { Bad "window: next" (& $log 'hosts:') }
        $upRuns = & $haettyCalls "up"
        Keys "{ESC}"; Start-Sleep 1
        if ((& $haettyCalls "up") -eq $upRuns -and -not (Log-Count 'ran `sudo|armed `sudo')) { Ok "window: Esc ran nothing, and no sudo was armed or run" } else { Bad "window: esc" (& $log 'sudo|ran `') }
        Keys "{ESC}"
        Check-Calls "window"
    } catch { Script-Error $_ } finally { Stop-All }

    $sshSource = @'
using System; using System.IO; using System.Text; using System.Threading; using System.Runtime.InteropServices;
public static class OscSsh {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  const string D = @"__STATE__";
  public static int Main(string[] a) {
    uint m;
    IntPtr i = GetStdHandle(-10); if (GetConsoleMode(i, out m)) SetConsoleMode(i, (m & ~7u) | 0x200u);
    IntPtr o = GetStdHandle(-11); if (GetConsoleMode(o, out m)) SetConsoleMode(o, m | 0x0004u);
    Stream input = Console.OpenStandardInput(), output = Console.OpenStandardOutput();
    MemoryStream got = new MemoryStream();
    Thread reader = new Thread(delegate() {
      byte[] b = new byte[256];
      while (true) {
        int n = input.Read(b, 0, b.Length);
        if (n <= 0) break;
        lock (got) { got.Write(b, 0, n); if (b[n - 1] == (byte)'c') break; }
      }
    });
    reader.IsBackground = true;
    byte[] probe = Encoding.ASCII.GetBytes("\u001b]7501;?\u001b\\\u001b[c");
    output.Write(probe, 0, probe.Length); output.Flush();
    reader.Start();
    reader.Join(3000);
    byte[] reply; lock (got) { reply = got.ToArray(); }
    File.WriteAllBytes(Path.Combine(D, "reply-" + File.ReadAllText(Path.Combine(D, "mode")).Trim()), reply);
    byte[] rest = Encoding.ASCII.GetBytes("remote$ claude\r\n\u001b]7501;state=blocked:kind=permission:msg=dHJ1c3QgdGhpcyBmb2xkZXI=\u001b\\");
    output.Write(rest, 0, rest.Length); output.Flush();
    Thread.Sleep(600000);
    return 0;
  }
}
'@
    [IO.File]::WriteAllText("$W\fake-ssh.cs", $sshSource.Replace("__STATE__", $S))
    $ps5 = Join-Path $sys "WindowsPowerShell\v1.0\powershell.exe"
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\fake-ssh.cs')) -OutputAssembly '$W\bin\ssh.exe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path -LiteralPath "$W\bin\ssh.exe")) { Bad "window: OSC 7501" "the fake ssh.exe was not built"; return }
    foreach ($mode in "on", "off") {
        try {
            [IO.File]::WriteAllText("$W\cfg\config", "program-status = $mode`n")
            [IO.File]::WriteAllText("$S\mode", $mode)
            if (Test-Path -LiteralPath "$W\gui.log") { [IO.File]::WriteAllText("$W\gui.log", "") }
            Assert-Isolated @{} $W
            Open-Gui 120 30 "--" @("ssh", "-t", "--", "far") $W
            [void](Wait-Until { (Test-Path -LiteralPath "$S\reply-$mode") -and (Get-Item -LiteralPath "$S\reply-$mode").Length -gt 0 } 10000)
            $reply = if (Test-Path -LiteralPath "$S\reply-$mode") { [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes("$S\reply-$mode")) -replace "`e", '^[' } else { "" }
            if ($mode -eq "on") {
                if ($reply -match '^\^\[\]7501;\?\^\[\\\^\[\[\?.*c$') { Ok "window: program-status on: the probe answered before DA1" } else { Bad "window: probe on" $reply }
                if (Wait-Until { (Log-Count 'program status blocked, mark Ask') -ge 1 } 10000) { Ok "window: on: blocked gives the tab the ? mark (state only in the log)" } else { Bad "window: status on" (& $log 'program status') }
                if (-not (Select-String -Path "$W\gui.log" -Pattern 'dHJ1c3Q|trust this folder' -Quiet -ErrorAction SilentlyContinue)) { Ok "window: the record's msg is not logged" } else { Bad "window: msg logged" "the record's msg is in the log" }
            } else {
                if ($reply -match '7501') { Bad "window: probe off" $reply } elseif ($reply -match '^\^\[\[\?.*c$') { Ok "window: program-status off: no answer to the probe (DA1 only)" } else { Bad "window: no DA1" $reply }
                Start-Sleep 1
                if (-not (Log-Count 'program status')) { Ok "window: off: no record taken" } else { Bad "window: status off" (& $log 'program status') }
            }
        } catch { Script-Error $_ } finally { Stop-All }
    }
}
if ($Window) { Invoke-WindowHalf }
$failed = Get-HaettyFailed
Write-Host "TOTAL tailscale.ps1: $(Get-HaettyPassed) passed, $failed failed"
Complete-HaettyRun $failed
exit $failed

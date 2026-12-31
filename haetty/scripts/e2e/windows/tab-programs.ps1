param([string]$From = "", [string]$Exe = "", [string]$Server = "", [string]$Ca = "")
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
if ($From) {
    if (-not $Exe) { $Exe = Join-Path $From "haetty-0.90.1.exe" }
    if (-not $Server) { $Server = Join-Path $From "fake_release_server.exe" }
}
if (-not $Ca) { $Ca = Join-Path $PSScriptRoot "..\..\..\crates\haetty-update\tests\TEST-ONLY-ca.pem" }
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "own.ps1")

$headless = if ($Exe) { Join-Path (Split-Path $Exe) "haetty-headless.exe" } else { "" }
foreach ($needed in $Exe, $Server, $headless, $Ca) {
    if (-not $needed -or -not (Test-Path -LiteralPath $needed -PathType Leaf)) {
        Write-Host "SKIP tab-programs.ps1: pass -From <folder with the 0.90.1 update-test haetty-0.90.1.exe, haetty-headless.exe, fake_release_server.exe>"
        Write-Host "TOTAL tabprograms (Windows): 0 passed, 0 failed"
        exit 0
    }
}
$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$origServer = (Resolve-Path -LiteralPath $Server).ProviderPath
$headless = (Resolve-Path -LiteralPath $headless).ProviderPath
$Ca = (Resolve-Path -LiteralPath $Ca).ProviderPath

$W = New-HaettyRun "tabprog" -NoDesktop
if (-not $W) { throw "tab-programs.ps1: no run folder" }
$W = (Get-Item -LiteralPath $W).FullName
$utf8 = New-Object Text.UTF8Encoding $false
function Write-Lf([string]$Path, [string]$Text) { [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), $utf8) }
foreach ($d in "app", "fake", "srv", "pack", "local", "roaming", "pf", "other", "home\projects\repo") { New-Item -ItemType Directory -Force "$W\$d" | Out-Null }
Copy-Item -LiteralPath $origExe "$W\app\haetty.exe"
Copy-Item -LiteralPath $headless "$W\app\haetty-headless.exe"
Copy-Item -LiteralPath $origExe "$W\other\haetty.exe"
$Exe = "$W\app\haetty.exe"
$pe = [IO.File]::ReadAllBytes($Exe)
$subsystem = [BitConverter]::ToUInt16($pe, [BitConverter]::ToInt32($pe, 60) + 92)
$pe = $null
Write-Host "INFO haetty.exe under test: subsystem $subsystem (2: a windowed program, as in a release; 3: a console program)"

$fakeSource = @'
using System; using System.IO; using System.Text; using System.Threading; using System.Runtime.InteropServices;
public static class FakeSsh {
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateFileW(string n, uint a, uint s, IntPtr p, uint d, uint f, IntPtr t);
  static readonly string Dir = AppDomain.CurrentDomain.BaseDirectory;
  static void Note(string what) {
    for (int i = 0; i < 50; i++) { try { File.AppendAllText(Path.Combine(Dir, "ran.log"), what + "\n"); return; } catch (IOException) { Thread.Sleep(20); } }
  }
  static bool Batch;
  static bool Password() {
    if (Batch) { Note("refused, batch"); return false; }
    var i = new Microsoft.Win32.SafeHandles.SafeFileHandle(CreateFileW("CONIN$", 0xC0000000, 3, IntPtr.Zero, 3, 0, IntPtr.Zero), true);
    var o = new Microsoft.Win32.SafeHandles.SafeFileHandle(CreateFileW("CONOUT$", 0xC0000000, 3, IntPtr.Zero, 3, 0, IntPtr.Zero), true);
    if (i.IsInvalid || o.IsInvalid) { Note("no console"); return false; }
    var w = new StreamWriter(new FileStream(o, FileAccess.Write)); w.Write("test password: "); w.Flush();
    string line = new StreamReader(new FileStream(i, FileAccess.Read)).ReadLine() ?? "";
    Note("password of " + line.Length + " characters");
    return true;
  }
  public static int Main(string[] a) {
    string all = string.Join(" ", a);
    if (Path.GetFileNameWithoutExtension(Environment.GetCommandLineArgs()[0]).ToLowerInvariant() == "scp") { Note("scp"); return 0; }
    string cmd = a.Length > 0 ? a[a.Length - 1] : "";
    if (Array.IndexOf(a, "-G") >= 0) { Console.Write("user t\nhostname 127.0.0.1\nport 22\n"); return 0; }
    Batch = all.Contains("BatchMode=yes");
    if (cmd == "as-jump") { Note("jump"); Password(); return 255; }
    if (Array.IndexOf(a, "test-y") >= 0) {
      Note("through a jump");
      var s = new System.Diagnostics.ProcessStartInfo(Environment.GetCommandLineArgs()[0], "as-jump"); s.UseShellExecute = false;
      var j = System.Diagnostics.Process.Start(s);
      if (!j.WaitForExit(120000)) { Note("jump past its limit"); j.Kill(); j.WaitForExit(5000); return 124; }
      return j.ExitCode;
    }
    if (cmd.Contains("uname -sm")) { Note("uname"); Console.Write("Linux x86_64\nglibc 99.0\n"); return 0; }
    if (cmd.Contains("cat-file -e")) {
      Note("task check");
      if (!Password()) { Console.Error.WriteLine("Permission denied (test)."); return 255; }
      Console.Write(File.ReadAllText(Path.Combine(Dir, "version.txt")).Trim() + "\nOK\n"); return 0;
    }
    if (cmd.Contains("task new")) { Note("task new"); Console.Write("t1 on task/t1-x in /x: session 1\n"); Thread.Sleep(3000); return 0; }
    if (cmd.Contains(" handoff --summary ")) { Note("handoff"); Console.Write("handed over (test)\n"); return 0; }
    if (cmd.Contains(" wait worker ")) { Note("wait worker"); Console.Write("t1 is done (test)\n"); return 0; }
    if (cmd.Contains(" --version ")) {
      Note("version");
      if (!Password()) { Console.Error.WriteLine("Permission denied (test)."); return 255; }
      Console.Write(File.ReadAllText(Path.Combine(Dir, "version.txt")).Trim() + "\n"); return 0;
    }
    if (cmd.Contains("rsync")) {
      Note(Batch ? "transfer check, batch" : "transfer check");
      if (!Password()) { Console.Error.WriteLine("Permission denied (test)."); return 255; }
      Console.Write("dir\nhave 0\nend\n"); return 0;
    }
    if (cmd.StartsWith("test -d")) { Note("installed?"); return 0; }
    if (cmd.Contains(".local/bin/haetty") && cmd.Contains("ln -s")) { Note("link"); Console.Write("set\n"); return 0; }
    if (all.Contains("test-x") && all.Contains("bridge")) {
      Note("bridge");
      Console.Error.WriteLine(Password() ? "the password was read (test)" : "Permission denied (test)."); return 1;
    }
    if (all.Contains("bridge")) { Console.Error.WriteLine("remote haetty 0.0.1 (protocol 1), here 0.90.1"); return 1; }
    Note("something else"); return 1;
  }
}
'@
Write-Lf "$W\fake.cs" $fakeSource
$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\fake.cs')) -OutputAssembly '$W\fake\ssh.exe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path -LiteralPath "$W\fake\ssh.exe")) { throw "tab-programs.ps1: the fake ssh.exe was not built" }
Copy-Item -LiteralPath "$W\fake\ssh.exe" "$W\fake\scp.exe"

function Write-NeedsGlibc([string]$Path) {
    $names = [Text.Encoding]::ASCII.GetBytes("`0libc.so.6`0GLIBC_2.34`0")
    $m = New-Object IO.MemoryStream; $b = New-Object IO.BinaryWriter $m
    $b.Write([byte[]](0x7F, 0x45, 0x4C, 0x46, 2, 1)); $b.Write([byte[]]::new(34)); $b.Write([uint64](96 + $names.Length))
    $b.Write([byte[]]::new(10)); $b.Write([uint16]64); $b.Write([uint16]3); $b.Write([uint16]0)
    $b.Write([uint16]1); $b.Write([uint16]1); $b.Write([uint32]1); $b.Write([uint32]16); $b.Write([uint32]0)
    $b.Write([uint32]0); $b.Write([uint32]0); $b.Write([uint32]11); $b.Write([uint32]0)
    $b.Write([byte[]]$names); $b.Write([byte[]]::new(64))
    foreach ($s in @(@(0x6FFFFFFE, 64, 32, 2, 1), @(3, 96, $names.Length, 0, 0))) {
        $b.Write([uint32]0); $b.Write([uint32]$s[0]); $b.Write([byte[]]::new(16)); $b.Write([uint64]$s[1]); $b.Write([uint64]$s[2])
        $b.Write([uint32]$s[3]); $b.Write([uint32]$s[4]); $b.Write([byte[]]::new(16))
    }
    [IO.File]::WriteAllBytes($Path, $m.ToArray())
}

$sys = Join-Path $env:SystemRoot "System32"
Get-ChildItem env: | Where-Object { $_.Name -match '^(HAETTY_(SESSION_ID|PROXY_DIR|PROXIED|COORDINATOR|CONSOLE_INPUT|WINDOW|ATTACH)|SSH_.*|DISPLAY|HTTPS_PROXY|ALL_PROXY|NO_PROXY)$' } | ForEach-Object { Remove-Item -LiteralPath "env:$($_.Name)" }
$env:LOCALAPPDATA = "$W\local"; $env:APPDATA = "$W\roaming"
$env:ProgramFiles = "$W\pf"; $env:ProgramW6432 = "$W\pf"; ${env:ProgramFiles(x86)} = "$W\pf"
$env:HAETTY_SSH_CONFIG = "$W\ssh_config"; $env:HAETTY_UPDATE_TEST_ROOT = $Ca
$env:PATH = @("$W\fake", (Split-Path $script:GitExe), $sys, $env:SystemRoot) -join ';'
Set-HaettyClaudeGuard
$first = @(($env:PATH -split ';') | Where-Object { Test-Path -LiteralPath (Join-Path $_ "ssh.exe") })[0]
if ($first -ne "$W\fake") { throw "tab-programs.ps1: refusing: the first ssh.exe on PATH is not the fake one" }
if (@(($env:PATH -split ';') | Where-Object { Test-Path -LiteralPath (Join-Path $_ "tailscale.exe") }).Count) { throw "tab-programs.ps1: refusing: a tailscale.exe is on PATH" }

function Ran { @(Get-Content -LiteralPath "$W\fake\ran.log" -ErrorAction SilentlyContinue) }
function Ran-Count([string]$What) { @(Ran | Where-Object { $_ -eq $What }).Count }
function Wait-For([scriptblock]$Cond, [int]$Seconds = 15) {
    $end = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $end) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 200 }
    [bool](& $Cond)
}
function Ids { @((Status).sessions | ForEach-Object { $_.id }) }
function Screen([string]$Id) { "$(Run-Haetty @('screen', $Id))" }
function Shows([string]$Id, [string]$Text, [int]$Seconds = 20) { Wait-For { ((Screen $Id) -replace '\s+', '').Contains(($Text -replace '\s+', '')) } $Seconds }
function Log-Lines([string]$Pattern) { @(Select-String -LiteralPath "$W\gui.log" -Pattern $Pattern -ErrorAction SilentlyContinue).Count }
function New-Tab([scriptblock]$Do) {
    $had = Ids
    & $Do
    $script:Fresh = ""
    [void](Wait-For { $script:Fresh = @(Ids | Where-Object { $had -notcontains $_ })[0]; [bool]$script:Fresh } 15)
    $script:Fresh
}

function Open-Install {
    $n = Log-Lines 'remote test-r: haetty remote install offered in a new tab'
    Palette "Go to tab 2"
    for ($i = 0; $i -lt 8; $i++) {
        Keys "{ENTER}" 1200
        if ((Log-Lines 'remote test-r: haetty remote install offered in a new tab') -gt $n) { return }
    }
}
function Open-Task { Palette "New task on host"; Keys "{ENTER}"; Keys "x" 200; Keys "{ENTER}" }
function Open-Transfer {
    $n = Ran-Count "transfer check, batch"
    Palette "Files: send to a device"
    Keys "{ENTER}" 400; Keys "$W\a.txt" 200; Keys "{TAB}" 200; Keys "dest" 200; Keys "{ENTER}"
    [void](Wait-For { (Ran-Count "transfer check, batch") -gt $n })
    Start-Sleep 1
    Keys "{TAB}" 200; Keys "{TAB}" 200; Keys "t"
}

Add-Type -TypeDefinition @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class QuietOthers {
  delegate bool P(IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr OpenDesktopW(string n, uint f, bool i, uint a);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr d);
  [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr d, P p, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr w, System.Text.StringBuilder s, int n);
  public static string Seen = "";
  public static int Count(string desktop, int gui) {
    Seen = "";
    IntPtr d = OpenDesktopW(desktop, 0, false, 0x10000000); if (d == IntPtr.Zero) return -1;
    int n = 0;
    EnumDesktopWindows(d, delegate(IntPtr w, IntPtr l) { uint p; GetWindowThreadProcessId(w, out p); if (IsWindowVisible(w) && p != (uint)gui) { n++; var c = new System.Text.StringBuilder(128); GetClassNameW(w, c, 128); string o = "gone"; try { o = System.Diagnostics.Process.GetProcessById((int)p).ProcessName; } catch (Exception) { } Seen += c + " of " + o + "; "; } return true; }, IntPtr.Zero);
    CloseDesktop(d); return n;
  }
}
"@
function Body([string]$Id) { ((Screen $Id) -replace '(?s)^.*?\ntitle:[^\n]*\n', '').Trim() }
function Ended([string]$Id, [int]$Seconds = 15) { Wait-For { (Screen $Id) -match '  exited 0  ' } $Seconds }
function Check([bool]$Good, [string]$What, [string]$Id) { if ($Good) { Ok $What } else { Bad $What ("screen: " + ((Body $Id) -replace '\s+', ' ') + " | ran: " + ((Ran) -join ', ')) } }
function Waiting-Ssh { @(Get-CimInstance Win32_Process -Filter "Name='ssh.exe'" | Where-Object { "$($_.ExecutablePath)" -ieq "$W\fake\ssh.exe" } | ForEach-Object { Hold-Process $_.ProcessId }) }
function Typed([string]$Id, [string]$Line, [string]$Step, [string]$Command, [string]$Then) {
    $n = Ran-Count $Step; $p = Ran-Count "password of 2 characters"
    Keys "cls & $Line{ENTER}" 300
    Check ((Wait-For { (Ran-Count $Step) -gt $n }) -and (Shows $Id "test password:")) "${Command}: the password ssh asks for is asked in the tab" $Id
    Keys "pw{ENTER}"
    Check ((Shows $Id $Then) -and (Ran-Count "password of 2 characters") -eq $p + 1) "${Command}: the typed password reaches ssh and its answer is shown" $Id
}
function No-Terminal([string]$Id, [string]$Line, [string]$Step, [string]$Command, [string]$Ends, [int]$Within = 45, [string]$From = "< NUL") {
    $n = Ran-Count $Step; $p = Ran-Count "password of 2 characters"
    $whole = if ($From.EndsWith("|")) { "$From $Line" } else { "$Line $From" }
    Keys "cls & $whole{ENTER}" 300
    $started = Wait-For { (Ran-Count $Step) -gt $n }
    Start-Sleep 2
    Keys "pw{ENTER}" 1500
    $quiet = -not (Screen $Id).Contains("test password:")
    $ended = Shows $Id $Ends $Within
    Check ($started -and $quiet -and $ended -and (Ran-Count "password of 2 characters") -eq $p) "$Command, no terminal as its input: nothing is asked in the tab, no answer is taken, and it ends with the reason" $Id
    $back = Wait-For { @(Waiting-Ssh).Count -eq 0 -and (Body $Id) -match '>$' } 10
    Check $back "$Command, no terminal as its input: no ssh of it is left and the shell is back" $Id
    if (-not $back) { Stop-Held (Waiting-Ssh); Start-Sleep 1 }
}
function Empty-Tab([string]$Why) {
    $u = Ran-Count "uname"
    $t = New-Tab { Open-Install }
    Start-Sleep 3
    $others = [QuietOthers]::Count((Quiet-Desktop), $script:Gui.Id)
    Check ($t -and (Body $t) -eq "" -and (Ran-Count "uname") -eq $u) "$Why, install: the tab stays empty and no ssh is started" $t
    if ($others -eq 0) { Ok "$Why, install: no message box" } else { Bad "$Why, install: a window beside haetty's" "${others}: $([QuietOthers]::Seen)" }
    foreach ($k in @("task", "task check", { Open-Task }), @("transfer", "transfer check", { Open-Transfer })) {
        $n = Ran-Count $k[1]; $p = Ran-Count "password of 2 characters"
        $t = New-Tab $k[2]
        [void](Wait-For { (Ran-Count $k[1]) -gt $n })
        Keys "pw{ENTER}" 1500
        Check ($t -and (Body $t) -eq "" -and (Ran-Count $k[1]) -eq $n + 1 -and (Ran-Count "password of 2 characters") -eq $p) "$Why, $($k[0]): the tab stays empty and takes no answer" $t
        $others = [QuietOthers]::Count((Quiet-Desktop), $script:Gui.Id)
        if ($others -eq 0) { Ok "$Why, $($k[0]): no message box" } else { Bad "$Why, $($k[0]): a window beside haetty's" "${others}: $([QuietOthers]::Seen)" }
    }
}

$release = $null
try {
    Write-NeedsGlibc "$W\pack\haetty"
    Write-Lf "$W\pack\haetty-headless" "#!/bin/sh`n"
    Write-Lf "$W\pack\LICENSE" "MIT`n"
    $tar = "$W\srv\haetty-0.90.1-x86_64-linux.tar.gz"
    & "$sys\tar.exe" --format=ustar -czf $tar -C "$W\pack" haetty haetty-headless LICENSE
    Write-Lf "$W\notes.md" "### Fixed`n- release`n"
    $manifest = Run-Haetty @("release-manifest", "--version", "0.90.1", "--commit", "bbbbbbbbbbbb0000000000000000000000000000", "--built", "2026-12-12T00:00:00Z", "--protocol", "27", "--notes", "$W\notes.md", "--asset", "x86_64-linux=${tar}:haetty,haetty-headless,LICENSE")
    Write-Lf "$W\srv\manifest.json" ((@($manifest) -join "`n") + "`n")
    $release = Start-Process -FilePath $origServer -ArgumentList "`"$W\srv`"" -PassThru -WindowStyle Hidden
    [void]$release.Handle
    if (-not (Wait-For { Test-Path -LiteralPath "$W\srv\port" } 10)) { throw "the release server did not start" }
    $port = (Get-Content -LiteralPath "$W\srv\port" -Raw).Trim()

    Write-Lf "$W\fake\version.txt" "$(Run-Haetty @('--version'))`n"
    Write-Lf "$W\ssh_config" "Host test-r`n  HostName 127.0.0.1`nHost test-x`n  HostName 127.0.0.1`nHost test-y`n  HostName 127.0.0.1`n"
    Write-Lf "$W\s.md" "a summary`n"
    Write-Lf "$W\cfg\config" "update-url = https://localhost:$port/r`nssh-host.test-r.daemon = yes`nssh-host.test-x.daemon = yes`nssh-host.test-y.daemon = yes`nobserve-new-tabs = true`nrestore-tabs = false`nsidebar = hide`ntransfer-tool = scp`n"
    Write-Lf "$W\a.txt" "one`n"
    [void](RepoGit "$W\home\projects\repo" init -q -b main)

    Start-Gui "cmd.exe" @("/d") "$W\home\projects\repo" @("--cols", "150", "--rows", "30")
    $bin = "$W\state\run"
    $path = @(Get-ChildItem -LiteralPath $bin -Recurse -Filter "haetty.path" -ErrorAction SilentlyContinue)[0]
    if (-not $path) { throw "no bin\haetty.path under the test's own run folder" }
    $path = $path.FullName; $twin = Join-Path (Split-Path $path) "haetty.exe"
    $here = Get-Content -LiteralPath $path -Raw
    if ((Test-Path -LiteralPath $twin) -and $here.Trim() -ieq $Exe) { Ok "the run folder's console haetty.exe leads to the program under test" } else { Bad "console haetty.exe" "missing, or it leads elsewhere" }

    $shell = @(Ids)[0]
    $check = "haetty remote check test-x"
    $handoff = "haetty handoff --summary $W\s.md --to new-tab --host test-r"
    $wait = "haetty wait worker any --host test-r --timeout 60"
    $waitShort = "haetty wait worker any --host test-r --timeout 5"
    $brief = "haetty task new --title x --brief - --host test-r"
    $jump = "haetty handoff --summary $W\s.md --to new-tab --host test-y"
    $waitJump = "haetty wait worker any --host test-y --timeout 5"
    $noTerminal = "ssh could not ask here (no terminal). Log in with a key in ssh-agent, or run this in the shell of a haetty tab"
    Typed $shell $check "bridge" "remote check" "test-x: the password was read (test)"
    Typed $shell $handoff "task check" "handoff --host" "handed over (test)"
    Typed $shell $wait "version" "wait worker --host" "t1 is done (test)"
    No-Terminal $shell $check "bridge" "remote check" "test-x: no answer within 30 s"
    No-Terminal $shell $handoff "task check" "handoff --host" "test-r: ssh failed (exit 255): Permission denied (test). $noTerminal."
    No-Terminal $shell $waitShort "version" "wait worker --host" "test-r: the login was refused $noTerminal."
    No-Terminal $shell $brief "task check" "task new --host with the brief from a pipe" "$noTerminal with ``--brief FILE`` in place of the pipe." 45 "type $W\s.md |"
    No-Terminal $shell $waitJump "jump" "wait worker --timeout 5 through a jump host that asks" "timed out after 5 s:" 15
    No-Terminal $shell $jump "jump" "handoff through a jump host that asks" "test-y: no answer within 60 s." 75
    Keys "cls{ENTER}" 500

    Palette "SSH: connect"; Start-Sleep 1
    Keys "/" 250; Keys "test-r" 300; Keys "{ENTER}" 300; Keys "{ENTER}" 1500
    $t = New-Tab { Open-Install }
    Check ($t -and (Shows $t "Enter installs; anything else cancels:") -and (Shows $t "release: 0.90.1-bbbbbbbbbbbb")) "install: the tab shows the plan and the question" $t
    Check ((Ran-Count "uname") -eq 1 -and (Ran-Count "installed?") -eq 0) "install: before the answer only the system was read" $t
    Keys "{ENTER}"
    Check ((Shows $t "now points at 0.90.1-bbbbbbbbbbbb") -and (Ran-Count "link") -eq 1 -and (Ended $t)) "install: Enter in the window's tab is read and installs" $t
    $t = New-Tab { Open-Install }
    [void](Shows $t "Enter installs; anything else cancels:")
    Keys "x{ENTER}"
    Check ((Shows $t "cancelled; nothing was run") -and (Ran-Count "installed?") -eq 1) "install: x and Enter cancels" $t

    $t = New-Tab { Open-Task }
    Check ($t -and (Shows $t "test password:")) "task: the password ssh asks for is asked in the tab" $t
    Keys "pw{ENTER}"
    Check ((Wait-For { (Ran-Count "task new") -eq 1 }) -and (Shows $t "t1 on task/t1-x")) "task: the typed password reaches ssh and the host's answer is shown" $t

    $t = New-Tab { Open-Transfer }
    Check ($t -and (Shows $t "test password:")) "transfer: the password ssh asks for is asked in the tab" $t
    Keys "pw{ENTER}"
    Check ((Shows $t "1 of 1 exist in test-r:dest: a.txt") -and (Ran-Count "scp") -eq 0) "transfer: the question is shown and nothing is copied yet" $t
    Keys "y{ENTER}"
    Check ((Wait-For { (Ran-Count "scp") -eq 1 }) -and (Ended $t)) "transfer: y is read and the copy starts" $t

    if ($subsystem -eq 2) {
        Write-Lf $path "$W\other\haetty.exe"
        Empty-Tab "console haetty.exe of another version"
        Write-Lf $path $here
        Remove-Item -LiteralPath $twin -Force
        Empty-Tab "no console haetty.exe"
    } else {
        Write-Host "INFO not checked: the empty tabs, which only a windowed program has"
    }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally {
    $dp = 0; try { $dp = [int](Status).daemon_pid } catch {}
    $daemon = if ($dp) { Hold-Process $dp }
    if ($script:Gui) { Stop-HeldTree $script:Gui }
    if ($daemon) { Stop-HeldTree $daemon }
    Stop-Held $release
    $left = { @(Get-CimInstance Win32_Process | Where-Object { "$($_.ExecutablePath)".StartsWith($W, [StringComparison]::OrdinalIgnoreCase) -or ("$($_.ExecutablePath)" -ieq $origServer -and "$($_.CommandLine)".Contains($W)) }).Count }
    if (Wait-For { (& $left) -eq 0 } 10) { Ok "no program of this run is left, the release server included" } else { Bad "left" "$(& $left) programs" }
    $late = Ran-Count "jump past its limit"
    if ($late -eq 0) { Ok "no ssh to a jump host had to be ended by its own limit" } else { Bad "ssh to a jump host" "$late ended by the fake ssh's limit of 120 s" }
}
Total "tabprograms (Windows)"
exit (Get-HaettyFailed)

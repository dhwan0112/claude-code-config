param(
    [string]$From = "",
    [string]$Exe = "",
    [string]$Server = "",
    [string]$Ca = ""
)
$ErrorActionPreference = "Continue"
if ($From) {
    if (-not $Exe) { $Exe = Join-Path $From "haetty-0.90.1.exe" }
    if (-not $Server) { $Server = Join-Path $From "fake_release_server.exe" }
}
if (-not $Ca) { $Ca = Join-Path $PSScriptRoot "..\..\..\crates\haetty-update\tests\TEST-ONLY-ca.pem" }

. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
. (Join-Path $PSScriptRoot "remote-install-lib.ps1")

function Skip-Run([string]$Why) {
    Write-Host "SKIP remote-install-win.ps1: $Why"
    Write-Host "TOTAL remoteinstallwin (Windows): 0 passed, 0 failed"
    exit 0
}

if (-not ("RemoteInstallWatch" -as [type])) {
    Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class RemoteInstallWatch {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern IntPtr GetThreadDesktop(uint thread);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetUserObjectInformationW(IntPtr h, int index, StringBuilder s, int bytes, out int need);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateFileW(string p, uint access, uint share, IntPtr sa, uint how, uint flags, IntPtr template);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  static readonly IntPtr None = new IntPtr(-1);
  static IntPtr held = None;
  static volatile bool release, ended;
  static Thread holder, watcher;
  static readonly HashSet<IntPtr> known = new HashSet<IntPtr>();
  static readonly List<string> seen = new List<string>();
  static int rounds;
  public static string Desktop() {
    StringBuilder s = new StringBuilder(256); int need;
    return GetUserObjectInformationW(GetThreadDesktop(GetCurrentThreadId()), 2, s, 512, out need) ? s.ToString() : "";
  }
  static void Look(bool first) {
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      if (IsWindowVisible(h) && known.Add(h) && !first) {
        uint pid; GetWindowThreadProcessId(h, out pid);
        StringBuilder c = new StringBuilder(128); GetClassNameW(h, c, 128);
        lock (seen) seen.Add(pid + " " + c);
      }
      return true;
    }, IntPtr.Zero);
    rounds++;
  }
  public static void WatchWindows() {
    Look(true); ended = false;
    watcher = new Thread(delegate() { while (!ended) { Look(false); Thread.Sleep(25); } });
    watcher.IsBackground = true; watcher.Start();
  }
  public static string[] Windows() { ended = true; if (watcher != null) watcher.Join(2000); lock (seen) return seen.ToArray(); }
  public static int Rounds() { return rounds; }
  public static bool Hold(string path) {
    held = CreateFileW(path, 0x80000000, 3, IntPtr.Zero, 3, 0x02200000, IntPtr.Zero);
    return held != None;
  }
  public static void HoldWhenMade(string path) {
    release = false;
    holder = new Thread(delegate() { while (!release && !Hold(path)) Thread.Sleep(1); });
    holder.IsBackground = true; holder.Start();
  }
  public static bool Free() {
    release = true;
    if (holder != null) { holder.Join(2000); holder = null; }
    bool had = held != None;
    if (had) CloseHandle(held);
    held = None;
    return had;
  }
}
'@
}

if (-not $Exe -or -not (Test-Path -LiteralPath $Exe -PathType Leaf) -or -not $Server -or -not (Test-Path -LiteralPath $Server -PathType Leaf)) {
    Skip-Run "pass -From <tools\build.ps1 -UpdateTest folder> or both -Exe <0.90.1 update-test haetty.exe> and -Server <fake_release_server.exe>"
}
if (-not (Test-Path -LiteralPath $Ca -PathType Leaf)) { throw "remote-install-win.ps1: missing test CA '$Ca'" }
$tools = Get-TestSshdTools
if (-not $tools) { Skip-Run "no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)" }
$desktop = [RemoteInstallWatch]::Desktop()
if ($env:HAETTY_E2E_QUIET -ne "1" -or -not $desktop -or $desktop -eq "Default") {
    Write-Host "remote-install-win.ps1: refusing: it runs with HAETTY_E2E_QUIET=1 on a desktop of its own, not on '$desktop'"
    exit 2
}

$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$origSrv = (Resolve-Path -LiteralPath $Server).ProviderPath
$Ca = (Resolve-Path -LiteralPath $Ca).ProviderPath

$W = New-HaettyRun "rinstwin" -NoDesktop
if (-not $W) { throw "remote-install-win.ps1: no run folder (lib.ps1 failed)" }
foreach ($dir in "$W\tool", "$W\bin", "$W\in", "$W\srv", "$W\pack", "$W\elsewhere") { New-Item -ItemType Directory -Force $dir | Out-Null }
$toolBin = "$W\tool\haetty.exe"
$srvBin = "$W\tool\fake_release_server.exe"
Copy-Item -LiteralPath $origExe $toolBin -Force -ErrorAction Stop
Copy-Item -LiteralPath $origSrv $srvBin -Force -ErrorAction Stop
New-SshShim "$W\bin"

$VER = "0.90.1"
$COMMIT = "bbbbbbbbbbbb0000000000000000000000000000"
$NAME = "$VER-bbbbbbbbbbbb"
$OLD = "0.1.0-aaaaaaaaaaaa"
$FILES = "haetty.exe", "haetty-headless.exe", "LICENSE"
$verOut = (Run-Tool $toolBin @("--version")).Combined.Trim()
if ($verOut -notmatch "0\.90\.1" -or $verOut -notmatch "bbbbbbbbbbbb") {
    throw "remote-install-win.ps1: -Exe must be the 0.90.1 (commit bbbbbbbbbbbb) update-test build; got '$verOut'"
}

$big = [byte[]]::new(1500003)
[Random]::new(94).NextBytes($big)
[IO.File]::WriteAllBytes("$W\pack\haetty.exe", $big)
[IO.File]::WriteAllBytes("$W\pack\haetty-headless.exe", [byte[]]((0..255) * 40))
Write-Lf "$W\pack\LICENSE" "MIT`n"
$zip = "$W\srv\haetty-$VER-x86_64-windows.zip"
$archive = [IO.Compression.ZipFile]::Open($zip, 'Create')
try {
    foreach ($packed in $FILES) { [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, "$W\pack\$packed", $packed, 'Optimal') }
} catch { throw } finally { $archive.Dispose() }
Write-Lf "$W\notes.md" "### Fixed`n- release`n"
$man = Run-Tool $toolBin @("release-manifest", "--version", $VER, "--commit", $COMMIT, "--built", "2026-12-29T00:00:00Z", "--protocol", "27", "--notes", "$W\notes.md", "--asset", "x86_64-windows=${zip}:$($FILES -join ',')")
if ($man.Rc -ne 0 -or -not $man.Out.Trim()) { throw "remote-install-win.ps1: release-manifest failed ($($man.Rc)): $($man.Combined)" }
Write-Lf "$W\srv\manifest.json" $man.Out

function Get-InstalledListing {
    $dir = Join-Path $env:HAETTY_REAL_LOCALAPPDATA "Programs\haetty"
    if (-not (Test-Path -LiteralPath $dir)) { return "none" }
    (@(Get-Item -LiteralPath $dir -Force) + @(Get-ChildItem -LiteralPath $dir -Force -Depth 1) | ForEach-Object { "$($_.FullName)|$($_.LastWriteTimeUtc.Ticks)" } | Sort-Object) -join "`n"
}

$srvProc = $null
$sshd = $null
$realSsh = if ($tools.WindowsSsh) { $tools.WindowsSsh } else { $tools.GitSsh }
if (-not $env:HAETTY_REAL_LOCALAPPDATA) { throw "remote-install-win.ps1: HAETTY_REAL_LOCALAPPDATA is not set (test-guard.ps1 sets it)" }
$installedBefore = Get-InstalledListing

try {
    [RemoteInstallWatch]::WatchWindows()
    $srvProc = Start-ReleaseServer $srvBin "$W\srv"
    if (-not (Test-Path -LiteralPath "$W\srv\port")) { throw "release server did not start" }
    $sPort = (Get-Content -LiteralPath "$W\srv\port" -Raw).Trim()

    $sshd = Start-TestSshd -Dir "$W\sshd" -HostAlias "test-r" -RemoteEnv @{ PROCESSOR_ARCHITECTURE = "AMD64" }
    Ok "isolated sshd on 127.0.0.1:$($sshd.Port)"

    $LAD = "$($sshd.RemoteHome)\local"
    $ROOT = "$LAD\Programs\haetty"
    Assert-HaettyPath $LAD

    $logins = [ordered]@{
        c = @{ Hosts = "w-c", "w-x", "w-n"; First = "@chcp 65001 >nul" }
        k = @{ Hosts = "w-k", "w-y"; First = "@chcp 949 >nul" }
        a = @{ Hosts = @("w-a"); First = "@set PROCESSOR_ARCHITECTURE=ARM64" }
        b = @{ Hosts = @("w-b"); First = "@set LOCALAPPDATA=$W\elsewhere" }
        p = @{ Hosts = @("w-p"); First = "" }
    }
    $body = ""
    foreach ($l in $logins.Keys) {
        $key = "$($sshd.Dir)\k\$l"
        $made = Complete-TestSshdTool (Start-TestSshdTool $tools.Keygen @("-q", "-t", "ed25519", "-N", "", "-C", "test-$l", "-f", ($key -replace '\\', '/')) $sshd.ListenerEnvironment -OnlyEnvironment)
        if ($made.Rc -ne 0) { throw "ssh-keygen: $($made.Err)" }
        Protect-TestSshFile $key
        $login = "$($sshd.Dir)\login-$l.sh"
        if ($l -eq "p") {
            Write-Lf $login "exec powershell.exe -NoProfile -Command `"`$SSH_ORIGINAL_COMMAND`"`n"
        } else {
            [IO.File]::WriteAllText("$login.first", "$($logins[$l].First)`r`n", $utf8)
            $first = ConvertTo-TestSshdPosix "$login.first"
            Write-Lf $login "f=`"`$HOME/login-`$`$.cmd`"`n{ cat `"$first`"; printf '@%s\r\n' `"`$SSH_ORIGINAL_COMMAND`"; } > `"`$f`"`nexec cmd.exe //d //c `"`$(cygpath -w `"`$f`")`"`n"
        }
        [IO.File]::AppendAllText($sshd.AuthorizedKeys, "command=`"sh $(ConvertTo-TestSshdPosix $login)`",no-pty,no-port-forwarding $((Get-Content -LiteralPath "$key.pub" -Raw).Trim())`n")
        $body += "Host $($logins[$l].Hosts -join ' ')`n  HostName 127.0.0.1`n  Port $($sshd.Port)`n  User $($sshd.User)`n  IdentityFile $($key -replace '\\', '/')`n  BatchMode yes`n"
    }
    Write-TestSshConfig $sshd "$W\ssh_config" $body -NoDefaultIdentity
    foreach ($l in $logins.Keys) { [void](Test-TestSshConfigIsolation $sshd $logins[$l].Hosts[0] -Config "$W\ssh_config") }

    $conf = "update-url = https://localhost:$sPort/r`n"
    $shells = [ordered]@{ "w-c" = "cmd"; "w-k" = "cmd"; "w-a" = "cmd"; "w-b" = "cmd"; "w-p" = "powershell"; "w-x" = "posix"; "w-y" = "posix" }
    foreach ($h in $shells.Keys) { $conf += "ssh-host.$h.daemon = yes`nssh-host.$h.shell = $($shells[$h])`n" }
    Write-Lf "$W\cfg\config" ($conf + "ssh-host.w-n.daemon = no`nssh-host.w-n.shell = cmd`n")

    $instEnv = @{
        HAETTY_INSTANCE = "dev"; HAETTY_STATE_DIR = "$W\state"; HAETTY_CONFIG_DIR = "$W\cfg"; HAETTY_SSH_CONFIG = "$W\ssh_config"
        HAETTY_UPDATE_TEST_ROOT = $Ca; HAETTY_TEST_SSH_IN = "$W\in"; HAETTY_TEST_REAL_SSH = $realSsh
        HOME = $sshd.ClientHome; USERPROFILE = $sshd.ClientHome; PATH = "$W\bin;$($env:PATH)"
    }
    $cleared = @{}
    $ask = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes("'lad=' + `$env:LOCALAPPDATA"))

    function Assert-RemoteRoot([string]$HostName) {
        if ($cleared[$HostName]) { return }
        $a = Invoke-TestSsh $sshd $realSsh @("-T", "--", $HostName, "powershell -NoProfile -NonInteractive -EncodedCommand $ask") -Config "$W\ssh_config"
        $got = if ($a.Out -match '(?m)^lad=([^\r\n]*)') { $Matches[1] } else { "no answer" }
        if ($a.Rc -ne 0 -or $got -ne $LAD) { throw "refusing: $HostName would install under '$got', not under this run's '$LAD'" }
        $cleared[$HostName] = $true
    }
    function Install([string[]]$Words, [AllowNull()][object]$Answer = "`n", [hashtable]$More = @{}) {
        if ($Words[0] -ne "w-n") { Assert-RemoteRoot $Words[0] }
        $with = $instEnv.Clone()
        foreach ($k in $More.Keys) { $with[$k] = $More[$k] }
        $r = Run-Tool $toolBin (@("remote", "install") + $Words) $Answer $with 120000
        $r | Add-Member Text ($r.Combined.Replace($LAD, "<lad>"))
        $r
    }
    function Check([bool]$Good, [string]$What, $Run) { if ($Good) { Ok $What } else { Bad $What "rc=$($Run.Rc) current=$(Current) there=$((There) -join ',') out=$($Run.Text)" } }
    function Current {
        $c = Get-Item -LiteralPath "$ROOT\current" -Force -ErrorAction SilentlyContinue
        if (-not $c) { "none" } elseif ($c.LinkType -eq "Junction") { Split-Path -Leaf ([string]($c.Target | Select-Object -First 1)) } else { "folder" }
    }
    function There { @(Get-ChildItem -LiteralPath $ROOT -Force -ErrorAction SilentlyContinue | ForEach-Object Name | Sort-Object) }
    function Same-Files {
        foreach ($f in $FILES) {
            $at = Get-Item -LiteralPath "$ROOT\$NAME\$f" -ErrorAction SilentlyContinue
            if (-not $at -or -not $at.IsReadOnly -or (Get-FileHash -LiteralPath $at.FullName).Hash -ne (Get-FileHash -LiteralPath "$W\pack\$f").Hash) { return $false }
        }
        $true
    }
    function Clear-Host-Folder {
        foreach ($j in @(Get-ChildItem -LiteralPath $ROOT -Force -ErrorAction SilentlyContinue | Where-Object LinkType -eq "Junction")) { [IO.Directory]::Delete($j.FullName) }
        Remove-TreeSafe $ROOT
    }
    function Set-Old {
        Clear-Host-Folder
        New-Item -ItemType Directory -Force "$ROOT\$OLD" | Out-Null
        New-Item -ItemType Junction -Path "$ROOT\current" -Target "$ROOT\$OLD" | Out-Null
    }
    function Failed-Line($Run) { Write-Host "INFO shown: $((($Run.Text -split "`r?`n") | Where-Object { $_ -match 'failed' }) -join ' ')" }
    function Args-Files { @(Get-ChildItem -LiteralPath "$W\in" -Filter "*.args" | Sort-Object CreationTimeUtc, LastWriteTimeUtc) }

    $calls = (Args-Files).Count
    $said = ""
    try { [void](Install @("w-b")) } catch { $said = "$($_.Exception.Message)" }
    if ($said.StartsWith("refusing: w-b would install under '$W\elsewhere'") -and (Args-Files).Count -eq $calls -and @(Get-ChildItem -LiteralPath "$W\elsewhere" -Force).Count -eq 0) {
        Ok "a host whose LOCALAPPDATA is not this run's is refused before haetty starts; nothing is written there"
    } else {
        Bad "guard" "said=$said there=$(@(Get-ChildItem -LiteralPath "$W\elsewhere" -Force -Recurse).Count) calls=$calls/$((Args-Files).Count)"
        throw "the guard on the host's folder does not hold: nothing more is run"
    }
    foreach ($h in "w-c", "w-k", "w-a", "w-p", "w-x", "w-y") { Assert-RemoteRoot $h }
    Ok "every other host installs under this run's folder only"

    $r = Install @("w-n")
    Check ($r.Rc -ne 0 -and (Args-Files).Count -eq $calls -and $r.Text.Contains("ssh-host.w-n.daemon = yes")) "a host without daemon = yes is refused before any ssh" $r
    $r = Install @("w-a")
    Check ($r.Rc -eq 2 -and $r.Text.Contains("Windows on ARM64: only x86_64") -and -not $r.Text.Contains("Enter installs") -and (There).Count -eq 0) "ARM64 is refused before the plan (exit 2)" $r
    $r = Install @("w-c") "x`n"
    Check ($r.Rc -eq 1 -and $r.Text.Contains("(Windows x86_64, build ") -and $r.Text.Contains("cancelled") -and -not (Test-Path -LiteralPath $ROOT)) "cmd: the real probe answers, the plan is shown; a letter instead of Enter makes nothing" $r
    $r = Install @("w-c") $null
    Check ($r.Rc -eq 1 -and $r.Text.Contains("cancelled") -and -not (Test-Path -LiteralPath $ROOT)) "cmd: end of input instead of Enter makes nothing" $r

    $from = (Args-Files).Count
    $r = Install @("w-c")
    Check ($r.Rc -eq 0 -and (Same-Files) -and (Current) -eq $NAME -and ((There) -join ",") -eq "$NAME,current") "cmd: installed: three files equal by sha256 and read-only, current set, nothing else there" $r
    $inst = @(Get-Content -LiteralPath "$ROOT\$NAME\INSTALLED" -ErrorAction SilentlyContinue)
    Check ($inst -contains "version=$NAME" -and $inst -contains "commit=$COMMIT" -and $inst -contains "source=remote-install") "cmd: INSTALLED is written like the layout's" $r
    Check ($r.Text -notmatch "powershell|EncodedCommand|ssh -|haettyStep|LiteralPath") "the output shows no command line" $r
    $steps = @(); $badCmd = @()
    foreach ($af in @(Args-Files | Select-Object -Skip $from)) {
        $a = @([IO.File]::ReadAllText($af.FullName).TrimEnd("`n") -split "`n")
        $at = [Array]::IndexOf($a, "--")
        if ($a -ccontains "-G") { continue }
        $own = @($a | Select-Object -First ([Math]::Max($at, 0)) | Where-Object { $_ -cmatch '^-(A|L|R|D|o|t)$' -or ($_ -cmatch '^-o.' -and $_ -notmatch '^-o(BatchMode=yes|ConnectTimeout=\d+)$') })
        $c = $a[-1]
        if ($at -lt 0 -or $own.Count -or $c.Length -ge 8191 -or $c -cnotmatch '^powershell -NoProfile -NonInteractive -EncodedCommand ([A-Za-z0-9+/=]+)$') { $badCmd += ($own -join " ") + " " + $c.Substring(0, [Math]::Min(40, $c.Length)); continue }
        $script = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($Matches[1]))
        if ($script -match "^\`$haettyStep = '(\w+)'") { $steps += $Matches[1] } else { $steps += "unnamed" }
    }
    $r | Add-Member Text "steps=$($steps -join ' ') bad=$($badCmd -join ' | ')" -Force
    Check (($steps -join " ") -eq "probe exists prepare put put put put sums finish link") "the steps run in order: probe, check, folder, four files, hashes, finish, link" $r
    Check ($badCmd.Count -eq 0 -and $steps.Count -gt 0) "every step is one powershell -EncodedCommand under 8191 characters, with no forwarding and no terminal" $r

    $r = Install @("w-c")
    Check ($r.Rc -eq 0 -and $r.Text.Contains("exists already: left alone") -and (Current) -eq $NAME -and (Same-Files)) "cmd: a second run leaves the folder and the link alone" $r
    Clear-Host-Folder
    $r = Install @("w-c") "`n" @{ HAETTY_TEST_SSH_FLIP = "haetty.exe" }
    Check ($r.Rc -eq 1 -and $r.Text.Contains("haetty.exe does not match its sha256 after the copy") -and (There).Count -eq 0) "cmd: a file changed on the way is refused and its .partial folder removed" $r

    Set-Old
    $r = Install @("w-c")
    Check ($r.Rc -eq 0 -and (Same-Files) -and (Current) -eq $OLD -and $r.Text.Contains("--activate")) "cmd: another version's current stays without --activate" $r
    $held = [RemoteInstallWatch]::Hold("$ROOT\current")
    try { $r = Install @("w-c", "--activate") } finally { [void][RemoteInstallWatch]::Free() }
    Check ($held -and $r.Rc -eq 1 -and $r.Text.Contains("because it is being used by another process") -and (Current) -eq $OLD -and ((There) -join ",") -eq "$OLD,$NAME,current") "cmd: --activate with current held: exit 1, the cause is shown, the old one stays" $r
    Failed-Line $r
    New-Item -ItemType Junction -Path "$ROOT\current.new.999999999" -Target "$ROOT\$OLD" | Out-Null
    New-Item -ItemType Junction -Path "$ROOT\current.new.$PID" -Target "$ROOT\$OLD" | Out-Null
    $r = Install @("w-c", "--activate")
    Check ($r.Rc -eq 0 -and $r.Text.Contains("now points at $NAME") -and (Current) -eq $NAME -and (Test-Path -LiteralPath "$ROOT\$OLD")) "cmd: --activate moves current; the old release stays" $r
    Check (((There) -join ",") -eq "$OLD,$NAME,current,current.new.$PID") "cmd: a current.new.<pid> of an ended process goes, one of a live process stays" $r

    Clear-Host-Folder
    New-Item -ItemType Directory -Force "$ROOT\current" | Out-Null
    Write-Lf "$ROOT\current\mine.txt" "x"
    $r = Install @("w-c", "--activate")
    Check ($r.Rc -eq 1 -and $r.Text.Contains("is a folder, not a junction: not touched") -and (Current) -eq "folder" -and (Test-Path -LiteralPath "$ROOT\current\mine.txt")) "cmd: a real folder named current is not touched" $r
    Clear-Host-Folder
    [RemoteInstallWatch]::HoldWhenMade("$ROOT\.$NAME.partial\LICENSE")
    try { $r = Install @("w-c") } finally { $held = [RemoteInstallWatch]::Free() }
    Check ($held -and $r.Rc -eq 1 -and $r.Text -match "moving the folder into place failed.*(is denied|used by another process)" -and -not (Test-Path -LiteralPath "$ROOT\$NAME") -and (Current) -eq "none") "cmd: a file of the copy held by another program: exit 1, the cause is shown, no release folder, no link" $r
    Failed-Line $r

    Clear-Host-Folder
    $r = Install @("w-p")
    Check ($r.Rc -eq 0 -and (Same-Files) -and (Current) -eq $NAME) "powershell login: installed, sha256 equal, current set" $r
    Set-Old
    $r = Install @("w-p", "--activate")
    Check ($r.Rc -eq 0 -and (Same-Files) -and (Current) -eq $NAME -and ((There) -join ",") -eq "$OLD,$NAME,current") "powershell login: --activate moves current" $r
    Set-Old
    $r = Install @("w-k", "--activate")
    Check ($r.Rc -eq 0 -and (Same-Files) -and (Current) -eq $NAME) "cmd at code page 949: --activate moves current" $r
    Set-Old
    $held = [RemoteInstallWatch]::Hold("$ROOT\current")
    try { $r = Install @("w-k", "--activate") } finally { [void][RemoteInstallWatch]::Free() }
    $korean = (Get-UICulture).Name -like "ko*"
    $words = -not $korean -or $r.Text.Contains("다른 프로세스에서 사용 중")
    Check ($held -and $r.Rc -eq 1 -and $r.Text.Contains("the link failed (exit 1)") -and -not $r.Text.Contains([string][char]0xFFFD) -and $words -and (Current) -eq $OLD) "cmd at code page 949: the failure's words are readable$(if (-not $korean) { ' (this Windows is not Korean: only that nothing is garbled)' })" $r
    Failed-Line $r

    Clear-Host-Folder
    foreach ($h in "w-x", "w-y") {
        $r = Install @($h)
        Check ($r.Rc -eq 1 -and $r.Text.Contains("ssh-host.$h.shell = cmd") -and -not (Test-Path -LiteralPath $ROOT)) "shell = posix on a cmd host ($h): exit 1, the setting is named, nothing is made" $r
    }

    $late = Run-Tool "$W\bin\ssh.exe" @("/d", "/c", "ping -n 40 127.0.0.1 >nul & rem $W\late") $null @{ HAETTY_TEST_SSH_IN = ""; HAETTY_TEST_REAL_SSH = "$env:SystemRoot\System32\cmd.exe" } 2500
    $running = @(Get-RunProcesses $W | Where-Object { $_ -match '^(ssh|cmd|haetty)\.exe ' })
    if ($late.TimedOut -and $running.Count -eq 0) { Ok "a call past its time limit ends with everything it started" } else { Bad "time limit" "timedOut=$($late.TimedOut) running=$($running -join ', ')" }

    $pipes = @([IO.Directory]::GetFiles('\\.\pipe\'))
    if ($pipes -notcontains [string]$sshd.RemoteEnv.HAETTY_SOCKET -and @(Get-ChildItem -LiteralPath "$($sshd.Dir)\rstate" -Force).Count -eq 0) { Ok "no remote daemon was started" } else { Bad "daemon" "a pipe or a state folder of the remote side is there" }
    $extra = @(Get-ChildItem -LiteralPath $LAD -Recurse -Force | ForEach-Object { $_.FullName.Substring($LAD.Length + 1) } | Where-Object { $_ -ne "Programs" -and $_ -notlike "Microsoft*" })
    if ($extra.Count -eq 0) { Ok "nothing else appeared under the host's LOCALAPPDATA" } else { Bad "extra" ($extra -join ", ") }
    $wins = @([RemoteInstallWatch]::Windows())
    if ($wins.Count -eq 0 -and [RemoteInstallWatch]::Rounds() -gt 100) { Ok "no window was shown on this desktop during the run" } else { Bad "windows" "rounds=$([RemoteInstallWatch]::Rounds()) $($wins -join ', ')" }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally {
    [void][RemoteInstallWatch]::Free()
    Stop-ReleaseServer $srvProc
    $left = if ($sshd) { @(Stop-TestSshd $sshd) } else { @() }
    $rest = @(Get-RunProcesses $W)
    $srvAlive = $srvProc -and -not $srvProc.HasExited
    if ($left.Count -eq 0 -and $rest.Count -eq 0 -and -not $srvAlive) { Ok "no process of this run is left" } else { Bad "leftovers" "sshd=$($left -join ',') server=$srvAlive run=$($rest -join ', ')" }
    if ($srvProc) { $srvProc.Dispose() }
    if ((Get-InstalledListing) -ceq $installedBefore) { Ok "the installed haetty's folder has the same names and times as before" } else { Bad "installed haetty" "names or times under its folder changed during the run" }
    Clear-ReadOnlyTree $W
}
Total "remoteinstallwin (Windows)"
exit (Get-HaettyFailed)

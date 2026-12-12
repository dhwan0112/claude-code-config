<#
  Dot-sourced by the Windows end-to-end scripts that need a remote: Git for Windows' sshd.exe (an MSYS program) run by
  the current user, never as a service. Windows has no sshd of its own on a test machine and none is installed.
  The caller has a run folder already (scripts\test-guard.ps1: Initialize-HaettyGuard, Set-HaettyClaudeGuard).

    $S = Start-TestSshd -Dir "$W\sshd"
    try { $env:HAETTY_SSH_CONFIG = $S.Config; <ssh -F $S.Config $S.HostAlias ...> } finally { [void](Stop-TestSshd $S) }

  Start-TestSshd -Dir DIR [-HostAlias test-a] [-Passphrase TEXT] [-RemoteEnv @{}] [-AskHostKey] [-GitRoot DIR]
    makes DIR (it must not exist, must lie in the run folder and must have no space in its path: the fixture writes
    paths into sshd_config and ssh_config and reads them from `ssh -G` unquoted, and refuses such a DIR before it
    makes anything; Hangul in the path is fine) with a host key, a user key and, with -Passphrase, a
    second, passphrase-protected key (host alias test-p, BatchMode no), authorized_keys, sshd_config, the listener's
    log and listener.pid (its Windows PID and start time; sshd's own PidFile holds an MSYS PID, which is no Windows
    PID), the client's ssh_config (the file for HAETTY_SSH_CONFIG) and known_hosts. It starts the listener on
    127.0.0.1 and a free high port (a clash: another port, five tries), runs the probe and returns the fixture's
    object; when the probe finds anything off it stops everything again and throws. -AskHostKey leaves known_hosts
    empty and sets StrictHostKeyChecking ask, for a test of the host-key question (the probe uses a file of its own).
  Stop-TestSshd $S              the listener, every connection and every program of a login, each by PID plus start
                                time; returns the PIDs that were still there when it gave up (none is the rule)
  Stop-TestSshdConnection $S    drops the connections: each connection's own sshd.exe, the listener stays
  Stop-TestSshdListener $S, Start-TestSshdListener $S, Restart-TestSshdListener $S
                                the listener alone, on the same port; connections that are up stay up
  Get-TestSshdConnection $S, Get-TestSshdProcesses $S
  Get-TestSshdWindows $S        the visible top-level windows of the fixture's processes, as "<pid> <class>" (none is
                                the rule); Get-TestSshdWindows without a fixture: those of every process, to see that
                                the desktop the script runs on lists windows at all
  Invoke-TestSsh $S SSH ARGS [-TimeoutMs N] [-Config FILE]; Start-TestSsh / Complete-TestSshdTool for one that runs
                                while the test does something else: SSH -F <config> ARGS without a window, the
                                client's HOME and USERPROFILE in DIR, no agent, no askpass
  Write-TestSshConfig $S FILE BODY   another client config: BODY (Host blocks, an Include) and then the lines that
                                keep it inside DIR; Test-TestSshConfigIsolation $S HOST [-Config FILE] is the probe's
                                part (a) for a host of it, to run before the first connection to that host
  Protect-TestSshFile FILE      one access entry, the user's: for a file an Include of such a config names and for
                                a private key the test makes itself. Windows' own ssh.exe refuses an included file
                                with the entries every file under %PUBLIC% inherits ("Bad permissions", INTERACTIVE),
                                also under -F, although the file -F names passes with those same entries

  The object: Dir, Port, HostAlias, User, Config, KnownHosts, UserKey, LockedKey, RemoteHome, RemoteBin, RemoteEnv,
  RemoteProgramFiles, Log, ListenerPid, ListenerStart, Tools (Sshd, GitSsh, WindowsSsh, Keygen), Evidence (the probe's
  lines, for the caller to print) and Facts (Shell, Tmp).

  What isolates what:
    the listener    ListenAddress 127.0.0.1 and AddressFamily inet, nothing else; `sshd -T` is read before every start
                    and the start is refused unless its only listenaddress is 127.0.0.1:<port>; afterwards the one
                    listening socket of that port must be 127.0.0.1 and owned by the listener's PID. No forwarding of
                    any kind, no password login, no user rc file, no ~/.ssh/environment, no subsystem.
    a login's home  MSYS takes a login's home from the HOME of the process that asks (db_home: env in Git's
                    etc\nsswitch.conf), so the listener is started with HOME = DIR\rhome: a login starts there, and
                    bash finds no startup file of the person's. StrictModes stays on: Git's mounts are `noacl`, where
                    MSYS reports every file as the user's own with mode 644 and every folder with 755.
    a login's environment  the listener is started with an environment made here, not the caller's. Of its own
                    environment sshd on MSYS hands a login PATH, PATHEXT, COMSPEC, SYSTEMROOT, SYSTEMDRIVE, WINDIR,
                    PROGRAMFILES, ALLUSERSPROFILE, COMPUTERNAME, OS, CYGWIN, MSYSTEM and TZ and nothing else (seen:
                    a LOCALAPPDATA, a USERNAME or a HAETTY_* of the listener does not arrive). The fixture sets the
                    first seven: PATH is DIR\rhome\bin, Git's usr\bin and mingw64\bin and Windows' own folders, each
                    refused when it holds a claude or a tailscale.exe; ProgramFiles is the empty DIR\pf, so
                    `%ProgramFiles%\Tailscale` is not the real one. That holds because the listener's environment
                    has no ProgramW6432: a new 64-bit process gets its ProgramFiles from ProgramW6432 when that one
                    is there, whatever ProgramFiles itself was given (a script that changes ProgramFiles in an
                    environment it inherited must change ProgramW6432 with it); the probe asks a Windows program
                    of a login (cmd.exe) for the value it has. SetEnv adds USERPROFILE, LOCALAPPDATA, APPDATA,
                    TEMP, TMP and TMPDIR in DIR and the remote instance's HAETTY_INSTANCE=dev, HAETTY_SOCKET,
                    HAETTY_STATE_DIR, HAETTY_CONFIG_DIR and CLAUDE_CONFIG_DIR (-RemoteEnv adds or replaces); sshd
                    reads only its first SetEnv line, so they are one line, and a backslash is written twice.
    the client      ssh_config names IdentityFile, IdentitiesOnly yes, IdentityAgent none, UserKnownHostsFile and
                    GlobalKnownHostsFile in DIR; a private key file has one access entry, the user's (icacls), which
                    Windows' own ssh.exe demands. For Windows' own ssh.exe those lines are the whole isolation: it
                    takes `~` from the account's profile folder whatever HOME and USERPROFILE say (seen with
                    `ssh -G`), so a test never starts it without -F and never with a config that lacks them
                    (Test-TestSshConfigIsolation first). Git's ssh.exe takes `~` from HOME, then
                    HOMEDRIVE+HOMEPATH, then USERPROFILE, and gets HOME = DIR\chome besides.
    the processes   the listener is started in a job object of this fixture (no breakaway, so MSYS keeps every
                    program of a login in it; the job ends them all when the calling PowerShell ends, however it
                    ends). A Windows parent PID is useless here: MSYS replaces a process on exec, so the parent of
                    a connection's sshd.exe is a PID that is gone. The job's PID list is what Stop-TestSshd and
                    Stop-TestSshdConnection walk, and each process is ended by its PID after its start time matched.
                    The listener's own PID and start time are kept only while that list holds the PID: a listener
                    that ended at once (a taken port) and whose PID another process got is not taken for it.
  The probe (Start-TestSshd's last step): (a) `ssh -G -F <config> <host>` with Windows' own ssh.exe and with Git's:
  identityfile, userknownhostsfile and globalknownhostsfile inside DIR, hostname 127.0.0.1, the port, identityagent
  none; (b) through a connection, in a `bash -c` shell and in a login shell: pwd, HOME, the SetEnv values letter for
  letter, PROGRAMFILES, every PATH folder (in DIR, Git's or Windows' own, none with a claude or a tailscale.exe),
  `command -v claude`, `command -v haetty`, `command -v tailscale`, the Claude Code folder a haetty there would read
  (CLAUDE_CONFIG_DIR, else USERPROFILE's or HOME's .claude; RULES #150) inside DIR, no value that names the real
  profile folder, no Claude Code or haetty tab marker; (c) the listener's socket.

  A login's shell is MSYS bash (/usr/bin/bash): POSIX shell words work there, cmd and PowerShell words do not (only
  Windows' own sshd gives those shells). A login shell (`bash -l`) reads Git's /etc/profile, which puts ~/bin,
  /usr/local/bin, /usr/bin and /bin before the PATH above and sets LANG from Windows' language. /tmp is MSYS's
  `usertemp` mount, kept in memory that every MSYS program of the user shares: it is the person's real temp folder
  whenever any Git Bash runs, so nothing on the remote side may name /tmp (TMP, TEMP and TMPDIR are in DIR).
  A login with a terminal (`ssh -t`; -tt when ssh's own input is no terminal, and the size is then 0 0) has an MSYS
  pty (/dev/pty0, `stty` works). A Windows program started there gets a pseudo console of MSYS's making: a
  conhost.exe and a cygwin-console-helper.exe join the fixture's job, and that console's `ESC [ 6 n` (it asks the
  terminal for the cursor) reaches the client before the program's output. None of it shows a window.
  Started from an elevated PowerShell the listener and every login are elevated.
#>
if (-not (Get-Command Assert-HaettyPath -ErrorAction SilentlyContinue)) { . (Join-Path $PSScriptRoot "..\..\test-guard.ps1") }
if (-not ('HaettyTestJob' -as [type])) {
    Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class HaettyTestJob {
  [StructLayout(LayoutKind.Sequential)] struct IOC { public ulong r, w, o, rb, wb, ob; }
  [StructLayout(LayoutKind.Sequential)] struct BASIC { public long PerProcessUserTimeLimit; public long PerJobUserTimeLimit; public uint LimitFlags; public UIntPtr MinimumWorkingSetSize; public UIntPtr MaximumWorkingSetSize; public uint ActiveProcessLimit; public UIntPtr Affinity; public uint PriorityClass; public uint SchedulingClass; }
  [StructLayout(LayoutKind.Sequential)] struct EXT { public BASIC Basic; public IOC Io; public UIntPtr ProcessMemoryLimit; public UIntPtr JobMemoryLimit; public UIntPtr PeakProcessMemoryUsed; public UIntPtr PeakJobMemoryUsed; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct SI { public int cb; public string lpReserved; public string lpDesktop; public string lpTitle; public int dwX; public int dwY; public int dwXSize; public int dwYSize; public int dwXCountChars; public int dwYCountChars; public int dwFillAttribute; public int dwFlags; public short wShowWindow; public short cbReserved2; public IntPtr lpReserved2; public IntPtr hStdInput; public IntPtr hStdOutput; public IntPtr hStdError; }
  [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr hProcess; public IntPtr hThread; public int dwProcessId; public int dwThreadId; }
  [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr CreateJobObjectW(IntPtr sa, string name);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool SetInformationJobObject(IntPtr job, int cls, ref EXT info, int len);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool QueryInformationJobObject(IntPtr job, int cls, IntPtr info, int len, IntPtr ret);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
  [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool CreateProcessW(string app, StringBuilder cmd, IntPtr pa, IntPtr ta, bool inherit, uint flags, IntPtr env, string cwd, ref SI si, out PI pi);
  [DllImport("kernel32.dll", SetLastError = true)] static extern uint ResumeThread(IntPtr thread);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool TerminateProcess(IntPtr process, uint code);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  public static string[] VisibleWindows(int[] pids) {
    System.Collections.Generic.List<string> found = new System.Collections.Generic.List<string>();
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (IsWindowVisible(h) && (pids == null || Array.IndexOf(pids, (int)pid) >= 0)) { StringBuilder c = new StringBuilder(128); GetClassNameW(h, c, 128); found.Add(pid + " " + c); }
      return true;
    }, IntPtr.Zero);
    return found.ToArray();
  }
  static Exception Last(string what) { int e = Marshal.GetLastWin32Error(); return new System.ComponentModel.Win32Exception(e, what + ": error " + e); }
  public static IntPtr Create() {
    IntPtr job = CreateJobObjectW(IntPtr.Zero, null);
    if (job == IntPtr.Zero) throw Last("CreateJobObjectW");
    EXT x = new EXT(); x.Basic.LimitFlags = 0x2000;
    if (!SetInformationJobObject(job, 9, ref x, Marshal.SizeOf(typeof(EXT)))) { Exception e = Last("SetInformationJobObject"); CloseHandle(job); throw e; }
    return job;
  }
  public static int Start(IntPtr job, string commandLine, string cwd, string[] environment) {
    Array.Sort(environment, StringComparer.OrdinalIgnoreCase);
    IntPtr env = Marshal.StringToHGlobalUni(string.Join("\0", environment) + "\0\0");
    try {
      SI si = new SI(); si.cb = Marshal.SizeOf(typeof(SI));
      PI pi;
      StringBuilder sb = new StringBuilder(commandLine, 32768);
      if (!CreateProcessW(null, sb, IntPtr.Zero, IntPtr.Zero, false, 0x4 | 0x400 | 0x08000000, env, cwd, ref si, out pi)) throw Last("CreateProcessW");
      try {
        if (!AssignProcessToJobObject(job, pi.hProcess)) { Exception e = Last("AssignProcessToJobObject"); TerminateProcess(pi.hProcess, 1); throw e; }
        if (ResumeThread(pi.hThread) == 0xFFFFFFFF) { Exception e = Last("ResumeThread"); TerminateProcess(pi.hProcess, 1); throw e; }
        return pi.dwProcessId;
      } finally { CloseHandle(pi.hThread); CloseHandle(pi.hProcess); }
    } finally { Marshal.FreeHGlobal(env); }
  }
  public static int[] Pids(IntPtr job) {
    int size = 8 + IntPtr.Size * 4096;
    IntPtr buf = Marshal.AllocHGlobal(size);
    try {
      if (!QueryInformationJobObject(job, 3, buf, size, IntPtr.Zero)) throw Last("QueryInformationJobObject");
      int n = Marshal.ReadInt32(buf, 4);
      int[] pids = new int[n];
      for (int i = 0; i < n; i++) pids[i] = (int)(long)Marshal.ReadIntPtr(buf, 8 + i * IntPtr.Size);
      return pids;
    } finally { Marshal.FreeHGlobal(buf); }
  }
  public static void Close(IntPtr job) { if (job != IntPtr.Zero) CloseHandle(job); }
}
'@
}

function Get-TestSshdTools([string]$GitRoot = "") {
    $roots = [System.Collections.Generic.List[string]]::new()
    foreach ($r in $GitRoot, $env:HAETTY_TEST_GIT_ROOT) { if ($r) { $roots.Add($r) } }
    foreach ($g in @(Get-Command git.exe -All -CommandType Application -ErrorAction SilentlyContinue)) {
        $d = Split-Path $g.Source
        for ($i = 0; $i -lt 3 -and $d; $i++) { $roots.Add($d); $d = Split-Path $d }
    }
    $roots.Add((Join-Path ([Environment]::GetFolderPath("ProgramFiles")) "Git"))
    foreach ($r in $roots) {
        if (-not (Test-Path -LiteralPath (Join-Path $r "usr\bin\sshd.exe") -PathType Leaf)) { continue }
        $bin = Join-Path $r "usr\bin"
        $win = Join-Path $env:SystemRoot "System32\OpenSSH\ssh.exe"
        return [pscustomobject]@{
            Root = $r; Sshd = "$bin\sshd.exe"; GitSsh = "$bin\ssh.exe"; Keygen = "$bin\ssh-keygen.exe"; Id = "$bin\id.exe"
            WindowsSsh = $(if (Test-Path -LiteralPath $win -PathType Leaf) { $win } else { $null })
        }
    }
    $null
}

function ConvertTo-TestSshdPosix([string]$Path) {
    $f = [IO.Path]::GetFullPath($Path)
    "/" + $f.Substring(0, 1).ToLowerInvariant() + ($f.Substring(2) -replace '\\', '/')
}

function ConvertFrom-TestSshdPosix([string]$Path) {
    if ($Path -match '^/([A-Za-z])(/.*)?$') {
        $rest = if ($Matches[2]) { $Matches[2] -replace '/', '\' } else { "\" }
        return $Matches[1].ToUpperInvariant() + ":" + $rest
    }
    $Path -replace '/', '\'
}

function Start-TestSshdTool([string]$File, [string[]]$Arguments, [hashtable]$Environment = @{}, [switch]$OnlyEnvironment) {
    $psi = [System.Diagnostics.ProcessStartInfo]::new($File)
    foreach ($a in $Arguments) { [void]$psi.ArgumentList.Add($a) }
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8; $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    if ($OnlyEnvironment) { $psi.Environment.Clear() }
    foreach ($k in $Environment.Keys) {
        if ($null -eq $Environment[$k]) { [void]$psi.Environment.Remove($k) } else { $psi.Environment[$k] = [string]$Environment[$k] }
    }
    $p = [System.Diagnostics.Process]::Start($psi)
    $p.StandardInput.Close()
    [pscustomobject]@{ Process = $p; Out = $p.StandardOutput.ReadToEndAsync(); Err = $p.StandardError.ReadToEndAsync() }
}

function Complete-TestSshdTool($Run, [int]$TimeoutMs = 20000) {
    $ended = $Run.Process.WaitForExit($TimeoutMs)
    if (-not $ended) { try { $Run.Process.Kill() } catch {}; [void]$Run.Process.WaitForExit(5000) }
    try { [void][System.Threading.Tasks.Task]::WaitAll(@($Run.Out, $Run.Err), 10000) } catch {}
    [pscustomobject]@{
        Rc = $(if ($ended) { $Run.Process.ExitCode } else { $null }); TimedOut = -not $ended
        Out = $(if ($Run.Out.Status -eq 'RanToCompletion') { $Run.Out.Result } else { "" })
        Err = $(if ($Run.Err.Status -eq 'RanToCompletion') { $Run.Err.Result } else { "" })
    }
}

function Start-TestSsh($Sshd, [string]$Ssh, [string[]]$Arguments, [string]$Config = "") {
    $cfg = if ($Config) { $Config } else { $Sshd.Config }
    $client = @{ HOME = $Sshd.ClientHome; USERPROFILE = $Sshd.ClientHome; SSH_AUTH_SOCK = $null; SSH_AGENT_PID = $null; SSH_ASKPASS = $null; SSH_ASKPASS_REQUIRE = $null; DISPLAY = $null }
    Start-TestSshdTool $Ssh (@("-F", $cfg) + $Arguments) $client
}

function Invoke-TestSsh($Sshd, [string]$Ssh, [string[]]$Arguments, [int]$TimeoutMs = 30000, [string]$Config = "") {
    Complete-TestSshdTool (Start-TestSsh $Sshd $Ssh $Arguments $Config) $TimeoutMs
}

function Protect-TestSshFile([string]$Path) {
    Assert-HaettyPath $Path
    $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    $said = & (Join-Path $env:SystemRoot "System32\icacls.exe") $Path /inheritance:r /grant:r "*${sid}:(F)" 2>&1
    if ($LASTEXITCODE -ne 0) { throw "sshd.ps1: icacls on ${Path}: $said" }
}

function Write-TestSshConfig($Sshd, [string]$Path, [string]$Body, [switch]$NoDefaultIdentity, [string]$KnownHosts = "", [string]$HostKeyChecking = "yes") {
    Assert-HaettyPath $Path
    $known = if ($KnownHosts) { $KnownHosts } else { $Sshd.KnownHosts }
    $tail = @("Host *")
    if (-not $NoDefaultIdentity) { $tail += "  IdentityFile $($Sshd.UserKey -replace '\\', '/')" }
    $tail += "  IdentitiesOnly yes", "  IdentityAgent none", "  UserKnownHostsFile $($known -replace '\\', '/')",
        "  GlobalKnownHostsFile $($Sshd.GlobalKnownHosts -replace '\\', '/')", "  StrictHostKeyChecking $HostKeyChecking",
        "  ControlMaster no", "  ControlPath none"
    [IO.File]::WriteAllText($Path, ($Body.TrimEnd() + "`n" + ($tail -join "`n") + "`n").TrimStart())
}

function Test-TestSshConfigIsolation($Sshd, [string]$HostName, [string]$Config = "", [string[]]$Ssh = @()) {
    $clients = if ($Ssh.Count) { $Ssh } else { @($Sshd.Tools.WindowsSsh, $Sshd.Tools.GitSsh) | Where-Object { $_ } }
    $lines = @()
    foreach ($c in $clients) {
        $r = Invoke-TestSsh $Sshd $c @("-G", $HostName) -Config $Config
        if ($r.Rc -ne 0) { throw "sshd.ps1: refusing: ``ssh -G $HostName`` with $c ended with $($r.Rc): $($r.Err.Trim())" }
        $seen = @{ identityfile = 0; userknownhostsfile = 0; globalknownhostsfile = 0 }
        $value = @{}
        foreach ($l in ($r.Out -split "`r?`n")) {
            $k, $v = $l -split ' ', 2
            if (-not $k) { continue }
            if ($seen.ContainsKey($k)) {
                foreach ($f in ($v -split ' ' | Where-Object { $_ })) {
                    $seen[$k]++
                    if (-not (Test-HaettyInside (ConvertFrom-TestSshdPosix $f) $Sshd.Dir)) { throw "sshd.ps1: refusing: $c would use $k $f for $HostName, outside $($Sshd.Dir)" }
                }
            } elseif ($k -in "hostname", "port", "identityagent", "identitiesonly") { $value[$k] = $v }
        }
        foreach ($k in @($seen.Keys)) { if (-not $seen[$k]) { throw "sshd.ps1: refusing: ``ssh -G $HostName`` with $c names no $k" } }
        $want = @{ hostname = "127.0.0.1"; port = "$($Sshd.Port)"; identityagent = "none"; identitiesonly = "yes" }
        foreach ($k in $want.Keys) { if ($value[$k] -ne $want[$k]) { throw "sshd.ps1: refusing: $c resolves $k of $HostName to '$($value[$k])', not '$($want[$k])'" } }
        $lines += "ssh -G ${HostName}, $(Split-Path -Leaf $(if ($Config) { $Config } else { $Sshd.Config })) ($c): identityfile, userknownhostsfile and globalknownhostsfile inside the fixture's folder; hostname 127.0.0.1, port $($Sshd.Port), identityagent none, identitiesonly yes"
    }
    $lines
}

function Test-TestSshdListener($Sshd) {
    $rows = @(Get-NetTCPConnection -LocalPort $Sshd.Port -State Listen -ErrorAction SilentlyContinue)
    $shown = ($rows | ForEach-Object { "$($_.LocalAddress):$($_.LocalPort) owned by $($_.OwningProcess)" }) -join ', '
    if ($rows.Count -ne 1 -or $rows[0].LocalAddress -ne "127.0.0.1" -or $rows[0].OwningProcess -ne $Sshd.ListenerPid) {
        throw "sshd.ps1: refusing: port $($Sshd.Port) must have one listening socket, 127.0.0.1, owned by the listener (pid $($Sshd.ListenerPid)); found: $shown"
    }
    "listener: one listening socket on port $($Sshd.Port), $shown (the listener's PID)"
}

function Get-TestSshdLogin($Sshd, [string]$Ssh, [switch]$Login) {
    $script = ConvertTo-TestSshdPosix $Sshd.ProbeScript
    $command = if ($Login) { '$SHELL -l ' + $script } else { "sh $script" }
    $r = Invoke-TestSsh $Sshd $Ssh @($Sshd.HostAlias, $command) -TimeoutMs 60000 -Config $Sshd.ProbeConfig
    if ($r.Rc -ne 0) { throw "sshd.ps1: refusing: the probe's login through $Ssh ended with $($r.Rc): $(($r.Err.Trim() -split "`r?`n")[-1])" }
    $facts = @{}; $vars = @{}; $inEnv = $false; $twice = @()
    foreach ($l in ($r.Out -split "`r?`n")) {
        if ($l -eq "--env") { $inEnv = $true; continue }
        $i = $l.IndexOf('=')
        if ($i -lt 1) { continue }
        $k = $l.Substring(0, $i); $v = $l.Substring($i + 1)
        if (-not $inEnv) { $facts[$k] = $v } elseif ($vars.ContainsKey($k)) { $twice += $k } else { $vars[$k] = $v }
    }
    [pscustomobject]@{ Facts = $facts; Vars = $vars; Twice = $twice; Login = [bool]$Login; Ssh = $Ssh }
}

function Test-TestSshdLogin($Sshd, [string]$Ssh, [switch]$Login) {
    $p = Get-TestSshdLogin $Sshd $Ssh -Login:$Login
    $norm = { param($x) Get-HaettyNormPath (ConvertFrom-TestSshdPosix "$x") }
    $bad = @()
    $start = ConvertTo-TestSshdPosix $Sshd.RemoteHome
    if ($p.Facts.pwd -ne $start) { $bad += "a login starts in $($p.Facts.pwd)" }
    if ($p.Vars.HOME -ne $start) { $bad += "HOME is $($p.Vars.HOME)" }
    if ((& $norm $p.Facts.winhome) -ne (& $norm $Sshd.RemoteHome)) { $bad += "HOME is the Windows folder $($p.Facts.winhome)" }
    if ($p.Vars.SHELL -notmatch '/(ba)?sh$') { $bad += "the login shell is $($p.Vars.SHELL)" }
    foreach ($k in $Sshd.RemoteEnv.Keys) {
        $want = $Sshd.RemoteEnv[$k]; $got = $p.Vars[$k]
        $same = if ($k -in "TEMP", "TMP", "TMPDIR") { (& $norm $got) -eq (& $norm $want) } else { $got -ceq $want }
        if (-not $same) { $bad += "$k is '$got', not '$want'" }
    }
    $claude = if ($p.Vars.CLAUDE_CONFIG_DIR) { $p.Vars.CLAUDE_CONFIG_DIR } elseif ($p.Vars.USERPROFILE) { Join-Path $p.Vars.USERPROFILE ".claude" } else { Join-Path "$($p.Facts.winhome)" ".claude" }
    if (-not (Test-HaettyInside (ConvertFrom-TestSshdPosix $claude) $Sshd.Dir)) { $bad += "the Claude Code folder a haetty there takes (CLAUDE_CONFIG_DIR, else USERPROFILE's or HOME's .claude) is outside the fixture's folder" }
    if ((& $norm $p.Vars.PROGRAMFILES) -ne (& $norm $Sshd.RemoteProgramFiles)) { $bad += "PROGRAMFILES is $($p.Vars.PROGRAMFILES)" }
    if ((& $norm $p.Facts.winprogramfiles) -ne (& $norm $Sshd.RemoteProgramFiles)) { $bad += "a Windows program of a login has ProgramFiles '$($p.Facts.winprogramfiles)'" }
    if ($p.Twice.Count) { $bad += "set twice: $($p.Twice -join ', ')" }
    $folders = @($p.Facts.winpath -split ';' | Where-Object { $_ })
    foreach ($d in $folders) {
        $inDir = Test-HaettyInside $d $Sshd.Dir
        if (-not $inDir -and -not (Test-HaettyInside $d $Sshd.Tools.Root) -and -not (Test-HaettyInside $d $env:SystemRoot)) { $bad += "PATH has $d" }
        if (-not $inDir -and ((Test-HaettyClaudeIn $d) -or (Test-Path -LiteralPath (Join-Path $d "tailscale.exe")))) { $bad += "PATH folder $d holds a claude or a tailscale.exe" }
    }
    foreach ($n in "claude", "haetty", "tailscale") {
        if ($p.Facts[$n] -and -not (Test-HaettyInside (ConvertFrom-TestSshdPosix $p.Facts[$n]) $Sshd.Dir)) { $bad += "$n is $($p.Facts[$n])" }
    }
    $real = (Get-HaettyNormPath $env:HAETTY_REAL_HOME) -replace '\\', '/'
    $realPosix = (ConvertTo-TestSshdPosix $env:HAETTY_REAL_HOME).ToLowerInvariant()
    foreach ($k in $p.Vars.Keys) {
        $v = ("$($p.Vars[$k])" -replace '\\', '/').ToLowerInvariant()
        if ($v.Contains($real) -or $v.Contains($realPosix)) { $bad += "$k names the real profile folder" }
        if ($k -match '^(CLAUDECODE|CLAUDE_CODE_.*|CLAUDE_.*SESSION.*|HAETTY_SESSION_ID|HAETTY_PROXY_DIR|HAETTY_PROXIED)$') { $bad += "the marker $k is set" }
    }
    $kind = if ($Login) { "a login shell (bash -l)" } else { "a command's shell (bash -c)" }
    if ($bad.Count) { throw "sshd.ps1: refusing: $kind on the remote side, through ${Ssh}: $($bad -join '; ')" }
    $Sshd.Facts.Shell = $p.Vars.SHELL
    $Sshd.Facts.Tmp = $p.Facts.wintmp
    $found = ("claude", "haetty", "tailscale" | ForEach-Object { "$_ $(if ($p.Facts[$_]) { 'in rhome\bin' } else { 'none' })" }) -join ', '
    "$kind through ${Ssh}: starts in rhome, HOME there, SHELL $($p.Vars.SHELL); $($Sshd.RemoteEnv.Count) SetEnv values as set ($($Sshd.RemoteEnv.Keys -join ', ')); PROGRAMFILES in the fixture's folder, and a Windows program started there (cmd.exe) has the same ProgramFiles; PATH $($folders.Count) folders, each the fixture's, Git's or Windows' own, none with a claude or a tailscale.exe; $found; haetty's Claude Code folder in the fixture's; no value names the real profile folder"
}

function Get-TestSshdProcesses($Sshd) {
    if ($Sshd.Job -eq [IntPtr]::Zero) { return }
    foreach ($id in [HaettyTestJob]::Pids($Sshd.Job)) {
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if (-not $p) { continue }
        try { [pscustomobject]@{ Id = $id; Start = $p.StartTime; Path = $p.Path; Name = $p.ProcessName } } catch {}
    }
}

function Get-TestSshdWindows($Sshd = $null) {
    if (-not $Sshd) { return @([HaettyTestJob]::VisibleWindows($null)) }
    if ($Sshd.Job -eq [IntPtr]::Zero) { return @() }
    @([HaettyTestJob]::VisibleWindows([int[]]@([HaettyTestJob]::Pids($Sshd.Job))))
}

function Get-TestSshdConnection($Sshd) {
    @(Get-TestSshdProcesses $Sshd | Where-Object { $_.Id -ne $Sshd.ListenerPid -and $_.Path -and $_.Path -ieq $Sshd.Tools.Sshd })
}

function Stop-TestSshdProcess([int]$ProcId, [datetime]$Start, [int]$WaitMs = 5000) {
    $p = Get-Process -Id $ProcId -ErrorAction SilentlyContinue
    if (-not $p) { return $false }
    try { if ($p.StartTime -ne $Start) { return $false } } catch { return $false }
    try { $p.Kill() } catch {}
    [void]$p.WaitForExit($WaitMs)
    $true
}

function Stop-TestSshdConnection($Sshd, $Connection = $null, [int]$WaitMs = 5000) {
    $which = if ($Connection) { @($Connection) } else { @(Get-TestSshdConnection $Sshd) }
    $n = 0
    foreach ($c in $which) { if (Stop-TestSshdProcess $c.Id $c.Start $WaitMs) { $n++ } }
    $n
}

function Get-TestSshdListening([string]$Log, [int]$Port) {
    $text = ""
    try {
        $fs = [IO.File]::Open($Log, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
        try { $text = (New-Object IO.StreamReader $fs).ReadToEnd() } finally { $fs.Dispose() }
    } catch {}
    [pscustomobject]@{ Text = $text; Count = [regex]::Matches($text, "Server listening on 127\.0\.0\.1 port $Port\.").Count }
}

function Start-TestSshdListener($Sshd) {
    $t = Complete-TestSshdTool (Start-TestSshdTool $Sshd.Tools.Sshd @("-T", "-f", (ConvertTo-TestSshdPosix $Sshd.ServerConfig)) $Sshd.ListenerEnvironment -OnlyEnvironment)
    if ($t.Rc -ne 0) { throw "sshd.ps1: ``sshd -T`` ended with $($t.Rc): $($t.Err.Trim())" }
    $cfg = @($t.Out -split "`r?`n")
    $listen = @($cfg | Where-Object { $_ -match '^listenaddress ' })
    if ($listen.Count -ne 1 -or $listen[0] -ne "listenaddress 127.0.0.1:$($Sshd.Port)") { throw "sshd.ps1: refusing: sshd would listen on [$($listen -join '; ')], not on 127.0.0.1:$($Sshd.Port) alone" }
    $must = "passwordauthentication no", "kbdinteractiveauthentication no", "pubkeyauthentication yes", "permituserrc no", "permituserenvironment no",
        "allowtcpforwarding no", "allowagentforwarding no", "allowstreamlocalforwarding no", "x11forwarding no", "gatewayports no", "permittunnel no", "strictmodes yes",
        "authorizedkeysfile $(ConvertTo-TestSshdPosix $Sshd.AuthorizedKeys)"
    $missing = @($must | Where-Object { $cfg -cnotcontains $_ })
    $extra = @($cfg | Where-Object { $_ -match '^(acceptenv|subsystem) ' })
    $setenv = @($cfg | Where-Object { $_ -match '^setenv ' } | ForEach-Object { $_.Substring(7) } | Sort-Object)
    $wantenv = @($Sshd.RemoteEnv.Keys | ForEach-Object { "$_=$($Sshd.RemoteEnv[$_])" } | Sort-Object)
    if ($missing.Count -or $extra.Count -or (Compare-Object $setenv $wantenv -CaseSensitive)) {
        throw "sshd.ps1: refusing: sshd's parsed configuration differs: missing [$($missing -join '; ')], not wanted [$($extra -join '; ')], SetEnv as parsed [$($setenv -join '; ')]"
    }
    $before = (Get-TestSshdListening $Sshd.Log $Sshd.Port).Count
    $line = '"' + $Sshd.Tools.Sshd + '" -D -E "' + (ConvertTo-TestSshdPosix $Sshd.Log) + '" -f "' + (ConvertTo-TestSshdPosix $Sshd.ServerConfig) + '"'
    $block = [string[]]@($Sshd.ListenerEnvironment.Keys | ForEach-Object { "$_=$($Sshd.ListenerEnvironment[$_])" })
    $procId = [HaettyTestJob]::Start($Sshd.Job, $line, $Sshd.RemoteHome, $block)
    $p = Get-Process -Id $procId -ErrorAction SilentlyContinue
    $start = $null
    try { $start = $p.StartTime } catch {}
    if (@([HaettyTestJob]::Pids($Sshd.Job)) -notcontains $procId) { $p = $null; $start = $null }
    $end = (Get-Date).AddSeconds(20)
    $up = $false
    while ((Get-Date) -lt $end -and $p -and -not $p.HasExited) {
        if ((Get-TestSshdListening $Sshd.Log $Sshd.Port).Count -gt $before) { $up = $true; break }
        Start-Sleep -Milliseconds 100
    }
    if (-not $up) {
        if ($p -and $start) { [void](Stop-TestSshdProcess $procId $start) }
        $text = (Get-TestSshdListening $Sshd.Log $Sshd.Port).Text
        if ($text -match 'Address already in use|Cannot bind any address') { return $false }
        throw "sshd.ps1: the listener did not come up: $((($text -split "`r?`n") | Where-Object { $_ } | Select-Object -Last 3) -join ' | ')"
    }
    $Sshd.ListenerPid = $procId; $Sshd.ListenerStart = $start
    [IO.File]::WriteAllText((Join-Path $Sshd.Dir "listener.pid"), "$procId $($start.ToString('o'))`n")
    $true
}

function Stop-TestSshdListener($Sshd, [int]$WaitMs = 5000) {
    if (-not $Sshd.ListenerPid) { return }
    [void](Stop-TestSshdProcess $Sshd.ListenerPid $Sshd.ListenerStart $WaitMs)
    $end = (Get-Date).AddMilliseconds($WaitMs)
    while ((Get-Date) -lt $end -and @(Get-NetTCPConnection -LocalPort $Sshd.Port -State Listen -ErrorAction SilentlyContinue).Count) { Start-Sleep -Milliseconds 100 }
    $Sshd.ListenerPid = 0
}

function Restart-TestSshdListener($Sshd) {
    Stop-TestSshdListener $Sshd
    if (-not (Start-TestSshdListener $Sshd)) { throw "sshd.ps1: port $($Sshd.Port) was taken while the listener was down" }
    Test-TestSshdListener $Sshd
}

function Stop-TestSshd($Sshd) {
    if (-not $Sshd -or $Sshd.Job -eq [IntPtr]::Zero) { return @() }
    Stop-TestSshdListener $Sshd
    [void](Stop-TestSshdConnection $Sshd)
    $end = (Get-Date).AddSeconds(3)
    while ((Get-Date) -lt $end -and @(Get-TestSshdProcesses $Sshd).Count) { Start-Sleep -Milliseconds 100 }
    foreach ($p in @(Get-TestSshdProcesses $Sshd)) { [void](Stop-TestSshdProcess $p.Id $p.Start 3000) }
    $end = (Get-Date).AddSeconds(5)
    while ((Get-Date) -lt $end -and @([HaettyTestJob]::Pids($Sshd.Job)).Count) { Start-Sleep -Milliseconds 100 }
    $left = @([HaettyTestJob]::Pids($Sshd.Job))
    [HaettyTestJob]::Close($Sshd.Job)
    $Sshd.Job = [IntPtr]::Zero
    $left
}

function Get-TestSshdFreePort {
    for ($i = 0; $i -lt 20; $i++) {
        $l = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
        $l.ExclusiveAddressUse = $true
        $l.Start()
        $port = ([System.Net.IPEndPoint]$l.LocalEndpoint).Port
        $l.Stop()
        if (-not @(Get-NetTCPConnection -LocalPort $port -ErrorAction SilentlyContinue).Count) { return $port }
    }
    throw "sshd.ps1: no free port found"
}

function Start-TestSshd {
    param([Parameter(Mandatory = $true)][string]$Dir, [string]$HostAlias = "test-a", [string]$Passphrase = "", [hashtable]$RemoteEnv = @{}, [switch]$AskHostKey, [string]$GitRoot = "")
    $tools = Get-TestSshdTools $GitRoot
    if (-not $tools) { throw "sshd.ps1: no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)" }
    Assert-HaettyPath $Dir
    if (Test-Path -LiteralPath $Dir) { throw "sshd.ps1: $Dir exists already: a test folder's name is not used twice" }
    $Dir = [IO.Path]::GetFullPath($Dir)
    if ($Dir -match '\s') { throw "sshd.ps1: refusing: $Dir has a space in its path: the fixture writes paths into sshd_config and ssh_config and reads them from ``ssh -G`` unquoted, where a space ends one" }
    $rhome = Join-Path $Dir "rhome"; $rtmp = Join-Path $Dir "rtmp"; $keys = Join-Path $Dir "k"
    foreach ($d in $Dir, $keys, $rhome, "$rhome\bin", "$rhome\local", "$rhome\roaming", $rtmp, "$Dir\rstate", "$Dir\rcfg", "$Dir\rclaude", "$Dir\pf", "$Dir\chome") { New-Item -ItemType Directory -Force $d | Out-Null }
    $sys = Join-Path $env:SystemRoot "System32"
    $path = @("$rhome\bin", "$($tools.Root)\usr\bin", "$($tools.Root)\mingw64\bin", $sys, $env:SystemRoot, "$sys\Wbem", "$sys\WindowsPowerShell\v1.0", "$sys\OpenSSH")
    foreach ($d in $path) {
        if ((Test-HaettyClaudeIn $d) -or (Test-Path -LiteralPath (Join-Path $d "tailscale.exe"))) { throw "sshd.ps1: refusing: $d, a folder of the remote side's PATH, holds a claude or a tailscale.exe" }
    }
    $remote = [ordered]@{
        USERPROFILE = $rhome; LOCALAPPDATA = "$rhome\local"; APPDATA = "$rhome\roaming"; TEMP = $rtmp; TMP = $rtmp; TMPDIR = ($rtmp -replace '\\', '/')
        HAETTY_INSTANCE = "dev"; HAETTY_SOCKET = "\\.\pipe\haetty-test-sshd-$PID-$([IO.Path]::GetRandomFileName().Replace('.', ''))"
        HAETTY_STATE_DIR = "$Dir\rstate"; HAETTY_CONFIG_DIR = "$Dir\rcfg"; CLAUDE_CONFIG_DIR = "$Dir\rclaude"
    }
    foreach ($k in $RemoteEnv.Keys) { $remote["$k"] = [string]$RemoteEnv[$k] }
    foreach ($k in $remote.Keys) {
        if ($k -notmatch '^[A-Za-z_][A-Za-z0-9_]*$' -or $remote[$k] -match '["\r\n]') { throw "sshd.ps1: SetEnv cannot carry $k" }
    }
    $S = [pscustomobject]@{
        Dir = $Dir; Port = 0; HostAlias = $HostAlias; User = ""; Tools = $tools
        Config = "$Dir\ssh_config"; ProbeConfig = "$Dir\ssh_config_probe"; KnownHosts = "$Dir\known_hosts"; ProbeKnownHosts = "$Dir\known_hosts_probe"; GlobalKnownHosts = "$Dir\known_hosts_global"
        UserKey = "$keys\user"; LockedKey = $(if ($Passphrase) { "$keys\locked" } else { $null }); HostKey = "$keys\host"; AuthorizedKeys = "$keys\authorized_keys"
        ServerConfig = "$Dir\sshd_config"; Log = "$Dir\sshd.log"; ProbeScript = "$Dir\probe.sh"
        RemoteHome = $rhome; RemoteBin = "$rhome\bin"; RemoteEnv = $remote; RemoteProgramFiles = "$Dir\pf"; ClientHome = "$Dir\chome"
        ListenerEnvironment = [ordered]@{
            SystemRoot = $env:SystemRoot; SystemDrive = $env:SystemDrive; windir = $env:SystemRoot; ComSpec = "$sys\cmd.exe"; PATHEXT = ".COM;.EXE;.BAT;.CMD"
            PATH = ($path -join ';'); HOME = $rhome; USERPROFILE = $rhome; LOCALAPPDATA = "$rhome\local"; APPDATA = "$rhome\roaming"; TEMP = $rtmp; TMP = $rtmp
            ProgramFiles = "$Dir\pf"
        }
        Job = [HaettyTestJob]::Create(); ListenerPid = 0; ListenerStart = $null; AskHostKey = [bool]$AskHostKey
        Evidence = @(); Facts = @{}
    }
    try {
        $who = Complete-TestSshdTool (Start-TestSshdTool $tools.Id @("-un") $S.ListenerEnvironment -OnlyEnvironment)
        $S.User = $who.Out.Trim()
        if ($who.Rc -ne 0 -or -not $S.User) { throw "sshd.ps1: ``id -un`` gave no user name: $($who.Err.Trim())" }
        $made = @(@{ File = $S.HostKey; Comment = "test-host"; Pass = "" }, @{ File = $S.UserKey; Comment = "test-user"; Pass = "" })
        if ($Passphrase) { $made += @{ File = $S.LockedKey; Comment = "test-locked"; Pass = $Passphrase } }
        foreach ($k in $made) {
            $r = Complete-TestSshdTool (Start-TestSshdTool $tools.Keygen @("-q", "-t", "ed25519", "-N", $k.Pass, "-C", $k.Comment, "-f", ($k.File -replace '\\', '/')) $S.ListenerEnvironment -OnlyEnvironment)
            if ($r.Rc -ne 0 -or -not (Test-Path -LiteralPath "$($k.File).pub")) { throw "sshd.ps1: ssh-keygen made no $($k.Comment) key: $($r.Err.Trim())" }
            Protect-TestSshFile $k.File
        }
        $pubs = @((Get-Content -LiteralPath "$($S.UserKey).pub" -Raw).Trim())
        if ($Passphrase) { $pubs += (Get-Content -LiteralPath "$($S.LockedKey).pub" -Raw).Trim() }
        [IO.File]::WriteAllText($S.AuthorizedKeys, ($pubs -join "`n") + "`n")
        $setenv = "SetEnv " + (($remote.Keys | ForEach-Object { '"' + $_ + '=' + ($remote[$_] -replace '\\', '\\') + '"' }) -join ' ')
        for ($try = 1; ; $try++) {
            $S.Port = Get-TestSshdFreePort
            $lines = @(
                "Port $($S.Port)", "AddressFamily inet", "ListenAddress 127.0.0.1", "HostKey $(ConvertTo-TestSshdPosix $S.HostKey)",
                "PidFile $(ConvertTo-TestSshdPosix "$Dir\sshd.pid")", "AuthorizedKeysFile $(ConvertTo-TestSshdPosix $S.AuthorizedKeys)",
                "PubkeyAuthentication yes", "PasswordAuthentication no", "KbdInteractiveAuthentication no", "PermitUserRC no", "PermitUserEnvironment no",
                "AllowTcpForwarding no", "AllowAgentForwarding no", "AllowStreamLocalForwarding no", "X11Forwarding no", "PermitTunnel no", "GatewayPorts no",
                "PrintMotd no", "LogLevel VERBOSE", $setenv
            )
            [IO.File]::WriteAllText($S.ServerConfig, ($lines -join "`n") + "`n")
            if (Start-TestSshdListener $S) { break }
            if ($try -ge 5) { throw "sshd.ps1: five ports in a row were taken" }
        }
        $S.Evidence += "sshd -T before the start: listenaddress 127.0.0.1:$($S.Port) and no other; strictmodes yes; no password login, no forwarding (TCP, agent, stream-local, X11, tunnel, gateway ports), no user rc, no user environment file, no subsystem, no AcceptEnv; SetEnv as parsed is what was written ($($remote.Count) values)"
        $hostPub = (Get-Content -LiteralPath "$($S.HostKey).pub" -Raw).Trim() -split ' '
        $known = "[127.0.0.1]:$($S.Port) $($hostPub[0]) $($hostPub[1])`n"
        [IO.File]::WriteAllText($S.ProbeKnownHosts, $known)
        [IO.File]::WriteAllText($S.KnownHosts, $(if ($AskHostKey) { "" } else { $known }))
        [IO.File]::WriteAllText($S.GlobalKnownHosts, "")
        $hostBlock = { param($alias, $key, $batch) "Host $alias`n  HostName 127.0.0.1`n  Port $($S.Port)`n  User $($S.User)`n  IdentityFile $($key -replace '\\', '/')`n  BatchMode $batch`n" }
        $body = & $hostBlock $HostAlias $S.UserKey "yes"
        if ($Passphrase) { $body += & $hostBlock "test-p" $S.LockedKey "no" }
        Write-TestSshConfig $S $S.Config $body -NoDefaultIdentity -HostKeyChecking $(if ($AskHostKey) { "ask" } else { "yes" })
        Write-TestSshConfig $S $S.ProbeConfig (& $hostBlock $HostAlias $S.UserKey "yes") -NoDefaultIdentity -KnownHosts $S.ProbeKnownHosts
        $probe = 'printf "pwd=%s\n" "$(pwd)"', 'printf "winhome=%s\n" "$(cygpath -w "$HOME")"', 'printf "wintmp=%s\n" "$(cygpath -w /tmp)"',
            'printf "winpath=%s\n" "$(cygpath -w -p "$PATH")"', 'printf "claude=%s\n" "$(command -v claude)"', 'printf "haetty=%s\n" "$(command -v haetty)"',
            'printf "tailscale=%s\n" "$(command -v tailscale)"', 'printf "winprogramfiles=%s\n" "$(cmd.exe //c "echo %ProgramFiles%" | tr -d "\r")"', 'echo --env', 'env'
        [IO.File]::WriteAllText($S.ProbeScript, ($probe -join "`n") + "`n")
        $S.Evidence += Test-TestSshdListener $S
        $S.Evidence += Test-TestSshConfigIsolation $S $HostAlias
        if ($Passphrase) { $S.Evidence += Test-TestSshConfigIsolation $S "test-p" }
        $S.Evidence += Test-TestSshConfigIsolation $S $HostAlias -Config $S.ProbeConfig
        $through = if ($tools.WindowsSsh) { $tools.WindowsSsh } else { $tools.GitSsh }
        $S.Evidence += Test-TestSshdLogin $S $through
        $S.Evidence += Test-TestSshdLogin $S $through -Login
    } catch {
        [void](Stop-TestSshd $S)
        throw
    }
    $S
}

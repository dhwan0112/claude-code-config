param([Parameter(Mandatory = $true)][string]$Exe)
$ErrorActionPreference = "Continue"
$env:HAETTY_E2E_QUIET = "1"
$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$origHeadless = Join-Path (Split-Path $origExe) "haetty-headless.exe"
if (-not (Test-Path -LiteralPath $origHeadless -PathType Leaf)) {
    throw "regression.ps1: haetty-headless.exe must lie beside -Exe ($origHeadless)"
}
. (Join-Path $PSScriptRoot "lib.ps1")

$script:RunStart = (Get-Date).AddSeconds(-2)
$script:Aborted = $false
$script:OwnedByPid = @{}

$W = New-HaettyRun "regrun" -NoDesktop
if (-not $W) { throw "regression.ps1: no run folder (lib.ps1 failed)" }
$W = (Get-Item -LiteralPath $W).FullName
Copy-Item -LiteralPath $origExe "$W\bin\haetty.exe" -Force -ErrorAction Stop
Copy-Item -LiteralPath $origHeadless "$W\bin\haetty-headless.exe" -Force -ErrorAction Stop
$Exe = "$W\bin\haetty.exe"
$HlExe = "$W\bin\haetty-headless.exe"

foreach ($d in "$W\fakebin", "$W\proj1", "$W\proj2", "$W\proj9") {
    New-Item -ItemType Directory -Force $d | Out-Null
}
foreach ($k in "HAETTY_WINDOW", "HAETTY_ATTACH", "HAETTY_DUMP_FRAME") {
    Remove-Item "env:$k" -ErrorAction SilentlyContinue
}

function Write-Lf([string]$Path, [string]$Text) {
    $parent = Split-Path -Parent $Path
    if ($parent) { New-Item -ItemType Directory -Force $parent | Out-Null }
    [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), (New-Object Text.UTF8Encoding $false))
}

$probeSrc = @'
using System;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class RegProbe {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleOutputCP(uint cp);
  static string Esc(byte[] b, int len) {
    StringBuilder sb = new StringBuilder();
    for (int i = 0; i < len; i++) {
      byte c = b[i];
      if (c == 0x1b) sb.Append("\\e");
      else if (c == 0x0d) sb.Append("\\r");
      else if (c == 0x0a) sb.Append("\\n");
      else if (c == 0x07) sb.Append("\\a");
      else if (c >= 0x20 && c < 0x7f) sb.Append((char)c);
      else sb.Append(string.Format("\\x{0:x2}", c));
    }
    return sb.ToString();
  }
  public static int Main(string[] args) {
    SetConsoleOutputCP(65001);
    IntPtr hOut = GetStdHandle(-11);
    uint om;
    if (GetConsoleMode(hOut, out om)) SetConsoleMode(hOut, om | 0x0004u);
    IntPtr hIn = GetStdHandle(-10);
    uint im;
    if (GetConsoleMode(hIn, out im)) SetConsoleMode(hIn, 0x0200u);
    Stream sout = Console.OpenStandardOutput();
    foreach (string a in args) {
      string seq = a.StartsWith("kitty=") ? ("\x1b[>" + a.Substring(6) + "u") : ("\x1b[?" + a + "h");
      byte[] sb = Encoding.ASCII.GetBytes(seq);
      sout.Write(sb, 0, sb.Length);
    }
    byte[] ready = Encoding.ASCII.GetBytes("READY\r\n");
    sout.Write(ready, 0, ready.Length);
    sout.Flush();
    Thread cap = new Thread(delegate() { Thread.Sleep(90000); Environment.Exit(0); });
    cap.IsBackground = true;
    cap.Start();
    Stream sin = Console.OpenStandardInput();
    byte[] buf = new byte[4096];
    while (true) {
      int n = sin.Read(buf, 0, buf.Length);
      if (n <= 0) break;
      byte[] line = Encoding.ASCII.GetBytes("GOT " + Esc(buf, n) + "\r\n");
      sout.Write(line, 0, line.Length);
      sout.Flush();
    }
    return 0;
  }
}
'@

$sleeperSrc = @'
using System;
using System.Threading;
public static class RegSleeper {
  public static int Main() {
    Thread.Sleep(180000);
    return 0;
  }
}
'@

$claudeSrc = @'
using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading;
public static class RegClaude {
  const string LogPath = @"__LOG__";
  public static int Main(string[] args) {
    string line = Process.GetCurrentProcess().Id + " " + string.Join(" ", args) + "\n";
    for (int i = 0; i < 40; i++) {
      try {
        File.AppendAllText(LogPath, line, new UTF8Encoding(false));
        break;
      } catch (IOException) {
        Thread.Sleep(25);
      }
    }
    Console.Write("FAKECLAUDE\r\n");
    Console.Out.Flush();
    Thread.Sleep(180000);
    return 0;
  }
}
'@

$joinerSrc = @'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class RegJoiner {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleOutputCP(uint cp);
  static void Emit(Stream s, byte[] data) {
    s.Write(data, 0, data.Length);
    s.Flush();
  }
  public static int Main(string[] args) {
    SetConsoleOutputCP(65001);
    IntPtr hOut = GetStdHandle(-11);
    uint om;
    if (GetConsoleMode(hOut, out om)) SetConsoleMode(hOut, om | 0x0004u);
    Stream s = Console.OpenStandardOutput();
    Emit(s, Encoding.ASCII.GetBytes("\x1b[?25l"));
    string mode = args.Length > 0 ? args[0] : "split";
    int holdSec = args.Length > 1 ? int.Parse(args[1]) : 4;
    if (holdSec > 60) holdSec = 60;
    byte[] cafe = Encoding.ASCII.GetBytes("cafe");
    byte[] acute = new byte[] { 0xCC, 0x81 };
    byte[] crlfHeart = new byte[] { 0x0D, 0x0A, 0xE2, 0x9D, 0xA4 };
    byte[] vs16 = new byte[] { 0xEF, 0xB8, 0x8F };
    if (mode == "split") {
      Thread.Sleep(1500);
      Emit(s, cafe);
      Thread.Sleep(1000);
      Emit(s, acute);
      Thread.Sleep(1000);
      Emit(s, crlfHeart);
      Thread.Sleep(1000);
      Emit(s, vs16);
    } else if (mode == "frame-split") {
      Thread.Sleep(1500);
      Emit(s, cafe);
      Thread.Sleep(1000);
      Emit(s, acute);
    } else if (mode == "frame-whole") {
      byte[] whole = new byte[cafe.Length + acute.Length];
      Buffer.BlockCopy(cafe, 0, whole, 0, cafe.Length);
      Buffer.BlockCopy(acute, 0, whole, cafe.Length, acute.Length);
      Emit(s, whole);
    }
    Thread.Sleep(holdSec * 1000);
    return 0;
  }
}
'@

$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
$ProbeExe = "$W\bin\probe.exe"
$SleeperExe = "$W\bin\sleeper.exe"
$FakeClaudeExe = "$W\fakebin\claude.exe"
$JoinerExe = "$W\bin\joiner.exe"
$StartsLog = "$W\claude-starts.log"

Remove-Item -LiteralPath $ProbeExe, $SleeperExe, $FakeClaudeExe, $JoinerExe -Force -ErrorAction SilentlyContinue
Write-Lf "$W\probe.cs" $probeSrc
Write-Lf "$W\sleeper.cs" $sleeperSrc
Write-Lf "$W\claude.cs" ($claudeSrc.Replace("__LOG__", $StartsLog))
Write-Lf "$W\joiner.cs" $joinerSrc

& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\probe.cs')) -OutputAssembly '$ProbeExe' -OutputType ConsoleApplication" | Out-Null
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\sleeper.cs')) -OutputAssembly '$SleeperExe' -OutputType ConsoleApplication" | Out-Null
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\claude.cs')) -OutputAssembly '$FakeClaudeExe' -OutputType ConsoleApplication" | Out-Null
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\joiner.cs')) -OutputAssembly '$JoinerExe' -OutputType ConsoleApplication" | Out-Null
foreach ($built in $ProbeExe, $SleeperExe, $FakeClaudeExe, $JoinerExe) {
    if (-not (Test-Path -LiteralPath $built -PathType Leaf)) { throw "regression.ps1: failed to compile $built" }
}

function Read-ProcPath([System.Diagnostics.Process]$Proc) {
    for ($try = 0; $try -lt 10; $try++) {
        try {
            $path = $Proc.MainModule.FileName
            if ($path) { return $path }
        } catch {}
        if ($try -eq 0) {
            try {
                $row = Get-CimInstance Win32_Process -Filter "ProcessId = $($Proc.Id)" -ErrorAction SilentlyContinue
                if ($row -and $row.ExecutablePath) { return [string]$row.ExecutablePath }
            } catch {}
        }
        try { if ($Proc.HasExited) { return "" } } catch { return "" }
        Start-Sleep -Milliseconds 25
    }
    ""
}
function Track-Proc([System.Diagnostics.Process]$Proc, [string]$WantPath = $Exe) {
    if (-not $Proc -or $Proc.Id -le 0 -or $Proc.Id -eq $PID) { return }
    if ($script:OwnedByPid.ContainsKey($Proc.Id)) { return }
    try {
        $null = $Proc.Handle
        if ($Proc.HasExited -or $Proc.StartTime -lt $script:RunStart) { return }
        $path = Read-ProcPath $Proc
        if (-not $path -or $path -ine $WantPath) { return }
        $script:OwnedByPid[$Proc.Id] = $Proc
    } catch {}
}
function Track-Pid([int]$PidVal, [datetime]$NotBefore, [string]$PathPrefix = "", [int]$WantParent = 0) {
    if ($PidVal -le 0 -or $PidVal -eq $PID -or $script:OwnedByPid.ContainsKey($PidVal)) { return }
    $pr = $null
    try {
        $pr = Get-Process -Id $PidVal -ErrorAction Stop
        $null = $pr.Handle
        if ($pr.HasExited -or $pr.StartTime -lt $NotBefore -or $pr.StartTime -lt $script:RunStart) {
            $pr.Dispose()
            return
        }
        if ($PathPrefix) {
            $path = $pr.MainModule.FileName
            if (-not $path -or -not $path.StartsWith($PathPrefix, [StringComparison]::OrdinalIgnoreCase)) {
                $pr.Dispose()
                return
            }
        }
        if ($WantParent -gt 0) {
            $row = Get-CimInstance Win32_Process -Filter "ProcessId = $PidVal" -ErrorAction SilentlyContinue
            if (-not $row -or [int]$row.ParentProcessId -ne $WantParent) {
                $pr.Dispose()
                return
            }
        }
        $script:OwnedByPid[$PidVal] = $pr
    } catch { if ($pr) { $pr.Dispose() } }
}
function Track-RunProcs {
    foreach ($wp in @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) })) {
        Track-Pid ([int]$wp.ProcessId) $script:RunStart "$W\"
    }
}
function Capture-Children {
    for ($passIdx = 0; $passIdx -lt 2; $passIdx++) {
        $snap = @($script:OwnedByPid.Values)
        foreach ($parent in $snap) {
            try {
                if ($parent.HasExited) { continue }
                $ppid = $parent.Id
                $pstart = $parent.StartTime
                foreach ($ch in @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $ppid")) {
                    Track-Pid ([int]$ch.ProcessId) $pstart "" $ppid
                }
            } catch {}
        }
    }
}
function Status-Obj {
    $raw = Run-Haetty @("status", "--json") $null @{ HAETTY_LOG = "warn" }
    if (-not $raw) { return $null }
    try { $raw | ConvertFrom-Json } catch { $null }
}
function Daemon-Pid {
    $st = Status-Obj
    if ($null -eq $st) { return -1 }
    if ($st -and $st.daemon_pid) {
        $dp = [int]$st.daemon_pid
        Track-Pid $dp $script:RunStart "$W\"
        $dp
    } else { 0 }
}
function Owned-Alive {
    Track-RunProcs
    $alive = New-Object System.Collections.Generic.List[int]
    foreach ($pr in $script:OwnedByPid.Values) {
        try { if (-not $pr.HasExited) { [void]$alive.Add($pr.Id) } } catch {}
    }
    @($alive)
}
function Wait-For([int]$Sec, [scriptblock]$Cond) {
    $end = (Get-Date).AddSeconds($Sec)
    while ((Get-Date) -lt $end) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 150 }
    [bool](& $Cond)
}
function Kill-Handle([int]$PidVal) {
    if ($PidVal -le 0 -or -not $script:OwnedByPid.ContainsKey($PidVal)) { return $false }
    $pr = $script:OwnedByPid[$PidVal]
    try { if (-not $pr.HasExited) { $pr.Kill() } } catch {}
    Wait-For 10 { try { $pr.HasExited } catch { $true } }
}
function Teardown {
    Track-RunProcs
    Capture-Children
    foreach ($wp in @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath -ieq $Exe -and "$($_.CommandLine)" -notmatch '\bdaemon\b' })) {
        $wid = [int]$wp.ProcessId
        Track-Pid $wid $script:RunStart "$W\"
        [void](Kill-Handle $wid)
    }
    $d = Daemon-Pid
    Capture-Children
    if ($d -gt 0 -and $script:OwnedByPid.ContainsKey($d)) { [void](Kill-Handle $d) }
    Track-RunProcs
    Capture-Children
    foreach ($pr in @($script:OwnedByPid.Values)) {
        try { if (-not $pr.HasExited) { $pr.Kill() } } catch {}
    }
    foreach ($pr in @($script:OwnedByPid.Values)) {
        [void](Wait-For 5 { try { $pr.HasExited } catch { $true } })
    }
    Start-Sleep -Milliseconds 300
}

function Sessions-Sorted {
    $st = Status-Obj
    if (-not $st -or -not $st.sessions) { return @() }
    @($st.sessions | Sort-Object created_ms)
}
function Running-Sessions { @(Sessions-Sorted | Where-Object { $_.state -eq "running" }) }
function Sid-At([int]$Index0) {
    $s = Sessions-Sorted
    if ($s.Count -gt $Index0) { [string]$s[$Index0].id } else { "" }
}
function Last-Sid {
    $s = Sessions-Sorted
    if ($s.Count) { [string]$s[-1].id } else { "" }
}
function Screen-Of([string]$Sid) {
    if (-not $Sid) { return "" }
    Run-Haetty @("status", "--screen", $Sid) $null @{ HAETTY_LOG = "warn" }
}
function Wait-Screen([string]$Sid, [string]$Needle, [int]$Sec = 12) {
    Wait-For $Sec { (Screen-Of $Sid).Contains($Needle) }
}
function Start-RegGui([string]$LogTag, [string[]]$ExtraArgs = @(), [string]$Cwd = "", [switch]$Restore, [int]$Cols = 80, [int]$Rows = 20, [hashtable]$ExtraEnv = @{}) {
    if (-not $Cwd) { $Cwd = $W }
    $saved = @{}
    $toSet = @{ HAETTY_LOG_FILE = "$W\$LogTag.log" }
    foreach ($k in $ExtraEnv.Keys) { $toSet[$k] = $ExtraEnv[$k] }
    foreach ($k in $toSet.Keys) {
        $saved[$k] = [Environment]::GetEnvironmentVariable($k)
        [Environment]::SetEnvironmentVariable($k, [string]$toSet[$k])
    }
    $restoreArgs = if ($Restore) { @("--start-folder", "launch") } else { @("--restore-tabs", "false", "--start-folder", "launch") }
    $al = @($Exe, "--cols", "$Cols", "--rows", "$Rows") + $restoreArgs + (Engine-Args) + $ExtraArgs
    try {
        $pr = Start-Quiet $al $Cwd
    } finally {
        foreach ($k in $saved.Keys) { [Environment]::SetEnvironmentVariable($k, $saved[$k]) }
    }
    $script:Gui = $pr
    Track-Proc $pr
    Quiet-Up $pr.Id
    Start-Sleep 2
    [void](Daemon-Pid)
    Capture-Children
    [int]$pr.Id
}
function Send-Quiet([scriptblock]$Do) {
    try { & $Do } catch {
        $script:Aborted = $true
        Bad "keys" "$_"
        Teardown
        Total "regression (Windows)" -Stopped
        exit 2
    }
}
function K([int]$PidVal, [string]$Chord, [int]$WaitMs = 500) { Send-Quiet { Quiet-Chord $PidVal $Chord $WaitMs } }
function Typ([int]$PidVal, [string]$Text, [int]$WaitMs = 400) { Send-Quiet { Quiet-Type $PidVal $Text $WaitMs } }

function Crash-Info {
    $r = Running-Sessions
    $att = @($r | Where-Object { [int]$_.attached -gt 0 }).Count
    $ids = @($r | ForEach-Object { if ($_.claude_session) { [string]$_.claude_session } else { "-" } }) -join ' '
    "$($r.Count) $att $ids"
}
function Starts-Count {
    $txt = Read-LogText $StartsLog
    if (-not $txt) { return 0 }
    @($txt -split "`r?`n" | Where-Object { $_.Trim() }).Count
}
function Resumes-Summary {
    $txt = Read-LogText $StartsLog
    if (-not $txt) { return "" }
    $counts = @{}
    foreach ($m in [regex]::Matches($txt, '--resume\s+([0-9a-f-]+)')) {
        $cid = $m.Groups[1].Value
        $counts[$cid] = 1 + [int]$counts[$cid]
    }
    (@($counts.Keys | Sort-Object | ForEach-Object { "$($counts[$_])x$_" }) -join ' ')
}
function Read-LogText([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return "" }
    try {
        $fs = [IO.File]::Open($Path, "Open", "Read", "ReadWrite, Delete")
        try { (New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd() } finally { $fs.Dispose() }
    } catch { "" }
}

try {
    Write-Host "INFO skipped sections: osc52 & ctrl+shift+v (shared Windows clipboard), mouse wheel \e[<64; (not covered on Windows yet), resize (covered by windows.ps1 and panes.ps1 on branch windows/2026-12-27-e2e-twins-keys), real-claude ctrl+c (covered by real-runs.ps1), ibus IME (Linux; not covered on Windows yet), WM_CLASS/_NET_WM_ICON/install-desktop (X11/XDG)"

    Write-Lf "$W\cfg\config" "sidebar = hide`n"
    $g = Start-RegGui "keys" @($ProbeExe, "1006", "1000", "2004", "1004", "kitty=1")
    $ksid = Last-Sid
    if ($ksid -and (Wait-Screen $ksid "READY" 12)) {
        Typ $g "a" 200
        Typ $g "Z" 200
        K $g "shift+enter" 500
        $sc = Screen-Of $ksid
        $gotLines = (@($sc -split "`r?`n" | Where-Object { $_.TrimStart().StartsWith("GOT ") }) -join "`n")
        foreach ($want in "a", "Z", "\e[13;2u", "\e[I") {
            if ($gotLines.Contains($want)) { Ok "keys: $want" } else { Bad "keys: $want" "not in probe GOT lines" }
        }
    } else {
        Bad "keys" "probe not READY"
    }
    Teardown

    Write-Lf "$W\cfg\config" "keybind = ctrl+shift+n=new_tab`nwindow-padding = 4`nsidebar = hide`n"
    $g = Start-RegGui "tabs" @($ProbeExe)
    $t0 = Sid-At 0
    if ($t0 -and (Wait-Screen $t0 "READY" 12)) {
        K $g "ctrl+shift+t" 1200
        [void](Wait-For 10 { (Sessions-Sorted).Count -eq 2 })
        if ((Sessions-Sorted).Count -eq 2) { Ok "new tab (2 sessions)" } else { Bad "new tab" "sessions=$((Sessions-Sorted).Count)" }
        $t1 = Sid-At 1
        [void](Wait-Screen $t1 "READY" 10)
        Typ $g "x2" 500
        $s0 = Screen-Of $t0; $s1 = Screen-Of $t1
        if ($s1.Contains("GOT x") -and -not $s0.Contains("GOT x")) { Ok "input goes to the new tab" } else { Bad "tab input" "tab1 has=$($s0.Contains('GOT x')) tab2 has=$($s1.Contains('GOT x'))" }
        K $g "alt+1" 400
        Typ $g "y1" 500
        $s0 = Screen-Of $t0; $s1 = Screen-Of $t1
        if ($s0.Contains("GOT y") -and -not $s1.Contains("GOT y")) { Ok "alt+1 selects tab 1" } else { Bad "alt+1" "tab1 has=$($s0.Contains('GOT y')) tab2 has=$($s1.Contains('GOT y'))" }
        K $g "ctrl+shift+w" 600
        if ((Sessions-Sorted).Count -eq 2) { Ok "first ctrl+shift+w only warns" } else { Bad "close confirm" "sessions=$((Sessions-Sorted).Count)" }
        K $g "ctrl+shift+w" 1000
        [void](Wait-For 8 { (Sessions-Sorted).Count -eq 1 })
        if ((Sessions-Sorted).Count -eq 1) { Ok "second ctrl+shift+w closes" } else { Bad "close" "sessions=$((Sessions-Sorted).Count)" }
        K $g "ctrl+shift+p" 400; Typ $g "new" 250; K $g "enter" 1200
        [void](Wait-For 8 { (Sessions-Sorted).Count -eq 2 })
        if ((Sessions-Sorted).Count -eq 2) { Ok "palette: new tab" } else { Bad "palette" "sessions=$((Sessions-Sorted).Count)" }
        K $g "ctrl+shift+n" 1200
        [void](Wait-For 8 { (Sessions-Sorted).Count -eq 3 })
        if ((Sessions-Sorted).Count -eq 3) { Ok "config keybind ctrl+shift+n" } else { Bad "config keybind" "sessions=$((Sessions-Sorted).Count)" }
        K $g "ctrl+shift+p" 400; Typ $g "close tab" 250; K $g "enter" 600
        if ((Sessions-Sorted).Count -eq 3) { Ok "palette Close tab: the first Enter only warns" } else { Bad "palette close confirm" "sessions=$((Sessions-Sorted).Count)" }
        K $g "ctrl+shift+p" 400; Typ $g "close tab" 250; K $g "enter" 1000
        [void](Wait-For 8 { (Sessions-Sorted).Count -eq 2 })
        if ((Sessions-Sorted).Count -eq 2) { Ok "palette Close tab: the second Enter closes" } else { Bad "palette close" "sessions=$((Sessions-Sorted).Count)" }
    } else {
        Bad "tabs" "probe not READY"
    }
    Teardown

    Write-Lf "$W\cfg\config" "sidebar = hide`n"
    Remove-Item -Recurse -Force "$W\state\tabs" -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force "$W\state\tabs" | Out-Null
    $g = Start-RegGui "ts1" @($SleeperExe) "$W\proj1"
    K $g "ctrl+shift+t" 1200
    [void](Wait-For 10 { (Sessions-Sorted).Count -eq 2 })
    Start-Sleep 1
    $lastFile = "$W\state\tabs\last.tsv"
    $rows = if (Test-Path -LiteralPath $lastFile) { @((Read-LogText $lastFile) -split "`r?`n" | Where-Object { $_ -and -not $_.StartsWith("#") }).Count } else { 0 }
    if ($rows -eq 2) { Ok "tab set last has 2 tabs" } else { Bad "tab set last" "rows=$rows" }
    Teardown

    $g = Start-RegGui "ts2" @($SleeperExe) "$W\proj2" -Restore
    [void](Wait-For 12 { (Sessions-Sorted).Count -eq 3 })
    $nTs2 = (Sessions-Sorted).Count
    if ($nTs2 -eq 3) { Ok "restart reopened 2 tabs (+1 requested)" } else { Bad "restore" "new sessions=$nTs2" }
    if (Test-Path -LiteralPath "$W\state\tabs\previous.tsv" -PathType Leaf) { Ok "set previous written" } else { Bad "previous" "missing" }
    Teardown

    $g = Start-RegGui "ts3" @($SleeperExe) "$W\proj2"
    [void](Wait-For 10 { (Sessions-Sorted).Count -eq 1 })
    $nTs3 = (Sessions-Sorted).Count
    if ($nTs3 -eq 1) { Ok "restore-tabs false: only the requested tab" } else { Bad "restore off" "new sessions=$nTs3" }
    Teardown

    Remove-Item -Recurse -Force "$W\state\tabs" -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force "$W\state\tabs" | Out-Null
    Write-Lf $StartsLog ""
    $key9 = "$W\proj9" -replace '[^A-Za-z0-9]', '-'
    $proj9Tr = "$W\claude\projects\$key9"
    New-Item -ItemType Directory -Force $proj9Tr | Out-Null
    Write-Lf "$proj9Tr\aaaa-1111.jsonl" "{}`n"
    Write-Lf "$proj9Tr\bbbb-2222.jsonl" "{}`n"

    $g = Start-RegGui "r1" @($FakeClaudeExe) "$W\proj9" -Restore
    K $g "ctrl+shift+t" 1200
    [void](Wait-For 12 { (Running-Sessions).Count -ge 2 })
    $rIds = @(Running-Sessions | ForEach-Object { [string]$_.id })
    if ($rIds.Count -ge 2) {
        [void](Run-Haetty @("statusline") '{"session_id":"aaaa-1111"}' @{ HAETTY_SESSION_ID = $rIds[0]; HAETTY_LOG = "warn" })
        [void](Run-Haetty @("statusline") '{"session_id":"bbbb-2222"}' @{ HAETTY_SESSION_ID = $rIds[1]; HAETTY_LOG = "warn" })
        [void](Wait-For 8 { $lt = Read-LogText $lastFile; $lt.Contains("aaaa-1111") -and $lt.Contains("bbbb-2222") })
        $lt = Read-LogText $lastFile
        if ($lt.Contains("aaaa-1111") -and $lt.Contains("bbbb-2222")) { Ok "tab set has both conversation ids" } else { Bad "last.tsv" $lt }
    } else {
        Bad "tab set has both conversation ids" "only $($rIds.Count) session(s)"
    }

    $g1Gone = Kill-Handle $g
    if (-not $g1Gone) { Bad "r1 kill" "window $g still running" }
    Start-Sleep -Milliseconds 500
    $g = Start-RegGui "r2" @() "$W\proj9" -Restore
    [void](Wait-For 10 { (Crash-Info) -eq "2 2 aaaa-1111 bbbb-2222" })
    $ci2 = Crash-Info; $st2 = Starts-Count; $rs2 = Resumes-Summary
    if ($g1Gone -and $ci2 -eq "2 2 aaaa-1111 bbbb-2222" -and $st2 -eq 2 -and -not $rs2) { Ok "reattached 2 tabs, no Claude started, no --resume" } else { Bad "reattach" "gone=$g1Gone $ci2 starts=$st2 [$rs2]" }
    if ((Read-LogText "$W\r2.log").Contains("reattaching session")) { Ok "GUI log: reattaching" } else { Bad "reattach log" "missing reattaching session" }

    $g2Gone = Kill-Handle $g
    if (-not $g2Gone) { Bad "r2 kill" "window $g still running" }
    Start-Sleep -Milliseconds 500
    $g = Start-RegGui "r3" @($FakeClaudeExe) "$W\proj9" -Restore
    [void](Wait-For 12 { (Running-Sessions).Count -eq 3 -and (Starts-Count) -eq 3 })
    $ci3 = Crash-Info; $parts3 = $ci3 -split ' '; $st3 = Starts-Count; $rs3 = Resumes-Summary
    if ($g2Gone -and $parts3.Count -ge 2 -and $parts3[0] -eq "3" -and $parts3[1] -eq "3" -and $st3 -eq 3 -and -not $rs3) { Ok "explicit program: 2 reattached + 1 new, no --resume" } else { Bad "explicit" "gone=$g2Gone $ci3 starts=$st3 [$rs3]" }

    Teardown
    Write-Lf $StartsLog ""
    $g4 = Start-RegGui "r4" @() "$W\proj9" -Restore
    [void](Wait-For 15 { (Running-Sessions).Count -eq 3 -and (Resumes-Summary) -eq "1xaaaa-1111 1xbbbb-2222" })
    $ci4 = Crash-Info; $parts4 = $ci4 -split ' '; $rs4 = Resumes-Summary
    if ($rs4 -eq "1xaaaa-1111 1xbbbb-2222" -and $parts4.Count -ge 1 -and $parts4[0] -eq "3") { Ok "restored 3 tabs, each conversation resumed exactly once" } else { Bad "restore" "$ci4 [$rs4]" }

    $g5 = Start-RegGui "r5" @($SleeperExe) "$W\proj9"
    [void](Wait-For 10 { (Running-Sessions).Count -eq 4 })
    $g5Gone = Kill-Handle $g5
    if (-not $g5Gone) { Bad "r5 kill" "window $g5 still running" }
    Start-Sleep -Milliseconds 600
    K $g4 "ctrl+shift+p" 400; Typ $g4 "attach det" 300; K $g4 "enter" 1500
    [void](Wait-For 10 { $c = (Crash-Info) -split ' '; $c.Count -ge 2 -and $c[0] -eq "4" -and $c[1] -eq "4" })
    $ci5 = Crash-Info; $parts5 = $ci5 -split ' '
    if ($g5Gone -and $parts5.Count -ge 2 -and $parts5[0] -eq "4" -and $parts5[1] -eq "4") { Ok "palette 'Attach detached sessions' took the orphan" } else { Bad "palette attach" "gone=$g5Gone $ci5" }
    Teardown

    $heart = [string][char]0x2764
    $wantCafe = "cafe" + [char]0x0301
    $wantHeart = $heart + [char]0xFE0F
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $HlExe
    foreach ($arg in @("--cols", "20", "--rows", "4", "--timeout", "20", "-e", "wait-text cafe", "-e", "sleep 1500", "-e", "wait-text $heart", "-e", "sleep 1500", "--dump", "text", "--", $JoinerExe, "split", "2")) {
        [void]$psi.ArgumentList.Add($arg)
    }
    $psi.WorkingDirectory = $W
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8; $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    $hlProc = [System.Diagnostics.Process]::Start($psi)
    Track-Proc $hlProc $HlExe
    $hlOutTask = $hlProc.StandardOutput.ReadToEndAsync()
    $hlErrTask = $hlProc.StandardError.ReadToEndAsync()
    if (-not $hlProc.WaitForExit(35000)) { try { $hlProc.Kill() } catch {}; [void]$hlProc.WaitForExit(5000) }
    [void][System.Threading.Tasks.Task]::WaitAll(@($hlOutTask, $hlErrTask), 5000)
    $hlOut = if ($hlOutTask.IsCompleted) { $hlOutTask.Result } else { "" }
    $idx1 = $hlOut.IndexOf($wantCafe, [StringComparison]::Ordinal)
    $idx2 = if ($idx1 -ge 0) { $hlOut.IndexOf($wantHeart, $idx1 + $wantCafe.Length, [StringComparison]::Ordinal) } else { -1 }
    if ($idx1 -ge 0 -and $idx2 -gt $idx1) { Ok "headless: late combining mark and VS16 shown" } else { Bad "headless: late joiners" "rc=$($hlProc.ExitCode) len=$($hlOut.Length) cafe=$idx1 heart=$idx2" }

    foreach ($v in "split", "whole") {
        Remove-Item -LiteralPath "$W\join-$v.ppm" -Force -ErrorAction SilentlyContinue
        [void](Start-RegGui "join-$v" @($JoinerExe, "frame-$v", "10") $W -Cols 20 -Rows 4 -ExtraEnv @{ HAETTY_DUMP_FRAME = "$W\join-$v.ppm" })
        Start-Sleep 6
        Teardown
    }
    $okFrame = $false
    if ((Test-Path -LiteralPath "$W\join-split.ppm") -and (Test-Path -LiteralPath "$W\join-whole.ppm")) {
        $bSplit = [IO.File]::ReadAllBytes("$W\join-split.ppm")
        $bWhole = [IO.File]::ReadAllBytes("$W\join-whole.ppm")
        if ($bSplit.Length -gt 0 -and $bSplit.Length -eq $bWhole.Length) {
            $same = $true
            for ($i = 0; $i -lt $bSplit.Length; $i++) {
                if ($bSplit[$i] -ne $bWhole[$i]) { $same = $false; break }
            }
            $okFrame = $same
        }
    }
    if ($okFrame) { Ok "GUI frame: late combining mark drawn as in one read" } else { Bad "GUI frame: late combining mark" "join-split.ppm differs or missing" }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally {
    Teardown
    Start-Sleep -Milliseconds 400
    if (-not $script:Aborted) {
        $remProcs = @(Owned-Alive)
        $liveDaemon = Daemon-Pid
        if ($remProcs.Count -eq 0 -and $liveDaemon -eq 0) { Ok "no process of this run is left" } else { Bad "leftovers" "$($remProcs.Count) process(es), daemon $(if ($liveDaemon -lt 0) { 'unknown: haetty status could not be read' } else { $liveDaemon })" }
    }
    foreach ($pr in @($script:OwnedByPid.Values)) {
        try { $pr.Dispose() } catch {}
    }
}
Total "regression (Windows)"
exit (Get-HaettyFailed)

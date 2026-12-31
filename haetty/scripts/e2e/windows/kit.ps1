if (-not ('HaettyFrame' -as [type])) {
    Add-Type -TypeDefinition @'
using System; using System.IO; using System.Runtime.InteropServices;
public static class HaettyFrame {
  [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
  public static byte[] Load(string p, out int w, out int h, out int off) {
    w = 0; h = 0; off = 0;
    byte[] b; try { b = File.ReadAllBytes(p); } catch (IOException) { return null; }
    int i = 0; string[] tok = new string[4];
    for (int t = 0; t < 4; t++) {
      while (i < b.Length && b[i] <= 32) i++;
      int s = i; while (i < b.Length && b[i] > 32) i++;
      if (i >= b.Length) return null;
      tok[t] = System.Text.Encoding.ASCII.GetString(b, s, i - s);
    }
    i++;
    if (tok[0] != "P6") return null;
    w = int.Parse(tok[1]); h = int.Parse(tok[2]); off = i;
    return b.Length == off + 3 * w * h ? b : null;
  }
  public static int NonGrey(string p) {
    int w, h, o; byte[] b = Load(p, out w, out h, out o); if (b == null) return -1;
    int n = 0;
    for (int i = o; i + 2 < b.Length; i += 3) {
      int r = b[i], g = b[i + 1], bl = b[i + 2];
      if (Math.Max(Math.Abs(r - g), Math.Max(Math.Abs(g - bl), Math.Abs(r - bl))) > 12) n++;
    }
    return n;
  }
  public static bool SameLeft(string a, string c, int x0) {
    int wa, ha, oa, wc, hc, oc;
    byte[] A = Load(a, out wa, out ha, out oa), C = Load(c, out wc, out hc, out oc);
    if (A == null || C == null || wa != wc || ha != hc) return false;
    int x = Math.Min(x0, wa);
    for (int y = 0; y < ha; y++)
      for (int k = 0; k < 3 * x; k++)
        if (A[oa + 3 * y * wa + k] != C[oc + 3 * y * wc + k]) return false;
    return true;
  }
}
'@
}

function Open-Gui([int]$Cols, [int]$Rows, [string]$Program, [string[]]$Arguments, [string]$Cwd, [switch]$Restore) {
    $al = @("--notifications", "false", "--cols", "$Cols", "--rows", "$Rows", "--start-folder", "launch") + $(if ($Restore) { @() } else { @("--restore-tabs", "false") }) + (Engine-Args)
    if ($Program) { $al += @($Program) + $Arguments } else { $al += Cmd-Tab-Args }
    if ($script:Quiet) { $script:Gui = Start-Quiet (@($Exe) + $al) $Cwd; Quiet-Up $script:Gui.Id; Start-Sleep 2; Set-Cells $Cols $Rows; return }
    $script:Gui = Start-Process -FilePath $Exe -ArgumentList $al -WorkingDirectory $Cwd -PassThru
    for ($i = 0; $i -lt 60; $i++) { Start-Sleep -Milliseconds 250; $script:Gui.Refresh(); if ($script:Gui.MainWindowHandle -ne 0) { break } }
    Start-Sleep 2
    Focus-Diag "window up"
    Guard-Pointer "the window"
    Set-Cells $Cols $Rows
}

if (-not ('HaettyStops' -as [type])) {
    Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.ComponentModel; using System.Diagnostics;
public static class HaettyStops {
  static readonly List<Process> held = new List<Process>();
  static readonly DateTime since = Process.GetCurrentProcess().StartTime;
  public static int Count { get { return held.Count; } }
  public static string Add(object id) {
    if (!(id is int || id is uint || id is long)) return "'" + id + "' is no process id";
    long n = Convert.ToInt64(id);
    if (n <= 0 || n > int.MaxValue) return n + " is no process id";
    try {
      Process p = Process.GetProcessById((int)n);
      IntPtr h = p.Handle;
      if (p.StartTime <= since) return "process " + n + " is older than this run";
      held.Add(p);
      return "";
    } catch (ArgumentException) { return "process " + n + " does not run";
    } catch (InvalidOperationException) { return "process " + n + " has ended";
    } catch (Win32Exception e) { return "process " + n + ": " + e.Message; }
  }
  public static string StopAll() {
    List<string> bad = new List<string>();
    foreach (Process p in held) {
      try { if (!p.HasExited) p.Kill(); }
      catch (InvalidOperationException) { }
      catch (Win32Exception e) { bad.Add("process " + p.Id + ": " + e.Message); }
    }
    held.Clear();
    return string.Join("; ", bad);
  }
}
'@
}
function Register-Stop($ProcessId) { $why = [HaettyStops]::Add($ProcessId); if ($why) { Bad "stop list" $why } }
function Stop-All {
    try { Stop-Gui } catch {}
    $why = [HaettyStops]::StopAll(); if ($why) { Bad "stop list" $why }
    $left = @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase) })
    foreach ($row in $left) {
        $p = Own-Process $row.ProcessId
        if ($p) { try { if ("$($p.Path)".StartsWith("$W\", [StringComparison]::OrdinalIgnoreCase)) { $p.Kill() } } catch {} }
    }
}
function Script-Error($E) { Bad "script error" "$($E.InvocationInfo.ScriptName):$($E.InvocationInfo.ScriptLineNumber): $($E.Exception.Message)" }
function Snap([string]$Name, [int]$WaitMs = 800) {
    Start-Sleep -Milliseconds $WaitMs
    for ($t = 0; $t -lt 20; $t++) {
        $fw = 0; $fh = 0; $fo = 0
        $b = [HaettyFrame]::Load("$W\f.ppm", [ref]$fw, [ref]$fh, [ref]$fo)
        if ($b) { [IO.File]::WriteAllBytes("$W\$Name.ppm", $b); return }
        Start-Sleep -Milliseconds 150
    }
    throw "kit.ps1: no complete frame in $W\f.ppm"
}
function Require-TestClipboard {
    if ((Log-Count "clipboard: this window's memory") -eq 0) { throw "this window uses the system clipboard: a drag would overwrite the person's" }
}
function Clip-Seq { [HaettyFrame]::GetClipboardSequenceNumber() }
function Grey-Count([string]$Name) { [HaettyFrame]::NonGrey("$W\$Name.ppm") }
function Same-Left([string]$A, [string]$B) { [HaettyFrame]::SameLeft("$W\$A.ppm", "$W\$B.ppm", $script:TermPx) }

function Gui-Scale {
    $s = Select-String -Path "$W\gui.log" -Pattern 'at scale ([0-9.]+)' -ErrorAction SilentlyContinue | Select-Object -Last 1
    if ($s) { [double]$s.Matches[0].Groups[1].Value } else { 1.0 }
}
function Set-Cells([int]$Cols, [int]$Rows) {
    $cs = Client-Size; $sc = Gui-Scale
    $script:WW = $cs[0]; $script:WH = $cs[1]
    $script:CW = [int][Math]::Floor(($WW - 2 * [Math]::Round(10 * $sc)) / $Cols)
    $script:CH = [int][Math]::Floor(($WH - 2 * [Math]::Round(6 * $sc)) / $Rows)
    $script:OX = [int][Math]::Floor(($WW - $Cols * $CW) / 2)
    $script:OY = [int][Math]::Floor(($WH - $Rows * $CH) / 2)
    $script:TermPx = $WW
    Write-Host "INFO window client ${WW}x$WH px, scale $sc, cell ${CW}x$CH px, grid origin ($OX, $OY)"
}
function Cell-X([int]$Col) { $script:OX + $Col * $script:CW + [int]($script:CW / 2) }
function Cell-Y([int]$Row) { $script:OY + $Row * $script:CH + [int]($script:CH / 2) }

function Guard-Pointer([string]$What) {
    Refuse-Quiet $What
    if (Someone-Active) { Stop-ForInput "$What not done" }
    if (-not (Front)) { Bad "focus" "the haetty window is not in the foreground: $What not done"; Stop-Gui; Total "aborted" -Stopped; exit 2 }
}
function Pointer-To([int]$X, [int]$Y) {
    Refuse-Quiet "a pointer move"
    $p = New-Object HW+PT; $p.x = $X; $p.y = $Y; [void][HW]::ClientToScreen($script:Gui.MainWindowHandle, [ref]$p)
    [void][HW]::SetCursorPos($p.x, $p.y)
    [HW]::mouse_event(0x0001, 0, 0, 0, [UIntPtr]::Zero)
}
function Mod-Key([string]$Mod) { switch ($Mod) { "shift" { 0x10 } "alt" { 0x12 } "ctrl" { 0x11 } default { 0 } } }
function Click-Cell([int]$Col, [int]$Row, [string]$Mod = "", [int]$WaitMs = 600) { Clicks-Cell $Col $Row 1 $Mod $WaitMs }
function Clicks-Cell([int]$Col, [int]$Row, [int]$Count, [string]$Mod = "", [int]$WaitMs = 600, [string]$Button = "left") {
    Guard-Pointer "the click"
    $vk = Mod-Key $Mod
    $dn, $up = if ($Button -eq "middle") { 0x0020, 0x0040 } else { 0x0002, 0x0004 }
    try {
        Pointer-To (Cell-X $Col) (Cell-Y $Row); Start-Sleep -Milliseconds 150
        if ($vk) { [HW]::keybd_event([byte]$vk, 0, 0, [UIntPtr]::Zero) }
        for ($i = 0; $i -lt $Count; $i++) {
            [HW]::mouse_event($dn, 0, 0, 0, [UIntPtr]::Zero); [HW]::mouse_event($up, 0, 0, 0, [UIntPtr]::Zero)
            Start-Sleep -Milliseconds 80
        }
    } finally {
        if ($vk) { [HW]::keybd_event([byte]$vk, 0, 2, [UIntPtr]::Zero) }
        Mark-Sent
    }
    Start-Sleep -Milliseconds $WaitMs
}
function Drag-Cells([int]$C0, [int]$R0, [int]$C1, [int]$R1, [string]$Mod = "", [int]$HoldMs = 0, [int]$WaitMs = 500, [int]$Y1Px = -1) {
    Guard-Pointer "the drag"
    $vk = Mod-Key $Mod
    $y1 = if ($Y1Px -ge 0) { $Y1Px } else { Cell-Y $R1 }
    try {
        if ($vk) { [HW]::keybd_event([byte]$vk, 0, 0, [UIntPtr]::Zero) }
        Pointer-To (Cell-X $C0) (Cell-Y $R0); Start-Sleep -Milliseconds 150
        [HW]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 150
        Pointer-To ([int](((Cell-X $C0) + (Cell-X $C1)) / 2)) ([int](((Cell-Y $R0) + $y1) / 2)); Start-Sleep -Milliseconds 100
        Pointer-To (Cell-X $C1) $y1; Start-Sleep -Milliseconds (100 + $HoldMs)
    } finally {
        [HW]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
        if ($vk) { [HW]::keybd_event([byte]$vk, 0, 2, [UIntPtr]::Zero) }
        Mark-Sent
    }
    Start-Sleep -Milliseconds $WaitMs
}

function New-CliInfo([string[]]$Arguments, [hashtable]$Env, [string]$Cwd) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe; foreach ($a in $Arguments) { [void]$psi.ArgumentList.Add($a) }
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.RedirectStandardInput = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8; $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    if ($Cwd) { $psi.WorkingDirectory = $Cwd }
    $psi.Environment["HAETTY_LOG"] = "warn"
    foreach ($k in $Env.Keys) { if ($null -eq $Env[$k]) { [void]$psi.Environment.Remove($k) } else { $psi.Environment[$k] = $Env[$k] } }
    $psi
}
function Start-Cli([string[]]$Arguments, [hashtable]$Env = @{}, [string]$Cwd = "") {
    $p = [System.Diagnostics.Process]::Start((New-CliInfo $Arguments $Env $Cwd))
    $p.StandardInput.Close()
    $p | Add-Member -NotePropertyName OutTask -NotePropertyValue $p.StandardOutput.ReadToEndAsync() -PassThru |
        Add-Member -NotePropertyName ErrTask -NotePropertyValue $p.StandardError.ReadToEndAsync() -PassThru
}
function Finish-Cli($P, [int]$TimeoutMs = 60000) {
    if (-not $P.WaitForExit($TimeoutMs)) { try { $P.Kill() } catch {}; [void]$P.WaitForExit(5000) }
    [void][System.Threading.Tasks.Task]::WaitAll(@($P.OutTask, $P.ErrTask), 10000)
    $o = if ($P.OutTask.IsCompleted) { $P.OutTask.Result } else { "" }
    $e = if ($P.ErrTask.IsCompleted) { $P.ErrTask.Result } else { "" }
    [pscustomobject]@{ rc = $P.ExitCode; out = $o.TrimEnd(); err = $e.TrimEnd(); all = ($o + $e).TrimEnd() }
}
function Run-Cli([string[]]$Arguments, [hashtable]$Env = @{}, [string]$Cwd = "", [int]$TimeoutMs = 60000) {
    Finish-Cli (Start-Cli $Arguments $Env $Cwd) $TimeoutMs
}
function Sessions { @(((Run-Cli @("status", "--json")).out | ConvertFrom-Json).sessions) }
function Sess([string]$Field) { $s = Sessions; if ($s.Count) { $s[-1].$Field } else { "" } }
function Grid { $s = Sessions; if ($s.Count) { "$($s[-1].cols)x$($s[-1].rows)" } else { "" } }
function Wait-Until([scriptblock]$Cond, [int]$TimeoutMs = 5000) {
    $end = (Get-Date).AddMilliseconds($TimeoutMs)
    while ((Get-Date) -lt $end) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 100 }
    [bool](& $Cond)
}
function Log-Count([string]$Pattern) { @(Select-String -Path "$W\gui.log" -Pattern $Pattern -ErrorAction SilentlyContinue).Count }
function Log-Has([string[]]$Texts) {
    foreach ($t in $Texts) { if (Select-String -Path "$W\gui.log", "$W\state\*.log" -Pattern $t -SimpleMatch -Quiet -ErrorAction SilentlyContinue) { return $t } }
    $null
}
function Json-Path([string]$P) { $P -replace '\\', '\\' }
function Claude-ProjectDir([string]$Folder) { Join-Path "$W\claude\projects" ($Folder -replace '[^A-Za-z0-9]', '-') }

function New-Fakes {
    $fd = "$W\fake"; Assert-HaettyPath $fd
    foreach ($d in $fd, "$fd\in", "$fd\out") { New-Item -ItemType Directory -Force $d | Out-Null }
    $src = @'
using System; using System.IO; using System.Text; using System.Threading; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices;
public static class FakeProgram {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  const string Dir = @"__DIR__";
  static readonly Encoding Utf8 = new UTF8Encoding(false);
  static void Out(string s) { Console.Write(s.Replace("\r\n", "\n").Replace("\n", "\r\n")); Console.Out.Flush(); }
  public static int Main(string[] a) {
    Console.OutputEncoding = Utf8;
    IntPtr o = GetStdHandle(-11); uint m; if (GetConsoleMode(o, out m)) SetConsoleMode(o, m | 0x0004);
    string me = Path.GetFileNameWithoutExtension(Process.GetCurrentProcess().MainModule.FileName).ToLowerInvariant();
    return me == "mouseprog" ? Mouse() : Claude(a);
  }
  static int Claude(string[] a) {
    int pid = Process.GetCurrentProcess().Id;
    string inDir = Path.Combine(Dir, "in");
    StringBuilder sb = new StringBuilder(); foreach (string x in a) sb.Append("[" + x.Split('\n')[0] + "]");
    File.AppendAllText(Path.Combine(Dir, "starts.log"), pid + "|" + Environment.CurrentDirectory + "|" + sb + "\n", Utf8);
    File.WriteAllText(Path.Combine(inDir, pid + ".args"), string.Join("\n", a), Utf8);
    StringBuilder env = new StringBuilder();
    foreach (System.Collections.DictionaryEntry e in Environment.GetEnvironmentVariables()) {
      string k = (string)e.Key;
      if (k.StartsWith("HAETTY_") || k == "CLAUDECODE" || k.Equals("PATH", StringComparison.OrdinalIgnoreCase)) env.Append(k + "=" + e.Value + "\n");
    }
    File.WriteAllText(Path.Combine(inDir, pid + ".env"), env.ToString(), Utf8);
    string input = Path.Combine(inDir, pid + ".in");
    File.WriteAllText(input, "", Utf8);
    Out("fake claude ready\n");
    Thread t = new Thread(() => {
      while (true) {
        ConsoleKeyInfo k;
        try { k = Console.ReadKey(true); } catch (Exception) { return; }
        if (k.KeyChar != '\0') File.AppendAllText(input, k.KeyChar.ToString(), Utf8);
        if (k.KeyChar == '\r' && File.Exists(Path.Combine(Dir, "exit-on-enter"))) Environment.Exit(0);
      }
    });
    t.IsBackground = true; t.Start();
    Dictionary<string, bool> done = new Dictionary<string, bool>(); string outDir = Path.Combine(Dir, "out");
    while (true) {
      string[] fs = Directory.Exists(outDir) ? Directory.GetFiles(outDir, "*.txt") : new string[0];
      Array.Sort(fs, StringComparer.Ordinal);
      foreach (string f in fs) {
        if (done.ContainsKey(f)) continue;
        string text; try { text = File.ReadAllText(f, Utf8); } catch (IOException) { break; }
        done[f] = true; Out(text);
      }
      Thread.Sleep(50);
    }
  }
  static int Mouse() {
    IntPtr i = GetStdHandle(-10); uint old; GetConsoleMode(i, out old);
    SetConsoleMode(i, 0x0200 | 0x0080);
    string log = Path.Combine(Dir, "mouse.bin"); File.WriteAllBytes(log, new byte[0]);
    Out("\x1b[?1049h\x1b[H\x1b[2J\x1b[?1000h\x1b[?1002h\x1b[?1006h");
    Out("ALT one two three\nMOUSE READY\n");
    Thread t = new Thread(() => {
      Stream s = Console.OpenStandardInput(); byte[] b = new byte[4096];
      while (true) {
        int n; try { n = s.Read(b, 0, b.Length); } catch (Exception) { return; }
        if (n <= 0) return;
        using (FileStream f = new FileStream(log, FileMode.Append)) f.Write(b, 0, n);
      }
    });
    t.IsBackground = true; t.Start();
    bool rewritten = false;
    while (!File.Exists(Path.Combine(Dir, "quit"))) {
      if (!rewritten && File.Exists(Path.Combine(Dir, "rewrite"))) { Out("\x1b[HALT changed row \x1b[K"); rewritten = true; }
      Thread.Sleep(20);
    }
    Out("\x1b[?1006l\x1b[?1002l\x1b[?1000l\x1b[?1049l");
    SetConsoleMode(i, old);
    return 0;
  }
}
'@
    [IO.File]::WriteAllText("$fd\fake.cs", $src.Replace("__DIR__", $fd))
    $ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$fd\fake.cs')) -OutputAssembly '$W\bin\claude.exe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path "$W\bin\claude.exe")) { throw "kit.ps1: the fake claude.exe was not built" }
    Copy-Item "$W\bin\claude.exe" "$W\bin\mouseprog.exe"
    $env:PATH = "$W\bin;$env:PATH"
    Set-HaettyClaudeGuard
    $fd
}
function Fake-Args([int]$FakePid) { $f = "$W\fake\in\$FakePid.args"; if (Test-Path $f) { [IO.File]::ReadAllText($f, [Text.Encoding]::UTF8) -split "`n" } }
function Fake-In([int]$FakePid) { $f = "$W\fake\in\$FakePid.in"; if (Test-Path $f) { [IO.File]::ReadAllText($f, [Text.Encoding]::UTF8) } else { "" } }
function Fake-Starts { @(Get-Content "$W\fake\starts.log" -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object { $_ }) }
function Fake-LastPid { $s = @(Fake-Starts); if ($s.Count) { [int](($s[-1] -split '\|')[0]) } else { 0 } }
function Fake-Print([string]$Name, [string]$Text) { [IO.File]::WriteAllText("$W\fake\out\$Name.tmp", $Text, (New-Object Text.UTF8Encoding $false)); Move-Item -Force "$W\fake\out\$Name.tmp" "$W\fake\out\$Name.txt" }

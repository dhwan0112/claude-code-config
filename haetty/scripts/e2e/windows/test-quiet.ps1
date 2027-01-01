param([int]$BlockMs = -1, [string]$Log = "", [int]$StallMs = 0)
$ErrorActionPreference = "Stop"
if ($Log) {
    Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition @'
using System; using System.IO; using System.Runtime.InteropServices; using System.Threading; using System.Windows.Forms;
public class KeyForm : Form {
  [DllImport("user32.dll")] static extern short GetKeyState(int vk);
  [DllImport("user32.dll")] static extern bool ReplyMessage(IntPtr r);
  [StructLayout(LayoutKind.Sequential)] struct Queued { public IntPtr hwnd; public uint message; public IntPtr wParam; public IntPtr lParam; public uint time; public int x; public int y; }
  [DllImport("user32.dll")] static extern bool PeekMessageW(out Queued m, IntPtr w, uint first, uint last, uint remove);
  string Letter(Message m) { Queued next; return m.WParam.ToInt32() == 0xE8 && PeekMessageW(out next, m.HWnd, 0x100, 0x109, 0) && next.message == 0x102 ? "+" : ""; }
  public string Log; public int StallMs;
  protected override void WndProc(ref Message m) {
    if (m.Msg == 0x102) { File.AppendAllText(Log + ".units", m.WParam.ToInt32() + " "); if (!char.IsSurrogate((char)m.WParam.ToInt32())) File.AppendAllText(Log + ".text", ((char)m.WParam.ToInt32()).ToString()); }
    if (m.Msg == 0x100 || m.Msg == 0x104) {
      File.AppendAllText(Log, (GetKeyState(0x11) < 0 ? "ctrl+" : "") + (GetKeyState(0x10) < 0 ? "shift+" : "") + (GetKeyState(0x12) < 0 ? "alt+" : "") + m.WParam.ToInt32() + Letter(m) + "\n");
    }
    if (m.Msg == 0x200 || m.Msg == 0x201 || m.Msg == 0x202) {
      long lp = m.LParam.ToInt64();
      int px = (short)(lp & 0xFFFF), py = (short)((lp >> 16) & 0xFFFF);
      string kind = m.Msg == 0x200 ? "move" : (m.Msg == 0x201 ? "down" : "up");
      File.AppendAllText(Log + ".ptr", kind + ":" + m.WParam.ToInt32() + ":" + px + "," + py + "\n");
    }
    if (m.Msg == 0x129 && StallMs > 0) { int ms = StallMs; StallMs = 0; ReplyMessage(IntPtr.Zero); Thread.Sleep(ms); return; }
    base.WndProc(ref m);
  }
  public static void Run(string log, int blockMs, int stallMs) {
    KeyForm f = new KeyForm(); f.Log = log; f.StallMs = stallMs; f.Width = 400; f.Height = 300; f.Show();
    File.AppendAllText(log, "ready\n");
    DateTime end = DateTime.Now.AddSeconds(140);
    while (DateTime.Now < end) {
      Thread.Sleep(Math.Max(1, blockMs));
      Application.DoEvents();
    }
  }
}
'@
    [KeyForm]::Run($Log, $BlockMs, $StallMs)
    exit 0
}
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "count.ps1")
. (Join-Path $PSScriptRoot "quiet.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
$run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
Set-HaettyClaudeGuard
$W = Join-Path $run "quiet"; Assert-HaettyPath $W; New-Item -ItemType Directory -Force $W | Out-Null
if ($BlockMs -lt 0) {
    $x = "C:\t\haetty.exe"
    foreach ($case in @(
            @("options and a program", @($x, "--cols", "80", "cmd.exe", "/d"), "$x|--notifications|false|--cols|80|cmd.exe|/d"),
            @("no word after the program", @($x), "$x|--notifications|false"),
            @("the gui subcommand", @($x, "gui", "--cols", "80"), "$x|gui|--notifications|false|--cols|80"),
            @("haetty ssh, which takes no option", @($x, "ssh", "test-a"), "$x|ssh|test-a"),
            @("a script that asks for notices", @($x, "--notifications", "true"), "$x|--notifications|true"),
            @("another program", @("C:\t\powershell.exe", "-NoProfile"), "C:\t\powershell.exe|-NoProfile"))) {
        $got = @(Notices-Off $case[1]) -join "|"
        if ($got -ceq $case[2]) { Ok "notices off: $($case[0])" } else { Bad "notices off: $($case[0])" $got }
    }
    $parts = foreach ($ms in 0, 30, 100, 300) {
        $a = @("-NoProfile", "-File", $PSCommandPath, "-BlockMs", "$ms")
        $one = Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList (Quiet-Line $a) -WindowStyle Hidden -PassThru -RedirectStandardOutput "$W\$ms.txt" -RedirectStandardError "$W\$ms.err"
        [void]$one.Handle; [pscustomobject]@{ Ms = $ms; Process = $one }
    }
    foreach ($one in $parts) {
        $done = $one.Process.WaitForExit(150000)
        if (-not $done) { Stop-HeldTree $one.Process }
        Get-Content -LiteralPath "$W\$($one.Ms).txt", "$W\$($one.Ms).err" | ForEach-Object { Write-Host $_ }
        if ($done -and $one.Process.ExitCode -eq 0) { Ok "blocked $($one.Ms) ms" } else { Bad "blocked $($one.Ms) ms" "failed or not done in time" }
    }
    Write-Host "TOTAL quiet.ps1 keys: $(Get-HaettyPassed) passed, $(Get-HaettyFailed) failed"
    Complete-HaettyRun (Get-HaettyFailed)
    exit (Get-HaettyFailed)
}
function Open-Form([string]$Name, [int]$Stall = 0) {
    $log = "$W\$Name-$BlockMs.log"
    $w = Start-Quiet @((Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"), "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $PSCommandPath, "-BlockMs", "$BlockMs", "-Log", $log, "-StallMs", "$Stall") $W
    for ($i = 0; $i -lt 100 -and -not (Test-Path -LiteralPath $log); $i++) { Start-Sleep -Milliseconds 200 }
    [pscustomobject]@{ Process = $w; Log = $log }
}
function Handles { [GC]::Collect(); [GC]::WaitForPendingFinalizers(); [GC]::Collect(); (Get-Process -Id $PID).HandleCount }
function Lines([string]$Path) { @([IO.File]::ReadAllLines($Path) | Select-Object -Skip 1) }
$form = Open-Form "keys"; $stalled = $null; $stalledPtr = $null
try {
    Quiet-Chord $form.Process.Id "a" 0
    $before = Handles
    for ($i = 0; $i -lt 20; $i++) { Quiet-Chord $form.Process.Id "ctrl+shift+p" 0; Quiet-Chord $form.Process.Id "p" 0 }
    $more = (Handles) - $before
    $got = Lines $form.Log
    $right = @($got | Where-Object { $_ -ceq "ctrl+shift+80" }).Count; $plain = @($got | Where-Object { $_ -ceq "80" }).Count
    if ($got.Count -eq 41 -and $right -eq 20 -and $plain -eq 20) { Ok "blocked $BlockMs ms: 20 of 20 ctrl+shift+p and 20 of 20 p arrived as sent" } else { Bad "keys at $BlockMs ms" "$right ctrl+shift+p, $plain p, $($got.Count) keys of 41" }
    if ($more -lt 20) { Ok "40 keys left $more more handles open" } else { Bad "handles" "$more more after 40 keys" }
    [IO.File]::Delete("$($form.Log).ptr")
    Quiet-Move $form.Process.Id 12 34 0 0
    Quiet-Click $form.Process.Id 50 60 -WaitMs 0
    Quiet-Click $form.Process.Id 70 80 -Double -WaitMs 0
    Quiet-Drag $form.Process.Id 10 20 40 20 -Steps 3 -ReleaseY 90 -AfterPress { [IO.File]::AppendAllText("$($form.Log).ptr", "mark:after-press`n") } -BeforeRelease { [IO.File]::AppendAllText("$($form.Log).ptr", "mark:before-release`n") } -WaitMs 0
    $ptrGot = (@([IO.File]::ReadAllLines("$($form.Log).ptr")) -join " ")
    $ptrWant = "move:0:12,34 move:0:50,60 down:1:50,60 up:0:50,60 move:0:70,80 down:1:70,80 up:0:70,80 down:1:70,80 up:0:70,80 move:0:10,20 down:1:10,20 mark:after-press move:1:20,20 move:1:30,20 move:1:40,20 mark:before-release move:1:40,90 up:0:40,90"
    if ($ptrGot -ceq $ptrWant) { Ok "blocked $BlockMs ms: Quiet-Move, Quiet-Click, Quiet-Click -Double and Quiet-Drag arrived in order" } else { Bad "pointer at $BlockMs ms" $ptrGot }
    if ($BlockMs -eq 0) {
        $ptrBefore = Handles
        for ($i = 0; $i -lt 40; $i++) { Quiet-Move $form.Process.Id ($i + 1) 15 0 0 }
        $ptrMore = (Handles) - $ptrBefore
        if ($ptrMore -lt 20) { Ok "40 posted pointer moves left $ptrMore more handles open" } else { Bad "pointer handles" "$ptrMore more after 40 moves" }
        $badSteps = ""
        try { Quiet-Drag $form.Process.Id 0 0 10 10 -Steps 0 -WaitMs 0 } catch { $badSteps = "$_" }
        if ($badSteps) { Ok "refused: Quiet-Drag -Steps 0" } else { Bad "drag steps refusal" "-Steps 0 was sent" }
        $n = @(Lines $form.Log).Count
        Quiet-Keys $form.Process.Id "%2^+t{DOWN}{BS}+{TAB}{HOME}" 0
        $got = @(Lines $form.Log | Select-Object -Skip $n) -join " "
        if ($got -ceq "alt+50 ctrl+shift+84 40 8 shift+9 36") { Ok "chords and named keys as SendKeys writes them" } else { Bad "SendKeys words" $got }
        [IO.File]::Delete("$($form.Log).text")
        $text = "Fix: `"a_B`" 1/2 <x> 50% {+}"
        Quiet-Keys $form.Process.Id ($text.Replace("{+}", "#").Replace("%", "{%}").Replace("#", "{+}")) 0
        $got = [IO.File]::ReadAllText("$($form.Log).text")
        if ($got -ceq $text.Replace("{+}", "+")) { Ok "text with capitals, and signs" } else { Bad "text" $got }
        [IO.File]::Delete("$($form.Log).units"); $n = @(Lines $form.Log).Count
        Quiet-Keys $form.Process.Id "a$([char]0xD55C)$([char]0xAE00)b$([char]0xD83D)$([char]0xDE00)c" 0
        $got = "$([IO.File]::ReadAllText("$($form.Log).units").Trim()) | $(@(Lines $form.Log | Select-Object -Skip $n) -join " ")"
        if ($got -ceq "97 54620 44544 98 55357 56832 99 | 65 232+ 232+ 66 232+ 67") { Ok "letters that are no key of the keyboard arrive as their code units, each in the queue behind one empty key when the window takes that key; a pair of halves behind one" } else { Bad "letters without a key" $got }
        $said = ""; try { Quiet-Keys $PID "$([char]0xD55C)" 0 } catch { $said = "$_" }
        if ($said -match "Start-Quiet") { Ok "refused: a letter without a key for a process that Start-Quiet did not start" } else { Bad "letter for another process" "said: $said" }
        foreach ($bad in "(ab)", "{NOKEY}", "^", "^$([char]0xD55C)", "$([char]0xD83D)x", "$([char]0xDE00)") { $said = ""; try { Quiet-Keys $form.Process.Id $bad 0 } catch { $said = "$_" }; $name = -join ($bad.ToCharArray() | ForEach-Object { if ([int]$_ -gt 126) { "<U+{0:X4}>" -f [int]$_ } else { "$_" } }); if ($said) { Ok "refused: $name" } else { Bad "refusal" "'$name' was sent" } }
        $stalled = Open-Form "stall" 5000
        $script:QuietLimitMs = 2000; $said = ""
        try { Quiet-Chord $stalled.Process.Id "ctrl+shift+p" 0 } catch { $said = "$_" }
        if ($said) { Ok "a window that does not take the key: refused ($said)" } else { Bad "stalled window" "the key counted as sent" }
        $stalledPtr = Open-Form "stallptr" 5000
        $saidPtr = ""
        try { Quiet-Click $stalledPtr.Process.Id 25 25 -WaitMs 0 } catch { $saidPtr = "$_" }
        if ($saidPtr) { Ok "a window that does not take a posted pointer click: refused ($saidPtr)" } else { Bad "stalled pointer window" "the click counted as sent" }
    }
} finally {
    foreach ($x in $form, $stalled, $stalledPtr) { if ($x -and -not $x.Process.HasExited) { $x.Process.Kill() } }
}
exit (Get-HaettyFailed)

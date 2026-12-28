param([int]$BlockMs = -1, [string]$Log = "", [int]$StallMs = 0)
$ErrorActionPreference = "Stop"
if ($Log) {
    Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition @'
using System; using System.IO; using System.Runtime.InteropServices; using System.Threading; using System.Windows.Forms;
public class KeyForm : Form {
  [DllImport("user32.dll")] static extern short GetKeyState(int vk);
  [DllImport("user32.dll")] static extern bool ReplyMessage(IntPtr r);
  public string Log; public int StallMs;
  protected override void WndProc(ref Message m) {
    if (m.Msg == 0x102) File.AppendAllText(Log + ".text", ((char)m.WParam.ToInt32()).ToString());
    if (m.Msg == 0x100 || m.Msg == 0x104) {
      File.AppendAllText(Log, (GetKeyState(0x11) < 0 ? "ctrl+" : "") + (GetKeyState(0x10) < 0 ? "shift+" : "") + (GetKeyState(0x12) < 0 ? "alt+" : "") + m.WParam.ToInt32() + "\n");
    }
    if (m.Msg == 0x129 && StallMs > 0) { int ms = StallMs; StallMs = 0; ReplyMessage(IntPtr.Zero); Thread.Sleep(ms); return; }
    base.WndProc(ref m);
  }
  public static void Run(string log, int blockMs, int stallMs) {
    KeyForm f = new KeyForm(); f.Log = log; f.StallMs = stallMs; f.Width = 400; f.Height = 300; f.Show();
    File.AppendAllText(log, "ready\n");
    DateTime end = DateTime.Now.AddSeconds(90);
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
$W = Join-Path $run "quiet"; Assert-HaettyPath $W; New-Item -ItemType Directory -Force $W | Out-Null
if ($BlockMs -lt 0) {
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
$form = Open-Form "keys"; $stalled = $null
try {
    Quiet-Chord $form.Process.Id "a" 0
    $before = Handles
    for ($i = 0; $i -lt 20; $i++) { Quiet-Chord $form.Process.Id "ctrl+shift+p" 0; Quiet-Chord $form.Process.Id "p" 0 }
    $more = (Handles) - $before
    $got = Lines $form.Log
    $right = @($got | Where-Object { $_ -ceq "ctrl+shift+80" }).Count; $plain = @($got | Where-Object { $_ -ceq "80" }).Count
    if ($got.Count -eq 41 -and $right -eq 20 -and $plain -eq 20) { Ok "blocked $BlockMs ms: 20 of 20 ctrl+shift+p and 20 of 20 p arrived as sent" } else { Bad "keys at $BlockMs ms" "$right ctrl+shift+p, $plain p, $($got.Count) keys of 41" }
    if ($more -lt 20) { Ok "40 keys left $more more handles open" } else { Bad "handles" "$more more after 40 keys" }
    if ($BlockMs -eq 0) {
        $n = @(Lines $form.Log).Count
        Quiet-Keys $form.Process.Id "%2^+t{DOWN}{BS}+{TAB}{HOME}" 0
        $got = @(Lines $form.Log | Select-Object -Skip $n) -join " "
        if ($got -ceq "alt+50 ctrl+shift+84 40 8 shift+9 36") { Ok "chords and named keys as SendKeys writes them" } else { Bad "SendKeys words" $got }
        [IO.File]::Delete("$($form.Log).text")
        $text = "Fix: `"a_B`" 1/2 <x> 50% {+}"
        Quiet-Keys $form.Process.Id ($text.Replace("{+}", "#").Replace("%", "{%}").Replace("#", "{+}")) 0
        $got = [IO.File]::ReadAllText("$($form.Log).text")
        if ($got -ceq $text.Replace("{+}", "+")) { Ok "text with capitals, and signs" } else { Bad "text" $got }
        foreach ($bad in "(ab)", "{NOKEY}", "^", "$([char]0xD55C)") { $said = ""; try { Quiet-Keys $form.Process.Id $bad 0 } catch { $said = "$_" }; if ($said) { Ok "refused: $bad" } else { Bad "refusal" "'$bad' was sent" } }
        $stalled = Open-Form "stall" 5000
        $script:QuietLimitMs = 2000; $said = ""
        try { Quiet-Chord $stalled.Process.Id "ctrl+shift+p" 0 } catch { $said = "$_" }
        if ($said) { Ok "a window that does not take the key: refused ($said)" } else { Bad "stalled window" "the key counted as sent" }
    }
} finally {
    foreach ($x in $form, $stalled) { if ($x -and -not $x.Process.HasExited) { $x.Process.Kill() } }
}
exit (Get-HaettyFailed)

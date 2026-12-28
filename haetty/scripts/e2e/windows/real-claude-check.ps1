param([Parameter(Mandatory = $true)][string]$Exe)
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
. (Join-Path $PSScriptRoot "real-claude.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
$W = New-HaettyRun "realcheck"
if (-not $W) { throw "real-claude-check.ps1: no run folder (lib.ps1 failed)" }
$VersionName = "9.9.9"
$Versions = "$W\share\claude\versions"; $V = "$Versions\$VersionName"
foreach ($d in "$W\proj", $Versions) { New-Item -ItemType Directory -Force $d | Out-Null }
"observe-new-tabs = true" | Set-Content "$W\cfg\config" -Encoding ascii
$Log = "$W\claude.log"
$src = @'
using System; using System.IO; using System.Text; using System.Runtime.InteropServices;
public static class TrustFake {
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
  [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
  [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
  const string Log = @"__LOG__";
  static readonly Encoding Utf8 = new UTF8Encoding(false);
  static readonly string[] Opts = { "No, exit", "Yes, I trust this folder and its repository" };
  static int sel = 0;
  static void Note(string s) { File.AppendAllText(Log, s + "\n", Utf8); }
  static void Out(string s) { Console.Write(s); Console.Out.Flush(); }
  static void Draw() {
    StringBuilder o = new StringBuilder("\u001b[2J\u001b[H Accessing workspace:\r\n\r\n " + Environment.CurrentDirectory + "\r\n\r\n");
    o.Append(" Quick safety check: Is this a project you created or one you trust?\r\n\r\n");
    for (int i = 0; i < Opts.Length; i++) o.Append((i == sel ? " \u276f " : "   ") + Opts[i] + "\r\n");
    o.Append("\r\n Enter to confirm \u00b7 Esc to cancel\r\n");
    Out(o.ToString());
  }
  public static int Main(string[] a) {
    Console.OutputEncoding = Utf8;
    IntPtr h = GetStdHandle(-11); uint m; if (GetConsoleMode(h, out m)) SetConsoleMode(h, m | 0x0004);
    Note("args " + string.Join(" ", a));
    Draw();
    bool trusted = false;
    while (true) {
      ConsoleKeyInfo k;
      try { k = Console.ReadKey(true); } catch (Exception) { return 0; }
      if (trusted) { Note("late key"); continue; }
      if (k.Key == ConsoleKey.DownArrow) { sel = 1; Draw(); }
      else if (k.Key == ConsoleKey.UpArrow) { sel = 0; Draw(); }
      else if (k.Key == ConsoleKey.Enter) {
        if (sel == 0) { Note("exit"); return 1; }
        Note("trusted"); trusted = true;
        Out("\u001b[2J\u001b[H> \r\n  ? for shortcuts\r\n");
      }
    }
  }
}
'@
[IO.File]::WriteAllText("$W\trust-fake.cs", $src.Replace("__LOG__", $Log))
$ps5 = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
& $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\trust-fake.cs')) -OutputAssembly '$W\trust-fake.exe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path "$W\trust-fake.exe")) { throw "real-claude-check.ps1: the trust fake was not built" }
Move-Item -LiteralPath "$W\trust-fake.exe" -Destination $V
function Log-Lines { @(Get-Content $Log -Encoding utf8 -ErrorAction SilentlyContinue) }
function Screen-Of([string]$Id) { (Run-Cli @("screen", $Id)).out }
function Tail-Of([string]$Text, [int]$Count) { (@($Text -split "`r?`n" | Where-Object { $_.Trim() }) | Select-Object -Last $Count) -join ' / ' }
function Session-Ids { @(Sessions | Sort-Object { [int64]$_.created_ms } | ForEach-Object { $_.id }) }

try {
$C = Get-RealClaudePath $V
Set-HaettyClaudeGuard
$same = (Test-Path -LiteralPath $C) -and ((Get-FileHash -LiteralPath $C).Hash -eq (Get-FileHash -LiteralPath $V).Hash)
if ((Split-Path -Leaf $C) -ceq "claude.exe" -and $same) { Ok "a versions\X.Y.Z claude is started through a $script:RealClaudeLinkKind named claude.exe ($C)" } else { Bad "path" "$C (the same file as ${V}: $same)" }
$named = "$W\made-up\bin\claude.exe", "$W\made-up\npm\claude.cmd"
$changed = @($named | Where-Object { (Get-RealClaudePath $_) -cne $_ })
if (-not $changed.Count) { Ok "a path already named claude.exe, or claude.cmd as npm installs it, is kept" } else { Bad "kept" "changed: $($changed -join ', ')" }
Open-Gui 100 30 $C @() "$W\proj"
[void](Wait-Until { @(Log-Lines).Count -ge 1 } 8000)
if (@(Log-Lines | Where-Object { $_.Contains("--settings") }).Count) { Ok "the linked claude gets haetty's integration (--settings)" } else { Bad "integration" "$(@(Log-Lines) | Select-Object -First 1)" }
$A = @(Session-Ids)[0]
$answered = Confirm-RealClaudeTrust $Exe $A 20
Start-Sleep -Milliseconds 800
if ($answered -and (@(Log-Lines) -ccontains "trusted")) { Ok "Confirm-RealClaudeTrust: Down, then Enter on Yes" } else { Bad "trust" "returned $answered; the log's end: $((@(Log-Lines) | Select-Object -Last 2) -join ' / ')" }
if ((Screen-Of $A).Contains("for shortcuts")) { Ok "the fake claude goes on past the question" } else { Bad "after trust" (Tail-Of (Screen-Of $A) 3) }
$again = Confirm-RealClaudeTrust $Exe $A 5
Start-Sleep -Milliseconds 500
if ($again -and -not (@(Log-Lines) -ccontains "late key")) { Ok "past the question: Confirm-RealClaudeTrust presses nothing" } else { Bad "past" "returned $again; keys after the answer: $(@(Log-Lines | Where-Object { $_ -ceq 'late key' }).Count)" }
Keys "^+t" 1500
$B = @(Session-Ids | Where-Object { $_ -ne $A }) | Select-Object -Last 1
[void](Wait-Until { $B -and (Screen-Of $B).Contains("No, exit") } 8000)
if ($B -and (Screen-Of $B).Contains("$([char]0x276f) No, exit")) { Ok "the question selects No, exit first (2.1.334)" } else { Bad "default" (Tail-Of (Screen-Of $B) 6) }
Keys "{ENTER}" 1000
$stateB = "$((@(Sessions | Where-Object { $_.id -eq $B }) | Select-Object -First 1).state)"
if ((@(Log-Lines) -ccontains "exit") -and $stateB -ne "running") { Ok "Enter alone answers No: claude ends (the pitfall the helper avoids)" } else { Bad "enter alone" "state '$stateB'; the log's end: $(@(Log-Lines) | Select-Object -Last 1)" }
Stop-All
$starts = @(Log-Lines | Where-Object { $_.StartsWith("args ") }).Count
Open-Gui 100 30 $V @() "$W\proj"
[void](Wait-Until { @(Log-Lines | Where-Object { $_.StartsWith("args ") }).Count -gt $starts } 8000)
$raw = @(Log-Lines | Where-Object { $_.StartsWith("args ") } | Select-Object -Skip $starts)
if ($raw.Count -and $raw[0].Contains("--settings")) { Ok "the raw versions\X.Y.Z path, without a link, gets haetty's integration (--settings)" } else { Bad "raw path" "$($raw | Select-Object -First 1)" }
} catch { Script-Error $_ } finally {
    Stop-All
    $linked = @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$env:HAETTY_RUN\real-claude-bin\", [StringComparison]::OrdinalIgnoreCase) })
    foreach ($leftover in $linked) {
        $held = Hold-Listed $leftover
        if ($held) { try { Stop-Held $held } finally { $held.Dispose() } }
    }
}
Total "real-claude-check (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)

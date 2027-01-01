param([Parameter(Mandatory = $true)][string]$Exe)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$W = New-HaettyRun "startfolder" -NoDesktop
if (-not $W) { throw "start-folder.ps1: no run folder (lib.ps1 failed)" }
foreach ($d in "launch", "other") { New-Item -ItemType Directory -Force "$W\$d" | Out-Null }
$sys = Join-Path $env:SystemRoot "System32"
$ps = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
@'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Launch {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct SI { public int cb; public string lpReserved; public string lpDesktop; public string lpTitle; public int dwX; public int dwY; public int dwXSize; public int dwYSize; public int dwXCountChars; public int dwYCountChars; public int dwFillAttribute; public int dwFlags; public short wShowWindow; public short cbReserved2; public IntPtr lpReserved2; public IntPtr hStdInput; public IntPtr hStdOutput; public IntPtr hStdError; }
  [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr hProcess; public IntPtr hThread; public int dwProcessId; public int dwThreadId; }
  [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool CreateProcessW(string app, StringBuilder cmd, IntPtr pa, IntPtr ta, bool inherit, uint flags, IntPtr env, string cwd, ref SI si, out PI pi);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr CreateDesktopW(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr sa);
  public static int Main(string[] a) {
    IntPtr desk = CreateDesktopW(a[0], IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
    if (desk == IntPtr.Zero) return 3;
    SI si = new SI(); si.cb = Marshal.SizeOf(typeof(SI)); si.lpDesktop = "WinSta0\\" + a[0];
    PI pi;
    if (!CreateProcessW(null, new StringBuilder(a[3]), IntPtr.Zero, IntPtr.Zero, false, 0x400, IntPtr.Zero, a[1], ref si, out pi)) return 4;
    System.IO.File.WriteAllText(a[2], pi.dwProcessId.ToString());
    WaitForSingleObject(pi.hProcess, 0xFFFFFFFF);
    return 0;
  }
}
'@ | Set-Content -Path "$W\launch.cs" -Encoding utf8
& $ps -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\launch.cs')) -OutputAssembly '$W\bin\launch.exe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path "$W\bin\launch.exe")) { throw "start-folder.ps1: launch.exe was not built" }
Write-Host "INFO every window runs on the desktop $(Quiet-Desktop), never the one in use; no key or pointer input is sent"
Write-Host "INFO 'a terminal': haetty's parent has a console (CREATE_NO_WINDOW); 'a shortcut': its parent has none (DETACHED_PROCESS), as for Explorer"

$script:N = 0
function First-Folder([string]$Case, [bool]$Terminal, [string]$Cwd, [string]$Config, [string[]]$Extra = @(), [switch]$Restore) {
    $script:N++
    $out = "$W\pwd-$($script:N).txt"
    [IO.File]::WriteAllText("$W\cfg\config", $Config, (New-Object Text.UTF8Encoding $false))
    $words = @($Exe, "--notifications", "false", "--cols", "90", "--rows", "20") + (Engine-Args) + $Extra
    if ($Restore) {
        $tab = (@("saved", "$W\other", "cmd.exe", (@("/d", "/k", "cd", ">", $out) -join [char]0x1f), "", "1", "", "", "", "", "") | ForEach-Object { $_ -replace '\\', '\\' }) -join "`t"
        [IO.File]::WriteAllText("$W\state\tabs\last.tsv", "# start-folder.ps1`n$tab`n", (New-Object Text.UTF8Encoding $false))
    } else {
        Remove-Item -LiteralPath "$W\state\tabs\last.tsv" -ErrorAction SilentlyContinue
        $words += @("--restore-tabs", "false", "--", "cmd.exe", "/d", "/k", "cd", ">", $out)
    }
    $pidFile = "$W\gui-$($script:N).pid"
    $flags = if ($Terminal) { 0x08000000 } else { 0x8 }
    $launcher = Hold-Process ([QuietDesk]::Start((Quiet-Line @("$W\bin\launch.exe", (Quiet-Desktop), $Cwd, $pidFile, (Quiet-Line $words))), $Cwd, $null, $flags)) -Path "$W\bin\launch.exe"
    $got = $null
    for ($i = 0; $i -lt 80; $i++) {
        Start-Sleep -Milliseconds 250
        if (-not $script:Gui -and (Test-Path $pidFile)) { $script:Gui = Hold-Process ([int](Get-Content -Raw $pidFile)) -Path $Exe }
        if (Test-Path $out) { $got = (Get-Content -Raw $out -ErrorAction SilentlyContinue); if ($got) { $got = $got.Trim(); break } }
    }
    if (-not $got) { Write-Host "DIAG ${Case}: $(@(Select-String -LiteralPath "$W\gui.log" -Pattern 'tab set|restor|reopen|skip|last\.tsv|previous' -ErrorAction SilentlyContinue | Select-Object -Last 8 | ForEach-Object { $_.Line -replace [regex]::Escape($W), '<run>' }) -join ' | ')" }
    Stop-Gui
    $script:Gui = $null
    Stop-Held $launcher
    $got
}
function Same([string]$A, [string]$B) { $A -and $B -and ($A.TrimEnd('\') -ieq $B.TrimEnd('\')) }
function Check([string]$What, [string]$Got, [string]$Want) {
    if (Same $Got $Want) { Ok $What } else { Bad $What "the first tab opened in '$($Got -replace [regex]::Escape($W), '<run>')', not '$($Want -replace [regex]::Escape($W), '<run>')'" }
}

Check "default (auto), started from a terminal in a folder: the first tab opens in that folder" (First-Folder "a" $true "$W\launch" "") "$W\launch"
Check "default (auto), started like a shortcut: the first tab opens at home" (First-Folder "b" $false "$W\launch" "") "$W\home"
Check "auto from a terminal in System32: home, as before" (First-Folder "c" $true $sys "") "$W\home"
Check "start-folder = home written in the file wins over a terminal start" (First-Folder "d" $true "$W\launch" "start-folder = home`n") "$W\home"
Check "--start-folder launch wins over a shortcut-like start" (First-Folder "e" $false "$W\launch" "" @("--start-folder", "launch")) "$W\launch"
Check "a restored tab reopens in its own folder, from a terminal too" (First-Folder "f" $true "$W\launch" "" -Restore) "$W\other"
Total "start-folder (Windows)"
exit (Get-HaettyFailed)

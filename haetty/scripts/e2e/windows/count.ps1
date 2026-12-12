# The pass and fail counts of the Windows end-to-end scripts, dot-sourced by lib.ps1 (and by the scripts that do
# without it). The counts live in a static class, not in a PowerShell variable: no statement of a script can set
# them, `Ok` and `Bad` only raise them, and they are read through Get-HaettyPassed and Get-HaettyFailed (always in
# parentheses as an argument: `exit (Get-HaettyFailed)`). tools\check-e2e-counters.ps1 holds the scripts to that.
if (-not ("HaettyCount" -as [type])) {
    Add-Type -TypeDefinition @"
public static class HaettyCount {
  static int passed;
  static int failed;
  public static int Passed { get { return passed; } }
  public static int Failed { get { return failed; } }
  public static void Pass() { passed++; }
  public static void Fail() { failed++; }
}
"@
}
function Ok($what) { [HaettyCount]::Pass(); Write-Host "PASS $what" }
function Bad($what, $why) { [HaettyCount]::Fail(); Write-Host "FAIL $what :: $why" }
function Get-HaettyPassed { [HaettyCount]::Passed }
function Get-HaettyFailed { [HaettyCount]::Failed }

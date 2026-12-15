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

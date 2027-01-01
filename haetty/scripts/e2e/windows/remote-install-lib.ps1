$utf8 = New-Object Text.UTF8Encoding $false
function Write-Lf([string]$Path, [string]$Text) {
    [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), $utf8)
}

function Run-Tool([string]$File, [string[]]$Arguments, [string]$InputText = $null, [hashtable]$ExtraEnv = @{}, [int]$TimeoutMs = 60000) {
    $psi = [System.Diagnostics.ProcessStartInfo]::new($File)
    foreach ($arg in $Arguments) { [void]$psi.ArgumentList.Add($arg) }
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = $utf8
    $psi.StandardErrorEncoding = $utf8
    foreach ($drop in "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY", "SSH_AUTH_SOCK", "SSH_AGENT_PID", "SSH_ASKPASS", "SSH_ASKPASS_REQUIRE") {
        [void]$psi.Environment.Remove($drop)
    }
    foreach ($k in $ExtraEnv.Keys) {
        if ($null -eq $ExtraEnv[$k]) { [void]$psi.Environment.Remove($k) } else { $psi.Environment[$k] = [string]$ExtraEnv[$k] }
    }
    $proc = [System.Diagnostics.Process]::Start($psi)
    try {
        [void]$proc.Handle
        if ($null -ne $InputText) {
            $bytes = $utf8.GetBytes($InputText)
            $proc.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length)
            $proc.StandardInput.BaseStream.Flush()
        }
        $proc.StandardInput.Close()
        $outTask = $proc.StandardOutput.ReadToEndAsync()
        $errTask = $proc.StandardError.ReadToEndAsync()
        $ended = $proc.WaitForExit($TimeoutMs)
        if (-not $ended) {
            try { $proc.Kill($true) } catch {}
            [void]$proc.WaitForExit(5000)
        }
        try { [void][System.Threading.Tasks.Task]::WaitAll(@($outTask, $errTask), 10000) } catch {}
        $outStr = if ($outTask.Status -eq 'RanToCompletion') { $outTask.Result } else { "" }
        $errStr = if ($errTask.Status -eq 'RanToCompletion') { $errTask.Result } else { "" }
        [pscustomobject]@{
            Rc = $(if ($ended) { $proc.ExitCode } else { -1 })
            TimedOut = -not $ended
            Out = $outStr
            Err = $errStr
            Combined = ($outStr + $errStr)
        }
    } finally {
        try { $proc.Dispose() } catch {}
    }
}

function Clear-ReadOnlyTree([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return }
    try { (Get-Item -LiteralPath $Path -Force).Attributes = 'Normal' } catch {}
    foreach ($item in @(Get-ChildItem -LiteralPath $Path -Recurse -Force -ErrorAction SilentlyContinue)) {
        try { $item.Attributes = 'Normal' } catch {}
    }
}

function Remove-TreeSafe([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return }
    Clear-ReadOnlyTree $Path
    Remove-Item -LiteralPath $Path -Recurse -Force -ErrorAction SilentlyContinue
}

$shimSrc = @'
using System;
using System.Diagnostics;
using System.IO;
using System.Text;
public static class SshShim {
  static string Q(string a) {
    if (a.Length == 0) return "\"\"";
    bool need = false;
    foreach (char c in a) if (c == ' ' || c == '\t' || c == '"') { need = true; break; }
    if (!need) return a;
    var sb = new StringBuilder();
    sb.Append('"');
    int bs = 0;
    foreach (char c in a) {
      if (c == '\\') { bs++; }
      else if (c == '"') { sb.Append('\\', bs * 2 + 1); sb.Append('"'); bs = 0; }
      else { sb.Append('\\', bs); bs = 0; sb.Append(c); }
    }
    sb.Append('\\', bs * 2);
    sb.Append('"');
    return sb.ToString();
  }
  static bool Puts(string[] args, string file) {
    string last = args.Length == 0 ? "" : args[args.Length - 1];
    int at = last.IndexOf("-EncodedCommand ");
    if (at < 0) return false;
    string script = Encoding.Unicode.GetString(Convert.FromBase64String(last.Substring(at + 16).Trim()));
    return script.StartsWith("$haettyStep = 'put'") && script.Contains("'" + file + "'");
  }
  public static int Main(string[] args) {
    string dir = Environment.GetEnvironmentVariable("HAETTY_TEST_SSH_IN");
    if (!string.IsNullOrEmpty(dir)) {
      string f = Path.Combine(dir, Process.GetCurrentProcess().Id + "-" + Guid.NewGuid().ToString("N") + ".args");
      File.WriteAllText(f, string.Join("\n", args) + "\n", new UTF8Encoding(false));
    }
    string flip = Environment.GetEnvironmentVariable("HAETTY_TEST_SSH_FLIP");
    bool changed = !string.IsNullOrEmpty(flip) && Puts(args, flip);
    string realSsh = Environment.GetEnvironmentVariable("HAETTY_TEST_REAL_SSH");
    var psi = new ProcessStartInfo();
    psi.FileName = realSsh;
    string[] qa = new string[args.Length];
    for (int i = 0; i < args.Length; i++) qa[i] = Q(args[i]);
    psi.Arguments = string.Join(" ", qa);
    psi.UseShellExecute = false;
    psi.RedirectStandardInput = changed;
    using (var pr = Process.Start(psi)) {
      if (changed) {
        using (Stream from = Console.OpenStandardInput()) using (Stream to = pr.StandardInput.BaseStream) {
          byte[] buf = new byte[65536];
          int n = from.Read(buf, 0, buf.Length);
          if (n > 0) buf[0] ^= 1;
          while (n > 0) { to.Write(buf, 0, n); n = from.Read(buf, 0, buf.Length); }
        }
      }
      if (!pr.WaitForExit(60000)) {
        try { pr.Kill(); } catch {}
        pr.WaitForExit(5000);
        return 124;
      }
      return pr.ExitCode;
    }
  }
}
'@

function New-SshShim([string]$Dir) {
    $shim = Join-Path $Dir "ssh.exe"
    $cs = Join-Path $Dir "ssh-shim.cs"
    Remove-Item -LiteralPath $shim -Force -ErrorAction SilentlyContinue
    Write-Lf $cs $shimSrc
    & (Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe") -NoProfile -Command "Add-Type -Path '$cs' -OutputAssembly '$shim' -OutputType ConsoleApplication" 2>&1 | Out-Null
    if (-not (Test-Path -LiteralPath $shim -PathType Leaf)) { throw "remote-install-lib.ps1: failed to compile the recording ssh.exe" }
}

function Start-ReleaseServer([string]$Bin, [string]$Dir) {
    $p = Start-Process -FilePath $Bin -ArgumentList "`"$Dir`"" -PassThru -WindowStyle Hidden
    [void]$p.Handle
    for ($i = 0; $i -lt 100 -and -not (Test-Path -LiteralPath "$Dir\port") -and -not $p.HasExited; $i++) { Start-Sleep -Milliseconds 100 }
    $p
}

function Stop-ReleaseServer($Process) {
    if (-not $Process) { return }
    try { if (-not $Process.HasExited) { $Process.Kill(); [void]$Process.WaitForExit(5000) } } catch {}
}

function Get-RunProcesses([string]$Dir) {
    @(Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -ne $PID -and ("$($_.ExecutablePath)".StartsWith("$Dir\", "OrdinalIgnoreCase") -or "$($_.CommandLine)".Contains("$Dir\", "OrdinalIgnoreCase")) } | ForEach-Object { "$($_.Name) $($_.ProcessId)" })
}

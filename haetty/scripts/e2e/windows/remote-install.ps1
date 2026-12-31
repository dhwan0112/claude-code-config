param(
    [string]$From = "",
    [string]$Exe = "",
    [string]$Server = "",
    [string]$Ca = ""
)
$ErrorActionPreference = "Continue"
if ($From) {
    if (-not $Exe) { $Exe = Join-Path $From "haetty-0.90.1.exe" }
    if (-not $Server) { $Server = Join-Path $From "fake_release_server.exe" }
}
if (-not $Ca) { $Ca = Join-Path $PSScriptRoot "..\..\..\crates\haetty-update\tests\TEST-ONLY-ca.pem" }

. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")

if (-not $Exe -or -not (Test-Path -LiteralPath $Exe -PathType Leaf) -or -not $Server -or -not (Test-Path -LiteralPath $Server -PathType Leaf)) {
    Write-Host "SKIP remote-install.ps1: pass -From <tools\build.ps1 -UpdateTest folder> or both -Exe <0.90.1 update-test haetty.exe> and -Server <fake_release_server.exe>"
    Write-Host "TOTAL remoteinstall (Windows): 0 passed, 0 failed"
    exit 0
}
if (-not (Test-Path -LiteralPath $Ca -PathType Leaf)) { throw "remote-install.ps1: missing test CA '$Ca'" }

$tools = Get-TestSshdTools
if (-not $tools) {
    Write-Host "SKIP remote-install.ps1: no Git for Windows sshd.exe (<Git>\usr\bin\sshd.exe)"
    Write-Host "TOTAL remoteinstall (Windows): 0 passed, 0 failed"
    exit 0
}
$tarBin = Join-Path $tools.Root "usr\bin\tar.exe"
if (-not (Test-Path -LiteralPath $tarBin -PathType Leaf)) {
    Write-Host "SKIP remote-install.ps1: no tar.exe at '$tarBin'"
    Write-Host "TOTAL remoteinstall (Windows): 0 passed, 0 failed"
    exit 0
}

$origExe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$origSrv = (Resolve-Path -LiteralPath $Server).ProviderPath
$Ca = (Resolve-Path -LiteralPath $Ca).ProviderPath

$W = New-HaettyRun "rinstall" -NoDesktop
if (-not $W) { throw "remote-install.ps1: no run folder (lib.ps1 failed)" }

foreach ($dir in "$W\tool", "$W\bin", "$W\in", "$W\srv", "$W\pack") {
    New-Item -ItemType Directory -Force $dir | Out-Null
}
Copy-Item -LiteralPath $origExe "$W\tool\haetty.exe" -Force -ErrorAction Stop
Copy-Item -LiteralPath $origSrv "$W\tool\fake_release_server.exe" -Force -ErrorAction Stop
$toolBin = "$W\tool\haetty.exe"
$srvBin = "$W\tool\fake_release_server.exe"

$utf8 = New-Object Text.UTF8Encoding $false
function Write-Lf([string]$Path, [string]$Text) {
    [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), $utf8)
}

function Write-FakeElf([string]$Path) {
    $strtab = [byte[]](0) + [Text.Encoding]::ASCII.GetBytes("libc.so.6`0GLIBC_2.34`0")
    $need = New-Object System.Collections.Generic.List[byte]
    foreach ($b in [BitConverter]::GetBytes([uint16]1)) { $need.Add($b) }
    foreach ($b in [BitConverter]::GetBytes([uint16]1)) { $need.Add($b) }
    foreach ($b in [BitConverter]::GetBytes([uint32]1)) { $need.Add($b) }
    foreach ($b in [BitConverter]::GetBytes([uint32]16)) { $need.Add($b) }
    foreach ($b in [BitConverter]::GetBytes([uint32]0)) { $need.Add($b) }
    foreach ($b in [BitConverter]::GetBytes([uint32]0)) { $need.Add($b) }
    foreach ($b in [BitConverter]::GetBytes([uint32]0)) { $need.Add($b) }
    foreach ($b in [BitConverter]::GetBytes([uint32]11)) { $need.Add($b) }
    foreach ($b in [BitConverter]::GetBytes([uint32]0)) { $need.Add($b) }
    $needBytes = $need.ToArray()
    $needOff = [uint64]64
    $strOff = [uint64](64 + $needBytes.Length)
    $shOff = [uint64]($strOff + $strtab.Length)

    $hdr = New-Object byte[] 64
    $hdr[0] = 0x7F; $hdr[1] = 0x45; $hdr[2] = 0x4C; $hdr[3] = 0x46; $hdr[4] = 2; $hdr[5] = 1
    [Array]::Copy([BitConverter]::GetBytes($shOff), 0, $hdr, 0x28, 8)
    [Array]::Copy([BitConverter]::GetBytes([uint16]64), 0, $hdr, 0x3A, 2)
    [Array]::Copy([BitConverter]::GetBytes([uint16]3), 0, $hdr, 0x3C, 2)

    $sh0 = New-Object byte[] 64
    $sh1 = New-Object byte[] 64
    [Array]::Copy([BitConverter]::GetBytes([uint32]0x6FFFFFFE), 0, $sh1, 4, 4)
    [Array]::Copy([BitConverter]::GetBytes($needOff), 0, $sh1, 24, 8)
    [Array]::Copy([BitConverter]::GetBytes([uint64]$needBytes.Length), 0, $sh1, 32, 8)
    [Array]::Copy([BitConverter]::GetBytes([uint32]2), 0, $sh1, 40, 4)
    [Array]::Copy([BitConverter]::GetBytes([uint32]1), 0, $sh1, 44, 4)

    $sh2 = New-Object byte[] 64
    [Array]::Copy([BitConverter]::GetBytes([uint32]3), 0, $sh2, 4, 4)
    [Array]::Copy([BitConverter]::GetBytes($strOff), 0, $sh2, 24, 8)
    [Array]::Copy([BitConverter]::GetBytes([uint64]$strtab.Length), 0, $sh2, 32, 8)

    $all = New-Object byte[] ($hdr.Length + $needBytes.Length + $strtab.Length + 192)
    $off = 0
    foreach ($chunk in @($hdr, $needBytes, $strtab, $sh0, $sh1, $sh2)) {
        [Array]::Copy($chunk, 0, $all, $off, $chunk.Length)
        $off += $chunk.Length
    }
    [IO.File]::WriteAllBytes($Path, $all)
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
            try { $proc.Kill() } catch {}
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

$shimPath = "$W\bin\ssh.exe"
Remove-Item -LiteralPath $shimPath -Force -ErrorAction SilentlyContinue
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
  public static int Main(string[] args) {
    string dir = Environment.GetEnvironmentVariable("HAETTY_TEST_SSH_IN");
    if (!string.IsNullOrEmpty(dir)) {
      string f = Path.Combine(dir, Process.GetCurrentProcess().Id + "-" + Guid.NewGuid().ToString("N") + ".args");
      File.WriteAllText(f, string.Join("\n", args) + "\n", new UTF8Encoding(false));
    }
    string realSsh = Environment.GetEnvironmentVariable("HAETTY_TEST_REAL_SSH");
    var psi = new ProcessStartInfo();
    psi.FileName = realSsh;
    string[] qa = new string[args.Length];
    for (int i = 0; i < args.Length; i++) qa[i] = Q(args[i]);
    psi.Arguments = string.Join(" ", qa);
    psi.UseShellExecute = false;
    using (var pr = Process.Start(psi)) {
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
$shimCs = "$W\ssh-shim.cs"
Write-Lf $shimCs $shimSrc
& (Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe") -NoProfile -Command "Add-Type -Path '$shimCs' -OutputAssembly '$shimPath' -OutputType ConsoleApplication" 2>&1 | Out-Null
if (-not (Test-Path -LiteralPath $shimPath -PathType Leaf)) {
    throw "remote-install.ps1: failed to compile recording ssh.exe shim"
}

$VER = "0.90.1"
$COMMIT = "bbbbbbbbbbbb0000000000000000000000000000"
$NAME = "$VER-bbbbbbbbbbbb"
$verOut = (Run-Tool $toolBin @("--version")).Combined.Trim()
if ($verOut -notmatch "0\.90\.1" -or $verOut -notmatch "bbbbbbbbbbbb") {
    throw "remote-install.ps1: -Exe must be the 0.90.1 (commit bbbbbbbbbbbb) update-test build; got '$verOut'"
}

Write-FakeElf "$W\pack\haetty"
Write-Lf "$W\pack\haetty-headless" "#!/bin/sh`necho `"fake headless`"`n"
Write-Lf "$W\pack\LICENSE" "MIT`n"
$tarOut = "$W\srv\haetty-$VER-x86_64-linux.tar.gz"
$tarRes = Run-Tool $tarBin @("--format=ustar", "-czf", (ConvertTo-TestSshdPosix $tarOut), "-C", (ConvertTo-TestSshdPosix "$W\pack"), "haetty", "haetty-headless", "LICENSE")
if ($tarRes.Rc -ne 0 -or -not (Test-Path -LiteralPath $tarOut -PathType Leaf)) {
    throw "remote-install.ps1: tar failed ($($tarRes.Rc)): $($tarRes.Combined)"
}
Write-Lf "$W\notes.md" "### Fixed`n- release`n"
$manRes = Run-Tool $toolBin @("release-manifest", "--version", $VER, "--commit", $COMMIT, "--built", "2026-12-12T00:00:00Z", "--protocol", "27", "--notes", "$W\notes.md", "--asset", "x86_64-linux=${tarOut}:haetty,haetty-headless,LICENSE")
if ($manRes.Rc -ne 0 -or -not $manRes.Out.Trim()) {
    throw "remote-install.ps1: release-manifest failed ($($manRes.Rc)): $($manRes.Combined)"
}
Write-Lf "$W\srv\manifest.json" $manRes.Out

$srvProc = $null
$sshd = $null
$realSsh = if ($tools.WindowsSsh) { $tools.WindowsSsh } else { $tools.GitSsh }

function Stop-SrvProc {
    if ($script:srvProc) {
        try {
            if (-not $script:srvProc.HasExited) {
                $script:srvProc.Kill()
                [void]$script:srvProc.WaitForExit(5000)
            }
        } catch {}
    }
}

try {
    $srvProc = Start-Process -FilePath $srvBin -ArgumentList "`"$W\srv`"" -PassThru -WindowStyle Hidden
    [void]$srvProc.Handle
    for ($i = 0; $i -lt 100 -and -not (Test-Path -LiteralPath "$W\srv\port"); $i++) {
        if ($srvProc.HasExited) { break }
        Start-Sleep -Milliseconds 100
    }
    if (-not (Test-Path -LiteralPath "$W\srv\port")) {
        Bad "release server" "no port file in $W\srv"
        throw "release server did not start"
    }
    $sPort = (Get-Content -LiteralPath "$W\srv\port" -Raw).Trim()
    Write-Lf "$W\cfg\config" "update-url = https://localhost:$sPort/r`nssh-host.test-r.daemon = yes`nssh-host.test-w.daemon = yes`nssh-host.test-n.daemon = no`n"

    $sshd = Start-TestSshd -Dir "$W\sshd" -HostAlias "test-r"
    Ok "isolated sshd on 127.0.0.1:$($sshd.Port) (pid $($sshd.ListenerPid))"

    $sshBody = "Host test-r test-w test-n`n  HostName 127.0.0.1`n  Port $($sshd.Port)`n  User $($sshd.User)`n  IdentityFile $($sshd.UserKey -replace '\\', '/')`n  BatchMode yes`n"
    Write-TestSshConfig $sshd "$W\ssh_config" $sshBody -NoDefaultIdentity
    [void](Test-TestSshConfigIsolation $sshd "test-r" -Config "$W\ssh_config")

    $rhome = $sshd.RemoteHome
    New-Item -ItemType Directory -Force "$rhome\.local\bin" | Out-Null
    $unamePosix = ConvertTo-TestSshdPosix "$W\uname-answer"
    $getconfPosix = ConvertTo-TestSshdPosix "$W\getconf-answer"
    Write-Lf "$($sshd.RemoteBin)\uname" "#!/bin/sh`ncat `"$unamePosix`"`n"
    Write-Lf "$($sshd.RemoteBin)\getconf" "#!/bin/sh`ncat `"$getconfPosix`"`n"
    Write-Lf "$W\uname-answer" "Linux x86_64`n"
    Write-Lf "$W\getconf-answer" "glibc 99.0`n"

    $OPTD = "$rhome\.local\opt\haetty"
    $LINK = "$rhome\.local\bin\haetty"
    $instEnv = @{
        HAETTY_INSTANCE = "dev"
        HAETTY_STATE_DIR = "$W\state"
        HAETTY_CONFIG_DIR = "$W\cfg"
        HAETTY_SSH_CONFIG = "$W\ssh_config"
        HAETTY_UPDATE_TEST_ROOT = $Ca
        HAETTY_TEST_SSH_IN = "$W\in"
        HAETTY_TEST_REAL_SSH = $realSsh
        HOME = $sshd.ClientHome
        USERPROFILE = $sshd.ClientHome
        PATH = "$W\bin;$($env:PATH)"
    }
    function Call-Inst([string[]]$ArgsList, [string]$Stdin = "`n") {
        Run-Tool $toolBin (@("remote", "install") + $ArgsList) $Stdin $instEnv 90000
    }
    function Copied-Items {
        if (-not (Test-Path -LiteralPath $OPTD)) { return @() }
        @(Get-ChildItem -LiteralPath $OPTD -Force -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Name)
    }
    function Args-Count {
        @(Get-ChildItem -LiteralPath "$W\in" -Filter "*.args" -ErrorAction SilentlyContinue).Count
    }
    function File-HashHex([string]$Path) {
        if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return "" }
        (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    }

    $r1 = Call-Inst @("test-r") "`n"
    $out1 = $r1.Combined
    if ($out1 -match "glibc:\s+host 99\.0, needs [0-9.]+") { Ok "the plan shows the host's and the needed glibc" } else { Bad "glibc line" $out1 }
    if ($out1.Contains("release: $NAME") -and $out1.Contains("into:    ~/.local/opt/haetty/$NAME/")) { Ok "the plan names the release and the folder before Enter" } else { Bad "plan" $out1 }
    if (Test-Path -LiteralPath "$OPTD\$NAME" -PathType Container) { Ok "the folder $NAME is in the fake remote home" } else { Bad "folder" $out1 }

    $shaOk = $true
    $shaDiag = @()
    foreach ($fn in "haetty", "haetty-headless", "LICENSE") {
        $h1 = File-HashHex "$W\pack\$fn"
        $h2 = File-HashHex "$OPTD\$NAME\$fn"
        if (-not $h1 -or $h1 -ne $h2) { $shaOk = $false }
        $shaDiag += "${fn}:${h1}/${h2}"
    }
    if ($shaOk) { Ok "every file's sha256 on the remote equals the release's" } else { Bad "sha" ($shaDiag -join "; ") }

    Write-Host "INFO skipped check (6/27): chmod 555 and executable mode bits are not preserved as POSIX modes on NTFS"

    $instPath = "$OPTD\$NAME\INSTALLED"
    $instLines = if (Test-Path -LiteralPath $instPath -PathType Leaf) { @([IO.File]::ReadAllText($instPath) -split "`r?`n") } else { @() }
    if (($instLines -contains "version=$NAME") -and ($instLines -contains "commit=$COMMIT") -and ($instLines -contains "source=remote-install")) {
        Ok "INSTALLED is written like the layout's"
    } else {
        Bad "installed" ($instLines -join " | ")
    }

    $link1Exists = Test-Path -LiteralPath $LINK
    $link1Reparse = $link1Exists -and (((Get-Item -LiteralPath $LINK -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0)
    $link1Size = if ($link1Exists -and (Test-Path -LiteralPath $LINK -PathType Leaf)) { (Get-Item -LiteralPath $LINK -Force).Length } else { -1 }
    $link1ShaMatch = $link1Exists -and ((File-HashHex $LINK) -eq (File-HashHex "$W\pack\haetty"))
    Write-Host "INFO first-install link state: exists=$link1Exists reparse=$link1Reparse size=$link1Size shaMatch=$link1ShaMatch"
    Write-Host "INFO skipped check (8/27): readlink on ~/.local/bin/haetty skipped on Windows (MSYS ln -s copies without symlink privilege)"

    $parts = @(Copied-Items | Where-Object { $_ -like "*.part*" })
    if ($parts.Count -eq 0) { Ok "no .part folder is left" } else { Bad "part" ($parts -join ", ") }
    if (-not $out1.Contains("ssh ")) { Ok "the output shows no ssh command line" } else { Bad "output" "the output shows an ssh command line" }

    $sshPre = @()
    foreach ($af in @(Get-ChildItem -LiteralPath "$W\in" -Filter "*.args" -ErrorAction SilentlyContinue)) {
        foreach ($ln in @([IO.File]::ReadAllText($af.FullName) -split "`r?`n")) {
            if ($ln -eq "--") { break }
            if ($ln) { $sshPre += $ln }
        }
    }
    $badOpts = @($sshPre | Where-Object { $_ -match '^-(A|L|R|D|o)$' -or $_ -match '^-o.+' })
    if ($sshPre.Count -gt 0 -and $badOpts.Count -eq 0) { Ok "no ssh option of haetty's own; no forwarding" } else { Bad "ssh options" ($sshPre -join " ") }

    Write-Host "INFO skipped check (12/27): existing symlink readlink check skipped on Windows (NTFS/MSYS symlink caveat)"
    Remove-TreeSafe $LINK
    Write-Lf $LINK "not a link`n"
    $rExists = Call-Inst @("test-r") "`n"
    $outExists = $rExists.Combined
    if ($outExists.Contains("exists already: left alone") -and $outExists.Contains("is there already and stays") -and $outExists.Contains("--activate")) {
        Ok "the existing folder is left alone and said so"
    } else {
        Bad "exists" $outExists
    }
    $linkText = if (Test-Path -LiteralPath $LINK -PathType Leaf) { [IO.File]::ReadAllText($LINK) } else { "" }
    $linkIsReparse = (Test-Path -LiteralPath $LINK) -and (((Get-Item -LiteralPath $LINK -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0)
    if ((Test-Path -LiteralPath $LINK -PathType Leaf) -and -not $linkIsReparse -and $linkText -eq "not a link`n") {
        Ok "a plain file where the link goes is left alone too"
    } else {
        Bad "file" "exists=$(Test-Path -LiteralPath $LINK) reparse=$linkIsReparse"
    }
    $rAct = Call-Inst @("test-r", "--activate") "`n"
    $outAct = $rAct.Combined
    $actSha = File-HashHex $LINK
    $wantHaettySha = File-HashHex "$W\pack\haetty"
    if ($outAct.Contains("now points at $NAME") -and $wantHaettySha -and $actSha -eq $wantHaettySha) {
        Ok "--activate replaced ~/.local/bin/haetty with the release binary (sha256 verified; readlink skipped on NTFS)"
    } else {
        Bad "activate" "sha=$actSha/$wantHaettySha out=$outAct"
    }
    Remove-TreeSafe $LINK
    Remove-TreeSafe $OPTD

    Write-Lf "$W\uname-answer" "Linux aarch64`n"
    $rArch = Call-Inst @("test-r") "`n"
    if ($rArch.Combined.Contains("aarch64: only Linux x86_64") -and (Copied-Items).Count -eq 0) {
        Ok "aarch64 is refused with its reason; nothing copied"
    } else {
        Bad "aarch64" "$($rArch.Combined) / $((Copied-Items) -join ',')"
    }

    Write-Lf "$W\uname-answer" "MINGW64_NT-10.0 x86_64`n"
    $rWin = Call-Inst @("test-r") "`n"
    if ($rWin.Combined.Contains("a Windows host behind a POSIX sshd (MSYS, Cygwin) is not served") -and (Copied-Items).Count -eq 0) {
        Ok "a Windows answer behind a POSIX sshd is refused as not served"
    } else {
        Bad "windows" $rWin.Combined
    }
    Write-Lf "$W\uname-answer" "Linux x86_64`n"

    Write-Lf "$W\getconf-answer" "glibc 2.1`n"
    $rOld = Call-Inst @("test-r") "`n"
    if (($rOld.Combined -match "(?m)^test-r: glibc 2\.1 on the host, this haetty needs [0-9.]+: nothing is installed\r?$") -and -not $rOld.Combined.Contains("Enter installs") -and (Copied-Items).Count -eq 0 -and -not (Test-Path -LiteralPath $LINK)) {
        Ok "an old glibc is refused before the plan; nothing copied"
    } else {
        Bad "old glibc" "$($rOld.Combined) / $((Copied-Items) -join ',')"
    }

    Write-Lf "$($sshd.RemoteBin)\getconf" "#!/bin/sh`nexit 1`n"
    Write-Lf "$($sshd.RemoteBin)\ldd" "#!/bin/sh`necho `"musl libc (x86_64)`" >&2`nexit 1`n"
    $rMusl = Call-Inst @("test-r") "`n"
    if ($rMusl.Combined.Contains("no glibc found on the host") -and (Copied-Items).Count -eq 0) {
        Ok "a musl answer is refused; nothing copied"
    } else {
        Bad "musl" "$($rMusl.Combined) / $((Copied-Items) -join ',')"
    }
    Remove-Item -LiteralPath "$($sshd.RemoteBin)\ldd" -Force -ErrorAction SilentlyContinue
    Write-Lf "$($sshd.RemoteBin)\getconf" "#!/bin/sh`ncat `"$getconfPosix`"`n"
    Write-Lf "$W\getconf-answer" "glibc 99.0`n"

    $rEof = Call-Inst @("test-r") $null
    if ($rEof.Combined.Contains("cancelled") -and (Copied-Items).Count -eq 0 -and -not (Test-Path -LiteralPath $LINK)) {
        Ok "end of input instead of Enter: nothing copied, no link"
    } else {
        Bad "eof" "$($rEof.Combined) / $((Copied-Items) -join ',')"
    }

    $rLetter = Call-Inst @("test-r") "y`n"
    if ($rLetter.Combined.Contains("cancelled") -and (Copied-Items).Count -eq 0) { Ok "a letter instead of Enter: nothing copied" } else { Bad "letter" "$($rLetter.Combined) / $((Copied-Items) -join ',')" }

    $rSpace = Call-Inst @("test-r") " `n"
    if ($rSpace.Combined.Contains("cancelled") -and (Copied-Items).Count -eq 0) { Ok "a space and Enter: nothing copied" } else { Bad "space" "$($rSpace.Combined) / $((Copied-Items) -join ',')" }

    $nBefore = Args-Count
    $rNoDaemon = Call-Inst @("test-n") "`n"
    $rUnknown = Call-Inst @("unknown-host.invalid") "`n"
    $nAfter = Args-Count
    if ($nAfter -eq $nBefore -and $rNoDaemon.Combined.Contains("ssh-host.test-n.daemon = yes") -and $rUnknown.Combined.Contains("daemon = yes")) {
        Ok "a host without daemon = yes is refused before any ssh"
    } else {
        Bad "daemon" "$($rNoDaemon.Combined) / $nAfter vs $nBefore"
    }

    $manText = [IO.File]::ReadAllText("$W\srv\manifest.json")
    Write-Lf "$W\srv\manifest.json" ($manText.Replace($COMMIT, "cccccccccccc0000000000000000000000000000"))
    Write-Lf "$W\srv\reload" "1`n"
    Start-Sleep -Milliseconds 900
    $rCommit = Call-Inst @("test-r") "`n"
    if ($rCommit.Combined.Contains("is commit cccccccccccc, this haetty is commit bbbbbbbbbbbb") -and (Copied-Items).Count -eq 0) {
        Ok "a release of another commit is refused"
    } else {
        Bad "commit" $rCommit.Combined
    }

    $manText2 = [IO.File]::ReadAllText("$W\srv\manifest.json")
    Write-Lf "$W\srv\manifest.json" ($manText2.Replace("`"version`":`"$VER`"", "`"version`":`"0.90.2`""))
    Write-Lf "$W\srv\reload" "2`n"
    Start-Sleep -Milliseconds 900
    $rVer = Call-Inst @("test-r") "`n"
    if ($rVer.Combined.Contains("no release to install") -and (Copied-Items).Count -eq 0) { Ok "a release whose manifest changed after signing or another version is refused" } else { Bad "version" "$($rVer.Combined) / $((Copied-Items) -join ',')" }

    $rStateItems = @(Get-ChildItem -LiteralPath "$($sshd.Dir)\rstate" -Force -ErrorAction SilentlyContinue)
    $remotePipe = [string]$sshd.RemoteEnv.HAETTY_SOCKET
    $pipeList = @([IO.Directory]::GetFiles('\\.\pipe\'))
    $pipePresent = ($remotePipe -and ($pipeList -contains $remotePipe))
    if ($rStateItems.Count -eq 0 -and -not $pipePresent) { Ok "no remote daemon: no socket and no state folder content" } else { Bad "daemon touched" "pipePresent=$pipePresent state=$(($rStateItems | Select-Object -ExpandProperty Name) -join ', ')" }

    $localPrefix = "$rhome\.local\"
    $localRel = @(Get-ChildItem -LiteralPath "$rhome\.local" -Recurse -Force -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName.Substring($localPrefix.Length) } | Sort-Object)
    if ($localRel.Count -eq 2 -and $localRel[0] -eq "bin" -and $localRel[1] -eq "opt") {
        Ok "nothing else appeared under the remote ~/.local (opt was removed by this test)"
    } else {
        Bad "extra" ($localRel -join ", ")
    }

    $sshdWins = @(Get-TestSshdWindows $sshd)
    if ($sshdWins.Count -eq 0) {
        Ok "no visible window was shown by the sshd job"
    } else {
        Bad "sshd windows" ($sshdWins -join ", ")
    }
} catch {
    Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally {
    Stop-SrvProc
    $leftSshd = if ($sshd) { @(Stop-TestSshd $sshd) } else { @() }
    Start-Sleep -Milliseconds 300
    $srvAlive = ($null -ne $srvProc) -and (-not $srvProc.HasExited)
    if ($leftSshd.Count -eq 0 -and -not $srvAlive) {
        Ok "no process of this run is left"
    } else {
        Bad "leftovers" "sshd=$($leftSshd -join ',') srvAlive=$srvAlive"
    }
    if ($srvProc) { try { $srvProc.Dispose() } catch {} }
    Clear-ReadOnlyTree $W
}
Total "remoteinstall (Windows)"
exit (Get-HaettyFailed)

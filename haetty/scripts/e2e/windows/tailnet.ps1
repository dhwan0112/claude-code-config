param([Parameter(Mandatory = $true)][string]$Exe, [string]$Out = "", [string]$GitRoot = "")
$ErrorActionPreference = "Continue"
. (Join-Path $PSScriptRoot "..\..\test-guard.ps1")
. (Join-Path $PSScriptRoot "sshd.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")

$script:RealNames = @($env:USERNAME, $env:COMPUTERNAME)
function Plain([string]$Text) {
    $t = $Text -replace [regex]::Escape($env:HAETTY_REAL_HOME), '%USERPROFILE%' -replace [regex]::Escape(($env:HAETTY_REAL_HOME -replace '\\', '/')), '%USERPROFILE%'
    foreach ($nm in $script:RealNames) { if ($nm) { $t = $t -replace "(?i)\b$([regex]::Escape($nm))\b", '<name>' } }
    $t
}
function Read-Shared([string]$Path) {
    try {
        $fs = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
        try { return (New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8)).ReadToEnd() } finally { $fs.Dispose() }
    } catch { return "" }
}
function File-LogCount([string]$Pattern, [string]$Path = "$W\gui.log") {
    $txt = Read-Shared $Path
    if (-not $txt) { return 0 }
    [regex]::Matches($txt, $Pattern, [Text.RegularExpressions.RegexOptions]::Multiline).Count
}
function Wait-Log([string]$Pattern, [int]$AtLeast = 1, [int]$Ms = 20000, [string]$Path = "$W\gui.log") {
    Wait-Until { (File-LogCount $Pattern $Path) -ge $AtLeast } $Ms
}
function Tail-Log([string]$Pattern, [string]$Path = "$W\gui.log") {
    $txt = Read-Shared $Path
    if (-not $txt) { return "" }
    $lines = @($txt -split "`r?`n" | Where-Object { $_ -match $Pattern } | Select-Object -Last 4)
    Plain ($lines -join ' | ')
}
function Send-Text([string]$Text) {
    Keys ((@($Text.ToCharArray()) | ForEach-Object { if ('+^%~(){}[]'.Contains([string]$_)) { "{$_}" } else { [string]$_ } }) -join '') 300
}
function Shot([string]$Name) {
    if (-not $Out) { return }
    New-Item -ItemType Directory -Force $Out | Out-Null
    Snap $Name 500
    Copy-Item -LiteralPath "$W\$Name.ppm" (Join-Path $Out "$Name.ppm") -Force
}
function Conn-Args {
    $files = @(Get-ChildItem -LiteralPath "$W\in" -Filter *.args -File -ErrorAction SilentlyContinue | Sort-Object LastWriteTime, Name)
    $list = [System.Collections.Generic.List[string]]::new()
    foreach ($item in $files) {
        $lines = @(Get-Content -LiteralPath $item.FullName -Encoding utf8 -ErrorAction SilentlyContinue)
        if ($lines -ccontains "-G") { continue }
        $list.Add(($lines -join ' '))
    }
    @($list)
}
function Remote-Cli([string[]]$Arguments) {
    $e = @{
        HAETTY_INSTANCE = "dev"
        HAETTY_SOCKET = $script:RemotePipe
        HAETTY_STATE_DIR = $script:RState
        LOCALAPPDATA = "$($script:RHome)\local"
        HAETTY_CONFIG_DIR = $script:RCfg
        APPDATA = "$($script:RHome)\roaming"
        CLAUDE_CONFIG_DIR = $script:RClaude
        HOME = $script:RHome
        USERPROFILE = $script:RHome
        ProgramFiles = $script:RPf
        ProgramW6432 = $script:RPf
        "ProgramFiles(x86)" = $script:RPf
        HAETTY_LOG_FILE = $null
        HAETTY_SSH_CONFIG = $null
        HAETTY_DUMP_FRAME = $null
    }
    Run-Cli $Arguments $e $script:RHome
}
function Remote-Sessions {
    $o = (Remote-Cli @("status", "--json")).out
    if ($o) { try { @(($o | ConvertFrom-Json).sessions) } catch { @() } } else { @() }
}
function Remote-Newest {
    $s = @(Remote-Sessions | Sort-Object created_ms)
    if ($s.Count) { $s[-1].id } else { "" }
}
function Remote-Screen([string]$Id) { (Remote-Cli @("status", "--screen", $Id)).out }
function Remote-Shows([string]$Id, [string]$Text, [int]$Ms = 20000) { Wait-Until { (Remote-Screen $Id).Contains($Text) } $Ms }
function Remote-Tail([string]$Id) { Plain ((@((Remote-Screen $Id) -split "`r?`n" | Where-Object { $_.Trim() }) | Select-Object -Last 3) -join ' | ') }
$script:HostOpens = 0
function Host-Tab([string]$Name, [string]$LastKey = "{ENTER}") {
    $script:HostOpens++
    Palette "SSH: connect"
    [void](Wait-Log 'hosts: \d+ rows' $script:HostOpens 20000)
    Keys "/"
    Send-Text $Name
    Keys "{ENTER}"
    Keys $LastKey
}

$W = New-HaettyRun "tsnrun"
$S = $null
$ownJob = [IntPtr]::Zero
try {
    $sys = Join-Path $env:SystemRoot "System32"
    $ps5 = Join-Path $sys "WindowsPowerShell\v1.0\powershell.exe"
    foreach ($d in "$W\in", "$W\fixture", "$W\pf", "$W\home\local", "$W\home\roaming") { New-Item -ItemType Directory -Force $d | Out-Null }
    foreach ($v in @(Get-ChildItem env: | Where-Object { $_.Name -match '^(HAETTY_SESSION_ID|HAETTY_PROXY_DIR|HAETTY_PROXIED|SSH_AUTH_SOCK|SSH_AGENT_PID|SSH_ASKPASS|SSH_ASKPASS_REQUIRE|DISPLAY)$' })) {
        Remove-Item -LiteralPath "env:$($v.Name)"
    }
    $env:LOCALAPPDATA = "$W\home\local"
    $env:APPDATA = "$W\home\roaming"
    $env:ProgramFiles = "$W\pf"
    $env:ProgramW6432 = "$W\pf"
    ${env:ProgramFiles(x86)} = "$W\pf"
    $env:HAETTY_SSH_CONFIG = "$W\ssh_config"
    $env:HAETTY_DUMP_FRAME = "$W\f.ppm"
    $base = @($sys, $env:SystemRoot, "$sys\Wbem", "$sys\WindowsPowerShell\v1.0")
    foreach ($d in $base) {
        if ((Test-HaettyClaudeIn $d) -or (Test-Path -LiteralPath (Join-Path $d "tailscale.exe"))) {
            throw "refusing: $(Plain $d) on PATH holds a claude or tailscale.exe"
        }
    }
    $env:PATH = (@("$W\bin") + $base) -join ';'
    Set-HaettyClaudeGuard

    $tport = Get-TestSshdFreePort
    $apiShort = "haetty-e2e-tsnapi-$PID-$([IO.Path]::GetRandomFileName().Replace('.', ''))"
    $apiPipe = "\\.\pipe\$apiShort"
    $script:RemotePipe = "\\.\pipe\haetty-e2e-tsnrem-$PID-$([IO.Path]::GetRandomFileName().Replace('.', ''))"

    $tools = Get-TestSshdTools $GitRoot
    $sshdUp = $false
    $realSsh = ""
    if ($tools) {
        $realSsh = if ($tools.WindowsSsh) { $tools.WindowsSsh } else { $tools.GitSsh }
        $S = Start-TestSshd -Dir "$W\s" -HostAlias "idle" -GitRoot $GitRoot -RemoteEnv @{
            HAETTY_TEST_TMP = $env:HAETTY_TEST_TMP
            HAETTY_SOCKET = $script:RemotePipe
            HAETTY_TEST_LOCALAPI = $apiPipe
            HAETTY_TEST_TAILNET_ADDRS = "127.0.0.2"
        }
        $script:RHome = $S.RemoteHome
        $script:RBin = $S.RemoteBin
        $script:RState = "$($S.Dir)\rstate"
        $script:RCfg = "$($S.Dir)\rcfg"
        $script:RClaude = "$($S.Dir)\rclaude"
        $script:RPf = $S.RemoteProgramFiles
        $script:RTmp = "$($S.Dir)\rtmp"
        $rJob = $S.Job

        Copy-Item -LiteralPath $Exe (Join-Path $script:RBin "haetty.exe") -Force
        $headless = Join-Path (Split-Path $Exe) "haetty-headless.exe"
        if (Test-Path -LiteralPath $headless) { Copy-Item -LiteralPath $headless (Join-Path $script:RBin "haetty-headless.exe") -Force }

        $winKey = "$($S.Dir)\k\win"
        $kr = Complete-TestSshdTool (Start-TestSshdTool $tools.Keygen @("-q", "-t", "ed25519", "-N", "", "-C", "test-tsbox", "-f", ($winKey -replace '\\', '/')) $S.ListenerEnvironment -OnlyEnvironment)
        if ($kr.Rc -ne 0) { throw "ssh-keygen: $($kr.Err.Trim())" }
        Protect-TestSshFile $winKey
        $login = "$($S.Dir)\cmdlogin.sh"
        $loginText = 'fn="$HOME/cmdlogin-$$.cmd"' + "`n" + 'printf ''@%s\r\n'' "$SSH_ORIGINAL_COMMAND" > "$fn"' + "`n" + 'exec cmd.exe //d //c "$(cygpath -w "$fn")"' + "`n"
        [IO.File]::WriteAllText($login, $loginText)
        $pub = (Get-Content -LiteralPath "$winKey.pub" -Raw).Trim()
        [IO.File]::AppendAllText($S.AuthorizedKeys, "command=""sh $(ConvertTo-TestSshdPosix $login)"",no-pty,no-port-forwarding $pub`n")
        $hostBlock = { param($alias, $k) "Host $alias`n  HostName 127.0.0.1`n  Port $($S.Port)`n  User $($S.User)`n  IdentityFile $($k -replace '\\', '/')`n  BatchMode yes`n" }
        Write-TestSshConfig $S "$W\ssh_config" ((& $hostBlock "tsbox" $winKey) + (& $hostBlock "idle" $S.UserKey)) -NoDefaultIdentity
        $sshdUp = $true
    } else {
        Write-Host "SKIP the ssh cases: no Git for Windows sshd.exe"
        [IO.File]::WriteAllText("$W\ssh_config", "")
        $ownJob = [HaettyTestJob]::Create()
        $rJob = $ownJob
        $script:RHome = "$W\rhome"
        $script:RBin = "$W\rhome\bin"
        $script:RState = "$W\rstate"
        $script:RCfg = "$W\rcfg"
        $script:RClaude = "$W\rclaude"
        $script:RPf = "$W\rpf"
        $script:RTmp = "$W\rtmp"
        foreach ($d in $script:RHome, $script:RBin, "$($script:RHome)\local", "$($script:RHome)\roaming", $script:RState, $script:RCfg, $script:RClaude, $script:RPf, $script:RTmp) {
            New-Item -ItemType Directory -Force $d | Out-Null
        }
        Copy-Item -LiteralPath $Exe (Join-Path $script:RBin "haetty.exe") -Force
        $headless = Join-Path (Split-Path $Exe) "haetty-headless.exe"
        if (Test-Path -LiteralPath $headless) { Copy-Item -LiteralPath $headless (Join-Path $script:RBin "haetty-headless.exe") -Force }
    }

    [IO.File]::WriteAllText("$W\whois", "kramers`n")
    [IO.File]::WriteAllText("$W\relay.mode", "fwd`n")
    [IO.File]::WriteAllText("$($script:RCfg)\config", "tailnet-listen = on`ntailnet-port = $tport`ntailnet-allow = kramers`n")
    $localCfg = @(
        "tailnet-port = $tport",
        "ssh-host.tsbox.daemon = yes",
        "ssh-host.tsbox.shell = cmd",
        "ssh-host.lone.t.ts.net.shell = cmd",
        "ssh-host.solo.t.ts.net.shell = cmd",
        "ssh-host.viaq.t.ts.net.shell = cmd"
    )
    [IO.File]::WriteAllText("$W\cfg\config", ($localCfg -join "`n") + "`n")

    $helpersCs = @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Pipes;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Threading;

public static class TsnHelpers {
    static readonly Encoding Utf8 = new UTF8Encoding(false);

    static string ReadSharedText(string path, string fallback) {
        for (int i = 0; i < 10; i++) {
            try {
                using (FileStream fs = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
                using (StreamReader sr = new StreamReader(fs, Utf8)) {
                    string v = sr.ReadToEnd().Trim();
                    return v.Length > 0 ? v : fallback;
                }
            } catch (IOException) {
                Thread.Sleep(10);
            }
        }
        return fallback;
    }

    static void Watchdog() {
        Thread w = new Thread(delegate() { Thread.Sleep(900000); Environment.Exit(0); });
        w.IsBackground = true;
        w.Start();
    }

    static int RunLocalApi(string pipeName, string whoisFile, string readyFile) {
        Watchdog();
        string statusBody = "{\"BackendState\":\"Running\",\"TUN\":true,\"TailscaleIPs\":[\"100.64.0.1\"],\"Self\":{\"UserID\":7,\"TailscaleIPs\":[\"100.64.0.1\"],\"Tags\":null}}";
        bool marked = false;
        while (true) {
            NamedPipeServerStream srv = new NamedPipeServerStream(pipeName, PipeDirection.InOut, NamedPipeServerStream.MaxAllowedServerInstances, PipeTransmissionMode.Byte, PipeOptions.Asynchronous);
            if (!marked) {
                File.WriteAllText(readyFile, "ok\n", Utf8);
                marked = true;
            }
            srv.WaitForConnection();
            NamedPipeServerStream conn = srv;
            ThreadPool.QueueUserWorkItem(delegate(object _) {
                try {
                    MemoryStream ms = new MemoryStream();
                    byte[] buf = new byte[1024];
                    while (true) {
                        int n = conn.Read(buf, 0, buf.Length);
                        if (n <= 0) return;
                        ms.Write(buf, 0, n);
                        string soFar = Encoding.ASCII.GetString(ms.GetBuffer(), 0, (int)ms.Length);
                        if (soFar.IndexOf("\r\n\r\n", StringComparison.Ordinal) >= 0) break;
                    }
                    string req = Encoding.ASCII.GetString(ms.GetBuffer(), 0, (int)ms.Length);
                    string first = req.Split(new string[] { "\r\n" }, StringSplitOptions.None)[0];
                    string[] parts = first.Split(' ');
                    string target = parts.Length > 1 ? parts[1] : "";
                    int code = 404;
                    string body = "{}";
                    if (target.StartsWith("/localapi/v0/status", StringComparison.Ordinal)) {
                        code = 200;
                        body = statusBody;
                    } else if (target.StartsWith("/localapi/v0/whois", StringComparison.Ordinal)) {
                        code = 200;
                        string who = ReadSharedText(whoisFile, "kramers");
                        body = "{\"Node\":{\"ID\":9,\"StableID\":\"n" + who + "CNTRL\",\"Name\":\"" + who + ".tail1.ts.net.\",\"User\":7,\"Sharer\":0,\"Tags\":null},\"UserProfile\":{\"ID\":7,\"LoginName\":\"someone@example.com\",\"DisplayName\":\"Someone\"},\"CapMap\":{}}";
                    }
                    byte[] data = Utf8.GetBytes(body);
                    string head = "HTTP/1.1 " + code + " X\r\nContent-Type: application/json\r\nContent-Length: " + data.Length + "\r\nConnection: close\r\n\r\n";
                    byte[] hb = Encoding.ASCII.GetBytes(head);
                    conn.Write(hb, 0, hb.Length);
                    conn.Write(data, 0, data.Length);
                    conn.Flush();
                    Timer killer = new Timer(delegate(object s) { try { conn.Dispose(); } catch {} }, null, 2000, Timeout.Infinite);
                    try {
                        byte[] drain = new byte[16];
                        conn.Read(drain, 0, drain.Length);
                    } catch {} finally {
                        killer.Dispose();
                    }
                } catch {} finally {
                    try { conn.Dispose(); } catch {}
                }
            });
        }
    }

    static void Shut(Socket s) {
        try { s.Shutdown(SocketShutdown.Both); } catch {}
        try { s.Close(); } catch {}
    }

    static void Pump(Socket a, Socket b, string modeFile) {
        byte[] buf = new byte[65536];
        try {
            while (true) {
                int n = a.Receive(buf);
                if (n <= 0) break;
                if (ReadSharedText(modeFile, "fwd") != "freeze") {
                    int off = 0;
                    while (off < n) {
                        int sent = b.Send(buf, off, n - off, SocketFlags.None);
                        if (sent <= 0) break;
                        off += sent;
                    }
                }
            }
        } catch {}
        Shut(a);
        Shut(b);
    }

    static int RunRelay(string listenIp, int port, string upstreamIp, string modeFile, string readyFile) {
        Watchdog();
        List<Socket[]> pairs = new List<Socket[]>();
        object gate = new object();
        TcpListener listener = null;
        bool marked = false;
        while (true) {
            bool want = ReadSharedText(modeFile, "fwd") != "down";
            if (want && listener == null) {
                TcpListener l = new TcpListener(IPAddress.Parse(listenIp), port);
                l.Server.SetSocketOption(SocketOptionLevel.Socket, SocketOptionName.ReuseAddress, true);
                l.Start(8);
                listener = l;
                if (!marked) {
                    File.WriteAllText(readyFile, "ok\n", Utf8);
                    marked = true;
                }
            }
            if (!want && listener != null) {
                try { listener.Stop(); } catch {}
                listener = null;
                lock (gate) {
                    foreach (Socket[] pr in pairs) { Shut(pr[0]); Shut(pr[1]); }
                    pairs.Clear();
                }
            }
            if (listener == null || !listener.Pending()) {
                Thread.Sleep(50);
                continue;
            }
            try {
                Socket c = listener.AcceptSocket();
                Socket u = new Socket(AddressFamily.InterNetwork, SocketType.Stream, ProtocolType.Tcp);
                u.Connect(IPAddress.Parse(upstreamIp), port);
                lock (gate) { pairs.Add(new Socket[] { c, u }); }
                Thread t1 = new Thread(delegate() { Pump(c, u, modeFile); });
                t1.IsBackground = true; t1.Start();
                Thread t2 = new Thread(delegate() { Pump(u, c, modeFile); });
                t2.IsBackground = true; t2.Start();
            } catch {
                Thread.Sleep(50);
            }
        }
    }

    static string Peer(string name, string ip) {
        return "\"" + name + "\":{\"HostName\":\"" + name + "\",\"DNSName\":\"" + name + ".t.ts.net.\",\"TailscaleIPs\":[\"" + ip + "\"],\"Online\":true}";
    }

    static int RunTailscale(string[] a) {
        if (a.Length < 1 || a[0] != "status") return 2;
        string json = "{\"BackendState\":\"Running\",\"Self\":{\"HostName\":\"here\"},\"Peer\":{" +
            Peer("lone", "127.0.0.2") + "," +
            Peer("solo", "127.0.0.2") + "," +
            Peer("tsbox", "127.0.0.2") + "," +
            Peer("viaq", "127.0.0.7") + "," +
            Peer("idle", "127.0.0.9") + "}}\n";
        Console.Out.Write(json);
        return 0;
    }

    static int RunSsh(string[] a) {
        string inDir = @"__INDIR__";
        string realSsh = @"__REALSSH__";
        string stamp = DateTime.UtcNow.Ticks.ToString("D20") + "-" + Process.GetCurrentProcess().Id;
        File.WriteAllText(Path.Combine(inDir, stamp + ".args"), string.Join("\n", a) + "\n", Utf8);
        if (string.IsNullOrEmpty(realSsh)) return 255;
        string line = Environment.CommandLine;
        int i = 0;
        if (line.StartsWith("\"", StringComparison.Ordinal)) {
            i = line.IndexOf('"', 1);
            i = i < 0 ? line.Length : i + 1;
        } else {
            while (i < line.Length && line[i] != ' ' && line[i] != '\t') i++;
        }
        string tail = line.Substring(i).TrimStart(' ', '\t');
        ProcessStartInfo psi = new ProcessStartInfo(realSsh, tail);
        psi.UseShellExecute = false;
        string sshDir = Path.GetDirectoryName(realSsh);
        string curPath = Environment.GetEnvironmentVariable("PATH") ?? "";
        psi.EnvironmentVariables["PATH"] = curPath + ";" + sshDir;
        Process child = Process.Start(psi);
        if (!child.WaitForExit(600000)) {
            try { child.Kill(); } catch {}
            return 124;
        }
        return child.ExitCode;
    }

    public static int Main(string[] a) {
        string me = Path.GetFileNameWithoutExtension(Process.GetCurrentProcess().MainModule.FileName).ToLowerInvariant();
        if (me == "tailscale") return RunTailscale(a);
        if (me == "ssh") return RunSsh(a);
        if (me == "localapi") return RunLocalApi(a[0], a[1], a[2]);
        if (me == "relay") return RunRelay(a[0], int.Parse(a[1]), a[2], a[3], a[4]);
        return 2;
    }
}
'@
    [IO.File]::WriteAllText("$W\fixture\helpers.cs", $helpersCs.Replace("__INDIR__", "$W\in").Replace("__REALSSH__", $realSsh))
    & $ps5 -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\fixture\helpers.cs')) -OutputAssembly '$W\fixture\localapi.exe' -OutputType ConsoleApplication" | Out-Null
    if (-not (Test-Path -LiteralPath "$W\fixture\localapi.exe")) { throw "localapi.exe was not built" }
    Copy-Item -LiteralPath "$W\fixture\localapi.exe" "$W\fixture\relay.exe" -Force
    Copy-Item -LiteralPath "$W\fixture\localapi.exe" "$W\bin\tailscale.exe" -Force
    Copy-Item -LiteralPath "$W\fixture\localapi.exe" "$W\bin\ssh.exe" -Force

    $jobEnv = [string[]]@(
        "SystemRoot=$env:SystemRoot",
        "SystemDrive=$env:SystemDrive",
        "windir=$env:SystemRoot",
        "ComSpec=$sys\cmd.exe",
        "PATHEXT=.COM;.EXE;.BAT;.CMD",
        "PATH=$($script:RBin);$sys;$env:SystemRoot;$sys\Wbem;$sys\WindowsPowerShell\v1.0",
        "HOME=$($script:RHome)",
        "USERPROFILE=$($script:RHome)",
        "LOCALAPPDATA=$($script:RHome)\local",
        "APPDATA=$($script:RHome)\roaming",
        "TEMP=$($script:RTmp)",
        "TMP=$($script:RTmp)",
        "ProgramFiles=$($script:RPf)",
        "ProgramW6432=$($script:RPf)",
        "ProgramFiles(x86)=$($script:RPf)",
        "HAETTY_INSTANCE=dev",
        "HAETTY_TEST_TMP=$($env:HAETTY_TEST_TMP)",
        "HAETTY_SOCKET=$($script:RemotePipe)",
        "HAETTY_STATE_DIR=$($script:RState)",
        "HAETTY_CONFIG_DIR=$($script:RCfg)",
        "CLAUDE_CONFIG_DIR=$($script:RClaude)",
        "HAETTY_LOG=debug",
        "HAETTY_LOG_FILE=$W\rdaemon.log",
        "HAETTY_TEST_LOCALAPI=$apiPipe",
        "HAETTY_TEST_TAILNET_ADDRS=127.0.0.2"
    )

    $laPid = [HaettyTestJob]::Start($rJob, "`"$W\fixture\localapi.exe`" `"$apiShort`" `"$W\whois`" `"$W\localapi.ready`"", $W, $jobEnv)
    Register-Stop $laPid
    $rlPid = [HaettyTestJob]::Start($rJob, "`"$W\fixture\relay.exe`" 127.0.0.7 $tport 127.0.0.2 `"$W\relay.mode`" `"$W\relay.ready`"", $W, $jobEnv)
    Register-Stop $rlPid
    if (-not (Wait-Until { (Test-Path -LiteralPath "$W\localapi.ready") -and (Test-Path -LiteralPath "$W\relay.ready") } 15000)) {
        throw "localapi or relay did not become ready"
    }

    $rp = [HaettyTestJob]::Start($rJob, "`"$($script:RBin)\haetty.exe`" daemon", $script:RHome, $jobEnv)
    Register-Stop $rp
    if (Wait-Log "tailnet: listening on 1 address" 1 20000 "$W\rdaemon.log") {
        Ok "the remote daemon (pid $rp) listens on its fake tailnet address, port $tport"
    } else {
        Bad "listener" (Tail-Log "." "$W\rdaemon.log")
    }

    [IO.File]::WriteAllText((Join-Path $script:RHome "ticker.cmd"), "@echo off`r`nset n=0`r`n:loop`r`nset /a n+=1 >nul`r`necho tick-%n%> `"$W\tick`"`r`nping -n 2 127.0.0.1 >nul`r`ngoto loop`r`n")

    Open-Gui 140 30 "cmd.exe" @("/d") $W
    $l0 = @(Sessions).Count
    $a0 = @(Conn-Args).Count
    Host-Tab "lone"
    if (Wait-Log "remote lone\.t\.ts\.net: connected over the tailnet") {
        Ok "Enter on a device without an ssh host: connected over the tailnet ($(Tail-Log 'remote lone\.t\.ts\.net: connected over'))"
    } else {
        Bad "connect" (Tail-Log "remote|hosts")
    }
    $rs = ""
    [void](Wait-Until { $script:rsTmp = Remote-Newest; [bool]$script:rsTmp } 15000)
    $rs = $script:rsTmp
    if ($rs -and (Remote-Shows $rs ">")) {
        Ok "the shell runs in the remote daemon (session $rs)"
    } else {
        Bad "remote shell" "$rs $(Remote-Tail $rs)"
    }
    Send-Text "echo T=%TERM_PROGRAM%"
    Keys "{ENTER}"
    Send-Text "if /i `"%USERPROFILE%`"==`"$($script:RHome)`" echo H=remote-home-ok"
    Keys "{ENTER}"
    if ((Remote-Shows $rs "T=haetty") -and (Remote-Shows $rs "H=remote-home-ok")) {
        Ok "typed keys reach the remote shell; its environment is the remote's"
    } else {
        Bad "typed" (Remote-Tail $rs)
    }
    if (@(Sessions).Count -eq $l0 -and @(Conn-Args).Count -eq $a0) {
        Ok "no new local session and no ssh was run"
    } else {
        Bad "local" "sessions $l0 -> $(@(Sessions).Count), ssh runs $a0 -> $(@(Conn-Args).Count)"
    }
    if (Wait-Log "connected as Control through the tailnet \(kramers\)" 1 15000 "$W\rdaemon.log") {
        Ok "the remote's log names the node that connected"
    } else {
        Bad "remote log" (Tail-Log "tailnet" "$W\rdaemon.log")
    }
    if ((File-LogCount '127\.0\.0\.1|someone@example|Someone' "$W\rdaemon.log") -gt 0) {
        Bad "log" "the remote's log has an address or a login name"
    } else {
        Ok "the remote's log has no address and no login name"
    }
    $loneRows = @(Last | Where-Object { $_ -match 'lone\.t\.ts\.net' -and ($_ -split "`t")[10] -eq "127.0.0.2" })
    if ($loneRows.Count -ge 1) {
        Ok "the tab set keeps the tailnet address of the host"
    } else {
        Bad "tab set" (Plain ((Last) -join ' / '))
    }
    Shot "tsn-1-ts-tab"

    [IO.File]::WriteAllText("$W\whois", "stranger`n")
    $rn = @(Remote-Sessions).Count
    Host-Tab "solo"
    if (Wait-Log "remote solo\.t\.ts\.net: stopped until Enter \(try 0\): refused by solo\.t\.ts\.net: not allowed") {
        Ok "not allowed: the refusal is the tab's line and the link stops"
    } else {
        Bad "refused" (Tail-Log "remote solo|hosts: solo")
    }
    if (Wait-Log "refused \(stranger\): not allowed" 1 10000 "$W\rdaemon.log") {
        Ok "the remote's log has the node name and the reason"
    } else {
        Bad "remote refusal" (Tail-Log "refused" "$W\rdaemon.log")
    }
    Start-Sleep 4
    if ((File-LogCount "refused \(stranger\): not allowed" "$W\rdaemon.log") -eq 1 -and @(Remote-Sessions).Count -eq $rn) {
        Ok "no retry of a refusal that will not change, no new remote session"
    } else {
        Bad "retries" "$(File-LogCount 'refused \(stranger\)' "$W\rdaemon.log") refusals, sessions $rn -> $(@(Remote-Sessions).Count)"
    }
    Shot "tsn-2-refused"
    Keys "{ENTER}"
    if ((Wait-Log "remote solo\.t\.ts\.net: retry at once \(Enter\)") -and (Wait-Log "refused \(stranger\): not allowed" 2 15000 "$W\rdaemon.log")) {
        Ok "Enter tries again at once (a second refusal)"
    } else {
        Bad "enter" (Tail-Log "remote solo")
    }
    [IO.File]::WriteAllText("$W\whois", "kramers`n")
    Keys "{ENTER}"
    if (Wait-Log "remote solo\.t\.ts\.net: connected over the tailnet") {
        Ok "allowed again: Enter connects over the tailnet"
    } else {
        Bad "allowed" (Tail-Log "remote solo")
    }

    if ($sshdUp) {
        [IO.File]::WriteAllText("$W\whois", "stranger`n")
        $a0 = @(Conn-Args).Count
        $rBeforeTsbox = @(Remote-Sessions).Count
        Host-Tab "tsbox"
        if ((Wait-Log "remote tsbox: the tailnet way gave no connection, trying ssh" 1 30000) -and (Wait-Log "remote tsbox: connected, daemon pid" 1 40000)) {
            Ok "refused by the tailnet: the ssh bridge connected (not over the tailnet)"
        } else {
            Bad "33b" (Tail-Log "remote tsbox|hosts: tsbox")
        }
        if ((File-LogCount "remote tsbox: connected over the tailnet") -gt 0) {
            Bad "33b" "connected over the tailnet"
        }
        $ca = @(Conn-Args)
        $lastA = if ($ca.Count) { $ca[-1] } else { "" }
        if ($ca.Count -gt $a0 -and $lastA -match '-T -- tsbox .*bridge') {
            Ok "ssh ran haetty bridge on tsbox after the refusal"
        } else {
            Bad "ssh args" (Plain $lastA)
        }
        [void](Wait-Until { @(Remote-Sessions).Count -gt $rBeforeTsbox } 15000)
        $rs2 = Remote-Newest
        if ($rs2 -and (Remote-Shows $rs2 ">")) {
            Send-Text "set /a 6*7+2000"
            Keys "{ENTER}"
        }
        if ($rs2 -and (Remote-Shows $rs2 "2042")) {
            Ok "typed keys reach the remote shell through the ssh bridge"
        } else {
            Bad "ssh typed" (Remote-Tail $rs2)
        }
        [IO.File]::WriteAllText("$W\whois", "kramers`n")

        $a0 = @(Conn-Args).Count
        Host-Tab "idle"
        if (Wait-Log "hosts: idle: no answer from idle on the tailnet" 1 20000) {
            Ok "no listener on the device: no answer, quickly"
        } else {
            Bad "no answer" (Tail-Log "hosts: idle")
        }
        [void](Wait-Until { @(Conn-Args).Count -gt $a0 } 15000)
        $ca = @(Conn-Args)
        $lastA = if ($ca.Count) { $ca[-1] } else { "" }
        if ($lastA -match 'bridge') {
            Bad "plain" "a bridge: $(Plain $lastA)"
        } elseif ($ca.Count -gt $a0) {
            Ok "a plain ssh tab as before, no bridge ($(Plain $lastA))"
        } else {
            Bad "plain" "no ssh ran"
        }
    }

    $rBeforeViaq = @(Remote-Sessions).Count
    Host-Tab "viaq"
    if (Wait-Log "remote viaq\.t\.ts\.net: connected over the tailnet") {
        Ok "a device behind the relay: connected over the tailnet"
    } else {
        Bad "relay" (Tail-Log "remote viaq")
    }
    [void](Wait-Until { @(Remote-Sessions).Count -gt $rBeforeViaq } 15000)
    $rv = Remote-Newest
    [void](Remote-Shows $rv ">")
    Send-Text "start /b `"`" `"$($script:RHome)\ticker.cmd`""
    Keys "{ENTER}"
    [void](Wait-Until { Test-Path -LiteralPath "$W\tick" } 10000)
    $rc = @(Remote-Sessions).Count
    [IO.File]::WriteAllText("$W\relay.mode", "down`n")
    if (Wait-Log "remote viaq\.t\.ts\.net: connection lost") {
        Ok "the drop is seen: connection lost"
    } else {
        Bad "lost" (Tail-Log "remote viaq")
    }
    Start-Sleep 1
    $t1 = (Read-Shared "$W\tick").Trim()
    Start-Sleep -Milliseconds 2200
    $t2 = (Read-Shared "$W\tick").Trim()
    if ($t1 -and $t2 -and $t1 -ne $t2) {
        Ok "the remote program keeps running during the drop"
    } else {
        Bad "running" "$t1 $t2"
    }
    Send-Text "type nul > `"$W\typed-during-drop`""
    Keys "{ENTER}"
    if (Wait-Log "remote viaq\.t\.ts\.net: a key was not sent" 1 8000) {
        Ok "the keys typed during the drop were dropped with a note"
    } else {
        Bad "note" (Tail-Log "remote viaq")
    }
    Shot "tsn-3-lost"
    [IO.File]::WriteAllText("$W\relay.mode", "fwd`n")
    if (Wait-Log "remote viaq\.t\.ts\.net: connected over the tailnet" 2 60000) {
        Ok "the tab reconnected by itself (back-off)"
    } else {
        Bad "reconnect" (Tail-Log "remote viaq")
    }
    Start-Sleep 1
    if (-not (Test-Path -LiteralPath "$W\typed-during-drop")) {
        Ok "a key typed during the drop never arrived"
    } else {
        Bad "replayed" "the file exists"
    }
    if ((Remote-Newest) -eq $rv -and @(Remote-Sessions).Count -eq $rc) {
        Ok "the same remote session again (no new one)"
    } else {
        Bad "same" "$(Remote-Newest) $(@(Remote-Sessions).Count) / $rv $rc"
    }
    Send-Text "set /a 6*7+3000"
    Keys "{ENTER}"
    if (Remote-Shows $rv "3042") {
        Ok "the same rows and input again after the reconnect"
    } else {
        Bad "rows" (Remote-Tail $rv)
    }

    [IO.File]::WriteAllText("$W\relay.mode", "freeze`n")
    if (Wait-Log "remote viaq\.t\.ts\.net: no answer for 45 s" 1 85000) {
        Ok "a silent connection is lost after 45 s without any frame"
    } else {
        Bad "silence" (Tail-Log "remote viaq")
    }
    Send-Text "type nul > `"$W\typed-while-silent`""
    Keys "{ENTER}"
    [IO.File]::WriteAllText("$W\relay.mode", "fwd`n")
    if (Wait-Log "remote viaq\.t\.ts\.net: connected over the tailnet" 3 80000) {
        Ok "and connected again once the relay forwards"
    } else {
        Bad "reconnect 2" (Tail-Log "remote viaq")
    }
    Start-Sleep 1
    if (-not (Test-Path -LiteralPath "$W\typed-while-silent") -and (Remote-Newest) -eq $rv) {
        Ok "nothing typed while lost arrived; the same session"
    } else {
        Bad "silent" "exists $(Test-Path -LiteralPath "$W\typed-while-silent"), newest $(Remote-Newest)"
    }
    Shot "tsn-4-after-silence"

    Stop-Gui
    $viaqSaved = @(Get-ChildItem -LiteralPath "$W\state\tabs" -Filter *.tsv -File -ErrorAction SilentlyContinue | ForEach-Object {
        Get-Content -LiteralPath $_.FullName -Encoding utf8 -ErrorAction SilentlyContinue | Where-Object {
            -not $_.StartsWith("#") -and $_ -match 'viaq\.t\.ts\.net' -and ($_ -split "`t")[10] -eq "127.0.0.7"
        }
    })
    if ($viaqSaved.Count -ge 1) {
        Ok "the tab set keeps the way: the tailnet address of viaq"
    } else {
        Bad "set" (Plain ((Last) -join ' / '))
    }
    $n2 = File-LogCount "remote lone\.t\.ts\.net: connected over the tailnet"
    $n3 = File-LogCount "remote viaq\.t\.ts\.net: connected over the tailnet"
    $rn = @(Remote-Sessions).Count
    Open-Gui 140 30 "" @() $W -Restore
    if (Wait-Log "remote viaq\.t\.ts\.net: connected over the tailnet" ($n3 + 1) 30000) {
        Ok "the window started again connected viaq over the tailnet by itself"
    } else {
        Bad "restart" (Tail-Log "remote")
    }
    if (Wait-Log "remote lone\.t\.ts\.net: connected over the tailnet" ($n2 + 1) 20000) {
        Ok "and lone, over the tailnet"
    } else {
        Bad "restart lone" (Tail-Log "remote lone")
    }
    Start-Sleep -Milliseconds 1500
    if (@(Remote-Sessions).Count -eq $rn) {
        Ok "the remote sessions were reattached, none started anew ($rn)"
    } else {
        Bad "reattach" "$rn -> $(@(Remote-Sessions).Count)"
    }
    if ((File-LogCount "has no session there any more") -gt 0) {
        Bad "gone" "a session was started again"
    }
    Stop-Gui
} catch {
    Script-Error $_
} finally {
    try { [void](Remote-Cli @("daemon", "--stop")) } catch {}
    Stop-All
    if ($S) { [void](Stop-TestSshd $S) }
    if ($ownJob -ne [IntPtr]::Zero) { [HaettyTestJob]::Close($ownJob) }
}
Total "tailnetrun"
exit (Get-HaettyFailed)

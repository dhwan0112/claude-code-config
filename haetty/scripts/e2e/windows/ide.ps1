param([Parameter(Mandatory = $true)][string]$Exe)
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$W = New-HaettyRun "ide" -NoDesktop
if (-not $W) { throw "ide.ps1: no run folder (lib.ps1 failed)" }
$W = (Get-Item -LiteralPath $W).FullName
New-Item -ItemType Directory -Force "$W\work" | Out-Null
$env:HAETTY_DUMP_FRAME = "$W\f.ppm"
$ps = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"

function Put([string]$Path, [string]$Text) { [IO.File]::WriteAllText($Path, $Text, (New-Object Text.UTF8Encoding $false)) }
function Text-Of([string]$Path) { try { [IO.File]::ReadAllText($Path) } catch [IO.IOException] { "" } }
function Shown([string]$Text) { "$Text".Replace($W, "<run>").Trim() -replace "`r?`n", " | " }
function Log-Lines {
    try {
        $f = [IO.File]::Open("$W\gui.log", "Open", "Read", "ReadWrite, Delete")
        try { @((New-Object IO.StreamReader $f, ([Text.Encoding]::UTF8)).ReadToEnd() -split "`r?`n") } finally { $f.Dispose() }
    } catch [IO.IOException] { @() }
}
function Editor-Lines { (@(Log-Lines | Where-Object { $_.Contains("editor ") }) | Select-Object -Last 4 | ForEach-Object { $_ -replace '^\S+ \S+ ', '' }) -join " | " }
function Stopped([string]$Why) { Bad "keys" $Why; Stop-All; Total "ide (Windows)" -Stopped; exit 2 }
function Send-Quiet([scriptblock]$Do) { try { & $Do } catch { Stopped "$_" } }
function K { $keys = $args; Send-Quiet { foreach ($c in $keys) { Quiet-Chord $script:Gui.Id $c } } }
function Type-In([string]$Text) { Send-Quiet { Quiet-Type $script:Gui.Id $Text } }
function Last-Enter { try { Quiet-Chord $script:Gui.Id "enter" } catch { if (-not $script:Gui.WaitForExit(5000)) { Stopped "$_" } } }
function Touch([string]$Name) { Put "$W\$Name" "" }
function Answer([int]$N) {
    for ($i = 0; $i -lt 60; $i++) { if (Test-Path -LiteralPath "$W\answer$N") { return (Text-Of "$W\answer$N").Trim() }; Start-Sleep -Milliseconds 100 }
    "none"
}
function Same([string]$A, [string]$B) {
    $x = [IO.File]::ReadAllBytes("$W\$A.ppm"); $y = [IO.File]::ReadAllBytes("$W\$B.ppm")
    $x.Length -eq $y.Length -and [Linq.Enumerable]::SequenceEqual([byte[]]$x, [byte[]]$y)
}
function Opened([string]$Name) {
    for ($i = 0; $i -lt 40; $i++) { Snap $Name 250; if ((Grey-Count $Name) -gt 0) { break } }
    Grey-Count $Name
}
function Closed([string]$Name) { for ($i = 0; $i -lt 40; $i++) { Snap $Name 250; if ((Grey-Count $Name) -eq 0) { break } } }
function Locks { @(Get-ChildItem -LiteralPath "$W\claude\ide" -Filter *.lock -ErrorAction SilentlyContinue) }

Put "$W\cfg\config" "ide-integration = true`nrestore-tabs = false`n"
Put "$W\work\a.txt" "one`nfixed`n"
@'
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Net.Sockets;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
public static class IdeClient {
    static readonly JavaScriptSerializer Json = new JavaScriptSerializer();
    static readonly RandomNumberGenerator Rng = RandomNumberGenerator.Create();
    static string work;
    static NetworkStream s;
    static byte[] Rand(int n) { byte[] b = new byte[n]; Rng.GetBytes(b); return b; }
    static void Log(string line) { File.AppendAllText(Path.Combine(work, "client.log"), line + "\n"); }
    static Dictionary<string, object> Obj(params object[] kv) {
        Dictionary<string, object> d = new Dictionary<string, object>();
        for (int i = 0; i + 1 < kv.Length; i += 2) d[(string)kv[i]] = kv[i + 1];
        return d;
    }
    static void Send(Dictionary<string, object> o) {
        byte[] p = Encoding.UTF8.GetBytes(Json.Serialize(o));
        byte[] m = Rand(4);
        MemoryStream f = new MemoryStream();
        f.WriteByte(0x81);
        if (p.Length < 126) f.WriteByte((byte)(0x80 | p.Length));
        else { f.WriteByte(0x80 | 126); f.WriteByte((byte)(p.Length >> 8)); f.WriteByte((byte)(p.Length & 0xFF)); }
        f.Write(m, 0, 4);
        for (int i = 0; i < p.Length; i++) f.WriteByte((byte)(p[i] ^ m[i % 4]));
        byte[] all = f.ToArray();
        s.Write(all, 0, all.Length);
    }
    static byte[] Exact(int n) {
        byte[] b = new byte[n];
        int got = 0;
        while (got < n) { int c = s.Read(b, got, n - got); if (c <= 0) throw new EndOfStreamException(); got += c; }
        return b;
    }
    static Dictionary<string, object> Recv() {
        byte[] h = Exact(2);
        long n = h[1] & 0x7F;
        if (n == 126) { byte[] e = Exact(2); n = (e[0] << 8) | e[1]; }
        else if (n == 127) { byte[] e = Exact(8); n = 0; foreach (byte x in e) n = (n << 8) | x; }
        return Json.Deserialize<Dictionary<string, object>>(Encoding.UTF8.GetString(Exact((int)n)));
    }
    static void Wait(string name) {
        for (int i = 0; i < 12000 && !File.Exists(Path.Combine(work, name)); i++) Thread.Sleep(50);
        if (!File.Exists(Path.Combine(work, name))) throw new TimeoutException("no " + name + " in 600 s");
    }
    static Dictionary<string, object> Call(int id, string tool, Dictionary<string, object> arguments) {
        return Obj("jsonrpc", "2.0", "id", id, "method", "tools/call", "params", Obj("name", tool, "arguments", arguments));
    }
    static void Run(string path, string port) {
        Dictionary<string, object> lockFile = Json.Deserialize<Dictionary<string, object>>(File.ReadAllText(Path.Combine(Environment.GetEnvironmentVariable("CLAUDE_CONFIG_DIR"), "ide", port + ".lock")));
        s = new TcpClient("127.0.0.1", int.Parse(port)).GetStream();
        string key = Convert.ToBase64String(Rand(16));
        byte[] req = Encoding.ASCII.GetBytes("GET / HTTP/1.1\r\nHost: 127.0.0.1:" + port + "\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: " + key + "\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: mcp\r\nX-Claude-Code-Ide-Authorization: " + lockFile["authToken"] + "\r\n\r\n");
        s.Write(req, 0, req.Length);
        StringBuilder head = new StringBuilder();
        while (!head.ToString().EndsWith("\r\n\r\n")) head.Append((char)Exact(1)[0]);
        Log(head.ToString().Split('\r')[0]);
        Send(Obj("jsonrpc", "2.0", "id", 0, "method", "initialize", "params", Obj("protocolVersion", "2025-11-25")));
        Log("initialize: " + ((Dictionary<string, object>)Recv()["result"])["protocolVersion"]);
        Send(Obj("jsonrpc", "2.0", "method", "notifications/initialized"));
        for (int step = 1; step <= 3; step++) {
            Wait("step" + step);
            string tab = "\u273b [Claude Code] " + Path.GetFileName(path) + " (step" + step + ") \u29c9";
            string text = File.ReadAllText(path).Replace("one", "two " + step);
            Send(Call(10 + step, "openDiff", Obj("old_file_path", path, "new_file_path", path, "new_file_contents", text, "tab_name", tab)));
            if (step == 3) {
                Wait("close");
                Send(Call(99, "close_tab", Obj("tab_name", tab)));
            }
            Dictionary<string, object> r = Recv();
            ArrayList content = (ArrayList)((Dictionary<string, object>)r["result"])["content"];
            string first = (string)((Dictionary<string, object>)content[0])["text"];
            string answer = Path.Combine(work, "answer" + step);
            File.WriteAllText(answer + ".new", r["id"] + " " + first + "\n");
            File.Move(answer + ".new", answer);
            Log("step " + step + ": " + first);
        }
        Thread.Sleep(600000);
    }
    public static int Main(string[] a) {
        work = Path.GetDirectoryName(Path.GetDirectoryName(Assembly.GetEntryAssembly().Location));
        string port = Environment.GetEnvironmentVariable("CLAUDE_CODE_SSE_PORT") ?? "";
        Console.Out.Write("fake claude: port " + port + "\r\n");
        Console.Out.Flush();
        File.WriteAllText(Path.Combine(work, "client.pid"), Process.GetCurrentProcess().Id.ToString());
        try { Run(Path.Combine(work, "work", "a.txt"), port); } catch (Exception e) { Log("error: " + e.GetType().Name + ": " + e.Message); return 1; }
        return 0;
    }
}
'@ | Set-Content -Path "$W\ide-client.cs" -Encoding utf8
Remove-Item -LiteralPath "$W\bin\claude.exe" -ErrorAction SilentlyContinue
$built = & $ps -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\ide-client.cs')) -ReferencedAssemblies System.Web.Extensions -OutputAssembly '$W\bin\claude.exe' -OutputType ConsoleApplication" 2>&1
if (-not (Test-Path -LiteralPath "$W\bin\claude.exe")) { throw "ide.ps1: the fake claude.exe was not built: $(Shown ($built -join "`n"))" }
$env:PATH = "$W\bin;$env:PATH"
Set-HaettyClaudeGuard

try {
Open-Gui 110 30 "" @() "$W\work"
[void]$script:Gui.Handle
[void](Wait-Until { @(Sessions).Count -ge 1 } 15000); Start-Sleep 2
$script:Shell = Get-Process -Id ([int](Sess pid)) -ErrorAction SilentlyContinue
if ($script:Shell) { [void]$script:Shell.Handle }
Type-In "claude"; K "enter"
if (Wait-Until { (Text-Of "$W\client.log") -match '(?m)^initialize: 2024-11-05$' } 30000) { Ok "claude through the proxy connected with the lock's token" }
else { Bad "connect" "client: $(Shown (Text-Of "$W\client.log")); log: $(Editor-Lines); proxy claude.exe: $(Test-Path -LiteralPath "$W\state\run\bin\claude.exe")" }
$locks = Locks
$port = if ($locks.Count -eq 1) { $locks[0].BaseName } else { "" }
$acl = if ($port) { Get-Acl -LiteralPath $locks[0].FullName } else { $null }
$rules = if ($acl) { @($acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])) } else { @() }
$mine = $rules.Count -eq 1 -and $rules[0].IdentityReference -eq [Security.Principal.WindowsIdentity]::GetCurrent().User -and "$($rules[0].AccessControlType)" -eq "Allow" -and $rules[0].FileSystemRights -eq [Security.AccessControl.FileSystemRights]::FullControl -and -not $rules[0].IsInherited
if ($port -match '^\d+$' -and $acl.AreAccessRulesProtected -and $mine) { Ok "lock file $port.lock (one access entry: this user's, full control, nothing inherited)" }
else { Bad "lock" "$($locks.Count) lock file(s), $($rules.Count) access entries, this user's alone with full control: $mine, inheritance off: $([bool]($acl -and $acl.AreAccessRulesProtected))" }
$g0 = Grid; Snap before
Write-Host "INFO the frame before a proposal: $(Grey-Count before) non-grey px"
Touch step1; $n = Opened proposal
if ($n -gt 0) { Ok "a proposal opened the overlay by itself ($n diff px)" } else { Bad "open" "$n" }
if ((Grid) -eq $g0) { Ok "the grid unchanged ($g0)" } else { Bad "grid" (Grid) }
$a = Answer 1; if ($a -ne "none") { Bad "no answer before a key" $a }
K "a"
$a = Answer 1; if ($a -eq "11 FILE_SAVED") { Ok "a: FILE_SAVED" } else { Bad "a" $a }
Snap after1; if (Same before after1) { Ok "the overlay closed: the frame before it" } else { Bad "closed after a" "frames differ" }
$t = Text-Of "$W\work\a.txt"; if ($t -ceq "one`nfixed`n") { Ok "haetty did not write the file" } else { Bad "file" ($t -replace "`r", '\r' -replace "`n", '\n') }
Touch step2; $n = Opened proposal2
if ($n -gt 0) { Ok "the next proposal opened" } else { Bad "open 2" "$n" }
K "d"
$a = Answer 2; if ($a -eq "12 DIFF_REJECTED") { Ok "d: DIFF_REJECTED" } else { Bad "d" $a }
Closed after2
Touch step3; $n = Opened proposal3
if ($n -gt 0) { Ok "the third proposal opened" } else { Bad "open 3" "$n" }
K "esc"; Snap esc 1500
if (Same before esc) { Ok "Esc: closed, and it does not open again" } else { Bad "esc" "frames differ" }
$a = Answer 3; if ($a -eq "none") { Ok "Esc: no answer" } else { Bad "esc answer" $a }
Touch close
$a = Answer 3; if ($a -eq "99 TAB_CLOSED") { Ok "Claude Code's close_tab: TAB_CLOSED" } else { Bad "close_tab" $a }
$client = Get-Process -Id ([int]"0$((Text-Of "$W\client.pid").Trim())") -ErrorAction SilentlyContinue
if ($client -and $client.Path -ieq "$W\bin\claude.exe") { Stop-Process -Id $client.Id -Force -ErrorAction SilentlyContinue; [void]$client.WaitForExit(5000) }
Start-Sleep -Milliseconds 500
Type-In "exit"; Last-Enter
if (Wait-Until { @(Get-ChildItem -LiteralPath "$W\claude\ide" -ErrorAction SilentlyContinue).Count -eq 0 } 10000) { Ok "the tab closed: no lock file" } else { Bad "lock gone" "$(@(Locks).Count) lock file(s) left" }
Stop-Gui
$leak = Log-Has @("two 1", "two 2", "fixed")
if ($leak) { Bad "logs" "file text in a log: $leak" } else { Ok "no file text in the logs" }
} catch { Script-Error $_ } finally {
    Stop-All
    if ($script:Shell -and -not $script:Shell.HasExited) { Stop-Process -Id $script:Shell.Id -Force -ErrorAction SilentlyContinue }
}
Total "ide (Windows)"
exit (Get-HaettyFailed)

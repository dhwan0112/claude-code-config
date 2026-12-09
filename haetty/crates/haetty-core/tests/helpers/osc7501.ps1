<#
  Windows counterpart of probe.py's `status`, run by Windows PowerShell 5.1 in a ConPTY: reads the console raw (with
  ENABLE_VIRTUAL_TERMINAL_INPUT), sends OSC 7501's probe and DA1 (as Claude Code does) with WriteFile and
  ENABLE_VIRTUAL_TERMINAL_PROCESSING, prints the whole reply as STATUS=REPLY, then reports state=blocked
  (kind=permission, ended by BEL), state=working (ST), state=done (BEL) and state=clear (ST), and prints DONE.
#>
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class HaettyStatusProbe {
    [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
    [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
    [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
    [DllImport("kernel32.dll")] static extern bool WriteFile(IntPtr h, byte[] b, uint n, out uint w, IntPtr o);
    [DllImport("kernel32.dll")] static extern bool ReadFile(IntPtr h, byte[] b, uint n, out uint r, IntPtr o);
    static readonly List<byte> got = new List<byte>();
    public static void Start() {
        IntPtr i = GetStdHandle(-10), o = GetStdHandle(-11);
        uint m;
        GetConsoleMode(i, out m);
        SetConsoleMode(i, (m & ~7u) | 0x200u);
        GetConsoleMode(o, out m);
        SetConsoleMode(o, m | 5u);
        Thread t = new Thread(() => {
            byte[] b = new byte[512];
            uint r;
            while (ReadFile(i, b, 512, out r, IntPtr.Zero) && r > 0) {
                lock (got) { for (int k = 0; k < r; k++) got.Add(b[k]); }
            }
        });
        t.IsBackground = true;
        t.Start();
    }
    public static void Write(string s) {
        byte[] b = Encoding.UTF8.GetBytes(s);
        uint w;
        WriteFile(GetStdHandle(-11), b, (uint)b.Length, out w, IntPtr.Zero);
    }
    public static string Reply(int ms) {
        DateTime end = DateTime.UtcNow.AddMilliseconds(ms);
        while (DateTime.UtcNow < end) {
            lock (got) { if (got.Count > 0 && got[got.Count - 1] == (byte)'c') break; }
            Thread.Sleep(20);
        }
        StringBuilder s = new StringBuilder();
        lock (got) {
            foreach (byte c in got) {
                if (c == 0x1b) s.Append("\\e");
                else if (c == 0x07) s.Append("\\a");
                else if (c >= 0x20 && c < 0x7f) s.Append((char)c);
                else s.AppendFormat("\\x{0:x2}", c);
            }
        }
        return s.ToString();
    }
}
'@
$e = [char]27
$bel = [char]7
$st = "$e\"
[HaettyStatusProbe]::Start()
[HaettyStatusProbe]::Write("$e]7501;?$st$e[c")
[HaettyStatusProbe]::Write("STATUS=$([HaettyStatusProbe]::Reply(5000))`r`n")
[HaettyStatusProbe]::Write("$e]7501;state=blocked:kind=permission:msg=dHJ1c3QgdGhpcyBmb2xkZXI=$bel")
[HaettyStatusProbe]::Write("$e]7501;state=working:app=x$st")
[HaettyStatusProbe]::Write("$e]7501;state=done$bel")
[HaettyStatusProbe]::Write("$e]7501;state=clear$st")
[HaettyStatusProbe]::Write("DONE`r`n")

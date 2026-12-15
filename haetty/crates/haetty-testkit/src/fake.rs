use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

pub fn powershell() -> PathBuf {
    let root =
        std::env::var_os("SystemRoot").filter(|v| !v.is_empty()).map_or_else(|| r"C:\Windows".into(), PathBuf::from);
    root.join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
}

pub fn git_bash() -> Option<PathBuf> {
    let base = std::env::var_os("HAETTY_REAL_PROGRAMFILES")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("ProgramFiles"))
        .filter(|v| !v.is_empty())
        .map_or_else(|| r"C:\Program Files".into(), PathBuf::from);
    let bash = base.join(r"Git\bin\bash.exe");
    bash.is_file().then_some(bash)
}

pub fn write_script(path: &Path, text: &str) {
    let mut bytes = b"\xEF\xBB\xBF".to_vec();
    bytes.extend_from_slice(text.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes());
    std::fs::write(crate::check(path), bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}

const NAMED_CS: &str = r#"using System;
using System.Diagnostics;
using System.IO;
public static class FakeNamed {
    public static int Main(string[] a) {
        string self = System.Reflection.Assembly.GetEntryAssembly().Location;
        string line = Environment.CommandLine;
        int i = 0;
        if (line.StartsWith("\"")) {
            i = line.IndexOf('"', 1);
            i = i < 0 ? line.Length : i + 1;
        } else {
            while (i < line.Length && line[i] != ' ' && line[i] != '\t') i++;
        }
        string rest = line.Substring(i).TrimStart(' ', '\t');
        string ps = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), @"WindowsPowerShell\v1.0\powershell.exe");
        ProcessStartInfo p = new ProcessStartInfo(ps, "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"" + self + ".fake.ps1\" " + rest);
        p.UseShellExecute = false;
        Process c = Process.Start(p);
        c.WaitForExit();
        return c.ExitCode;
    }
}
"#;

const MARK: &str = "\n--haetty-fake-text--\n";

const PRINT_CS: &str = r#"using System;
using System.IO;
public static class FakePrint {
    public static int Main(string[] a) {
        byte[] b = File.ReadAllBytes(System.Reflection.Assembly.GetEntryAssembly().Location);
        byte[] m = System.Text.Encoding.ASCII.GetBytes("\n--haetty-fake-text--\n");
        for (int i = b.Length - m.Length; i >= 0; i--) {
            bool hit = true;
            for (int j = 0; j < m.Length && hit; j++) hit = b[i + j] == m[j];
            if (hit) {
                Stream o = Console.OpenStandardOutput();
                o.Write(b, i + m.Length, b.Length - i - m.Length);
                o.Flush();
                return 0;
            }
        }
        return 3;
    }
}
"#;

const FAIL_CS: &str = r#"using System;
using System.IO;
public static class FakeFail {
    public static int Main(string[] a) {
        byte[] b = File.ReadAllBytes(System.Reflection.Assembly.GetEntryAssembly().Location);
        byte[] m = System.Text.Encoding.ASCII.GetBytes("\n--haetty-fake-text--\n");
        for (int i = b.Length - m.Length; i >= 0; i--) {
            bool hit = true;
            for (int j = 0; j < m.Length && hit; j++) hit = b[i + j] == m[j];
            if (hit) {
                Stream o = Console.OpenStandardError();
                o.Write(b, i + m.Length, b.Length - i - m.Length);
                o.Flush();
                return 1;
            }
        }
        return 3;
    }
}
"#;

const RECORDING_CS: &str = r#"using System;
using System.IO;
using System.Text;
public static class FakeRecording {
    public static int Main(string[] a) {
        string self = System.Reflection.Assembly.GetEntryAssembly().Location;
        StringBuilder b = new StringBuilder(Environment.CurrentDirectory);
        foreach (string x in a) b.Append('\0').Append(x);
        File.WriteAllText(self + ".tmp", b.ToString(), new UTF8Encoding(false));
        File.Move(self + ".tmp", self + ".started");
        string stay = Environment.GetEnvironmentVariable("HAETTY_FAKE_STAY_MS");
        if (!String.IsNullOrEmpty(stay)) {
            System.Threading.Thread.Sleep(Int32.Parse(stay));
            File.WriteAllText(self + ".ended", "x");
        }
        return 0;
    }
}
"#;

const ARGS_CS: &str = r#"using System;
using System.IO;
using System.Text;
public static class FakeArgs {
    public static int Main(string[] a) {
        string self = System.Reflection.Assembly.GetEntryAssembly().Location;
        File.WriteAllText(self + ".args", string.Join("\n", a) + "\n", new UTF8Encoding(false));
        return 0;
    }
}
"#;

const ASKING_CS: &str = r#"using System;
using System.Diagnostics;
using System.IO;
using System.IO.Pipes;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class FakeAsking {
    [DllImport("msvcrt.dll", CharSet = CharSet.Unicode, CallingConvention = CallingConvention.Cdecl)] static extern int _cputws(string s);
    [DllImport("msvcrt.dll", CallingConvention = CallingConvention.Cdecl)] static extern int _getch();
    [DllImport("msvcrt.dll", CallingConvention = CallingConvention.Cdecl)] static extern int _kbhit();
    [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
    [DllImport("kernel32.dll")] static extern uint GetFileType(IntPtr h);
    [DllImport("kernel32.dll")] static extern uint GetConsoleProcessList(uint[] list, uint count);
    [DllImport("kernel32.dll")] static extern IntPtr GetConsoleWindow();
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateFileW(string name, uint access, uint share, IntPtr security, uint disposition, uint flags, IntPtr template);
    [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint mode);
    [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint mode);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    static string Arg(string[] a, string name, string otherwise) {
        for (int i = 0; i + 1 < a.Length; i++) if (a[i] == name) return a[i + 1];
        return otherwise;
    }
    static void Say(Stream to, string text) {
        byte[] b = Encoding.UTF8.GetBytes(text);
        to.Write(b, 0, b.Length);
        to.Flush();
    }
    static void Copy(Stream from, Stream to) {
        byte[] b = new byte[65536];
        try {
            int n;
            while ((n = from.Read(b, 0, b.Length)) > 0) { to.Write(b, 0, n); to.Flush(); }
        } catch (IOException) { } catch (ObjectDisposedException) { }
    }
    public static int Main(string[] a) {
        string self = System.Reflection.Assembly.GetEntryAssembly().Location;
        Stream input = Console.OpenStandardInput(), output = Console.OpenStandardOutput(), error = Console.OpenStandardError();
        uint[] on = new uint[64];
        uint count = GetConsoleProcessList(on, 64);
        StringBuilder found = new StringBuilder("std=" + GetFileType(GetStdHandle(-10)) + "," + GetFileType(GetStdHandle(-11)) + "," + GetFileType(GetStdHandle(-12)) + " console=");
        for (int i = 0; i < count && i < 64; i++) found.Append(i == 0 ? "" : ",").Append(on[i]);
        IntPtr w = GetConsoleWindow();
        found.Append(" window=" + (w == IntPtr.Zero ? "none" : IsWindowVisible(w) ? "visible" : "hidden"));
        string mine = self + "." + Process.GetCurrentProcess().Id;
        try {
            File.WriteAllText(mine + ".tmp", found.ToString(), new UTF8Encoding(false));
            File.Delete(mine + ".found");
            File.Move(mine + ".tmp", mine + ".found");
        } catch (IOException) { } catch (UnauthorizedAccessException) { }
        IntPtr keys = CreateFileW("CONIN$", 0xC0000000, 3, IntPtr.Zero, 3, 0, IntPtr.Zero);
        uint mode;
        if (keys != new IntPtr(-1) && GetConsoleMode(keys, out mode)) SetConsoleMode(keys, mode & ~7u);
        string before = Arg(a, "--before", "");
        if (before.Length > 0) _cputws(before.Replace("\\n", "\n"));
        string secret = Arg(a, "--secret", "");
        int tries = Int32.Parse(Arg(a, "--tries", "3"));
        int slow = Int32.Parse(Arg(a, "--slow", "0"));
        bool right = tries == 0;
        for (int t = 1; t <= tries && !right; t++) {
            while (_kbhit() != 0) _getch();
            string question = Arg(a, "--prompt", "Enter passphrase for key 'k': ").Replace("{n}", t.ToString());
            if (slow == 0) _cputws(question);
            else foreach (char c in question) { _cputws(c.ToString()); Thread.Sleep(slow); }
            StringBuilder got = new StringBuilder();
            while (true) {
                int ch = _getch();
                if (ch == '\r') { if (_kbhit() != 0) _getch(); break; }
                if (ch == '\n') break;
                if (ch == '\b') { if (got.Length > 0) got.Length--; continue; }
                if (ch == 3) { Say(error, "\r\n"); return 255; }
                got.Append((char)ch);
            }
            _cputws("\n");
            right = got.ToString() == secret;
        }
        if (!right) {
            Say(error, "me@fake: Permission denied (publickey,password).\r\n");
            return 255;
        }
        string after = Arg(a, "--after", "");
        if (after.Length > 0) _cputws(after.Replace("\\n", "\n"));
        string pipe = Arg(a, "--pipe", "");
        if (pipe.Length == 0) { Say(output, "LOGGED-IN\n"); Copy(input, output); return 0; }
        NamedPipeClientStream p = new NamedPipeClientStream(".", pipe, PipeDirection.InOut, PipeOptions.Asynchronous);
        p.Connect(10000);
        Thread up = new Thread(delegate() { Copy(input, p); p.Dispose(); });
        up.IsBackground = true;
        up.Start();
        Copy(p, output);
        return 0;
    }
}
"#;

fn compiled(name: &str, source: &str) -> Vec<u8> {
    static BUILT: Mutex<Option<HashMap<String, Vec<u8>>>> = Mutex::new(None);
    let mut built = BUILT.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(b) = built.get_or_insert_with(HashMap::new).get(name) {
        return b.clone();
    }
    let dir = crate::root().join(format!("fake-{name}"));
    std::fs::create_dir_all(crate::check(&dir)).unwrap();
    let (cs, exe) = (dir.join(format!("{name}.cs")), dir.join(format!("{name}.exe")));
    std::fs::write(crate::check(&cs), source).unwrap();
    let q = |p: &Path| p.display().to_string().replace('\'', "''");
    let mut compile = Command::new(powershell());
    compile
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!(
            "Add-Type -TypeDefinition ([IO.File]::ReadAllText('{}')) -OutputAssembly '{}' -OutputType ConsoleApplication",
            q(&cs),
            q(crate::check(&exe))
        ))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = crate::platform::starting(|| compile.spawn()).and_then(|c| c.wait_with_output()).expect("powershell.exe");
    let bytes = std::fs::read(&exe).unwrap_or_else(|e| {
        panic!(
            "the fake program {name} was not built ({e}): {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    built.get_or_insert_with(HashMap::new).insert(name.to_string(), bytes.clone());
    bytes
}

pub fn named(exe: &Path, script: &str) {
    let dir = exe.parent().expect("a fake program's folder");
    std::fs::create_dir_all(crate::check(dir)).unwrap();
    std::fs::write(crate::check(exe), compiled("named", NAMED_CS)).unwrap_or_else(|e| panic!("{}: {e}", exe.display()));
    write_script(&PathBuf::from(format!("{}.fake.ps1", exe.display())), script);
}

pub fn recording(exe: &Path) {
    let dir = exe.parent().expect("a fake program's folder");
    std::fs::create_dir_all(crate::check(dir)).unwrap();
    std::fs::write(crate::check(exe), compiled("recording", RECORDING_CS))
        .unwrap_or_else(|e| panic!("{}: {e}", exe.display()));
}

pub const STAY_MS: &str = "HAETTY_FAKE_STAY_MS";

pub fn started(exe: &Path) -> Option<(String, Vec<String>)> {
    let text = std::fs::read_to_string(format!("{}.started", exe.display())).ok()?;
    let mut parts = text.split('\0').map(str::to_string);
    let cwd = parts.next()?;
    Some((cwd, parts.collect()))
}

pub fn args_recording(exe: &Path) -> PathBuf {
    let dir = exe.parent().expect("a fake program's folder");
    std::fs::create_dir_all(crate::check(dir)).unwrap();
    std::fs::write(crate::check(exe), compiled("args", ARGS_CS)).unwrap_or_else(|e| panic!("{}: {e}", exe.display()));
    PathBuf::from(format!("{}.args", exe.display()))
}

pub fn asking(exe: &Path) {
    let dir = exe.parent().expect("a fake program's folder");
    std::fs::create_dir_all(crate::check(dir)).unwrap();
    std::fs::write(crate::check(exe), compiled("asking", ASKING_CS))
        .unwrap_or_else(|e| panic!("{}: {e}", exe.display()));
}

pub fn asking_found(exe: &Path, pid: u32) -> Option<String> {
    std::fs::read_to_string(format!("{}.{pid}.found", exe.display())).ok()
}

pub fn printing_exe(text: &str) -> Vec<u8> {
    let mut v = compiled("print", PRINT_CS);
    v.extend_from_slice(MARK.as_bytes());
    v.extend_from_slice(text.as_bytes());
    v
}

pub fn failing_exe(text: &str) -> Vec<u8> {
    let mut v = compiled("fail", FAIL_CS);
    v.extend_from_slice(MARK.as_bytes());
    v.extend_from_slice(text.as_bytes());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_program_runs_its_script_a_printing_one_prints_and_a_failing_one_fails() {
        let d = crate::run_dir("fake-self-test");
        let exe = d.join(r"bin\claude.exe");
        let out = d.join("args.txt");
        named(&exe, &format!("$args | Set-Content -LiteralPath '{}' -Encoding UTF8\nexit 7\n", out.display()));
        let args = ["--settings", r"C:\a b\x.json", "-p", "--", "한글", "a\"b"];
        let st = Command::new(&exe).args(args).status().unwrap();
        assert_eq!(st.code(), Some(7));
        let got = std::fs::read_to_string(&out).unwrap();
        assert_eq!(got.trim_start_matches('\u{feff}').lines().collect::<Vec<_>>(), args);
        for (name, text) in [("haetty.exe", "haetty 0.4.0 (commit 0123456789ab)\n"), (".haetty.exe.check", "other")] {
            let p = d.join(name);
            std::fs::write(&p, printing_exe(text)).unwrap();
            let o = Command::new(&p).arg("--version").output().unwrap();
            assert!(o.status.success(), "{name}: {o:?}");
            assert_eq!(String::from_utf8_lossy(&o.stdout), text, "{name}");
        }
        let p = d.join("tailscale.exe");
        std::fs::write(&p, failing_exe("failed to connect\n")).unwrap();
        let o = Command::new(&p).args(["status", "--json"]).output().unwrap();
        assert_eq!((o.status.code(), o.stdout.as_slice()), (Some(1), &b""[..]), "{o:?}");
        assert_eq!(String::from_utf8_lossy(&o.stderr), "failed to connect\n");
        crate::remove_dir_all(&d);
    }
}

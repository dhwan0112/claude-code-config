pub const TARGET: &str = "x86_64-windows";
pub const MIN_BUILD: u32 = 17763;
pub const ROOT_SHOWN: &str = "%LOCALAPPDATA%\\Programs\\haetty";

const UTF8: &str = "try { [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) } catch { }\n";
const HEAD: &str = "$ErrorActionPreference = 'Stop'\n$ProgressPreference = 'SilentlyContinue'\n";
const ROOT: &str = "if (-not $env:LOCALAPPDATA) { exit 3 }\n$root = Join-Path $env:LOCALAPPDATA 'Programs\\haetty'\n";

fn script(step: &str, body: &str) -> String {
    format!("$haettyStep = '{step}'\n{UTF8}{HEAD}{ROOT}{body}")
}

pub fn command(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    format!("powershell -NoProfile -NonInteractive -EncodedCommand {}", haetty_cc::ide::base64(&bytes))
}

fn list(words: &[String]) -> String {
    words.iter().map(|w| format!("'{w}'")).collect::<Vec<_>>().join(", ")
}

pub fn probe() -> String {
    format!(
        "$haettyStep = 'probe'\n{UTF8}{HEAD}$v = [Environment]::OSVersion\n\"os=\" + $v.Platform\n\"build=\" + $v.Version.Build\n\"arch=\" + $env:PROCESSOR_ARCHITECTURE\n\"localappdata=\" + [int][bool]$env:LOCALAPPDATA\n$c = $null\nif ($env:LOCALAPPDATA) {{ $c = Get-Item -LiteralPath (Join-Path $env:LOCALAPPDATA 'Programs\\haetty\\current') -Force -ErrorAction SilentlyContinue }}\nif (-not $c) {{ \"current=none\" }} elseif ($c.LinkType -eq 'Junction') {{ \"current=junction \" + (Split-Path -Leaf ([string]($c.Target | Select-Object -First 1))) }} else {{ \"current=folder\" }}\n$id = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()\n\"elevated=\" + [int]$id.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)\n"
    )
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Current {
    None,
    Junction(String),
    Folder,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Probe {
    pub windows: bool,
    pub build: Option<u32>,
    pub arch: String,
    pub localappdata: bool,
    pub current: Current,
    pub elevated: bool,
}

pub fn parse_probe(out: &str) -> Probe {
    let mut p = Probe {
        windows: false,
        build: None,
        arch: String::new(),
        localappdata: false,
        current: Current::None,
        elevated: false,
    };
    for line in out.lines().map(str::trim) {
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        match k {
            "os" => p.windows = v == "Win32NT",
            "build" => p.build = v.parse().ok(),
            "arch" => p.arch = v.to_string(),
            "localappdata" => p.localappdata = v == "1",
            "current" => {
                p.current = match v.split_once(' ') {
                    Some(("junction", target)) => Current::Junction(target.trim().to_string()),
                    _ if v == "folder" => Current::Folder,
                    _ => Current::None,
                }
            }
            "elevated" => p.elevated = v == "1",
            _ => {}
        }
    }
    p
}

pub fn refusal(host: &str, p: &Probe) -> Option<String> {
    if !p.windows {
        return Some(format!("{host}: the probe did not answer as Windows: nothing is installed"));
    }
    if p.arch != "AMD64" {
        let arch = if p.arch.is_empty() { "an unknown architecture" } else { p.arch.as_str() };
        return Some(format!("{host}: Windows on {arch}: only x86_64 (AMD64) is installed"));
    }
    match p.build {
        Some(b) if b >= MIN_BUILD => {}
        Some(b) => {
            return Some(format!(
                "{host}: Windows build {b}: haetty needs build {MIN_BUILD} (Windows 10 1809) or later: nothing is installed"
            ))
        }
        None => return Some(format!("{host}: the Windows build was not read: nothing is installed")),
    }
    if !p.localappdata {
        return Some(format!("{host}: LOCALAPPDATA is not set in its ssh session: nothing is installed"));
    }
    None
}

pub fn looks_like_windows(out: &str, err: &str) -> bool {
    let all = format!("{out}\n{err}");
    [
        "is not recognized as an internal or external command",
        "is not recognized as the name of a cmdlet",
        "is not recognized as a name of a cmdlet",
        "CommandNotFoundException",
        "is not a valid statement separator",
        "InvalidEndOfLine",
    ]
    .iter()
    .any(|s| all.contains(s))
}

pub fn shell_maybe(host: &str) -> String {
    format!(
        "if {host} is Windows with its own OpenSSH, set ssh-host.{host}.shell = cmd (or powershell) in the config file"
    )
}

pub fn shell_hint(host: &str) -> String {
    format!(
        "{host}: this looks like Windows' OpenSSH: set ssh-host.{host}.shell = cmd (or powershell) in the config file: nothing is installed"
    )
}

const MOVE: &str = "function Retry-Haetty([scriptblock]$act) {\n  $t = [Diagnostics.Stopwatch]::StartNew()\n  while ($true) {\n    try { & $act; return }\n    catch {\n      $e = $_.Exception\n      while ($e.InnerException) { $e = $e.InnerException }\n      if (($e -is [UnauthorizedAccessException] -or $e -is [IO.IOException]) -and $t.ElapsedMilliseconds -lt 2000) { Start-Sleep -Milliseconds 100 } else { throw }\n    }\n  }\n}\nfunction Move-Haetty($from, $to) { Retry-Haetty { [IO.Directory]::Move($from, $to) } }\n";

const STALE: &str = "Get-ChildItem -LiteralPath $root -Filter 'current.new.*' -Force -ErrorAction SilentlyContinue | ForEach-Object {\n  $id = 0\n  if ([int]::TryParse($_.Name.Substring(12), [ref]$id) -and -not (Get-Process -Id $id -ErrorAction SilentlyContinue)) {\n    try { [IO.Directory]::Delete($_.FullName) } catch { }\n  }\n}\n";

fn partial(name: &str) -> String {
    format!("$p = Join-Path $root '.{name}.partial'\n")
}

const CLEAR: &str = "if (Test-Path -LiteralPath $p) { Get-ChildItem -LiteralPath $p -Force | ForEach-Object { $_.Attributes = 'Normal' }; Remove-Item -LiteralPath $p -Recurse -Force }\n";

pub fn exists(name: &str) -> String {
    script(
        "exists",
        &format!("if (Test-Path -LiteralPath (Join-Path $root '{name}') -PathType Container) {{ exit 0 }} else {{ exit 1 }}\n"),
    )
}

pub fn prepare(name: &str) -> String {
    script(
        "prepare",
        &format!(
            "{}New-Item -ItemType Directory -Force -Path $root | Out-Null\n{CLEAR}New-Item -ItemType Directory -Path $p | Out-Null\n",
            partial(name)
        ),
    )
}

pub fn put(name: &str, file: &str) -> String {
    script(
        "put",
        &format!(
            "{}$f = Join-Path $p '{file}'\n$i = [Console]::OpenStandardInput()\n$o = [IO.File]::Create($f)\ntry {{ $i.CopyTo($o) }} finally {{ $o.Close() }}\n",
            partial(name)
        ),
    )
}

pub fn sums(name: &str, files: &[String]) -> String {
    script(
        "sums",
        &format!(
            "{}foreach ($n in @({})) {{ (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $p $n)).Hash.ToLowerInvariant() + '  ' + $n }}\n",
            partial(name),
            list(files)
        ),
    )
}

pub fn finish(name: &str, files: &[String]) -> String {
    let mut all = files.to_vec();
    all.push("INSTALLED".into());
    script(
        "finish",
        &format!(
            "{MOVE}{}$d = Join-Path $root '{name}'\nforeach ($n in @({})) {{ (Get-Item -LiteralPath (Join-Path $p $n)).IsReadOnly = $true }}\nif (Test-Path -LiteralPath $d) {{ exit 4 }}\nMove-Haetty $p $d\n",
            partial(name),
            list(&all)
        ),
    )
}

pub fn discard(name: &str) -> String {
    script("discard", &format!("{}{CLEAR}", partial(name)))
}

pub fn link(name: &str, activate: bool) -> String {
    let head = format!(
        "{STALE}$l = Join-Path $root 'current'\n$d = Join-Path $root '{name}'\n$c = Get-Item -LiteralPath $l -Force -ErrorAction SilentlyContinue\nif (-not $c) {{ New-Item -ItemType Junction -Path $l -Target $d | Out-Null; 'set'; exit 0 }}\n"
    );
    let tail = if activate {
        format!("{MOVE}if ($c.LinkType -ne 'Junction') {{ 'notfile'; exit 0 }}\n$old = [string]($c.Target | Select-Object -First 1)\n$n = Join-Path $root ('current.new.' + $PID)\nNew-Item -ItemType Junction -Path $n -Target $d | Out-Null\ntry {{ Retry-Haetty {{ [IO.Directory]::Delete($l) }} }} catch {{ try {{ Retry-Haetty {{ [IO.Directory]::Delete($n) }} }} catch {{ }}; throw }}\ntry {{ Move-Haetty $n $l }}\ncatch {{\n  $first = $_\n  try {{ if (-not (Test-Path -LiteralPath $l)) {{ Retry-Haetty {{ New-Item -ItemType Junction -Path $l -Target $old | Out-Null }} }} }} catch {{ }}\n  try {{ if (Test-Path -LiteralPath $n) {{ Retry-Haetty {{ [IO.Directory]::Delete($n) }} }} }} catch {{ }}\n  throw $first\n}}\n'set'\n")
    } else {
        "'kept'\n".to_string()
    };
    script("link", &format!("{head}{tail}"))
}

pub fn plan_text(host: &str, name: &str, files: &str, size: u64, p: &Probe, activate: bool) -> String {
    let build = p.build.map_or(String::new(), |b| format!(", build {b}"));
    let link = if activate {
        format!("{ROOT_SHOWN}\\current will point there (--activate): the Start menu's haetty on {host} starts this version")
    } else {
        format!("{ROOT_SHOWN}\\current is set only if none is there yet (--activate moves it)")
    };
    let elevated = if p.elevated {
        format!("\n  {host}: this account is an administrator: a daemon started over ssh runs elevated, and a window on {host} may not reach it while it runs.")
    } else {
        String::new()
    };
    format!(
        "haetty remote install {host}\n  host:    {host} (Windows x86_64{build})\n  release: {name} (this haetty's own, signature checked here)\n  copies:  {files} ({size} bytes, sha256 checked on {host})\n  into:    {ROOT_SHOWN}\\{name}\\\n  link:    {link}\n  No elevation; no daemon on {host} is stopped; PATH, the Start menu and the registry are not touched.\n  A daemon that a remote tab starts over ssh has no Windows credentials there: no Credential Manager, no network shares.{elevated}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const CMD_LINE_MAX: usize = 8191;

    fn unbase64(s: &str) -> Vec<u8> {
        const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = Vec::new();
        let (mut acc, mut bits) = (0u32, 0);
        for c in s.bytes().take_while(|c| *c != b'=') {
            let v = A.iter().position(|a| *a == c).expect("a base64 letter") as u32;
            acc = acc << 6 | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((acc >> bits) as u8);
                acc &= (1 << bits) - 1;
            }
        }
        out
    }

    fn decoded(cmd: &str) -> String {
        let b64 = cmd.strip_prefix("powershell -NoProfile -NonInteractive -EncodedCommand ").expect("the prefix");
        let units: Vec<u16> = unbase64(b64).chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16(&units).expect("UTF-16")
    }

    fn files() -> Vec<String> {
        ["haetty.exe", "haetty-headless.exe", "LICENSE", "THIRD-PARTY-NOTICES.md"].map(String::from).to_vec()
    }

    fn every(n: &str) -> Vec<(&'static str, String)> {
        vec![
            ("probe", probe()),
            ("exists", exists(n)),
            ("prepare", prepare(n)),
            ("put", put(n, "haetty.exe")),
            ("sums", sums(n, &files())),
            ("finish", finish(n, &files())),
            ("discard", discard(n)),
            ("link", link(n, false)),
            ("link", link(n, true)),
        ]
    }

    #[test]
    fn every_step_survives_the_encoding_and_carries_its_marker() {
        for (step, s) in every("0.8.0-1a2b3c4d5e6f") {
            let c = command(&s);
            assert_eq!(decoded(&c), s, "{step}");
            assert!(s.starts_with(&format!("$haettyStep = '{step}'\n")), "{s}");
            assert!(c.len() < CMD_LINE_MAX, "{step}: {} characters", c.len());
            assert!(c.bytes().all(|b| b.is_ascii_alphanumeric() || b" -+/=".contains(&b)), "{c}");
        }
    }

    #[test]
    fn every_script_sends_utf_8_before_anything_else_whatever_the_console_s_code_page() {
        for (step, s) in every("0.8.0-1a2b3c4d5e6f") {
            let second = s.lines().nth(1).unwrap_or("");
            assert_eq!(
                second, "try { [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) } catch { }",
                "{step}"
            );
            assert!(s.find(second).unwrap() < s.find("$ErrorActionPreference").unwrap(), "{step}");
        }
    }

    #[test]
    fn the_scripts_touch_only_haetty_s_folder_and_start_or_register_nothing() {
        for (step, s) in every("0.8.0-1a2b3c4d5e6f") {
            for bad in [
                "Start-Process",
                "schtasks",
                "Register-ScheduledTask",
                "reg ",
                "Set-ItemProperty",
                "New-ItemProperty",
                "HKCU",
                "HKLM",
                "RunAs",
                "Stop-Process",
                "taskkill",
                "Start-Service",
                "[Environment]::SetEnvironmentVariable",
                "Invoke-WebRequest",
                "Invoke-Expression",
            ] {
                assert!(!s.contains(bad), "{step} contains {bad}");
            }
            if step != "probe" {
                assert!(s.contains("$root = Join-Path $env:LOCALAPPDATA 'Programs\\haetty'"), "{step}");
                assert!(s.contains("if (-not $env:LOCALAPPDATA) { exit 3 }"), "{step}");
            }
        }
    }

    #[test]
    fn the_copy_writes_into_the_partial_folder_and_the_finish_renames_only_when_free() {
        let n = "0.8.0-1a2b3c4d5e6f";
        assert!(put(n, "haetty.exe").contains("Join-Path $root '.0.8.0-1a2b3c4d5e6f.partial'"));
        assert!(put(n, "haetty.exe").contains("[Console]::OpenStandardInput()"));
        let f = finish(n, &files());
        assert!(f.contains("'INSTALLED'") && f.contains(".IsReadOnly = $true"), "{f}");
        let free = f.find("if (Test-Path -LiteralPath $d) { exit 4 }").unwrap();
        assert!(free < f.find("Move-Haetty $p $d").unwrap(), "{f}");
        assert!(!f.contains("Rename-Item"), "{f}");
        assert!(discard(n).contains("Remove-Item -LiteralPath $p -Recurse -Force"));
        assert!(!discard(n).contains("Join-Path $root '0.8.0-1a2b3c4d5e6f'"));
    }

    #[test]
    fn the_link_without_activate_never_swaps_and_with_it_swaps_only_a_junction() {
        let keep = link("v1", false);
        assert!(
            keep.contains("'kept'")
                && !keep.contains("[IO.Directory]::Delete($l)")
                && !keep.contains("Move-Haetty $n")
                && !keep.contains("Rename-Item"),
            "{keep}"
        );
        let swap = link("v1", true);
        let junction = swap.find("if ($c.LinkType -ne 'Junction') { 'notfile'; exit 0 }").unwrap();
        assert!(junction < swap.find("[IO.Directory]::Delete($l)").unwrap(), "{swap}");
        assert!(swap.contains("('current.new.' + $PID)") && swap.contains("try { Move-Haetty $n $l }"), "{swap}");
        let restore = swap.find("New-Item -ItemType Junction -Path $l -Target $old").unwrap();
        assert!(swap.find("$old = [string]($c.Target").unwrap() < swap.find("[IO.Directory]::Delete($l)").unwrap());
        assert!(swap.find("$first = $_").unwrap() < restore && restore < swap.rfind("'set'").unwrap(), "{swap}");
        assert!(
            swap.contains("Retry-Haetty { New-Item -ItemType Junction -Path $l -Target $old | Out-Null }"),
            "{swap}"
        );
        let removal = "try { Retry-Haetty { [IO.Directory]::Delete($l) } } catch { try { Retry-Haetty { [IO.Directory]::Delete($n) } } catch { }; throw }";
        assert!(swap.contains(removal), "{swap}");
        assert!(swap.find(removal).unwrap() < swap.find("try { Move-Haetty $n $l }").unwrap(), "{swap}");
        assert!(
            swap.contains(
                "try { if (Test-Path -LiteralPath $n) { Retry-Haetty { [IO.Directory]::Delete($n) } } } catch { }"
            ),
            "{swap}"
        );
        assert!(swap.trim_end().ends_with("throw $first\n}\n'set'"), "{swap}");
        for s in [&keep, &swap] {
            assert!(s.contains("if (-not $c) { New-Item -ItemType Junction -Path $l -Target $d"), "{s}");
            assert!(!s.contains("-Recurse"), "{s}");
        }
    }

    #[test]
    fn a_current_new_left_by_a_run_that_has_ended_goes_before_the_link_step_looks() {
        for s in [link("v1", false), link("v1", true)] {
            let stale = s.find("Get-ChildItem -LiteralPath $root -Filter 'current.new.*'").unwrap();
            assert!(stale < s.find("$c = Get-Item -LiteralPath $l").unwrap(), "{s}");
            assert!(s.contains("[int]::TryParse($_.Name.Substring(12), [ref]$id)"), "{s}");
            assert!(s.contains("-not (Get-Process -Id $id -ErrorAction SilentlyContinue)"), "{s}");
            assert!(s.contains("try { [IO.Directory]::Delete($_.FullName) } catch { }"), "{s}");
        }
        assert_eq!("current.new.".len(), 12);
    }

    #[test]
    fn a_rename_held_by_another_process_is_tried_again_for_two_seconds_like_the_layout_s() {
        for s in [finish("v1", &files()), link("v1", true)] {
            assert!(s.starts_with("$haettyStep = "), "{s}");
            assert!(
                s.contains("function Retry-Haetty([scriptblock]$act)") && s.contains("try { & $act; return }"),
                "{s}"
            );
            assert!(
                s.contains("function Move-Haetty($from, $to) { Retry-Haetty { [IO.Directory]::Move($from, $to) } }"),
                "{s}"
            );
            assert!(s.contains("$e -is [UnauthorizedAccessException] -or $e -is [IO.IOException]"), "{s}");
            assert!(
                s.contains("$t.ElapsedMilliseconds -lt 2000") && s.contains("Start-Sleep -Milliseconds 100"),
                "{s}"
            );
            assert!(s.contains("} else { throw }"), "{s}");
        }
        assert!(!link("v1", false).contains("Move-Haetty"));
    }

    #[test]
    fn the_hashes_are_printed_like_sha256sum() {
        let s = sums("v1", &files());
        assert!(s.contains("'haetty.exe', 'haetty-headless.exe', 'LICENSE', 'THIRD-PARTY-NOTICES.md'"), "{s}");
        assert!(s.contains(".Hash.ToLowerInvariant() + '  ' + $n"), "{s}");
        let read = crate::remote_install::parse_sums("ab12  haetty.exe\ncd34  LICENSE\r\n");
        assert_eq!(read[0], ("haetty.exe".into(), "ab12".into()));
    }

    fn probe_of(os: &str, build: &str, arch: &str, lad: &str, cur: &str, elev: &str) -> Probe {
        parse_probe(&format!(
            "os={os}\r\nbuild={build}\r\narch={arch}\r\nlocalappdata={lad}\r\ncurrent={cur}\r\nelevated={elev}\r\n"
        ))
    }

    #[test]
    fn the_probe_is_read_line_by_line() {
        let p = probe_of("Win32NT", "22631", "AMD64", "1", "junction 0.7.0-aaaaaaaaaaaa", "0");
        assert_eq!(
            p,
            Probe {
                windows: true,
                build: Some(22631),
                arch: "AMD64".into(),
                localappdata: true,
                current: Current::Junction("0.7.0-aaaaaaaaaaaa".into()),
                elevated: false,
            }
        );
        assert_eq!(probe_of("Win32NT", "19045", "AMD64", "1", "folder", "1").current, Current::Folder);
        assert!(probe_of("Win32NT", "19045", "AMD64", "1", "none", "1").elevated);
        assert_eq!(parse_probe("").current, Current::None);
        assert!(!parse_probe("garbage\nos\n=\n").windows);
    }

    #[test]
    fn the_probe_s_refusals_say_why() {
        let ok = probe_of("Win32NT", "17763", "AMD64", "1", "none", "0");
        assert_eq!(refusal("w", &ok), None);
        let r = |p: Probe| refusal("w", &p).unwrap();
        assert!(r(probe_of("Unix", "17763", "AMD64", "1", "none", "0")).contains("did not answer as Windows"));
        assert!(r(probe_of("Win32NT", "22631", "ARM64", "1", "none", "0")).contains("Windows on ARM64: only x86_64"));
        assert!(r(probe_of("Win32NT", "22631", "", "1", "none", "0")).contains("an unknown architecture"));
        assert_eq!(
            r(probe_of("Win32NT", "17134", "AMD64", "1", "none", "0")),
            "w: Windows build 17134: haetty needs build 17763 (Windows 10 1809) or later: nothing is installed"
        );
        assert!(r(probe_of("Win32NT", "x", "AMD64", "1", "none", "0")).contains("build was not read"));
        assert!(r(probe_of("Win32NT", "22631", "AMD64", "0", "none", "0")).contains("LOCALAPPDATA is not set"));
    }

    #[test]
    fn a_cmd_or_powershell_failure_under_a_posix_probe_gets_the_setting_s_name() {
        assert!(looks_like_windows("", "'uname' is not recognized as an internal or external command,\r\n"));
        assert!(looks_like_windows("", "uname : The term 'uname' is not recognized as the name of a cmdlet"));
        assert!(looks_like_windows("", "uname: The term 'uname' is not recognized as a name of a cmdlet, function, script file, or executable program."));
        assert!(looks_like_windows("+ FullyQualifiedErrorId : CommandNotFoundException", ""));
        let ps51 = "At line:1 char:11\r\n+ uname -sm && { getconf GNU_LIBC_VERSION 2>/dev/null || ldd --vers ...\r\n+           ~~\r\nThe token '&&' is not a valid statement separator in this version.\r\n    + CategoryInfo          : ParserError: (:) [], ParentContainsErrorRecordException\r\n    + FullyQualifiedErrorId : InvalidEndOfLine\r\n";
        assert!(looks_like_windows("", ps51));
        assert!(!looks_like_windows(
            "",
            "'uname'\u{c740}(\u{b294}) \u{b0b4}\u{bd80} \u{b610}\u{b294} \u{c678}\u{bd80} \u{ba85}\u{b839}"
        ));
        let m = shell_maybe("kdh02");
        assert_eq!(m, "if kdh02 is Windows with its own OpenSSH, set ssh-host.kdh02.shell = cmd (or powershell) in the config file");
        assert!(!looks_like_windows("", "sh: 1: uname: not found"));
        assert!(!looks_like_windows("", "Permission denied (publickey)."));
        let h = shell_hint("kdh02");
        assert!(h.contains("ssh-host.kdh02.shell = cmd (or powershell)") && h.contains("Windows' OpenSSH"), "{h}");
    }

    #[test]
    fn the_plan_names_the_folder_the_link_and_what_stays_untouched() {
        let p = probe_of("Win32NT", "22631", "AMD64", "1", "none", "0");
        let t = plan_text("kdh02", "0.8.0-1a2b3c4d5e6f", "haetty.exe, LICENSE", 99, &p, false);
        for want in [
            "haetty remote install kdh02",
            "(Windows x86_64, build 22631)",
            "into:    %LOCALAPPDATA%\\Programs\\haetty\\0.8.0-1a2b3c4d5e6f\\",
            "current is set only if none is there yet (--activate moves it)",
            "No elevation; no daemon on kdh02 is stopped; PATH, the Start menu and the registry are not touched.",
            "no Credential Manager, no network shares",
        ] {
            assert!(t.contains(want), "{want}: {t}");
        }
        assert!(!t.contains("administrator"), "{t}");
        let elevated = probe_of("Win32NT", "22631", "AMD64", "1", "none", "1");
        let a = plan_text("kdh02", "0.8.0-1a2b3c4d5e6f", "haetty.exe", 99, &elevated, true);
        assert!(a.contains("the Start menu's haetty on kdh02 starts this version"), "{a}");
        assert!(a.contains("this account is an administrator: a daemon started over ssh runs elevated"), "{a}");
    }
}

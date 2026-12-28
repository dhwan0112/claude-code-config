use haetty_core::Rgb;
use haetty_proto::wire::ProgramKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramId {
    Claude,
    Agy,
    OpenCode,
    Codex,
    Grok,
}

const fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

pub const OPENCODE_CANDIDATES: [(&str, Rgb, Rgb); 2] = [
    ("A violet", rgb(0x8b, 0x5c, 0xf6), rgb(0x8b, 0x5c, 0xf6)),
    ("B magenta", rgb(0xd9, 0x46, 0xef), rgb(0xd9, 0x46, 0xef)),
];

pub const PROGRAM_COLOURS: &[(ProgramId, Rgb, Rgb)] = &[
    (ProgramId::Claude, rgb(0xd9, 0x77, 0x57), rgb(0xc2, 0x41, 0x0c)),
    (ProgramId::Agy, rgb(0x4e, 0x8f, 0xf8), rgb(0x1d, 0x4e, 0xd8)),
    (ProgramId::OpenCode, OPENCODE_CANDIDATES[0].1, OPENCODE_CANDIDATES[0].2),
    (ProgramId::Codex, rgb(0x10, 0xa3, 0x7f), rgb(0x04, 0x78, 0x57)),
    (ProgramId::Grok, rgb(0xe8, 0xe8, 0xe8), rgb(0x4a, 0x4a, 0x4a)),
];

impl ProgramId {
    pub fn name(self) -> &'static str {
        match self {
            ProgramId::Claude => "claude",
            ProgramId::Agy => "agy",
            ProgramId::OpenCode => "opencode",
            ProgramId::Codex => "codex",
            ProgramId::Grok => "grok",
        }
    }

    pub fn of_kind(kind: ProgramKind) -> ProgramId {
        match kind {
            ProgramKind::Agy => ProgramId::Agy,
            ProgramKind::OpenCode => ProgramId::OpenCode,
            ProgramKind::Codex => ProgramId::Codex,
        }
    }
}

pub fn light(background: Rgb) -> bool {
    crate::chrome::theme_for(background) == winit::window::Theme::Light
}

pub fn colour(id: ProgramId, background: Rgb) -> Rgb {
    let (_, dark, light_column) = PROGRAM_COLOURS.iter().copied().find(|(p, _, _)| *p == id).unwrap_or((
        id,
        rgb(0xe8, 0xe8, 0xe8),
        rgb(0x4a, 0x4a, 0x4a),
    ));
    if light(background) {
        light_column
    } else {
        dark
    }
}

pub fn of_program(program: &str) -> Option<ProgramId> {
    let mut parts = program.rsplit(['/', '\\']);
    let base = parts.next().unwrap_or(program).to_ascii_lowercase();
    match base.as_str() {
        "agy" | "agy.exe" => Some(ProgramId::Agy),
        "opencode" | "opencode.exe" => Some(ProgramId::OpenCode),
        "codex" | "codex.exe" => Some(ProgramId::Codex),
        "grok" | "grok.exe" | "gork" | "cursor-agent" | "agent-host" => Some(ProgramId::Grok),
        "agent" | "agent.exe" => parts
            .any(|d| d.eq_ignore_ascii_case(".grok") || d.eq_ignore_ascii_case("cursor-agent"))
            .then_some(ProgramId::Grok),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::contrast::ratio;
    use haetty_core::theme::Theme;

    const GROK_WHITE: Rgb = rgb(0xff, 0xff, 0xff);

    fn hex(c: Rgb) -> String {
        format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
    }

    #[test]
    fn every_colour_has_three_to_one_on_its_columns_backgrounds() {
        let dark: Vec<Rgb> = Theme::builtin_names().filter_map(Theme::builtin).map(|t| t.background).collect();
        assert_eq!(dark.len(), 3);
        let paper = [rgb(0xff, 0xff, 0xff), rgb(0xfa, 0xfa, 0xfa), rgb(0xf0, 0xf0, 0xf0)];
        let mut rows: Vec<(String, Rgb, Rgb)> =
            PROGRAM_COLOURS.iter().map(|(id, d, l)| (id.name().to_string(), *d, *l)).collect();
        rows.extend(OPENCODE_CANDIDATES.iter().map(|(n, d, l)| (format!("opencode {n}"), *d, *l)));
        for (name, d, l) in rows {
            for bg in &dark {
                assert!(ratio(d, *bg) >= 3.0, "{name} dark {} on {}: {:.2}", hex(d), hex(*bg), ratio(d, *bg));
                assert!(!light(*bg), "{} is a dark background", hex(*bg));
            }
            for bg in &paper {
                assert!(ratio(l, *bg) >= 3.0, "{name} light {} on {}: {:.2}", hex(l), hex(*bg), ratio(l, *bg));
                assert!(light(*bg), "{} is a light background", hex(*bg));
            }
        }
    }

    #[test]
    fn white_would_vanish_on_the_light_backgrounds_which_is_why_grok_has_a_dark_grey_there() {
        for bg in [rgb(0xff, 0xff, 0xff), rgb(0xfa, 0xfa, 0xfa), rgb(0xf0, 0xf0, 0xf0)] {
            assert!(ratio(GROK_WHITE, bg) < 1.2, "white on {}", hex(bg));
            assert!(ratio(colour(ProgramId::Grok, bg), bg) >= 3.0);
        }
    }

    #[test]
    fn the_column_follows_the_background_luma_as_the_window_chrome_does() {
        let dark = Theme::builtin("IBM 5153 CGA").unwrap().background;
        let paper = rgb(0xfa, 0xfa, 0xfa);
        assert_eq!(colour(ProgramId::Claude, dark), rgb(0xd9, 0x77, 0x57));
        assert_eq!(colour(ProgramId::Claude, paper), rgb(0xc2, 0x41, 0x0c));
        assert_eq!(colour(ProgramId::Agy, dark), rgb(0x4e, 0x8f, 0xf8));
        assert_eq!(colour(ProgramId::Agy, paper), rgb(0x1d, 0x4e, 0xd8));
        assert_eq!(colour(ProgramId::Codex, paper), rgb(0x04, 0x78, 0x57));
        assert_eq!(colour(ProgramId::Grok, dark), rgb(0xe8, 0xe8, 0xe8));
        assert_eq!(colour(ProgramId::Grok, paper), rgb(0x4a, 0x4a, 0x4a));
        assert_eq!(colour(ProgramId::OpenCode, dark), OPENCODE_CANDIDATES[0].1, "the row uses candidate A");
        assert_eq!(colour(ProgramId::OpenCode, paper), OPENCODE_CANDIDATES[0].2);
        assert_eq!(colour(ProgramId::Claude, rgb(128, 128, 128)), rgb(0xc2, 0x41, 0x0c), "128 and over is light");
        assert_eq!(colour(ProgramId::Claude, rgb(127, 127, 127)), rgb(0xd9, 0x77, 0x57));
    }

    #[test]
    fn every_program_has_a_row_and_the_colours_differ() {
        for id in [ProgramId::Claude, ProgramId::Agy, ProgramId::OpenCode, ProgramId::Codex, ProgramId::Grok] {
            assert_eq!(PROGRAM_COLOURS.iter().filter(|(p, _, _)| *p == id).count(), 1, "{id:?}");
        }
        for (i, a) in PROGRAM_COLOURS.iter().enumerate() {
            for b in &PROGRAM_COLOURS[i + 1..] {
                assert_ne!(a.1, b.1, "{:?} and {:?} (dark)", a.0, b.0);
                assert_ne!(a.2, b.2, "{:?} and {:?} (light)", a.0, b.0);
            }
        }
    }

    #[test]
    fn programs_are_known_by_their_file_names() {
        let cases = [
            ("agy", Some(ProgramId::Agy)),
            ("/home/u/.local/bin/agy", Some(ProgramId::Agy)),
            (r"C:\Users\u\AppData\Local\agy\AGY.EXE", Some(ProgramId::Agy)),
            ("opencode", Some(ProgramId::OpenCode)),
            ("opencode.exe", Some(ProgramId::OpenCode)),
            ("/usr/bin/codex", Some(ProgramId::Codex)),
            ("codex.exe", Some(ProgramId::Codex)),
            ("grok", Some(ProgramId::Grok)),
            ("grok.exe", Some(ProgramId::Grok)),
            ("gork", Some(ProgramId::Grok)),
            ("cursor-agent", Some(ProgramId::Grok)),
            ("agent-host", Some(ProgramId::Grok)),
            ("agent", None),
            ("/usr/bin/agent", None),
            ("/home/u/.grok/bin/agent", Some(ProgramId::Grok)),
            ("/home/u/.local/share/cursor-agent/versions/1/agent", Some(ProgramId::Grok)),
            (r"C:\Users\u\.grok\bin\agent.exe", Some(ProgramId::Grok)),
            ("/bin/zsh", None),
            ("powershell.exe", None),
            ("", None),
            ("claude", None),
        ];
        for (program, want) in cases {
            assert_eq!(of_program(program), want, "{program}");
        }
        assert_eq!(ProgramId::of_kind(ProgramKind::Codex), ProgramId::Codex);
        assert_eq!(ProgramId::of_kind(ProgramKind::OpenCode).name(), "opencode");
    }
}

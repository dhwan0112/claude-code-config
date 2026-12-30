use haetty_core::Rgb;

use super::{section_title, Hit, Out, Section};
use crate::devices::{counts, fit_row, Accent, Device, Fit, Tone};
use crate::ui::{width, Greys};

pub fn tone(t: Tone, g: &Greys) -> Rgb {
    match t {
        Tone::Palette(Accent::P2) => g.added,
        Tone::Palette(Accent::P9) => g.ask,
        Tone::Normal => g.normal,
        Tone::Dim => g.dim,
    }
}

pub(super) fn draw(o: &mut Out, devices: &[Device], fit: &Fit) {
    match fit {
        Fit::Nothing => {}
        Fit::Title { folded } => {
            o.gap();
            section_title(o, Section::Devices, &counts(devices), *folded);
        }
        Fit::Rows(shown) => {
            o.gap();
            section_title(o, Section::Devices, &devices.len().to_string(), false);
            for d in shown.iter().filter_map(|&i| devices.get(i)) {
                row(o, d);
            }
        }
    }
}

fn row(o: &mut Out, d: &Device) {
    let g = o.g;
    let dot = tone(d.look.tone, &g);
    let room = o.w.saturating_sub(3 + width(d.look.glyph) + 1);
    let (name, right) = fit_row(&d.label, &d.right, room);
    o.line(
        0,
        &[(d.look.glyph, dot, false), (" ", g.normal, false), (&name, g.normal, false)],
        right.as_deref().map(|r| (r, g.dim)),
        Some(Hit::Device(d.key.clone())),
    );
}

#[cfg(test)]
mod tests {
    use super::super::{draw, draw_with, Hit, Model, Section};
    use crate::devices::{device, Accent, Device, Facts, Kind, Tone, LOOK, LOOK_GREY};
    use crate::ui::Greys;
    use haetty_core::{Cell, Rgb};
    use haetty_proto::wire::LogEvent;

    fn greys() -> Greys {
        let mut p = [Rgb { r: 0, g: 0, b: 0 }; 16];
        p[1] = Rgb { r: 200, g: 0, b: 0 };
        p[2] = Rgb { r: 0, g: 200, b: 0 };
        p[3] = Rgb { r: 200, g: 120, b: 0 };
        p[6] = Rgb { r: 0, g: 160, b: 200 };
        p[9] = Rgb { r: 255, g: 60, b: 60 };
        Greys::new(Rgb { r: 206, g: 206, b: 206 }, Rgb { r: 20, g: 20, b: 20 }, &p)
    }

    fn model<'a>(log: &'a [LogEvent], folded: &'a [Section], hidden: &'a [Section]) -> Model<'a> {
        Model {
            program: None,
            claude: None,
            folder: "~/projects/demo".into(),
            root: "/home/u/projects/demo".into(),
            branch: Some("main".into()),
            git: None,
            workers: &[],
            log,
            unintegrated: None,
            bare: None,
            proxy_missing: false,
            folded,
            hidden,
            tokens: None,
            lessons: None,
            tools: None,
            mark: false,
            now_ms: 600_000,
            selected: None,
            keys: false,
            host: None,
            bridged: false,
            status_only: false,
            processes: None,
        }
    }

    fn log(n: u64) -> Vec<LogEvent> {
        (0..n)
            .map(|i| LogEvent { seq: i, ms: i * 1000, kind: "turn_end".into(), session: "s".into(), fields: vec![] })
            .collect()
    }

    fn text(rows: &[Vec<Cell>]) -> Vec<String> {
        rows.iter()
            .map(|r| {
                r.iter()
                    .map(|c| if c.text.is_empty() { " " } else { c.text.as_str() })
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    fn sample(table: &[(crate::devices::DeviceState, crate::devices::Look)]) -> Vec<Device> {
        let f = |k: &str| Facts::named(k);
        vec![
            device(&Facts { tabs: 2, ..f("planck") }, Kind::Favourite, table),
            device(&Facts { tabs: 1, asks: 1, ..f("pauli") }, Kind::Now, table),
            device(
                &Facts { online: Some(false), last_seen: Some("2026-12-24".into()), ..f("dirac") },
                Kind::Now,
                table,
            ),
            device(&Facts { online: Some(true), ..f("kdh02") }, Kind::Recent, table),
            device(&Facts { dropped: Some("lost".into()), ..f("lost-one") }, Kind::Now, table),
        ]
    }

    fn row_of<'a>(rows: &'a [Vec<Cell>], name: &str) -> (usize, &'a Vec<Cell>) {
        let y = text(rows).iter().position(|l| l.contains(name)).unwrap();
        (y, &rows[y])
    }

    #[test]
    fn no_device_or_a_hidden_section_draws_no_devices_line_and_no_device_hit() {
        let g = greys();
        let l = log(12);
        for (w, h) in [(42, 30), (42, 9), (25, 12), (60, 40)] {
            let m = model(&l, &[], &[]);
            let (rows, hits) = draw_with(&m, &[], w, h, g);
            assert!(!text(&rows).iter().any(|t| t.contains("Devices")), "{w}x{h}");
            assert!(hits.iter().all(|(_, h)| !matches!(h, Hit::Device(_) | Hit::Fold(Section::Devices))), "{w}x{h}");
        }
        let hidden = [Section::Devices];
        let m = model(&l, &[], &hidden);
        assert_eq!(draw(&m, 42, 30, g), draw_with(&m, &sample(&LOOK), 42, 30, g), "sidebar-devices = false");
    }

    #[test]
    fn one_device_a_line_under_log_above_the_footer_with_its_hit() {
        let g = greys();
        let l = log(40);
        let d = sample(&LOOK);
        let m = model(&l, &[], &[]);
        let (rows, hits) = draw_with(&m, &d, 42, 30, g);
        let t = text(&rows);
        assert_eq!(rows.len(), 30);
        assert!(rows.iter().all(|r| r.len() == 42));
        let title = t.iter().position(|l| l.starts_with("│ Devices  5")).unwrap();
        let log_title = t.iter().position(|l| l.starts_with("│ Log")).unwrap();
        assert!(log_title < title, "{t:#?}");
        assert_eq!(t[title - 1], "│", "a gap above the title");
        assert_eq!(title + 6, 29, "the rows end right above the footer: {t:#?}");
        assert!(t[29].contains("~/projects/demo:main"), "the footer stays");
        assert!(t[title - 2].contains("turn ended"), "Log keeps its last lines above: {t:#?}");
        assert!(t[title + 1].starts_with("│ ● planck") && t[title + 1].ends_with("2 tabs"), "{}", t[title + 1]);
        assert!(t[title + 2].ends_with("asks · 1 tab"), "{}", t[title + 2]);
        assert!(t[title + 3].ends_with("offline · seen 12-24"), "{}", t[title + 3]);
        assert!(t[title + 4].ends_with("online"));
        assert!(t[title + 5].ends_with("lost"));
        let devices: Vec<(usize, String)> = hits
            .iter()
            .filter_map(|(y, h)| match h {
                Hit::Device(k) => Some((*y, k.clone())),
                _ => None,
            })
            .collect();
        let want: Vec<(usize, String)> = ["planck", "pauli", "dirac", "kdh02", "lost-one"]
            .iter()
            .enumerate()
            .map(|(n, k)| (title + 1 + n, k.to_string()))
            .collect();
        assert_eq!(devices, want);
        assert!(hits.iter().any(|(y, h)| *y == title && *h == Hit::Fold(Section::Devices)));
        let (plain, _) = draw(&m, 42, 30, g);
        assert!(
            text(&plain).iter().filter(|l| l.contains("turn ended")).count()
                > t.iter().filter(|l| l.contains("turn ended")).count(),
            "Log gave up its rows"
        );
    }

    #[test]
    fn the_dot_takes_its_colour_from_the_table_and_the_text_stays_grey() {
        let g = greys();
        let m = model(&[], &[], &[]);
        let (rows, _) = draw_with(&m, &sample(&LOOK), 42, 30, g);
        let dot = |name: &str| {
            let (_, r) = row_of(&rows, name);
            (r[2].text.clone(), r[2].fg, r[4].fg)
        };
        assert_eq!(dot("planck"), ("●".into(), Some(g.added), Some(g.normal)));
        assert_eq!(dot("pauli"), ("●".into(), Some(g.ask), Some(g.normal)));
        assert_eq!(dot("lost-one"), ("●".into(), Some(g.ask), Some(g.normal)));
        assert_eq!(dot("kdh02"), ("●".into(), Some(g.normal), Some(g.normal)));
        assert_eq!(dot("dirac"), ("●".into(), Some(g.dim), Some(g.normal)));
        let (_, r) = row_of(&rows, "planck");
        let at = r.iter().position(|c| c.text == "2").unwrap();
        assert_eq!(r[at].fg, Some(g.dim), "the right-hand text is dim");
        let (rows, _) = draw_with(&m, &sample(&LOOK_GREY), 42, 30, g);
        let dot = |name: &str| {
            let (_, r) = row_of(&rows, name);
            (r[2].text.clone(), r[2].fg)
        };
        assert_eq!(dot("planck"), ("●".into(), Some(g.normal)));
        assert_eq!(dot("pauli"), ("●".into(), Some(g.ask)));
        assert_eq!(dot("lost-one"), ("✗".into(), Some(g.normal)));
        assert_eq!(dot("kdh02"), ("·".into(), Some(g.dim)));
        assert_eq!(dot("dirac"), ("·".into(), Some(g.dim)));
        let accents = [g.wait, g.added, g.removed];
        assert!(rows.iter().flatten().all(|c| !c.fg.is_some_and(|f| accents.contains(&f))), "grey but the question");
    }

    #[test]
    fn every_tone_of_both_tables_is_its_own_palette_colour() {
        let mut p = [Rgb { r: 0, g: 0, b: 0 }; 16];
        for (i, c) in p.iter_mut().enumerate() {
            *c = Rgb { r: 10 * i as u8 + 5, g: 3, b: 7 };
        }
        let g = Greys::new(Rgb { r: 206, g: 206, b: 206 }, Rgb { r: 20, g: 20, b: 20 }, &p);
        for a in Accent::ALL {
            assert_eq!(super::tone(Tone::Palette(a), &g), p[a.index()], "{a:?}");
        }
        let mut seen: Vec<(Tone, Rgb)> = vec![];
        for (s, l) in LOOK.iter().chain(LOOK_GREY.iter()) {
            let c = super::tone(l.tone, &g);
            match l.tone {
                Tone::Palette(a) => assert_eq!(c, p[a.index()], "{s:?}"),
                Tone::Normal => assert_eq!(c, g.normal, "{s:?}"),
                Tone::Dim => assert_eq!(c, g.dim, "{s:?}"),
            }
            seen.push((l.tone, c));
        }
        for (t, c) in &seen {
            assert!(seen.iter().all(|(u, d)| t == u || c != d), "{t:?} shares its colour");
        }
    }

    #[test]
    fn the_selected_device_row_keeps_its_dot_colour() {
        let g = greys();
        let d = sample(&LOOK);
        let (_, hits) = draw_with(&model(&[], &[], &[]), &d, 42, 30, g);
        let k = hits.iter().position(|(_, h)| *h == Hit::Device("planck".into())).unwrap();
        let m = Model { selected: Some(k), keys: true, ..model(&[], &[], &[]) };
        let (rows, _) = draw_with(&m, &d, 42, 30, g);
        let y = hits[k].0;
        assert_eq!(rows[y][1].text, "›");
        assert_eq!(rows[y][2].fg, Some(g.added), "the dot keeps its colour");
        assert!(rows[y].iter().skip(3).filter(|c| !c.text.trim().is_empty()).all(|c| c.fg == Some(g.normal)));
        let f = hits.iter().position(|(_, h)| *h == Hit::Fold(Section::Devices)).unwrap();
        let (rows, _) = draw_with(&Model { selected: Some(f), ..model(&[], &[], &[]) }, &d, 42, 30, g);
        let title: Vec<_> = rows[hits[f].0].iter().skip(2).filter(|c| !c.text.trim().is_empty()).collect();
        assert!(title.iter().all(|c| c.fg == Some(g.normal)), "other rows as before");
    }

    #[test]
    fn short_space_and_folding_leave_the_title_with_its_counts() {
        let g = greys();
        let d = sample(&LOOK);
        let m = model(&[], &[], &[]);
        let (rows, _) = draw_with(&m, &d, 42, 9, g);
        let t = text(&rows);
        assert!(t.iter().any(|l| l.contains("planck")) && !t.iter().any(|l| l.contains("kdh02")), "{t:#?}");
        let (rows, _) = draw_with(&m, &d, 42, 8, g);
        let t = text(&rows);
        assert!(t.iter().any(|l| l.contains("dirac")) && !t.iter().any(|l| l.contains("lost-one")), "{t:#?}");
        let pinned: Vec<Device> = d.iter().cloned().map(|x| Device { kind: Kind::Favourite, ..x }).collect();
        let d = pinned;
        let (rows, hits) = draw_with(&m, &d, 42, 8, g);
        let t = text(&rows);
        assert!(t.iter().any(|l| l == "│ Devices  5 · 2 connected · 1 asks"), "{t:#?}");
        assert!(!hits.iter().any(|(_, h)| matches!(h, Hit::Device(_))));
        assert!(t[7].contains("demo:main"), "the footer stays");
        let (rows, _) = draw_with(&m, &d, 30, 8, g);
        assert!(text(&rows).iter().any(|l| l.starts_with("│ Devices  5 · 2 connected ·") && l.ends_with('…')));
        let folded = [Section::Devices];
        let (rows, _) = draw_with(&model(&[], &folded, &[]), &d, 42, 30, g);
        let t = text(&rows);
        assert!(t.iter().any(|l| l == "│ ▸ Devices  5 · 2 connected · 1 asks"), "{t:#?}");
        assert!(!t.iter().any(|l| l.contains("planck")));
        let (rows, hits) = draw_with(&m, &d, 42, 3, g);
        assert!(!text(&rows).iter().any(|l| l.contains("Devices")), "no room: nothing");
        assert!(hits.iter().all(|(_, h)| !matches!(h, Hit::Device(_) | Hit::Fold(Section::Devices))));
    }

    #[test]
    fn a_narrow_sidebar_drops_the_right_hand_text_before_it_cuts_the_name() {
        let g = greys();
        let d = vec![device(
            &Facts { online: Some(false), last_seen: Some("2026-12-24".into()), ..Facts::named("a-long-device-name") },
            Kind::Favourite,
            &LOOK,
        )];
        let m = model(&[], &[], &[]);
        let line = |w: usize| {
            let (rows, _) = draw_with(&m, &d, w, 20, g);
            text(&rows).into_iter().find(|l| l.contains("● ")).unwrap()
        };
        assert!(line(48).ends_with("offline · seen 12-24"), "{}", line(48));
        assert!(line(34).ends_with("a-long-device-name    offline") || line(34).ends_with(" offline"), "{}", line(34));
        assert_eq!(line(25), "│ ● a-long-device-name");
        assert_eq!(line(16), "│ ● a-long-dev…");
    }
}

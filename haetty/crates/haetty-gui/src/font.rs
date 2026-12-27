use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use fontdb::{Database, Family, Query, Stretch, Style as FdStyle, Weight};
use swash::{CacheKey, FontRef};

pub use crate::emoji::Presentation;

#[cfg(windows)]
const PRIMARY_DEFAULTS: &[&str] = &["IBM Plex Mono", "Cascadia Mono", "Consolas", "Lucida Console", "Courier New"];
#[cfg(not(windows))]
const PRIMARY_DEFAULTS: &[&str] =
    &["IBM Plex Mono", "DejaVu Sans Mono", "Noto Sans Mono", "Liberation Mono", "Ubuntu Mono", "Hack", "Fira Mono"];

#[cfg(windows)]
const FALLBACK_DEFAULTS: &[&str] = &[
    "IBM Plex Sans KR",
    "Malgun Gothic",
    "Segoe UI Symbol",
    "Segoe UI",
    "Cambria Math",
    "MS Gothic",
    "Segoe UI Emoji",
];
#[cfg(not(windows))]
const FALLBACK_DEFAULTS: &[&str] = &[
    "IBM Plex Sans KR",
    "Noto Sans Mono CJK KR",
    "Noto Sans CJK KR",
    "NanumGothicCoding",
    "NanumGothic",
    "Noto Sans Symbols 2",
    "Noto Sans Symbols2",
    "Noto Sans Symbols",
    "DejaVu Sans",
    "Noto Sans Math",
    "Noto Color Emoji",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
}

impl Style {
    fn index(self) -> usize {
        self.bold as usize | (self.italic as usize) << 1
    }
}

type FontData = Arc<dyn AsRef<[u8]> + Send + Sync>;

pub struct Face {
    data: FontData,
    offset: u32,
    key: CacheKey,
    pub name: String,
    pub color: bool,
}

impl Face {
    pub fn font(&self) -> FontRef<'_> {
        FontRef { data: (*self.data).as_ref(), offset: self.offset, key: self.key }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub face: usize,
    pub glyph: u16,
    pub synth_bold: bool,
    pub synth_italic: bool,
}

pub struct Fonts {
    db: Database,
    faces: Vec<Face>,
    by_id: HashMap<fontdb::ID, usize>,
    primary: [Option<usize>; 4],
    fallback: Vec<usize>,
    lookup: HashMap<(char, Style, Presentation), Option<Resolved>>,
    unscanned: Option<Vec<fontdb::ID>>,
}

impl Fonts {
    pub fn load(family: Option<&str>) -> Result<Fonts, String> {
        let mut db = Database::new();
        db.load_system_fonts();
        if let Some(dir) = haetty_proto::product::env("FONT_DIR") {
            db.load_fonts_dir(dir);
        }
        Self::from_db(db, family)
    }

    pub fn from_db(db: Database, family: Option<&str>) -> Result<Fonts, String> {
        Self::from_lists(db, family, PRIMARY_DEFAULTS, FALLBACK_DEFAULTS)
    }

    fn from_lists(db: Database, family: Option<&str>, primary: &[&str], fallback: &[&str]) -> Result<Fonts, String> {
        let mut f = Fonts {
            db,
            faces: vec![],
            by_id: HashMap::new(),
            primary: [None; 4],
            fallback: vec![],
            lookup: HashMap::new(),
            unscanned: None,
        };
        let mut names: Vec<&str> = family.into_iter().collect();
        names.extend_from_slice(primary);
        let mut chosen = None;
        for name in &names {
            if let Some(id) = f.query(name, Weight::NORMAL, FdStyle::Normal) {
                if let Some(idx) = f.open(id) {
                    chosen = Some((name.to_string(), idx));
                    break;
                }
            }
            if Some(*name) == family {
                log::warn!("font family {name:?} not found, using defaults");
            }
        }
        if chosen.is_none() {
            let mono: Vec<_> = f.db.faces().filter(|fi| fi.monospaced).map(|fi| fi.id).collect();
            for id in mono {
                if let Some(idx) = f.open(id) {
                    chosen = Some((f.faces[idx].name.clone(), idx));
                    break;
                }
            }
        }
        if chosen.is_none() {
            let any: Vec<_> = f.db.faces().map(|fi| fi.id).collect();
            for id in any {
                if let Some(idx) = f.open(id) {
                    chosen = Some((f.faces[idx].name.clone(), idx));
                    break;
                }
            }
        }
        let (name, regular) = chosen.ok_or("no usable font found on this system")?;
        f.primary[0] = Some(regular);
        let want = [
            (Weight::BOLD, FdStyle::Normal, 1),
            (Weight::NORMAL, FdStyle::Italic, 2),
            (Weight::BOLD, FdStyle::Italic, 3),
        ];
        for (w, s, slot) in want {
            if let Some(id) = f.query(&name, w, s) {
                let info = f.db.face(id).expect("face");
                let bold_ok = w != Weight::BOLD || info.weight.0 >= 600;
                let italic_ok = s == FdStyle::Normal || info.style != FdStyle::Normal;
                if bold_ok && italic_ok {
                    f.primary[slot] = f.open(id);
                }
            }
        }
        for name in fallback {
            if let Some(id) = f.query(name, Weight::NORMAL, FdStyle::Normal) {
                if let Some(idx) = f.open(id) {
                    if !f.fallback.contains(&idx) && Some(idx) != f.primary[0] {
                        f.fallback.push(idx);
                    }
                }
            }
        }
        log::info!(
            "font: primary {:?} (bold {}, italic {}), fallback [{}]",
            f.faces[regular].name,
            f.primary[1].is_some(),
            f.primary[2].is_some(),
            f.fallback.iter().map(|&i| f.faces[i].name.as_str()).collect::<Vec<_>>().join(", ")
        );
        Ok(f)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn fingerprint(&self) -> String {
        let regular = self.primary[0].map_or("", |i| self.faces[i].name.as_str());
        format!(
            "primary {:?} (bold {}, italic {}), fallback [{}]",
            regular,
            self.primary[1].is_some(),
            self.primary[2].is_some(),
            self.fallback.iter().map(|&i| self.faces[i].name.as_str()).collect::<Vec<_>>().join(", ")
        )
    }

    pub fn has_family(&self, name: &str) -> bool {
        self.query(name, Weight::NORMAL, FdStyle::Normal).is_some()
    }

    pub fn monospace_families(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .db
            .faces()
            .filter(|f| f.monospaced)
            .filter_map(|f| f.families.first().map(|(n, _)| n.clone()))
            .collect();
        v.sort_by_key(|n| n.to_lowercase());
        v.dedup();
        v
    }

    pub fn text_glyph(&mut self, c: char) -> bool {
        self.resolve(c, Style::default(), Presentation::Text).is_some_and(|r| !self.faces[r.face].color)
    }

    fn query(&self, name: &str, weight: Weight, style: FdStyle) -> Option<fontdb::ID> {
        let id = self.db.query(&Query { families: &[Family::Name(name)], weight, stretch: Stretch::Normal, style })?;
        Some(id)
    }

    fn open(&mut self, id: fontdb::ID) -> Option<usize> {
        if let Some(&i) = self.by_id.get(&id) {
            return Some(i);
        }
        let info = self.db.face(id)?;
        let name = info.families.first().map(|(n, _)| n.clone()).unwrap_or_else(|| info.post_script_name.clone());
        // SAFETY: font files are not expected to change while mapped (the
        // assumption fontdb's memmap feature makes); one map per file, shared
        // by all faces of a collection.
        let (data, index) = unsafe { self.db.make_shared_face_data(id) }?;
        let (offset, key, color) = {
            let font = FontRef::from_index((*data).as_ref(), index as usize)?;
            let color =
                [b"CBDT", b"sbix", b"COLR", b"SVG "].iter().any(|t| font.table(swash::tag_from_bytes(t)).is_some());
            (font.offset, font.key, color)
        };
        self.faces.push(Face { data, offset, key, name, color });
        let i = self.faces.len() - 1;
        self.by_id.insert(id, i);
        Some(i)
    }

    pub fn memory(&self) -> String {
        let mut files = HashSet::new();
        let mut mapped = 0;
        for f in &self.faces {
            if files.insert(Arc::as_ptr(&f.data) as *const () as usize) {
                mapped += (*f.data).as_ref().len();
            }
        }
        format!(
            "{} faces open ({} of {} installed), {} files mapped ({} KB, file-backed), {} lookups cached",
            self.faces.len(),
            self.faces.len(),
            self.db.len(),
            files.len(),
            mapped / 1024,
            self.lookup.len()
        )
    }

    pub fn face(&self, i: usize) -> &Face {
        &self.faces[i]
    }

    pub fn primary(&self) -> &Face {
        &self.faces[self.primary[0].expect("primary face")]
    }

    pub fn is_primary(&self, face: usize) -> bool {
        self.primary.contains(&Some(face))
    }

    fn glyph_in(&self, face: usize, c: char) -> u16 {
        self.faces[face].font().charmap().map(c)
    }

    pub fn resolve(&mut self, c: char, style: Style, pres: Presentation) -> Option<Resolved> {
        if let Some(r) = self.lookup.get(&(c, style, pres)) {
            return *r;
        }
        let r = self.resolve_uncached(c, style, pres);
        self.lookup.insert((c, style, pres), r);
        r
    }

    fn resolve_uncached(&mut self, c: char, style: Style, pres: Presentation) -> Option<Resolved> {
        let regular = self.primary[0].expect("primary face");
        let mut fixed: Vec<(usize, bool)> = self.primary[style.index()].map(|f| (f, false)).into_iter().collect();
        fixed.push((regular, true));
        fixed.extend(self.fallback.iter().map(|&f| (f, true)));
        let (mut i, mut j) = (0, 0);
        let mut scan: Option<Vec<fontdb::ID>> = None;
        let cands = std::iter::from_fn(|| loop {
            let (face, synth) = if i < fixed.len() {
                i += 1;
                fixed[i - 1]
            } else {
                if self.unscanned.is_none() {
                    let ids = self.db.faces().map(|f| f.id).filter(|id| !self.by_id.contains_key(id)).collect();
                    self.unscanned = Some(ids);
                }
                let ids = scan.get_or_insert_with(|| self.unscanned.clone().unwrap_or_default());
                let id = *ids.get(j)?;
                j += 1;
                let Some(face) = self.open(id) else { continue };
                if self.glyph_in(face, c) != 0 {
                    if !self.fallback.contains(&face) && Some(face) != self.primary[0] {
                        log::debug!("font: {:?} added as fallback for U+{:04X}", self.faces[face].name, c as u32);
                        self.fallback.push(face);
                    }
                    if let Some(list) = self.unscanned.as_mut() {
                        list.retain(|x| *x != id);
                    }
                }
                (face, true)
            };
            let glyph = self.glyph_in(face, c);
            let r = Resolved { face, glyph, synth_bold: synth && style.bold, synth_italic: synth && style.italic };
            return Some((r, self.faces[face].color, glyph != 0));
        });
        pick(pres, cands)
    }
}

pub fn pick<T>(pres: Presentation, cands: impl IntoIterator<Item = (T, bool, bool)>) -> Option<T> {
    let want_color = pres == Presentation::Emoji;
    let mut other = None;
    for (item, color, has) in cands {
        if !has {
            continue;
        }
        if color == want_color {
            return Some(item);
        }
        other.get_or_insert(item);
    }
    other
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(pres: Presentation, cands: &[(&'static str, bool, bool)]) -> (Option<&'static str>, usize) {
        let mut n = 0;
        let r = pick(pres, cands.iter().inspect(|_| n += 1).copied());
        (r, n)
    }

    #[test]
    fn fallback_order_by_presentation() {
        use Presentation::{Emoji, Text};
        let cands =
            [("primary", false, false), ("emoji", true, true), ("symbols2", false, true), ("scan", false, true)];
        assert_eq!(run(Text, &cands), (Some("symbols2"), 3));
        assert_eq!(
            run(Text, &[("primary", false, false), ("emoji", true, true), ("x", false, false)]).0,
            Some("emoji")
        );
        assert_eq!(run(Emoji, &[("primary", false, true), ("emoji", true, true)]), (Some("emoji"), 2));
        assert_eq!(run(Emoji, &[("symbols2", false, true), ("x", false, false)]).0, Some("symbols2"));
        assert_eq!(run(Text, &[("a", false, false), ("b", true, false)]).0, None);
        assert_eq!(run(Text, &[("primary", false, true), ("emoji", true, true)]), (Some("primary"), 1));
    }

    const PLEX: &[&str] = &["IBM Plex Mono", "IBM Plex Sans KR"];

    fn system() -> Database {
        let mut db = Database::new();
        db.load_system_fonts();
        db
    }

    fn has(db: &Database, name: &str) -> bool {
        db.faces().any(|fi| fi.families.iter().any(|(n, _)| n == name))
    }

    fn without(mut db: Database, names: &[&str]) -> Database {
        let ids: Vec<_> = db
            .faces()
            .filter(|fi| fi.families.iter().any(|(n, _)| names.contains(&n.as_str())))
            .map(|fi| fi.id)
            .collect();
        for id in ids {
            db.remove_face(id);
        }
        db
    }

    fn info(f: &Fonts, idx: usize) -> &fontdb::FaceInfo {
        let id = f.by_id.iter().find(|(_, &i)| i == idx).map(|(id, _)| *id).expect("opened face");
        f.db.face(id).expect("face info")
    }

    #[test]
    fn plex_heads_both_default_lists() {
        assert_eq!(PRIMARY_DEFAULTS[0], "IBM Plex Mono");
        assert_eq!(FALLBACK_DEFAULTS[0], "IBM Plex Sans KR");
        assert!(!PRIMARY_DEFAULTS[1..].iter().chain(&FALLBACK_DEFAULTS[1..]).any(|n| n.contains("Plex")));
    }

    #[test]
    fn plex_mono_is_the_default_when_installed() {
        let db = system();
        if !has(&db, "IBM Plex Mono") {
            eprintln!("IBM Plex Mono not installed; skipped");
            return;
        }
        let mut f = Fonts::from_db(db, None).expect("fonts");
        assert_eq!(f.primary().name, "IBM Plex Mono");
        let regular = info(&f, f.primary[0].expect("regular"));
        assert_eq!((regular.weight, regular.style), (Weight::NORMAL, FdStyle::Normal));
        let name = regular.post_script_name.as_str();
        assert!(["IBMPlexMono", "IBMPlexMono-Regular"].contains(&name), "regular face {name}");
        let (Some(bold), Some(italic)) = (f.primary[1], f.primary[2]) else {
            eprintln!("IBM Plex Mono installed without a bold or italic face; skipped");
            return;
        };
        let bold = info(&f, bold);
        assert!(bold.weight.0 >= 600, "bold weight {}", bold.weight.0);
        let italic = info(&f, italic);
        assert_ne!(italic.style, FdStyle::Normal);
        assert!(
            f.fingerprint().starts_with("primary \"IBM Plex Mono\" (bold true, italic true)"),
            "{}",
            f.fingerprint()
        );
        let mut probe = Fonts::from_db(system(), None).expect("fonts");
        let ids: Vec<_> = probe.db.faces().map(|fi| fi.id).collect();
        let mono_gear = ids
            .into_iter()
            .any(|id| probe.open(id).is_some_and(|i| !probe.faces[i].color && probe.glyph_in(i, '⚙') != 0));
        if !mono_gear {
            eprintln!("no monochrome face has U+2699; gear check skipped");
            return;
        }
        assert!(f.text_glyph('⚙'), "the gear must stay a text glyph");
    }

    #[test]
    fn without_plex_the_old_lists_apply() {
        let new = Fonts::from_db(without(system(), PLEX), None).expect("fonts").fingerprint();
        let old = Fonts::from_lists(without(system(), PLEX), None, &PRIMARY_DEFAULTS[1..], &FALLBACK_DEFAULTS[1..])
            .expect("fonts")
            .fingerprint();
        assert_eq!(new, old);
        assert!(!new.contains("Plex"), "{new}");
    }

    #[test]
    fn a_written_family_wins_over_plex() {
        let db = system();
        let Some(other) = PRIMARY_DEFAULTS[1..].iter().copied().find(|n| has(&db, n)) else {
            eprintln!("no other default monospaced family installed; skipped");
            return;
        };
        if !has(&db, "IBM Plex Mono") {
            eprintln!("IBM Plex Mono not installed; skipped");
            return;
        }
        assert_eq!(Fonts::from_db(db, Some(other)).expect("fonts").primary().name, other);
        assert_eq!(Fonts::from_db(system(), Some("No Such Family 0")).expect("fonts").primary().name, "IBM Plex Mono");
    }

    #[test]
    fn hangul_comes_from_plex_sans_kr() {
        let db = system();
        if !has(&db, "IBM Plex Sans KR") {
            eprintln!("IBM Plex Sans KR not installed; skipped");
            return;
        }
        let mut f = Fonts::from_db(db, None).expect("fonts");
        if f.glyph_in(f.primary[0].expect("regular"), '한') != 0 {
            eprintln!("{} has Hangul; skipped", f.primary().name);
            return;
        }
        let r = f.resolve('한', Style::default(), Presentation::Text).expect("hangul");
        assert_eq!(f.face(r.face).name, "IBM Plex Sans KR");
        assert!(!r.synth_bold);
        let b = f.resolve('한', Style { bold: true, italic: false }, Presentation::Text).expect("bold hangul");
        assert_eq!((b.face, b.glyph, b.synth_bold), (r.face, r.glyph, true));

        let mut g = Fonts::from_db(without(system(), &["IBM Plex Sans KR"]), None).expect("fonts");
        let want = FALLBACK_DEFAULTS[1..].iter().find_map(|n| {
            let id = g.query(n, Weight::NORMAL, FdStyle::Normal)?;
            let i = g.open(id)?;
            (g.glyph_in(i, '한') != 0).then(|| g.face(i).name.clone())
        });
        let Some(want) = want else {
            eprintln!("no other default fallback has Hangul; second half skipped");
            return;
        };
        let r = g.resolve('한', Style::default(), Presentation::Text).expect("hangul");
        assert_eq!(g.face(r.face).name, want);
    }
}

use crate::types::*;
use crate::{ColorSchemePref, DumpFormat, SessionEvent, TermColors};

#[derive(Clone, Debug)]
pub struct VtInit {
    pub size: GridSize,
    pub scrollback_limit: usize,
    pub colors: TermColors,
    pub color_scheme: ColorSchemePref,
    pub xtversion: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineKind {
    Ghostty,
    Native,
}

impl EngineKind {
    pub const NAMES: [&'static str; 2] = ["ghostty", "native"];

    pub fn default_kind() -> EngineKind {
        if cfg!(feature = "ghostty") {
            EngineKind::Ghostty
        } else {
            EngineKind::Native
        }
    }

    pub fn parse(s: &str) -> Option<EngineKind> {
        match s {
            "ghostty" => Some(EngineKind::Ghostty),
            "native" => Some(EngineKind::Native),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            EngineKind::Ghostty => "ghostty",
            EngineKind::Native => "native",
        }
    }
}

pub fn new_engine(kind: EngineKind, init: &VtInit) -> Result<(Box<dyn VtEngine>, Option<String>), String> {
    match kind {
        #[cfg(feature = "ghostty")]
        EngineKind::Ghostty => Ok((Box::new(crate::ghostty::GhosttyEngine::new(init)?), None)),
        #[cfg(not(feature = "ghostty"))]
        EngineKind::Ghostty => Ok((
            Box::new(crate::native::NativeEngine::new(init)),
            Some("engine = ghostty: this build has no libghostty-vt; the session runs on the native engine".into()),
        )),
        EngineKind::Native => Ok((Box::new(crate::native::NativeEngine::new(init)), None)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VtMode {
    BracketedPaste,
    FocusEvents,
    ColorSchemeReport,
    SyncOutput,
    MouseTracking,
}

pub trait VtEngine {
    fn feed(&mut self, bytes: &[u8]);
    fn take_replies(&mut self) -> Vec<u8>;
    fn take_events(&mut self) -> Vec<SessionEvent>;
    fn resize(&mut self, size: GridSize);
    fn snapshot(&mut self) -> Snapshot;
    fn mode(&self, m: VtMode) -> bool;
    fn scroll_viewport(&mut self, to: ScrollTo);
    fn set_colors(&mut self, c: &TermColors);
    fn set_color_scheme(&mut self, s: ColorSchemePref, out: &mut Vec<u8>);
    fn encode_key(&mut self, k: &KeyInput, out: &mut Vec<u8>);
    fn encode_mouse(&mut self, m: &MouseInput, size: GridSize, out: &mut Vec<u8>);
    fn encode_paste(&mut self, text: &str, out: &mut Vec<u8>);
    fn encode_focus(&mut self, focused: bool, out: &mut Vec<u8>);
    fn dump(&mut self, fmt: DumpFormat) -> String;
    fn scrollback_rows(&mut self) -> u64;
    fn rows(&mut self, from: u64, count: u32) -> crate::TextRows;
}

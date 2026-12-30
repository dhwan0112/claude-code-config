use std::io;
use std::time::Duration;

use haetty_proto::desktop::{CursorPos, Rect};

pub(crate) struct Captured {
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    pub data: Vec<u8>,
    pub damage: Option<Vec<Rect>>,
    pub cursor: Option<CursorPos>,
    pub stamp_ms: u64,
}

pub(crate) trait Source: Send {
    fn wait(&mut self, timeout: Duration) -> io::Result<Option<&Captured>>;
    fn current(&self) -> Option<&Captured>;
}

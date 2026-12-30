use std::fmt;

#[derive(Clone, PartialEq, Eq)]
pub struct Canvas {
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<u32>,
}

impl Canvas {
    pub fn new(width: u16, height: u16) -> Canvas {
        Canvas { width, height, pixels: vec![0; usize::from(width) * usize::from(height)] }
    }
}

impl fmt::Debug for Canvas {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Canvas")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("pixels", &self.pixels.len())
            .finish()
    }
}

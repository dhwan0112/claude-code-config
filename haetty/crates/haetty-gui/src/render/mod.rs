pub mod boxdraw;
pub mod canvas;
pub mod contrast;
pub mod image;
pub mod paint;
pub mod shapes;
pub mod soft;

use haetty_core::{Rgb, Snapshot};

use crate::config::PaddingColor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellMetrics {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preedit {
    pub text: String,
    pub cursor: Option<(usize, usize)>,
}

pub struct Scene<'a> {
    pub snap: &'a Snapshot,
    pub dirty: &'a [bool],
    pub full: bool,
    pub focused: bool,
    pub preedit: Option<&'a Preedit>,
    pub hover_link: Option<&'a str>,
    pub images: &'a [image::Image<'a>],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaddingStyle {
    pub min: (u32, u32),
    pub balance: bool,
    pub color: PaddingColor,
    pub debug: bool,
}

impl Default for PaddingStyle {
    fn default() -> Self {
        PaddingStyle { min: (0, 0), balance: false, color: PaddingColor::Background, debug: false }
    }
}

pub const DEBUG_PADDING: Rgb = Rgb { r: 255, g: 0, b: 0 };

#[derive(Debug)]
pub struct RenderError(pub String);

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub trait Renderer {
    fn cell_metrics(&self) -> CellMetrics;
    fn set_font_px(&mut self, px: f32);
    fn set_padding(&mut self, style: PaddingStyle);
    fn resize(&mut self, width: u32, height: u32);
    fn render(&mut self, scene: &Scene) -> Result<(), RenderError>;
    fn set_look(&mut self, look: paint::Look);
    fn memory(&self) -> String;
    fn set_fonts(&mut self, fonts: crate::font::Fonts);
    fn text_glyph(&mut self, c: char) -> bool;
    fn monospace_families(&mut self) -> Vec<String>;
}

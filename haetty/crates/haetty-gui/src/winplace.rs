use crate::tabsets::WindowRow;

#[derive(Clone, Debug, PartialEq)]
pub struct Mon {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub scale: f64,
    pub primary: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Px(u32, u32),
    Cells(u16, u16),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub monitor: Option<usize>,
    pub rel: Option<(i32, i32)>,
    pub size: Option<Size>,
    pub maximized: bool,
    pub scale: Option<f64>,
}

pub const SAME_SCALE: f64 = 0.01;

pub fn place(row: &WindowRow, mons: &[Mon], positions: bool) -> Place {
    let named = (!row.monitor.is_empty()).then(|| mons.iter().position(|m| m.name == row.monitor)).flatten();
    let target = named.or_else(|| mons.iter().position(|m| m.primary)).or((!mons.is_empty()).then_some(0));
    let cells = (row.cols > 0 && row.rows > 0).then_some(Size::Cells(row.cols, row.rows));
    let scale = target.filter(|_| positions).map(|i| mons[i].scale);
    let Some(m) = target.filter(|_| positions).map(|i| &mons[i]) else {
        return Place { monitor: target, rel: None, size: cells, maximized: row.maximized, scale };
    };
    let px = (row.width > 0 && row.height > 0 && (row.scale - m.scale).abs() < SAME_SCALE)
        .then_some(Size::Px(row.width, row.height));
    let rel = row.x.zip(row.y);
    Place { monitor: target, rel, size: px.or(cells), maximized: row.maximized, scale }
}

pub fn clamp(m: &Mon, rel: (i32, i32), size: (u32, u32)) -> ((i32, i32), (u32, u32)) {
    let (w, h) = (size.0.min(m.w), size.1.min(m.h));
    let axis = |origin: i32, off: i32, span: u32, len: u32| -> i32 {
        let lo = i64::from(origin);
        let hi = lo + i64::from(span) - i64::from(len);
        (lo + i64::from(off)).clamp(lo, hi.max(lo)) as i32
    };
    ((axis(m.x, rel.0, m.w, w), axis(m.y, rel.1, m.h, h)), (w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(name: &str, x: i32, y: i32, w: u32, h: u32, scale: f64, primary: bool) -> Mon {
        Mon { name: name.into(), x, y, w, h, scale, primary }
    }

    fn row(monitor: &str, at: Option<(i32, i32)>, cells: (u16, u16), px: (u32, u32), scale: f64) -> WindowRow {
        WindowRow {
            id: "w1".into(),
            x: at.map(|a| a.0),
            y: at.map(|a| a.1),
            cols: cells.0,
            rows: cells.1,
            width: px.0,
            height: px.1,
            monitor: monitor.into(),
            scale,
            ..WindowRow::default()
        }
    }

    fn two() -> Vec<Mon> {
        vec![mon("DP-1", 0, 0, 1920, 1080, 1.0, false), mon("HDMI-1", 1920, 0, 2560, 1440, 1.5, true)]
    }

    #[test]
    fn a_named_monitor_that_is_there_takes_the_window_at_its_saved_place_and_pixels() {
        let p = place(&row("DP-1", Some((120, 80)), (120, 36), (1210, 781), 1.0), &two(), true);
        assert_eq!(
            p,
            Place {
                monitor: Some(0),
                rel: Some((120, 80)),
                size: Some(Size::Px(1210, 781)),
                maximized: false,
                scale: Some(1.0)
            }
        );
        assert_eq!(clamp(&two()[0], (120, 80), (1210, 781)), ((120, 80), (1210, 781)));
        let q = place(&row("HDMI-1", Some((10, 20)), (100, 30), (1500, 900), 1.5), &two(), true);
        assert_eq!((q.monitor, q.size, q.scale), (Some(1), Some(Size::Px(1500, 900)), Some(1.5)));
        assert_eq!(clamp(&two()[1], (10, 20), (1500, 900)), ((1930, 20), (1500, 900)));
    }

    #[test]
    fn a_missing_monitor_puts_the_window_on_the_primary_one_clamped_inside_it() {
        let mons = two();
        let p = place(&row("HDMI-9", Some((3000, 2500)), (0, 0), (800, 600), 1.5), &mons, true);
        assert_eq!((p.monitor, p.rel, p.size), (Some(1), Some((3000, 2500)), Some(Size::Px(800, 600))));
        let ((x, y), (w, h)) = clamp(&mons[1], (3000, 2500), (800, 600));
        assert_eq!(((x, y), (w, h)), ((1920 + 2560 - 800, 1440 - 600), (800, 600)));
    }

    #[test]
    fn without_a_primary_monitor_the_first_one_is_taken() {
        let mons = vec![mon("screen", 0, 0, 1600, 1000, 1.0, false), mon("other", 1600, 0, 800, 600, 1.0, false)];
        let p = place(&row("HDMI-9", Some((3000, 2500)), (0, 0), (800, 600), 1.0), &mons, true);
        assert_eq!((p.monitor, p.size), (Some(0), Some(Size::Px(800, 600))));
        assert_eq!(clamp(&mons[0], (3000, 2500), (800, 600)), ((800, 400), (800, 600)));
        let none = place(&row("", None, (100, 30), (0, 0), 0.0), &mons, true);
        assert_eq!((none.monitor, none.rel, none.size), (Some(0), None, Some(Size::Cells(100, 30))));
    }

    #[test]
    fn an_offset_off_the_monitor_is_clamped_on_every_side() {
        let m = mon("DP-1", -1920, 200, 1920, 1080, 1.0, false);
        assert_eq!(clamp(&m, (-500, -40), (800, 600)), ((-1920, 200), (800, 600)));
        assert_eq!(clamp(&m, (1800, 1000), (800, 600)), ((-800, 680), (800, 600)));
        assert_eq!(clamp(&m, (300, 100), (800, 600)), ((-1620, 300), (800, 600)));
        assert_eq!(clamp(&m, (i32::MAX, i32::MIN), (800, 600)), ((-800, 200), (800, 600)));
    }

    #[test]
    fn a_window_larger_than_the_monitor_is_shrunk_to_it_at_its_corner() {
        let m = mon("eDP-1", 0, 0, 1366, 768, 1.0, true);
        assert_eq!(clamp(&m, (200, 100), (3000, 2000)), ((0, 0), (1366, 768)));
        assert_eq!(clamp(&m, (200, 100), (1000, 2000)), ((200, 0), (1000, 768)));
    }

    #[test]
    fn another_scale_restores_the_grid_in_cells_not_pixels() {
        let mons = vec![mon("screen", 0, 0, 1600, 1000, 1.0, false)];
        let p = place(&row("", None, (100, 30), (3000, 2000), 2.0), &mons, true);
        assert_eq!((p.size, p.scale), (Some(Size::Cells(100, 30)), Some(1.0)));
        let unknown = place(&row("screen", Some((5, 5)), (100, 30), (1000, 600), 0.0), &mons, true);
        assert_eq!((unknown.rel, unknown.size), (Some((5, 5)), Some(Size::Cells(100, 30))));
        let close = place(&row("screen", None, (100, 30), (1000, 600), 1.004), &mons, true);
        assert_eq!(close.size, Some(Size::Px(1000, 600)));
        let nothing = place(&row("screen", None, (0, 0), (1000, 600), 2.0), &mons, true);
        assert_eq!(nothing.size, None);
    }

    #[test]
    fn wayland_gets_no_position_and_the_size_in_cells() {
        let p = place(&row("DP-1", Some((120, 80)), (120, 36), (1210, 781), 1.0), &two(), false);
        assert_eq!(
            p,
            Place { monitor: Some(0), rel: None, size: Some(Size::Cells(120, 36)), maximized: false, scale: None }
        );
        let mixed = vec![mon("eDP-1", 0, 0, 2880, 1800, 2.0, false), mon("DP-1", 2880, 0, 1920, 1080, 1.0, false)];
        assert_eq!(place(&WindowRow::default(), &mixed, false).scale, None, "the first output's scale is a guess");
        assert_eq!(place(&row("eDP-1", None, (100, 30), (0, 0), 2.0), &mixed, false).scale, None);
        assert_eq!(place(&WindowRow::default(), &mixed, true).scale, Some(2.0));
        let px_only = place(&row("DP-1", Some((120, 80)), (0, 0), (1210, 781), 1.0), &two(), false);
        assert_eq!((px_only.rel, px_only.size), (None, None));
    }

    #[test]
    fn maximized_is_kept_with_the_last_normal_geometry() {
        let mut r = row("DP-1", Some((40, 30)), (120, 36), (1210, 781), 1.0);
        r.maximized = true;
        let p = place(&r, &two(), true);
        assert!(p.maximized);
        assert_eq!((p.rel, p.size), (Some((40, 30)), Some(Size::Px(1210, 781))));
        assert!(place(&r, &two(), false).maximized);
        assert!(place(&r, &[], true).maximized);
    }

    #[test]
    fn without_monitors_nothing_is_placed() {
        let p = place(&row("DP-1", Some((120, 80)), (120, 36), (1210, 781), 1.0), &[], true);
        assert_eq!(
            p,
            Place { monitor: None, rel: None, size: Some(Size::Cells(120, 36)), maximized: false, scale: None }
        );
        let empty = place(&WindowRow::default(), &[], true);
        assert_eq!((empty.size, empty.rel, empty.scale), (None, None, None));
    }
}

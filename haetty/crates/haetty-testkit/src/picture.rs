pub fn bounce(step: u32, span: u32) -> u32 {
    if span == 0 {
        return 0;
    }
    let along = step % (2 * span);
    if along <= span {
        along
    } else {
        2 * span - along
    }
}

pub fn frame(cols: u32, rows: u32, step: u32) -> Vec<String> {
    let rows = rows.max(2);
    let cols = cols.max(8);
    let field = rows - 1;
    let x = bounce(step, cols - 1);
    let y = bounce(step.wrapping_mul(2) / 3, field - 1);
    let mut out: Vec<String> = (0..field)
        .map(|r| {
            (0..cols)
                .map(|c| match (c == x, r == y, c == 0 || c == cols - 1) {
                    (true, true, _) => 'O',
                    (_, _, true) => '|',
                    _ => ' ',
                })
                .collect()
        })
        .collect();
    out.push(format!("{:<width$}", format!("frame {step:06}"), width = cols as usize));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ball_bounces_between_the_walls_and_comes_back() {
        let xs: Vec<u32> = (0..10).map(|s| bounce(s, 4)).collect();
        assert_eq!(xs, [0, 1, 2, 3, 4, 3, 2, 1, 0, 1]);
        assert_eq!(bounce(5, 0), 0);
    }

    #[test]
    fn a_frame_is_deterministic_has_one_ball_and_the_counter_on_the_last_row() {
        let a = frame(20, 6, 7);
        assert_eq!(a, frame(20, 6, 7));
        assert_eq!(a.len(), 6);
        assert!(a.iter().all(|r| r.chars().count() == 20));
        assert_eq!(a.iter().map(|r| r.matches('O').count()).sum::<usize>(), 1);
        assert!(a[5].starts_with("frame 000007"));
        assert_ne!(frame(20, 6, 7), frame(20, 6, 8));
    }
}

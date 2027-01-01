use std::time::Duration;

pub const LINE: Duration = Duration::from_secs(120);
pub const LOGIN: Duration = Duration::from_secs(60);
pub const ASK: Duration = Duration::from_secs(30);
pub const RUN: Duration = Duration::from_secs(30 * 60);
const SLACK: Duration = Duration::from_secs(15);
const MARGIN: Duration = Duration::from_secs(90);

pub const UNGRANTED: Duration = Duration::from_secs(LINE.as_secs() + SLACK.as_secs());
pub const GRANTED: Duration = Duration::from_secs(LOGIN.as_secs() + ASK.as_secs() + RUN.as_secs() + MARGIN.as_secs());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_daemon_s_two_waits_are_longer_than_what_a_window_may_take() {
        assert_eq!((UNGRANTED.as_secs(), GRANTED.as_secs()), (135, 33 * 60));
        assert!(UNGRANTED > LINE && GRANTED > LOGIN + ASK + RUN + Duration::from_secs(60));
    }
}

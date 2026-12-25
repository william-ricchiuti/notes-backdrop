//! Small decisions the app makes about when to draw and what to say, kept here (away from
//! AppKit) so they are tested on any machine.

use std::time::{Duration, Instant};

/// Why nobody can see the screens. Each ends on its own: waking the display doesn't
/// unlock the Mac.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AwayCause {
    /// The displays or the whole Mac went to sleep.
    Asleep,
    Locked,
    /// Fast user switching: another user's session has the screen.
    SwitchedOut,
}

/// Which [`AwayCause`]s hold now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Away {
    asleep: bool,
    locked: bool,
    switched_out: bool,
}

impl Away {
    pub fn any(self) -> bool {
        self.asleep || self.locked || self.switched_out
    }

    pub fn begin(&mut self, cause: AwayCause) {
        match cause {
            AwayCause::Asleep => self.asleep = true,
            AwayCause::Locked => self.locked = true,
            AwayCause::SwitchedOut => self.switched_out = true,
        }
    }

    /// The end of one cause. Unlocking, or a session coming back, takes someone at an awake
    /// screen, so those end everything, in case another notification was missed.
    pub fn end(&mut self, cause: AwayCause) {
        match cause {
            AwayCause::Asleep => self.asleep = false,
            AwayCause::Locked | AwayCause::SwitchedOut => *self = Away::default(),
        }
    }
}

/// When to look again at a screen that still owes a drawing: after a second, then half as
/// often each time, down to once a minute. Notifications do the real work (and start it
/// over); this only covers a missed one, so it must not keep the Mac awake all day.
#[derive(Debug, Clone, Copy, Default)]
pub struct Recheck {
    at: Option<Instant>,
    tries: u32,
}

impl Recheck {
    const MAX: Duration = Duration::from_secs(60);

    fn delay(tries: u32) -> Duration {
        Duration::from_secs(1 << tries.min(6)).min(Self::MAX)
    }

    /// Whether to look now. The first call only starts the clock.
    pub fn due(&mut self, now: Instant) -> bool {
        let due = match self.at {
            Some(at) if now < at => return false,
            Some(_) => {
                self.tries += 1;
                true
            }
            None => false,
        };
        self.at = Some(now + Self::delay(self.tries));
        due
    }

    /// The next time [`due`](Self::due) is true.
    pub fn at(&self) -> Option<Instant> {
        self.at
    }

    pub fn reset(&mut self) {
        *self = Recheck::default();
    }
}

/// Whether the new `ignorePaths` hides something the old one didn't.
pub fn hides_more(old: &[String], new: &[String]) -> bool {
    new.iter().any(|p| !p.trim().is_empty() && !old.contains(p))
}

/// Whether a wallpaper window (x, y, width, height in points) isn't where it should be. A
/// point of slack, for sizes that aren't whole points at the display's scale.
pub fn misplaced(window: [f64; 4], display: [f64; 4]) -> bool {
    window.iter().zip(&display).any(|(a, b)| (a - b).abs() > 1.0)
}

/// The alert (title, text) for an app with the old bundle id that is running next to this
/// one. The App Store version is called Notes Backdrop as well but keeps the old id, so
/// `name` (what macOS calls the running app) tells which it is; `file` is its file name.
pub fn other_app_notice(name: Option<&str>, file: Option<&str>) -> (String, String) {
    const OLD: &str = "Constellate";
    let name = name.map(str::trim).filter(|n| !n.is_empty()).unwrap_or(OLD);
    if name.starts_with("Notes Backdrop") {
        return (
            "Notes Backdrop is open twice".into(),
            "The App Store version is running too, and both draw the wallpaper. Keep one: quit the other from its \
             menu-bar icon and turn off its Start at Login."
                .into(),
        );
    }
    let file = file.map(str::to_string).unwrap_or_else(|| format!("{name}.app"));
    (
        format!("{name} is still running"),
        format!(
            "Notes Backdrop replaces {name}. Quit {name} from its menu-bar icon, then move {file} from Applications \
             to the Bin, so the two don't both draw the wallpaper."
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waking_the_display_does_not_unlock_the_mac() {
        let mut a = Away::default();
        assert!(!a.any());
        a.begin(AwayCause::Locked);
        a.begin(AwayCause::Asleep);
        a.end(AwayCause::Asleep);
        assert!(a.any(), "awake but still locked");
        a.end(AwayCause::Locked);
        assert!(!a.any());
        // Another user's session: a system wake isn't ours.
        a.begin(AwayCause::SwitchedOut);
        a.end(AwayCause::Asleep);
        assert!(a.any());
        a.end(AwayCause::SwitchedOut);
        assert!(!a.any());
        // The display's wake was missed: unlocking still brings the wallpaper back.
        a.begin(AwayCause::Asleep);
        a.begin(AwayCause::Locked);
        a.end(AwayCause::Locked);
        assert!(!a.any());
    }

    #[test]
    fn rechecks_thin_out_to_once_a_minute() {
        let start = Instant::now();
        let mut r = Recheck::default();
        assert!(!r.due(start));
        let mut waits = Vec::new();
        let mut now = start;
        for _ in 0..9 {
            let at = r.at().unwrap();
            assert!(!r.due(now), "not before its time");
            waits.push((at - now).as_secs());
            now = at;
            assert!(r.due(now));
        }
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
        r.reset();
        assert_eq!(r.at(), None);
        assert!(!r.due(now));
        assert_eq!(r.at(), Some(now + Duration::from_secs(1)));
    }

    #[test]
    fn hiding_something_new() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(hides_more(&l(&[]), &l(&["Private"])));
        assert!(hides_more(&l(&["Private"]), &l(&["Work"])));
        assert!(!hides_more(&l(&["Private", "Work"]), &l(&["Work"])), "showing more again");
        assert!(!hides_more(&l(&["Private"]), &l(&["Private", ""])));
    }

    #[test]
    fn windows_out_of_place() {
        let d = [1512.0, 0.0, 2560.0, 1440.0];
        assert!(!misplaced(d, d));
        assert!(!misplaced([1512.0, 0.5, 2560.0, 1439.5], d));
        assert!(misplaced([0.0, 0.0, 2560.0, 1440.0], d));
        assert!(misplaced([1512.0, 0.0, 1512.0, 982.0], d));
    }

    #[test]
    fn the_app_store_version_is_not_constellate() {
        let (title, text) = other_app_notice(Some("Notes Backdrop"), Some("Notes Backdrop.app"));
        assert!(!format!("{title}{text}").contains("Constellate") && !text.contains("Bin"));
        assert!(text.contains("App Store"));
        let (title, text) = other_app_notice(Some("Constellate"), Some("Constellate 2.app"));
        assert_eq!(title, "Constellate is still running");
        assert!(text.contains("move Constellate 2.app from Applications"));
        assert!(other_app_notice(None, None).1.contains("Constellate.app"));
    }
}

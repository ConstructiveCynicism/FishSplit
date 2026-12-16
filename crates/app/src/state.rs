//! What the reader has reported, shared between the reader's thread and the window.

use std::sync::{Arc, Mutex};

use fish_data::{
    FISH, FISH_COUNT,
    protocol::{
        KEY_CASTING, KEY_CAUGHT, KEY_HELLO, KEY_SCENE, KEY_STATUS, STATUS_ATTACHED,
        STATUS_ATTACHING, STATUS_UNMAPPED, STATUS_WAITING, decode_caught, hello_matches,
    },
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// The reader has not said anything yet.
    Starting,
    /// No Silksong process.
    Waiting,
    /// Silksong is starting; Mono is not resolved yet.
    Attaching,
    /// Live.
    Attached,
    /// Attached, but this build does not know where catches are kept.
    Unmapped,
    /// `--demo`: made-up catches, no game.
    Demo,
    /// The reader could not be run, or stopped.
    Failed(String),
}

#[derive(Debug)]
pub struct Tracker {
    pub link: Link,
    /// The scene Hornet is in; empty on the menu or when not attached.
    pub scene: String,
    /// Times each fish has been caught, when the reader can tell.
    pub caught: Option<[u32; FISH_COUNT]>,
    /// Whether the line is out, when the reader can tell.
    pub casting: Option<bool>,
    /// Casts seen since the tool started or the count was last reset.
    pub casts: u32,
}

pub type Shared = Arc<Mutex<Tracker>>;

impl Tracker {
    pub fn new() -> Self {
        Self { link: Link::Starting, scene: String::new(), caught: None, casting: None, casts: 0 }
    }

    pub fn shared() -> Shared {
        Arc::new(Mutex::new(Self::new()))
    }

    /// Everything worth a line goes to the log file; the window shows none of it.
    pub fn log(&mut self, line: impl Into<String>) {
        crate::logfile::write(&line.into());
    }

    pub fn fail(&mut self, why: impl Into<String>) {
        let why = why.into();
        self.log(why.clone());
        self.link = Link::Failed(why);
        self.scene.clear();
        self.caught = None;
        self.casting = None;
    }

    /// One protocol variable from the reader. Returns whether anything changed.
    pub fn set_variable(&mut self, key: &str, value: &str) -> bool {
        if matches!(self.link, Link::Failed(_)) {
            return false;
        }
        match key {
            KEY_HELLO if !hello_matches(value) => {
                self.fail(format!(
                    "the reader speaks {value:?}, this build expects {:?}",
                    fish_data::protocol::hello()
                ));
            }
            KEY_HELLO => {}
            KEY_STATUS => {
                self.link = match value {
                    STATUS_WAITING => Link::Waiting,
                    STATUS_ATTACHING => Link::Attaching,
                    STATUS_ATTACHED => Link::Attached,
                    STATUS_UNMAPPED => Link::Unmapped,
                    other => {
                        self.log(format!("unknown reader status {other:?}"));
                        return true;
                    }
                };
                self.log(format!("reader: {value}"));
            }
            KEY_SCENE => self.scene = value.to_owned(),
            KEY_CASTING => {
                let now = match value {
                    "1" => Some(true),
                    "0" => Some(false),
                    _ => None,
                };
                // Only a line seen in and then out is a cast: one already out when the tool
                // starts, or when the game comes back, was thrown before anyone was counting.
                if self.casting == Some(false) && now == Some(true) {
                    self.casts += 1;
                    self.log(format!("cast {}", self.casts));
                }
                self.casting = now;
            }
            KEY_CAUGHT => {
                let now = decode_caught(value);
                self.log_catches(now.as_ref());
                self.caught = now;
            }
            _ => return false,
        }
        true
    }

    /// The log's record of a run: each new fish, and whenever the whole picture changes (a
    /// save loaded, the game no longer readable).
    fn log_catches(&mut self, now: Option<&[u32; FISH_COUNT]>) {
        let total = |counts: &[u32; FISH_COUNT]| counts.iter().filter(|&&c| c > 0).count();
        let summary = |counts: &[u32; FISH_COUNT]| {
            let names: Vec<_> =
                (0..FISH_COUNT).filter(|&i| counts[i] > 0).map(|i| FISH[i].name).collect();
            format!("catches: {}/{FISH_COUNT} {}", names.len(), names.join(", "))
        };
        match (self.caught, now) {
            (Some(_), None) => self.log("catches: cannot be read"),
            (None, Some(now)) => self.log(summary(now)),
            (Some(before), Some(now)) => {
                let new: Vec<_> =
                    (0..FISH_COUNT).filter(|&i| before[i] == 0 && now[i] > 0).collect();
                let lost = (0..FISH_COUNT).any(|i| before[i] > 0 && now[i] == 0);
                if lost || new.len() > 3 {
                    self.log(summary(now));
                } else {
                    let mut count = total(&before);
                    for i in new {
                        count += 1;
                        self.log(format!("caught: {} ({count}/{FISH_COUNT})", FISH[i].name));
                    }
                }
            }
            (None, None) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use fish_data::protocol::{encode_caught, hello};

    use super::*;

    #[test]
    fn a_cast_is_the_line_going_out() {
        let mut t = Tracker::new();
        // Already out when the tool starts: thrown before anyone was counting.
        t.set_variable(KEY_CASTING, "1");
        assert_eq!(t.casts, 0);
        t.set_variable(KEY_CASTING, "0");
        t.set_variable(KEY_CASTING, "1");
        t.set_variable(KEY_CASTING, "0");
        t.set_variable(KEY_CASTING, "1");
        assert_eq!(t.casts, 2);
        // The game closing and coming back mid-cast is not a cast either.
        t.set_variable(KEY_CASTING, "");
        t.set_variable(KEY_CASTING, "1");
        assert_eq!(t.casts, 2);
    }

    #[test]
    fn follows_the_reader() {
        let mut t = Tracker::new();
        t.set_variable(KEY_HELLO, &hello());
        t.set_variable(KEY_STATUS, STATUS_ATTACHED);
        t.set_variable(KEY_SCENE, "Greymoor_15");
        let mut counts = [0; FISH_COUNT];
        counts[4] = 2;
        t.set_variable(KEY_CAUGHT, &encode_caught(&counts));
        assert_eq!(t.link, Link::Attached);
        assert_eq!(t.scene, "Greymoor_15");
        assert_eq!(t.caught, Some(counts));

        t.set_variable(KEY_CAUGHT, "");
        assert_eq!(t.caught, None);
    }

    #[test]
    fn a_reader_for_another_table_is_refused_for_good() {
        let mut t = Tracker::new();
        t.set_variable(KEY_HELLO, "1:deadbeef");
        assert!(matches!(t.link, Link::Failed(_)));
        t.set_variable(KEY_STATUS, STATUS_ATTACHED);
        t.set_variable(KEY_CAUGHT, &encode_caught(&[1; FISH_COUNT]));
        assert!(matches!(t.link, Link::Failed(_)));
        assert_eq!(t.caught, None);
    }
}

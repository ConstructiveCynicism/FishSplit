//! What the reader has reported, shared between the reader's thread and the window.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use fish_data::{
    FISH_COUNT,
    protocol::{
        KEY_CAUGHT, KEY_HELLO, KEY_SCENE, KEY_STATUS, STATUS_ATTACHED, STATUS_ATTACHING,
        STATUS_UNMAPPED, STATUS_WAITING, decode_caught, hello_matches,
    },
};

const LOG_LINES: usize = 200;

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
    pub log: VecDeque<String>,
}

pub type Shared = Arc<Mutex<Tracker>>;

impl Tracker {
    pub fn new() -> Self {
        Self { link: Link::Starting, scene: String::new(), caught: None, log: VecDeque::new() }
    }

    pub fn shared() -> Shared {
        Arc::new(Mutex::new(Self::new()))
    }

    pub fn log(&mut self, line: impl Into<String>) {
        if self.log.len() == LOG_LINES {
            self.log.pop_front();
        }
        self.log.push_back(line.into());
    }

    pub fn fail(&mut self, why: impl Into<String>) {
        let why = why.into();
        self.log(why.clone());
        self.link = Link::Failed(why);
        self.scene.clear();
        self.caught = None;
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
            KEY_CAUGHT => self.caught = decode_caught(value),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use fish_data::protocol::{encode_caught, hello};

    use super::*;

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

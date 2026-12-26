//! What the reader has reported, shared between the reader's thread and the window.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use fish_data::{
    FISH, FISH_COUNT, Lure,
    protocol::{
        KEY_CASTING, KEY_CAUGHT, KEY_HELLO, KEY_LANDED, KEY_LURE, KEY_PAUSED, KEY_ROD, KEY_SAVE,
        KEY_SCENE, KEY_STATUS, STATUS_ATTACHED, STATUS_ATTACHING, STATUS_MENU, STATUS_UNMAPPED,
        STATUS_WAITING, Save, decode_caught, hello_matches,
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
    /// The game is up but no save is being played. The tally stands as the last one left it.
    Menu,
    /// Live.
    Attached,
    /// Attached, but this build does not know where catches are kept.
    Unmapped,
    /// `--demo`: made-up catches, no game.
    Demo,
    /// A build that does not read the game.
    #[cfg(not(feature = "memory"))]
    Hand,
    /// The reader could not be run, or stopped.
    Failed(String),
}

#[derive(Debug)]
pub struct Tracker {
    pub link: Link,
    /// The scene Hornet is in, or was when the save was left.
    pub scene: String,
    /// Whether the fishing rod is equipped, or was when the save was left. `None` is the reader
    /// having given up on reading it; until it has said anything the rod counts as not equipped,
    /// or the pools would flash up as a save loads.
    pub rod: Option<bool>,
    /// The lure on the line, once the reader has read it.
    pub lure: Option<Lure>,
    /// Times each fish has been caught, when the reader can tell.
    pub caught: Option<[u32; FISH_COUNT]>,
    /// Times each fish has been clicked. Only used while `caught` is `None`.
    pub marks: [u32; FISH_COUNT],
    /// Fish seen coming out of the water and not picked up since: catches the inventory never
    /// hears of. Kept in memory only, like the casts.
    pub left: [u32; FISH_COUNT],
    /// The reader's own count of fish out of the water, as last heard.
    landed: [u32; FISH_COUNT],
    /// The slot of the save being played, or of the last one that was.
    slot: Option<i32>,
    /// Whether the line is out, when the reader can tell.
    pub casting: Option<bool>,
    /// Whether the game's time is standing still, when the reader can tell.
    paused: Option<bool>,
    /// Casts seen since the tool started, another save was begun or the count was last reset.
    pub casts: u32,
    /// How long the line has been out with the game's time running, up to when it last was.
    line_time: Duration,
    /// Since when the line has been out with the game's time running, while it is.
    line_since: Option<Instant>,
    /// The reader is of another build: starting it again would change nothing.
    mismatched: bool,
}

pub type Shared = Arc<Mutex<Tracker>>;

/// Called after something outside the window's own thread changes, to get it repainted.
pub type Notify = Arc<dyn Fn() + Send + Sync>;

impl Tracker {
    pub fn new() -> Self {
        Self {
            link: Link::Starting,
            scene: String::new(),
            rod: Some(false),
            lure: None,
            caught: None,
            marks: [0; FISH_COUNT],
            left: [0; FISH_COUNT],
            landed: [0; FISH_COUNT],
            slot: None,
            casting: None,
            paused: None,
            casts: 0,
            line_time: Duration::ZERO,
            line_since: None,
            mismatched: false,
        }
    }

    pub fn shared() -> Shared {
        Arc::new(Mutex::new(Self::new()))
    }

    /// Everything worth a line goes to the log file; the window shows none of it.
    pub fn log(&mut self, line: impl Into<String>) {
        crate::logfile::write(&line.into());
    }

    /// The reader is gone. What was caught stands, as it does with the game closed: the dot
    /// says it is no longer live.
    pub fn fail(&mut self, why: impl Into<String>) {
        let why = why.into();
        self.log(why.clone());
        self.link = Link::Failed(why);
        self.scene.clear();
        self.rod = Some(false);
        self.lure = None;
        self.casting = None;
        self.paused = None;
        self.line(false, Instant::now());
    }

    /// A new reader is about to be started in place of one that stopped. False when that
    /// cannot help.
    pub fn restart(&mut self) -> bool {
        if !self.mismatched {
            self.link = Link::Starting;
        }
        !self.mismatched
    }

    /// The time the line has been out since the cast counter was last at zero, less any spent
    /// with the game paused. The reader looks twenty times a second, so it is good to about a
    /// twentieth.
    pub fn line_out(&self) -> Duration {
        self.line_time + self.line_since.map_or(Duration::ZERO, |since| since.elapsed())
    }

    /// Whether that time is running: the line is out and the game is not paused. Not knowing
    /// whether it is paused counts as not.
    pub fn line_running(&self) -> bool {
        self.casting == Some(true) && self.paused != Some(true)
    }

    /// Times a fish has been caught, the ones left lying included. Those only count for a fish
    /// the game has as caught: one that was never picked up is not in the journal.
    pub fn times(&self, fish: usize) -> u32 {
        times(self.caught.as_ref(), &self.marks, &self.left, fish)
    }

    fn line(&mut self, out: bool, at: Instant) {
        match (self.line_since, out) {
            (None, true) => self.line_since = Some(at),
            (Some(since), false) => {
                self.line_time += at.duration_since(since);
                self.line_since = None;
            }
            _ => {}
        }
    }

    /// The cast counter and the line's time start over together.
    pub fn reset_casts(&mut self) {
        self.casts = 0;
        self.line_time = Duration::ZERO;
        self.line_since = self.line_since.map(|_| Instant::now());
    }

    /// The scene whose pools are to be shown: none while the fishing rod is not equipped. If that
    /// cannot be read (a game update, say) they are shown, rather than lost mid-run.
    pub fn fishing_in(&self) -> &str {
        if self.rod == Some(false) { "" } else { &self.scene }
    }

    /// Whether a save is being played without the fishing rod equipped, or was when it was left.
    /// Before any save has been entered nothing is known of the rod, so this is false.
    pub fn rod_off(&self) -> bool {
        self.slot.is_some() && self.rod == Some(false) && !matches!(self.link, Link::Failed(_))
    }

    /// A catch put in by hand, which took a cast.
    pub fn mark(&mut self, fish: usize) {
        self.marks[fish] += 1;
        self.casts += 1;
    }

    /// Takes back every catch of a fish put in by hand, and their casts.
    pub fn unmark(&mut self, fish: usize) {
        // The counter may have been reset since.
        self.casts = self.casts.saturating_sub(self.marks[fish]);
        self.marks[fish] = 0;
    }

    pub fn unmark_all(&mut self) {
        (0..FISH_COUNT).for_each(|fish| self.unmark(fish));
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
                self.mismatched = true;
            }
            KEY_STATUS => {
                self.link = match value {
                    STATUS_WAITING => Link::Waiting,
                    STATUS_ATTACHING => Link::Attaching,
                    STATUS_MENU => Link::Menu,
                    STATUS_ATTACHED => Link::Attached,
                    STATUS_UNMAPPED => Link::Unmapped,
                    other => {
                        self.log(format!("unknown reader status {other:?}"));
                        return true;
                    }
                };
                self.log(format!("reader: {value}"));
            }
            KEY_SAVE => {
                // Empty on leaving a save: whether to start over depends on what comes next.
                if let Some(save) = Save::decode(value) {
                    self.enter(save);
                }
            }
            KEY_SCENE => self.scene = value.to_owned(),
            KEY_CASTING => {
                let now = flag(value);
                // Only a line seen in and then out is a cast: one already out when the tool
                // starts, or when the game comes back, was thrown before anyone was counting.
                if self.casting == Some(false) && now == Some(true) {
                    self.casts += 1;
                    self.log(format!("cast {}", self.casts));
                }
                self.casting = now;
                self.line(self.line_running(), Instant::now());
            }
            KEY_PAUSED => {
                self.paused = flag(value);
                self.line(self.line_running(), Instant::now());
            }
            // A reader starts its count from nothing.
            KEY_HELLO => self.landed = [0; FISH_COUNT],
            KEY_LANDED => {
                if let Some(now) = decode_caught(value) {
                    for fish in 0..FISH_COUNT {
                        let more = now[fish].saturating_sub(self.landed[fish]);
                        if more > 0 {
                            self.left[fish] = self.left[fish].saturating_add(more);
                            self.log(format!("out of the water: {}", FISH[fish].name));
                        }
                    }
                    self.landed = now;
                }
            }
            KEY_ROD => {
                self.rod = flag(value);
                self.log(match self.rod {
                    Some(true) => "rod: equipped",
                    Some(false) => "rod: not equipped, hiding the room's pools",
                    None => "rod: cannot be read, showing the room's pools regardless",
                });
            }
            KEY_LURE => {
                self.lure = value.parse().ok().map(Lure::from_state);
                self.log(format!("lure: {:?}", self.lure));
            }
            KEY_CAUGHT => {
                let now = decode_caught(value);
                self.log_catches(now.as_ref());
                // A fish that has reached the inventory was picked up.
                if let (Some(before), Some(now)) = (&self.caught, &now) {
                    for fish in 0..FISH_COUNT {
                        let picked_up = now[fish].saturating_sub(before[fish]);
                        self.left[fish] = self.left[fish].saturating_sub(picked_up);
                    }
                }
                self.caught = now;
            }
            _ => return false,
        }
        true
    }

    /// A save is being played again. Resuming the one that was left carries on; another slot, or
    /// a new game (in a slot whose save was deleted, say), starts everything over. The scene and
    /// the catches need nothing here: the reader reports the save's own straight after this.
    fn enter(&mut self, save: Save) {
        if save.new || self.slot.is_some_and(|slot| slot != save.slot) {
            self.log(format!("save: slot {}, starting over", save.slot));
            self.reset_casts();
            self.marks = [0; FISH_COUNT];
            self.left = [0; FISH_COUNT];
        } else {
            self.log(format!("save: slot {}", save.slot));
        }
        self.slot = Some(save.slot);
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
            // Said each time the reader says it: nothing on screen but the dot's colour does.
            (None, None) => self.log("catches: cannot be read"),
        }
    }
}

/// [`Tracker::times`], from its parts.
pub fn times(
    caught: Option<&[u32; FISH_COUNT]>,
    marks: &[u32; FISH_COUNT],
    left: &[u32; FISH_COUNT],
    fish: usize,
) -> u32 {
    match caught {
        Some(caught) if caught[fish] > 0 => caught[fish].saturating_add(left[fish]),
        Some(_) => 0,
        None => marks[fish],
    }
}

/// A yes or no from the reader; `None` is that it cannot tell.
fn flag(value: &str) -> Option<bool> {
    match value {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use fish_data::protocol::{encode_caught, hello};

    use super::*;

    #[test]
    fn catches_by_hand_bring_and_take_their_casts() {
        let mut t = Tracker::new();
        t.casts = 5;
        t.mark(3);
        t.mark(3);
        t.mark(4);
        assert_eq!((t.marks[3], t.marks[4], t.casts), (2, 1, 8));
        t.unmark(3);
        assert_eq!((t.marks[3], t.marks[4], t.casts), (0, 1, 6));
        t.unmark(3);
        assert_eq!(t.casts, 6);
        t.unmark_all();
        assert_eq!((t.marks[4], t.casts), (0, 5));
        // Reset in between: there is nothing left to take back.
        t.mark(4);
        t.casts = 0;
        t.unmark(4);
        assert_eq!(t.casts, 0);
    }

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

    /// A tracker some way into a run on slot 2, back at the menu.
    fn left_slot_2() -> Tracker {
        let mut t = Tracker::new();
        t.set_variable(KEY_SAVE, "2");
        t.set_variable(KEY_STATUS, STATUS_ATTACHED);
        t.set_variable(KEY_SCENE, "Greymoor_15");
        t.set_variable(KEY_CAUGHT, &encode_caught(&[1; FISH_COUNT]));
        t.set_variable(KEY_CASTING, "0");
        t.set_variable(KEY_CASTING, "1");
        t.set_variable(KEY_SAVE, "");
        t.set_variable(KEY_STATUS, STATUS_MENU);
        t.set_variable(KEY_CASTING, "");
        t
    }

    #[test]
    fn the_rod_counts_as_off_only_once_in_a_save() {
        let mut t = Tracker::new();
        t.set_variable(KEY_STATUS, STATUS_MENU);
        assert!(!t.rod_off());
        t.set_variable(KEY_SAVE, "2");
        t.set_variable(KEY_STATUS, STATUS_ATTACHED);
        t.set_variable(KEY_ROD, "0");
        assert!(t.rod_off());
        t.set_variable(KEY_ROD, "1");
        assert!(!t.rod_off());
        // What was on screen when the save was left stays there.
        t.set_variable(KEY_SAVE, "");
        t.set_variable(KEY_STATUS, STATUS_MENU);
        assert!(!t.rod_off());
        // Not knowing is no reason to hide everything.
        t.set_variable(KEY_ROD, "");
        assert!(!t.rod_off());
    }

    #[test]
    fn the_lure_is_unknown_until_it_is_read() {
        let mut t = Tracker::new();
        assert_eq!(t.lure, None);
        t.set_variable(KEY_LURE, "2");
        assert_eq!(t.lure, Some(Lure::Lifeblood));
        t.set_variable(KEY_LURE, "1");
        assert_eq!(t.lure, Some(Lure::Lava));
        t.fail("gone");
        assert_eq!(t.lure, None);
    }

    #[test]
    fn a_reader_that_stops_leaves_the_tally_and_can_be_started_again() {
        let mut t = left_slot_2();
        t.fail("stopped");
        assert!(matches!(t.link, Link::Failed(_)));
        assert_eq!(t.caught, Some([1; FISH_COUNT]));
        // Nothing gets through until a new one is started.
        assert!(!t.set_variable(KEY_SCENE, "Tut_02"));
        assert!(t.restart());
        t.set_variable(KEY_HELLO, &hello());
        t.set_variable(KEY_STATUS, STATUS_ATTACHED);
        assert_eq!(t.link, Link::Attached);

        // One from another build would only say the same again.
        t.set_variable(KEY_HELLO, "0:00000000");
        assert!(!t.restart());
        assert!(matches!(t.link, Link::Failed(_)));
    }

    #[test]
    fn the_line_is_timed_while_it_is_out() {
        let mut t = Tracker::new();
        let start = Instant::now();
        let at = |secs| start + Duration::from_secs(secs);
        t.line(true, at(0));
        t.line(true, at(1));
        t.line(false, at(5));
        t.line(false, at(6));
        t.line(true, at(10));
        t.line(false, at(12));
        assert_eq!(t.line_out(), Duration::from_secs(7));
        t.reset_casts();
        assert_eq!(t.line_out(), Duration::ZERO);
        // Counting while it is out, and stopped when the game is lost.
        t.set_variable(KEY_CASTING, "1");
        std::thread::sleep(Duration::from_millis(20));
        assert!(t.line_out() >= Duration::from_millis(20));
        t.fail("gone");
        let stood = t.line_out();
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(t.line_out(), stood);
    }

    #[test]
    fn the_line_is_not_timed_while_the_game_is_paused() {
        let mut t = Tracker::new();
        t.set_variable(KEY_CASTING, "1");
        assert!(t.line_running());
        t.set_variable(KEY_PAUSED, "1");
        assert!(!t.line_running());
        let stood = t.line_out();
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(t.line_out(), stood);
        // Pausing with the line out and carrying on is still the one cast.
        t.set_variable(KEY_PAUSED, "0");
        assert!(t.line_running());
        assert_eq!(t.casts, 0);
        std::thread::sleep(Duration::from_millis(5));
        assert!(t.line_out() > stood);
        // Not knowing is no reason to stop the clock.
        t.set_variable(KEY_PAUSED, "");
        assert!(t.line_running());
    }

    #[test]
    fn a_fish_left_lying_is_a_catch_of_a_fish_already_caught() {
        let landed = |fish: usize, times: u32| {
            let mut counts = [0; FISH_COUNT];
            counts[fish] = times;
            encode_caught(&counts)
        };
        let mut t = Tracker::new();
        t.set_variable(KEY_HELLO, &hello());
        t.set_variable(KEY_SAVE, "2");
        t.set_variable(KEY_CAUGHT, &landed(4, 0));
        t.set_variable(KEY_LANDED, &landed(4, 0));
        // Out of the water, but not in the journal until it is picked up.
        t.set_variable(KEY_LANDED, &landed(4, 1));
        assert_eq!((t.times(4), t.left[4]), (0, 1));
        t.set_variable(KEY_CAUGHT, &landed(4, 1));
        assert_eq!((t.times(4), t.left[4]), (1, 0));
        // Two more, of which one is picked up.
        t.set_variable(KEY_LANDED, &landed(4, 3));
        assert_eq!(t.times(4), 3);
        t.set_variable(KEY_CAUGHT, &landed(4, 2));
        assert_eq!((t.times(4), t.left[4]), (3, 1));
        // Handed in at the board: the inventory is emptied, which is no fish picked up.
        t.set_variable(KEY_CAUGHT, &landed(4, 1));
        assert_eq!(t.times(4), 2);
        // A reader started again counts from nothing, which is no fish either.
        t.set_variable(KEY_HELLO, &hello());
        t.set_variable(KEY_LANDED, &landed(4, 0));
        t.set_variable(KEY_LANDED, &landed(4, 1));
        assert_eq!(t.left[4], 2);
        // Another save starts over.
        t.set_variable(KEY_SAVE, "");
        t.set_variable(KEY_SAVE, "3");
        assert_eq!(t.left[4], 0);
    }

    #[test]
    fn the_menu_keeps_the_tally() {
        let t = left_slot_2();
        assert_eq!(t.link, Link::Menu);
        assert_eq!(t.caught, Some([1; FISH_COUNT]));
        assert_eq!(t.scene, "Greymoor_15");
        assert_eq!(t.casts, 1);
    }

    #[test]
    fn pools_show_only_with_the_rod_equipped() {
        let mut t = Tracker::new();
        t.set_variable(KEY_SCENE, "Greymoor_15");
        assert_eq!(t.fishing_in(), "");
        t.set_variable(KEY_ROD, "0");
        assert_eq!(t.fishing_in(), "");
        // Unreadable: better shown than lost.
        t.set_variable(KEY_ROD, "");
        assert_eq!(t.fishing_in(), "Greymoor_15");
        t.set_variable(KEY_ROD, "1");
        assert_eq!(t.fishing_in(), "Greymoor_15");
        // Quitting out leaves them up.
        t.set_variable(KEY_SAVE, "");
        t.set_variable(KEY_STATUS, STATUS_MENU);
        assert_eq!(t.fishing_in(), "Greymoor_15");
    }

    #[test]
    fn resuming_the_same_save_carries_on() {
        let mut t = left_slot_2();
        t.set_variable(KEY_SAVE, "2");
        assert_eq!(t.casts, 1);
        // The game closed and started again in between.
        t.set_variable(KEY_SAVE, "");
        t.set_variable(KEY_STATUS, STATUS_WAITING);
        assert_eq!(t.caught, Some([1; FISH_COUNT]));
        t.set_variable(KEY_SAVE, "2");
        assert_eq!(t.casts, 1);
    }

    #[test]
    fn another_save_or_a_new_game_starts_over() {
        for save in ["3", "3:new", "2:new"] {
            let mut t = left_slot_2();
            t.marks[0] = 1;
            t.set_variable(KEY_SAVE, save);
            assert_eq!(t.casts, 0, "{save}");
            assert_eq!(t.marks[0], 0, "{save}");
        }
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

//! Global hotkeys: they fire while the game has focus, which is the whole point.
//!
//! The hook's callback runs on the hook's own thread. It only sends the action and wakes the
//! window; everything else happens on the UI thread.
//!
//! A new hotkey is captured through the same hook, not from the window's key events: egui
//! reports Numpad 1 as plain 1, and what the hook saw is certain to be what it will match.

use std::sync::mpsc::{self, Receiver, Sender};

use livesplit_hotkey::{
    Error, Hook, Hotkey,
    KeyCode::{self, *},
    KeyCodeClass, Modifiers,
};

use crate::{config::Hotkeys, logfile, state::Notify, view::Action};

#[derive(Default)]
pub struct Bindings {
    /// `None` when the platform refused a hook (see `problems`).
    hook: Option<Hook>,
    registered: Vec<Hotkey>,
    /// Where the next key pressed arrives while one is being captured.
    capture: Option<Receiver<Hotkey>>,
    /// What could not be bound and why, for the settings window.
    pub problems: Vec<String>,
}

impl Bindings {
    pub fn new() -> Self {
        let mut problems = Vec::new();
        let hook = Hook::new()
            .map_err(|e| problems.push(format!("global hotkeys are unavailable: {e}")))
            .ok();
        problems.iter().for_each(|problem| logfile::write(problem));
        Self { hook, problems, ..Self::default() }
    }

    fn clear(&mut self) {
        self.capture = None;
        if let Some(hook) = &self.hook {
            for key in self.registered.drain(..) {
                let _ = hook.unregister(key);
            }
        }
    }

    /// Listens for the next key instead of the config's hotkeys, until `rebind`.
    pub fn capture(&mut self, notify: &Notify) {
        self.clear();
        let Some(hook) = &self.hook else { return };
        let (pressed, capture) = mpsc::channel();
        // The hook cannot be asked for "any key", so every one is registered.
        for key in capturable() {
            let (pressed, notify) = (pressed.clone(), notify.clone());
            let bound = hook.register(key, move || {
                let _ = pressed.send(key);
                notify();
            });
            if bound.is_ok() {
                self.registered.push(key);
            }
        }
        self.capture = Some(capture);
    }

    /// The first key pressed since `capture`.
    pub fn captured(&self) -> Option<Hotkey> {
        self.capture.as_ref()?.try_recv().ok()
    }

    /// Whether there is a hook to bind or capture anything with.
    pub fn available(&self) -> bool {
        self.hook.is_some()
    }

    /// A hotkey as a runner would say it: "Ctrl + Numpad 1", with letters as the keyboard's
    /// own layout has them.
    pub fn label(&self, key: Hotkey) -> String {
        let name = key_name(key.key_code, self.hook.as_ref());
        if key.modifiers.is_empty() { name } else { format!("{} + {name}", key.modifiers) }
    }

    /// Drops every binding, or the capture, and registers the config's.
    pub fn rebind(&mut self, hotkeys: &Hotkeys, actions: &Sender<Action>, notify: &Notify) {
        self.clear();
        let Some(hook) = &self.hook else { return };
        self.problems.clear();
        let bindings = hotkeys.bindings();
        for (n, (key, action)) in bindings.iter().enumerate() {
            if bindings[..n].iter().any(|(earlier, _)| earlier == key) {
                self.problems.push(format!(
                    "{} is set more than once; only one of them works",
                    self.label(*key)
                ));
            } else {
                logfile::write(&format!("hotkey {} is {action:?}", self.label(*key)));
            }
        }
        for (key, action) in with_more_held(&bindings) {
            let (actions, notify) = (actions.clone(), notify.clone());
            let bound = hook.register(key, move || {
                let _ = actions.send(action);
                notify();
            });
            match bound {
                Ok(()) => self.registered.push(key),
                Err(Error::AlreadyRegistered) => {}
                Err(e) => self.problems.push(format!("{}: {e}", self.label(key))),
            }
        }
        self.problems.iter().for_each(|problem| logfile::write(problem));
    }

    /// Bindings without a hook, capturing whatever is sent.
    #[cfg(test)]
    pub fn capturing_from(capture: Receiver<Hotkey>) -> Self {
        Self { capture: Some(capture), ..Self::default() }
    }
}

/// The hook fires a hotkey only when exactly its modifiers are down, and keeps its own idea of
/// which those are. So a hotkey would be dead while Shift or Ctrl is held for the game, and all
/// of them after Windows kept a modifier's release from the hook (Win+L, or an elevated window
/// coming up while it was held) until that key was pressed again. Each one is therefore bound
/// with every set of modifiers that includes its own; where two share a key, a set goes to the
/// one that asks for more of it.
fn with_more_held(bindings: &[(Hotkey, Action)]) -> Vec<(Hotkey, Action)> {
    let mut bound: Vec<(Hotkey, Action)> = Vec::new();
    for (key, _) in bindings {
        if bound.iter().any(|(other, _)| other.key_code == key.key_code) {
            continue;
        }
        for held in (0..=Modifiers::all().bits()).map(Modifiers::from_bits_truncate) {
            let mut best: Option<&(Hotkey, Action)> = None;
            for binding in bindings {
                let asks = binding.0.modifiers;
                if binding.0.key_code == key.key_code
                    && held.contains(asks)
                    && best.is_none_or(|b| {
                        asks.bits().count_ones() > b.0.modifiers.bits().count_ones()
                    })
                {
                    best = Some(binding);
                }
            }
            if let Some((_, action)) = best {
                bound.push((key.key_code.with_modifiers(held), *action));
            }
        }
    }
    bound
}

fn key_name(key: KeyCode, hook: Option<&Hook>) -> String {
    if key.classify() == KeyCodeClass::WritingSystem {
        let printed = hook.and_then(|h| key.try_resolve(h));
        let printed = printed.as_deref().unwrap_or(key.resolve_en_us());
        // The window's fonts lack most other scripts.
        if printed.chars().all(|c| c.is_alphanumeric() || c.is_ascii_graphic())
            && !matches!(key, IntlRo)
        {
            return printed.to_owned();
        }
    }
    // "NumpadAdd" -> "Numpad Add", "Numpad1" -> "Numpad 1", "F5" as it is.
    let mut name = String::new();
    for c in key.name().chars() {
        if !c.is_lowercase() && name.ends_with(char::is_lowercase) {
            name.push(' ');
        }
        name.push(c);
    }
    name
}

/// Every key with every set of modifiers, less what closes or leaves the window that is
/// capturing. A modifier is no hotkey by itself: it has to wait for the rest of its combination.
fn capturable() -> impl Iterator<Item = Hotkey> {
    KEYS.iter()
        .flat_map(|key| (0..=Modifiers::all().bits()).map(move |m| (*key, m)))
        .map(|(key, m)| key.with_modifiers(Modifiers::from_bits_truncate(m)))
        .filter(|k| !(k.modifiers.contains(Modifiers::ALT) && matches!(k.key_code, Tab | F4)))
}

#[rustfmt::skip]
const KEYS: &[KeyCode] = &[
    Backquote, Backslash, BracketLeft, BracketRight, Comma, Digit0, Digit1, Digit2, Digit3, Digit4,
    Digit5, Digit6, Digit7, Digit8, Digit9, Equal, IntlBackslash, IntlRo, IntlYen, KeyA, KeyB, KeyC,
    KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS,
    KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ, Minus, Period, Quote, Semicolon, Slash,
    Backspace, CapsLock, ContextMenu, Enter, Space, Tab, Convert, KanaMode, Lang1, Lang2, Lang3,
    Lang4, Lang5, NonConvert,
    Delete, End, Help, Home, Insert, PageDown, PageUp, ArrowDown, ArrowLeft, ArrowRight, ArrowUp,
    NumLock, Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8,
    Numpad9, NumpadAdd, NumpadBackspace, NumpadClear, NumpadClearEntry, NumpadComma, NumpadDecimal,
    NumpadDivide, NumpadEnter, NumpadEqual, NumpadHash, NumpadMultiply, NumpadParenLeft,
    NumpadParenRight, NumpadStar, NumpadSubtract,
    Escape, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F15, F16, F17, F18, F19,
    F20, F21, F22, F23, F24, PrintScreen, ScrollLock, Pause,
    BrowserBack, BrowserFavorites, BrowserForward, BrowserHome, BrowserRefresh, BrowserSearch,
    BrowserStop, LaunchApp1, LaunchApp2, LaunchMail, MediaPlayPause, MediaSelect, MediaStop,
    MediaTrackNext, MediaTrackPrevious, AudioVolumeDown, AudioVolumeMute, AudioVolumeUp,
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn keys_are_captured_once_each_and_never_a_bare_modifier() {
        let keys: Vec<Hotkey> = capturable().collect();
        assert_eq!(keys.iter().collect::<HashSet<_>>().len(), keys.len());
        for wanted in ["Numpad1", "Digit1", "Ctrl + Shift + KeyG", "Alt + F5", "Escape"] {
            assert!(keys.contains(&wanted.parse().unwrap()), "{wanted}");
        }
        for refused in ["ShiftLeft", "Ctrl + ControlLeft", "Alt + F4", "Alt + Tab"] {
            assert!(!keys.contains(&refused.parse().unwrap()), "{refused}");
        }
    }

    #[test]
    fn a_hotkey_fires_with_more_held_than_it_asks_for() {
        let key = |name: &str| name.parse::<Hotkey>().unwrap();
        let bindings = [
            (key("F5"), Action::NextGroup),
            (key("Shift + F5"), Action::PrevGroup),
            (key("Ctrl + KeyG"), Action::AddCast),
        ];
        let bound = with_more_held(&bindings);
        assert_eq!(bound.iter().map(|(k, _)| k).collect::<HashSet<_>>().len(), bound.len());
        let does = |name: &str| bound.iter().find(|(k, _)| *k == key(name)).map(|(_, a)| *a);
        assert_eq!(does("F5"), Some(Action::NextGroup));
        assert_eq!(does("Ctrl + Alt + F5"), Some(Action::NextGroup));
        assert_eq!(does("Shift + F5"), Some(Action::PrevGroup));
        assert_eq!(does("Ctrl + Shift + F5"), Some(Action::PrevGroup));
        assert_eq!(does("KeyG"), None);
        assert_eq!(does("Shift + KeyG"), None);
        assert_eq!(does("Ctrl + Shift + KeyG"), Some(Action::AddCast));
    }

    #[test]
    fn hotkeys_are_named_as_they_are_printed() {
        let label = |key: &str| Bindings::default().label(key.parse().unwrap());
        assert_eq!(label("KeyG"), "G");
        assert_eq!(label("Digit1"), "1");
        assert_eq!(label("Numpad1"), "Numpad 1");
        assert_eq!(label("F5"), "F5");
        assert_eq!(label("Ctrl + Shift + PageUp"), "Ctrl + Shift + Page Up");
        assert_eq!(label("IntlRo"), "Intl Ro");
    }

    /// Needs a desktop and somebody (or something) to press a key within ten seconds.
    #[test]
    #[ignore = "listens to the real keyboard"]
    fn a_real_key_press_is_captured() {
        let (woken, wake) = mpsc::channel();
        let mut bindings = Bindings::new();
        let started = std::time::Instant::now();
        let notify: Notify = std::sync::Arc::new(move || {
            let _ = woken.send(());
        });
        bindings.capture(&notify);
        println!("listening to {} in {:?}", bindings.registered.len(), started.elapsed());
        wake.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        println!("captured {}", bindings.label(bindings.captured().unwrap()));
    }
}

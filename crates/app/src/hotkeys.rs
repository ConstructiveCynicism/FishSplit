//! Global hotkeys: they fire while the game has focus, which is the whole point.
//!
//! The hook's callback runs on the hook's own thread. It only sends the action and wakes the
//! window; everything else happens on the UI thread.

use std::sync::mpsc::Sender;

use livesplit_hotkey::{Hook, Hotkey};

use crate::{config::Hotkeys, state::Notify, view::Action};

#[derive(Default)]
pub struct Bindings {
    /// `None` when the platform refused a hook (see `problems`).
    hook: Option<Hook>,
    registered: Vec<Hotkey>,
    /// What could not be bound and why, for the settings window.
    pub problems: Vec<String>,
}

impl Bindings {
    pub fn new() -> Self {
        let mut problems = Vec::new();
        let hook = Hook::new()
            .map_err(|e| problems.push(format!("global hotkeys are unavailable: {e}")))
            .ok();
        Self { hook, registered: Vec::new(), problems }
    }

    /// Drops every binding and registers the config's.
    pub fn rebind(&mut self, hotkeys: &Hotkeys, actions: &Sender<Action>, notify: &Notify) {
        let Some(hook) = &self.hook else { return };
        self.problems.clear();
        for key in self.registered.drain(..) {
            let _ = hook.unregister(key);
        }
        for (key, action) in hotkeys.bindings() {
            let (actions, notify) = (actions.clone(), notify.clone());
            let bound = hook.register(key, move || {
                let _ = actions.send(action);
                notify();
            });
            match bound {
                Ok(()) => self.registered.push(key),
                Err(e) => self.problems.push(format!("{key}: {e}")),
            }
        }
    }
}

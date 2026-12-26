//! Sets the protocol's variables, and only when a value changes: a variable set is a call out
//! of the sandbox and a lock taken in the app.

use alloc::string::String;

use fish_data::{
    FISH_COUNT,
    protocol::{
        KEY_CASTING, KEY_CAUGHT, KEY_LANDED, KEY_LURE, KEY_PAUSED, KEY_ROD, KEY_SAVE, KEY_SCENE,
        KEY_STATUS, Save, encode_caught,
    },
};

/// The last value sent for each variable. The outer `Option` is `None` until the variable has
/// been sent at all, so the first value always goes out; an inner `None` is a value in its own
/// right ("cannot be read", sent as `""`).
pub struct Report {
    status: Option<&'static str>,
    save: Option<Option<Save>>,
    scene: Option<String>,
    caught: Option<Option<[u32; FISH_COUNT]>>,
    casting: Option<Option<bool>>,
    rod: Option<Option<bool>>,
    lure: Option<i32>,
    paused: Option<Option<bool>>,
    landed: Option<[u32; FISH_COUNT]>,
}

impl Report {
    pub fn new() -> Self {
        Self {
            status: None,
            save: None,
            scene: None,
            caught: None,
            casting: None,
            rod: None,
            lure: None,
            paused: None,
            landed: None,
        }
    }

    pub fn status(&mut self, status: &'static str) {
        if self.status != Some(status) {
            self.status = Some(status);
            asr::timer::set_variable(KEY_STATUS, status);
        }
    }

    pub fn save(&mut self, save: Option<Save>) {
        if self.save != Some(save) {
            self.save = Some(save);
            let value = save.map(|s| s.encode()).unwrap_or_default();
            asr::timer::set_variable(KEY_SAVE, &value);
        }
    }

    pub fn scene(&mut self, scene: &str) {
        if self.scene.as_deref() != Some(scene) {
            self.scene = Some(scene.into());
            asr::timer::set_variable(KEY_SCENE, scene);
        }
    }

    pub fn caught(&mut self, caught: Option<&[u32; FISH_COUNT]>) {
        if self.caught.as_ref().map(Option::as_ref) != Some(caught) {
            self.caught = Some(caught.copied());
            let value = caught.map(encode_caught).unwrap_or_default();
            asr::timer::set_variable(KEY_CAUGHT, &value);
        }
    }

    pub fn casting(&mut self, casting: Option<bool>) {
        if self.casting != Some(casting) {
            self.casting = Some(casting);
            asr::timer::set_variable(KEY_CASTING, flag(casting));
        }
    }

    pub fn paused(&mut self, paused: Option<bool>) {
        if self.paused != Some(paused) {
            self.paused = Some(paused);
            asr::timer::set_variable(KEY_PAUSED, flag(paused));
        }
    }

    pub fn landed(&mut self, landed: &[u32; FISH_COUNT]) {
        if self.landed.as_ref() != Some(landed) {
            self.landed = Some(*landed);
            asr::timer::set_variable(KEY_LANDED, &encode_caught(landed));
        }
    }

    pub fn rod(&mut self, equipped: Option<bool>) {
        if self.rod != Some(equipped) {
            self.rod = Some(equipped);
            asr::timer::set_variable(KEY_ROD, flag(equipped));
        }
    }

    pub fn lure(&mut self, lure: i32) {
        if self.lure != Some(lure) {
            self.lure = Some(lure);
            asr::timer::set_variable(KEY_LURE, &alloc::format!("{lure}"));
        }
    }
}

fn flag(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "1",
        Some(false) => "0",
        None => "",
    }
}

//! Sets the protocol's variables, and only when a value changes: a variable set is a call out
//! of the sandbox and a lock taken in the app.

use alloc::string::String;

use fish_data::{
    FISH_COUNT,
    protocol::{KEY_CAUGHT, KEY_SCENE, KEY_STATUS, encode_caught},
};

pub struct Report {
    status: Option<&'static str>,
    scene: Option<String>,
    caught: Option<Option<[u32; FISH_COUNT]>>,
}

impl Report {
    pub fn new() -> Self {
        Self { status: None, scene: None, caught: None }
    }

    pub fn status(&mut self, status: &'static str) {
        if self.status != Some(status) {
            self.status = Some(status);
            asr::timer::set_variable(KEY_STATUS, status);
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
}

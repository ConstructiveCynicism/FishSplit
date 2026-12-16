//! Attaching to Silksong and the pointer paths that are already known to be right.
//!
//! Everything here follows AlexKnauth's silksong-autosplit-wasm (MIT), the auto splitter the
//! community runs: the process names, the `GameManager._instance` root and the field names.

use alloc::string::String;

use asr::{
    Process,
    future::next_tick,
    game_engine::unity::mono::{Image, Module, UnityPointer},
};

const PROCESS_NAMES: [&str; 2] = [
    "Hollow Knight Silksong.exe", // Windows
    "Hollow Knight Silksong",     // macOS, Linux
];

/// Scene names are short ("Bone_East_LavaChallenge" is among the longest).
const MAX_SCENE_NAME: usize = 128;

pub async fn wait_attach_process() -> Process {
    loop {
        if let Some(process) = PROCESS_NAMES.into_iter().find_map(Process::attach) {
            return process;
        }
        next_tick().await;
    }
}

pub struct Game<'a> {
    pub process: &'a Process,
    pub module: Module,
    pub image: Image,
    scene_name: UnityPointer<2>,
    line_out: UnityPointer<4>,
}

impl<'a> Game<'a> {
    /// Resolves once Mono has loaded Assembly-CSharp, which is a few seconds into the game's
    /// start. Until then the caller reports "attaching".
    pub async fn wait_attach(process: &'a Process) -> Game<'a> {
        let module = Module::wait_attach_auto_detect(process).await;
        let image = module.wait_get_default_image(process).await;
        Game {
            process,
            module,
            image,
            scene_name: UnityPointer::new("GameManager", 0, &["_instance", "sceneName"]),
            line_out: UnityPointer::new(
                "GameManager",
                0,
                &["_instance", "<hero_ctrl>k__BackingField", "cState", "lineCasterActive"],
            ),
        }
    }

    /// `GameManager._instance.sceneName`; `None` before the GameManager exists.
    pub fn scene_name(&self) -> Option<String> {
        let at = self.scene_name.deref_offsets(self.process, &self.module, &self.image).ok()?;
        let name = self.module.read_string::<MAX_SCENE_NAME>(self.process, at).ok()?;
        String::from_utf16(name.as_slice()).ok()
    }

    /// `HeroController.cState.lineCasterActive`: true from the throw of a cast until the line is
    /// back in, false in between (watched on Silksong 1.1.33404: it drops for about a second
    /// between two casts made back to back). `None` before there is a hero.
    pub fn casting(&self) -> Option<bool> {
        let flag: u8 = self.line_out.deref(self.process, &self.module, &self.image).ok()?;
        Some(flag != 0)
    }
}

//! Attaching to Silksong and the pointer paths that are already known to be right.
//!
//! Most of this follows AlexKnauth's silksong-autosplit-wasm (MIT), the auto splitter the
//! community runs: the process names, the `GameManager._instance` root and the field names.
//! Which save is being played (`GameState`, `profileID`, `playTime`) is from Silksong 1.1.33404's
//! own Assembly-CSharp, and so is where the game's time scale is kept (`TimeManager`).

use alloc::string::String;

use asr::{
    Process,
    future::next_tick,
    game_engine::unity::mono::{Image, Module, UnityPointer},
};
use fish_data::protocol::Save;

const PROCESS_NAMES: [&str; 2] = [
    "Hollow Knight Silksong.exe", // Windows
    "Hollow Knight Silksong",     // macOS, Linux
];

/// Scene names are short ("Bone_East_LavaChallenge" is among the longest).
const MAX_SCENE_NAME: usize = 128;

/// `GameState` values that are not play: INACTIVE, MAIN_MENU, LOADING (a save on its way in) and
/// PRIMER.
const STATES_OUTSIDE_A_SAVE: [i32; 4] = [0, 1, 2, 8];
/// The start-up and menu scenes. The state alone is not enough: while quitting it stays what it
/// was in play until the title screen is up.
const SCENES_OUTSIDE_A_SAVE: [&str; 4] = ["", "Pre_Menu_Intro", "Menu_Title", "Quit_To_Menu"];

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
    state: UnityPointer<2>,
    slot: UnityPointer<2>,
    play_time: UnityPointer<3>,
    lure: UnityPointer<3>,
    time_scales: [UnityPointer<1>; 4],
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
            state: UnityPointer::new(
                "GameManager",
                0,
                &["_instance", "<GameState>k__BackingField"],
            ),
            slot: UnityPointer::new("GameManager", 0, &["_instance", "profileID"]),
            play_time: UnityPointer::new(
                "GameManager",
                0,
                &["_instance", "playerData", "playTime"],
            ),
            lure: UnityPointer::new(
                "GameManager",
                0,
                &["_instance", "playerData", "LinecasterToolState"],
            ),
            time_scales: [
                "_timeScale",
                "_cameraShakeTimeScale",
                "_debugTimeScale",
                "_platformBackgroundTimeScale",
            ]
            .map(|scale| UnityPointer::new("TimeManager", 0, &[scale])),
        }
    }

    /// `GameManager._instance.sceneName`; `None` before the GameManager exists.
    pub fn scene_name(&self) -> Option<String> {
        let at = self.scene_name.deref_offsets(self.process, &self.module, &self.image).ok()?;
        let name = self.module.read_string::<MAX_SCENE_NAME>(self.process, at).ok()?;
        String::from_utf16(name.as_slice()).ok()
    }

    /// Whether a save is being played. `None` when that cannot be told: the GameManager does not
    /// exist yet, or is being replaced.
    ///
    /// The menu does not clear the last save's PlayerData, and loading replaces it a couple of
    /// seconds before the menu is left, so what PlayerData holds says nothing about this.
    pub fn in_save(&self) -> Option<bool> {
        let state: i32 = self.state.deref(self.process, &self.module, &self.image).ok()?;
        if STATES_OUTSIDE_A_SAVE.contains(&state) {
            return Some(false);
        }
        Some(!SCENES_OUTSIDE_A_SAVE.contains(&self.scene_name()?.as_str()))
    }

    /// The save being played. Only meaningful on entering it: `PlayerData.playTime` is zero for a
    /// new game and is first added to when the game saves.
    pub fn save(&self) -> Option<Save> {
        let slot: i32 = self.slot.deref(self.process, &self.module, &self.image).ok()?;
        let time: f32 = self.play_time.deref(self.process, &self.module, &self.image).ok()?;
        Some(Save { slot, new: time == 0.0 })
    }

    /// `PlayerData.LinecasterToolState`: which lure the Linecaster is set to (the field is from
    /// Silksong 1.1.33404's Assembly-CSharp). `None` when it cannot be read.
    pub fn lure(&self) -> Option<i32> {
        self.lure.deref(self.process, &self.module, &self.image).ok()
    }

    /// Whether the game's time is standing still, as it does on the pause menu. `None` when that
    /// cannot be read.
    ///
    /// Unity's own time scale is not in managed memory. The game sets it to the product of four
    /// statics of its `TimeManager` (`UpdateTimeScale`, Silksong 1.1.33404's Assembly-CSharp;
    /// not yet watched in a running game), and pausing sets the first of them, `_timeScale`, to
    /// zero (`GameManager.SetPausedState`). The cheat menu's own scale and the short slow-downs
    /// that go through `TimeControlInstance` are not looked at.
    pub fn paused(&self) -> Option<bool> {
        let mut scale = 1.0;
        for part in &self.time_scales {
            scale *= part.deref::<f32>(self.process, &self.module, &self.image).ok()?;
        }
        Some(scale == 0.0)
    }

    /// `HeroController.cState.lineCasterActive`: true from the throw of a cast until the line is
    /// back in, false in between (watched on Silksong 1.1.33404: it drops for about a second
    /// between two casts made back to back). `None` before there is a hero.
    pub fn casting(&self) -> Option<bool> {
        let flag: u8 = self.line_out.deref(self.process, &self.module, &self.image).ok()?;
        Some(flag != 0)
    }
}

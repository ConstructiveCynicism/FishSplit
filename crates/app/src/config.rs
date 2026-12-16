//! The settings file: `config.toml` in the platform's config directory.
//!
//! Changes stay additive: every field has a default, so a file written by an older build loads
//! in a newer one and unknown keys are ignored rather than fatal.

use std::{collections::BTreeMap, fs, io, path::PathBuf};

use directories::ProjectDirs;
use fish_data::GROUPS;
use livesplit_hotkey::Hotkey;
use serde::{Deserialize, Serialize};

use crate::view::{Action, ViewConfig};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Config {
    pub view: ViewConfig,
    pub hotkeys: Hotkeys,
}

/// Global hotkeys, as livesplit-hotkey writes them ("F5", "Ctrl+Shift+KeyG", "Numpad1").
/// Nothing is bound by default: a global key that fires in-game is the runner's choice.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Hotkeys {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toggle_all: Option<Hotkey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_group: Option<Hotkey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prev_group: Option<Hotkey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toggle_hide_caught: Option<Hotkey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clear_marks: Option<Hotkey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset_casts: Option<Hotkey>,
    /// Group id -> hotkey that ticks/unticks the group.
    pub groups: BTreeMap<String, Hotkey>,
}

impl Hotkeys {
    /// Every bound hotkey with what it does. Group ids that are no longer in the table are
    /// skipped.
    pub fn bindings(&self) -> Vec<(Hotkey, Action)> {
        let fixed = [
            (self.toggle_all, Action::ToggleAll),
            (self.next_group, Action::NextGroup),
            (self.prev_group, Action::PrevGroup),
            (self.toggle_hide_caught, Action::ToggleHideCaught),
            (self.clear_marks, Action::ClearMarks),
            (self.reset_casts, Action::ResetCasts),
        ];
        let groups = self.groups.iter().filter_map(|(id, key)| {
            let group = GROUPS.iter().position(|g| g.id == id)?;
            Some((*key, Action::ToggleGroup(group)))
        });
        fixed.into_iter().filter_map(|(key, action)| Some((key?, action))).chain(groups).collect()
    }
}

pub fn path() -> Option<PathBuf> {
    let dirs = ProjectDirs::from("", "", "SilksongFishTally")?;
    Some(dirs.config_dir().join("config.toml"))
}

/// The config, and a message for the log if the file could not be used. A file that does not
/// parse is moved aside rather than overwritten, so a hand edit gone wrong is not lost.
pub fn load() -> (Config, Option<String>) {
    let Some(path) = path() else {
        return (Config::default(), Some("no config directory on this system".into()));
    };
    match fs::read_to_string(&path) {
        Ok(text) => match toml::from_str(&text) {
            Ok(config) => (config, None),
            Err(e) => {
                let aside = path.with_extension("toml.bad");
                let _ = fs::rename(&path, &aside);
                let msg =
                    format!("{} did not parse ({e}); kept as {}", path.display(), aside.display());
                (Config::default(), Some(msg))
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => (Config::default(), None),
        Err(e) => (Config::default(), Some(format!("reading {}: {e}", path.display()))),
    }
}

pub fn save(config: &Config) -> Result<(), String> {
    let path = path().ok_or("no config directory on this system")?;
    let text = toml::to_string_pretty(config).map_err(|e| e.to_string())?;
    let io = |e: io::Error| format!("writing {}: {e}", path.display());
    fs::create_dir_all(path.parent().unwrap()).map_err(io)?;
    // Written beside and renamed over, so a crash mid-write cannot leave half a file.
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, text).map_err(io)?;
    fs::rename(&tmp, &path).map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::Mode;

    #[test]
    fn default_round_trips() {
        let config = Config::default();
        let text = toml::to_string_pretty(&config).unwrap();
        assert_eq!(toml::from_str::<Config>(&text).unwrap(), config);
    }

    #[test]
    fn an_empty_file_is_the_default() {
        assert_eq!(toml::from_str::<Config>("").unwrap(), Config::default());
    }

    #[test]
    fn hotkeys_parse_and_map_to_actions() {
        let config: Config = toml::from_str(
            r#"
            [view]
            mode = "single"
            focus = "greymoor-low"

            [hotkeys]
            toggle_all = "F5"
            next_group = "Ctrl+Shift+KeyG"

            [hotkeys.groups]
            greymoor-low = "Numpad1"
            not-a-group = "Numpad2"
            "#,
        )
        .unwrap();
        assert_eq!(config.view.mode, Mode::Single);
        let actions: Vec<Action> = config.hotkeys.bindings().into_iter().map(|b| b.1).collect();
        let greymoor = GROUPS.iter().position(|g| g.id == "greymoor-low").unwrap();
        assert_eq!(actions, [Action::ToggleAll, Action::NextGroup, Action::ToggleGroup(greymoor)]);
    }
}

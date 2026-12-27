//! The settings file: `config.toml` in the platform's config directory.
//!
//! Changes stay additive: every field has a default, so a file written by an older build loads
//! in a newer one and unknown keys are ignored rather than fatal.

use std::{fs, io, path::PathBuf};

use directories::ProjectDirs;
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
    pub next_group: Option<Hotkey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prev_group: Option<Hotkey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clear_marks: Option<Hotkey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub add_cast: Option<Hotkey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset_casts: Option<Hotkey>,
}

impl Hotkeys {
    /// The setting for an action, if it can have a hotkey.
    pub fn slot(&mut self, action: Action) -> &mut Option<Hotkey> {
        match action {
            Action::NextGroup => &mut self.next_group,
            Action::PrevGroup => &mut self.prev_group,
            Action::ClearMarks => &mut self.clear_marks,
            Action::AddCast => &mut self.add_cast,
            Action::ResetCasts => &mut self.reset_casts,
        }
    }

    /// Every bound hotkey with what it does.
    pub fn bindings(&self) -> Vec<(Hotkey, Action)> {
        [
            (self.next_group, Action::NextGroup),
            (self.prev_group, Action::PrevGroup),
            (self.clear_marks, Action::ClearMarks),
            (self.add_cast, Action::AddCast),
            (self.reset_casts, Action::ResetCasts),
        ]
        .into_iter()
        .filter_map(|(key, action)| Some((key?, action)))
        .collect()
    }
}

pub fn path() -> Option<PathBuf> {
    let dirs = ProjectDirs::from("", "", "FishSplit")?;
    Some(dirs.config_dir().join("config.toml"))
}

/// The config, and a message for the log if the file could not be used. A file that does not
/// parse is moved aside rather than overwritten, so a hand edit gone wrong is not lost.
pub fn load() -> (Config, Option<String>) {
    let Some(path) = path() else {
        return (Config::default(), Some("no config directory on this system".into()));
    };
    match fs::read_to_string(&path) {
        Ok(text) => match parse(&text) {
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

/// The config a file's text holds, with its numbers brought into range.
fn parse(text: &str) -> Result<Config, toml::de::Error> {
    let mut config: Config = toml::from_str(text)?;
    // Files from before the cells had a transparency of their own: the background's was theirs
    // too, and they keep the look they had.
    let table: toml::Table = toml::from_str(text)?;
    let view = table.get("view").and_then(|view| view.as_table());
    if view.is_some_and(|view| !view.contains_key("cell_transparency")) {
        config.view.cell_transparency = config.view.transparency;
    }
    config.view.clamp();
    Ok(config)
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
    fn numbers_out_of_range_are_brought_into_it() {
        let mut config: Config = toml::from_str(
            r#"
            [view]
            cell_size = 100000.0
            columns = 5000
            gap = -3.0
            total_goal = 0
            transparency = 250
            caught_transparency = 101
            [view.text]
            outline = 1000000.0
            counter_size = nan
            heading_size = inf
            "#,
        )
        .unwrap();
        config.view.clamp();
        let (view, default) = (&config.view, Config::default().view);
        assert_eq!((view.cell_size, view.columns, view.gap), (128.0, 60, 0.0));
        assert_eq!((view.total_goal, view.transparency), (1, 100));
        assert_eq!(view.caught_transparency, 100);
        assert_eq!(view.text.outline, crate::view::MAX_OUTLINE);
        assert_eq!(view.text.counter_size, default.text.counter_size);
        assert_eq!(view.text.heading_size, default.text.heading_size);
        // What was in range is left alone.
        let mut same = Config::default();
        same.view.clamp();
        assert_eq!(same, Config::default());
    }

    #[test]
    fn cells_keep_the_transparency_an_older_file_gave_them() {
        let view = |text| parse(text).unwrap().view;
        let old = view("[view]\ntransparency = 40");
        assert_eq!((old.transparency, old.cell_transparency), (40, 40));
        let new = view("[view]\ntransparency = 40\ncell_transparency = 10");
        assert_eq!((new.transparency, new.cell_transparency), (40, 10));
        assert_eq!(parse("").unwrap(), Config::default());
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
            add_cast = "F5"
            next_group = "Ctrl+Shift+KeyG"
            "#,
        )
        .unwrap();
        assert_eq!(config.view.mode, Mode::Single);
        let actions: Vec<Action> = config.hotkeys.bindings().into_iter().map(|b| b.1).collect();
        assert_eq!(actions, [Action::NextGroup, Action::AddCast]);
    }

    /// A file that does not parse is set aside and every setting lost, so files from older
    /// builds must keep parsing. Those had more view modes ("selected", "room"), a
    /// `toggle_all` hotkey and a hotkey per group: the modes are aliases of `Mode::All` and the
    /// keys that no longer exist are ignored.
    #[test]
    fn settings_from_older_builds_still_load() {
        for mode in ["selected", "room"] {
            let text = format!(
                r#"
                [view]
                mode = "{mode}"
                selected = ["greymoor-low"]
                show_counter = true

                [view.text]
                name_size = 0.0

                [hotkeys]
                toggle_all = "F5"

                [hotkeys.groups]
                greymoor-low = "Numpad1"
                "#
            );
            let config: Config = toml::from_str(&text).unwrap();
            assert_eq!(config.view.mode, Mode::All);
            assert_eq!(config.view.visible_groups("").len(), 1);
        }
    }
}

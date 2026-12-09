use crate::config::{profile_for, Config, Tile};
use crate::context::match_context;
use crate::layout::level;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Screen { Deck, Agents, Lyrics }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavCmd {
    Folder(String),
    Back,
    Profile(String),
    OpenScreen(Screen),
    ToggleLock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavState {
    pub profile: String,
    pub folder_stack: Vec<String>,
    pub locked: bool,
    pub screen: Screen,
}

/// Tiles at the level addressed by `stack` (empty = profile root) as `device` sees the profile.
/// None if the path is stale.
pub(crate) fn level_tiles<'a>(cfg: &'a Config, device: &str, profile: &str, stack: &[String]) -> Option<&'a [Tile]> {
    level(cfg, device, profile, stack).map(|l| l.tiles)
}

impl NavState {
    pub fn new(profile: impl Into<String>) -> Self {
        NavState { profile: profile.into(), folder_stack: vec![], locked: false, screen: Screen::Deck }
    }

    /// After a config reload: fall back to `fallback_profile` if our profile vanished (for
    /// `device`), and return to the profile root if the folder path no longer exists.
    pub fn repair(&mut self, cfg: &Config, device: &str, fallback_profile: &str) {
        if profile_for(cfg, device, &self.profile).is_none() {
            self.profile = fallback_profile.to_string();
            self.folder_stack.clear();
        } else if level_tiles(cfg, device, &self.profile, &self.folder_stack).is_none() {
            self.folder_stack.clear();
        }
    }

    /// Apply `cmd` for a session of `device` (device-only pages are visible to it).
    pub fn apply(&mut self, cmd: NavCmd, cfg: &Config, device: &str) -> Result<(), String> {
        match cmd {
            NavCmd::Folder(id) => {
                let tiles = level_tiles(cfg, device, &self.profile, &self.folder_stack)
                    .ok_or_else(|| format!("current location in profile \"{}\" no longer exists", self.profile))?;
                if !tiles.iter().any(|t| t.folder.as_ref().is_some_and(|f| f.id == id)) {
                    return Err(format!("no folder \"{id}\" at this level of profile \"{}\"", self.profile));
                }
                self.folder_stack.push(id);
            }
            NavCmd::Back => { self.folder_stack.pop(); }
            NavCmd::Profile(name) => {
                if profile_for(cfg, device, &name).is_none() {
                    return Err(format!("unknown profile \"{name}\""));
                }
                self.profile = name;
                self.folder_stack.clear();
            }
            NavCmd::OpenScreen(s) => self.screen = s,
            NavCmd::ToggleLock => self.locked = !self.locked,
        }
        Ok(())
    }

    /// Switch profile for a foreground-app change on a session of `device`. Returns true only if
    /// the profile changed. Never switches while locked. Rules naming a page `device` cannot see
    /// (another device's device-only page) are skipped; the first remaining match wins.
    pub fn follow_context(&mut self, exe: &str, cfg: &Config, device: &str) -> bool {
        if self.locked { return false; }
        let rule = cfg
            .global
            .context
            .iter()
            .filter(|r| profile_for(cfg, device, &r.profile).is_some())
            .find(|r| match_context(std::slice::from_ref(*r), exe).is_some());
        match rule.map(|r| r.profile.as_str()) {
            Some(p) if p != self.profile => {
                self.profile = p.to_string();
                self.folder_stack.clear();
                true
            }
            _ => false,
        }
    }
}

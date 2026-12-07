use crate::config::{Config, ContextRule, Tile};
use crate::context::match_context;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Screen { Deck, Agents }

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

/// Tiles at the level addressed by `stack` (empty = profile root). None if the path is stale.
pub(crate) fn level_tiles<'a>(cfg: &'a Config, profile: &str, stack: &[String]) -> Option<&'a [Tile]> {
    let mut tiles: &[Tile] = &cfg.profiles.get(profile)?.tiles;
    for id in stack {
        let f = tiles.iter().filter_map(|t| t.folder.as_ref()).find(|f| &f.id == id)?;
        tiles = &f.tiles;
    }
    Some(tiles)
}

impl NavState {
    pub fn new(profile: impl Into<String>) -> Self {
        NavState { profile: profile.into(), folder_stack: vec![], locked: false, screen: Screen::Deck }
    }

    /// After a config reload: fall back to `fallback_profile` if our profile vanished, and
    /// return to the profile root if the folder path no longer exists.
    pub fn repair(&mut self, cfg: &Config, fallback_profile: &str) {
        if !cfg.profiles.contains_key(&self.profile) {
            self.profile = fallback_profile.to_string();
            self.folder_stack.clear();
        } else if level_tiles(cfg, &self.profile, &self.folder_stack).is_none() {
            self.folder_stack.clear();
        }
    }

    pub fn apply(&mut self, cmd: NavCmd, cfg: &Config) -> Result<(), String> {
        match cmd {
            NavCmd::Folder(id) => {
                let tiles = level_tiles(cfg, &self.profile, &self.folder_stack)
                    .ok_or_else(|| format!("current location in profile \"{}\" no longer exists", self.profile))?;
                if !tiles.iter().any(|t| t.folder.as_ref().is_some_and(|f| f.id == id)) {
                    return Err(format!("no folder \"{id}\" at this level of profile \"{}\"", self.profile));
                }
                self.folder_stack.push(id);
            }
            NavCmd::Back => { self.folder_stack.pop(); }
            NavCmd::Profile(name) => {
                if !cfg.profiles.contains_key(&name) {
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

    /// Switch profile for a foreground-app change. Returns true only if the profile changed.
    /// Never switches while locked.
    pub fn follow_context(&mut self, exe: &str, rules: &[ContextRule]) -> bool {
        if self.locked { return false; }
        match match_context(rules, exe) {
            Some(p) if p != self.profile => {
                self.profile = p.to_string();
                self.folder_stack.clear();
                true
            }
            _ => false,
        }
    }
}

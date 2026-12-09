//! First-run config: written only when the config dir has no `tessel.toml` and no profiles.
use std::path::Path;

const TESSEL: &str = r##"[theme]
accent = "#7c5cff"
radius = 18
gap = 10
font = "Plus Jakarta Sans"

[devices.default]
start_profile = "home"

[[context]]               # auto-switch rules, first match wins
app = "Code.exe"
profile = "coding"
"##;

const HOME: &str = r##"name = "Home"
grid = { cols = 5, rows = 3 }

[[tile]]
id = "clock"
pos = [0, 0]
span = [2, 1]
widget = { kind = "clock", style = "dot_matrix", seconds = false, h24 = true }

[[tile]]
pos = [2, 0]
span = [2, 1]
widget = "now_playing"

[[tile]]
pos = [4, 0]
widget = "volume"

[[tile]]
pos = [0, 1]
label = "Agents"
icon = "bot"
on.tap = { open_screen = "agents" }

[[tile]]
pos = [1, 1]
label = "Apps"
icon = "folder"
on.tap = { folder = "apps" }

[tile.folder]
id = "apps"
grid = { cols = 3, rows = 2 }

[[tile.folder.tile]]
pos = [0, 0]
label = "Back"
icon = "arrow-left"
on.tap = "back"

[[tile.folder.tile]]
pos = [1, 0]
label = "Notepad"
icon = "notebook"
on.tap = { launch = { path = "notepad.exe" } }

[[tile.folder.tile]]
pos = [2, 0]
label = "Calculator"
icon = "calculator"
on.tap = { launch = { path = "calc.exe" } }

[[tile.folder.tile]]
pos = [0, 1]
label = "Explorer"
icon = "folder-open"
on.tap = { launch = { path = "explorer.exe" } }

[[tile]]
pos = [2, 1]
label = "Coding"
icon = "code"
on.tap = { profile = "coding" }

[[tile]]
pos = [3, 1]
label = "Media"
icon = "music"
on.tap = { profile = "media" }

[[tile]]
pos = [4, 1]
label = "Sleep"
icon = "moon"
on.tap = { power = "sleep" }

[[tile]]
pos = [0, 2]
label = "Lock"
icon = "lock"
on.tap = { power = "lock" }

[[tile]]                  # tap a gauge to see which processes use it
pos = [1, 2]
widget = { kind = "gauge", metric = "cpu" }

[[tile]]
pos = [2, 2]
widget = { kind = "gauge", metric = "ram" }

[[tile]]
pos = [3, 2]
widget = { kind = "gauge", metric = "gpu" }

[[tile]]
pos = [4, 2]
label = "Shutdown"
icon = "power"
style = { bg = "#3a1212" }
on.hold = { power = "shutdown" }
"##;

const CODING: &str = r##"name = "Coding"
grid = { cols = 5, rows = 3 }

[[tile]]
pos = [0, 0]
label = "Build"
icon = "hammer"
on.tap = { hotkey = "ctrl+shift+b" }

[[tile]]
pos = [1, 0]
span = [2, 1]
label = "Agents"
icon = "bot"
on.tap = { open_screen = "agents" }

[[tile]]
pos = [3, 0]
widget = { kind = "gauge", metric = "cpu" }

[[tile]]
pos = [4, 0]
label = "Home"
icon = "house"
on.tap = { profile = "home" }

[[tile]]
pos = [0, 1]
span = [3, 1]
widget = { kind = "visualizer", style = "bars" }

[[tile]]
pos = [3, 1]
widget = { kind = "timer", minutes = 25 }

[[tile]]
pos = [4, 1]
widget = { kind = "gauge", metric = "ram" }

[[tile]]
pos = [4, 2]
label = "Shutdown"
icon = "power"
style = { bg = "#3a1212" }
on.hold = { power = "shutdown" }
"##;

const MEDIA: &str = r##"name = "Media"
grid = { cols = 5, rows = 3 }

[[tile]]
pos = [0, 0]
span = [2, 2]
widget = "now_playing"

[[tile]]
pos = [2, 0]
span = [3, 1]
widget = "lyrics"

[[tile]]
pos = [2, 1]
label = "Previous"
icon = "skip-back"
on.tap = { media = "prev" }

[[tile]]
pos = [3, 1]
label = "Play"
icon = "play"
on.tap = { media = "play_pause" }

[[tile]]
pos = [4, 1]
label = "Next"
icon = "skip-forward"
on.tap = { media = "next" }

[[tile]]
pos = [0, 2]
span = [3, 1]
widget = "volume"

[[tile]]
pos = [3, 2]
label = "Lyrics"
icon = "mic-vocal"
on.tap = { open_screen = "lyrics" }

[[tile]]
pos = [4, 2]
label = "Home"
icon = "house"
on.tap = { profile = "home" }
"##;

fn has_profiles(dir: &Path) -> bool {
    std::fs::read_dir(dir.join("profiles"))
        .map(|rd| rd.filter_map(|e| e.ok()).any(|e| e.path().extension().is_some_and(|x| x == "toml")))
        .unwrap_or(false)
}

/// Write the default config if the directory has no `tessel.toml` and no profiles. Returns whether it wrote.
pub fn ensure(dir: &Path) -> std::io::Result<bool> {
    if dir.join("tessel.toml").exists() || has_profiles(dir) {
        return Ok(false);
    }
    let pdir = dir.join("profiles");
    std::fs::create_dir_all(&pdir)?;
    std::fs::write(dir.join("tessel.toml"), TESSEL)?;
    for (name, body) in [("home", HOME), ("coding", CODING), ("media", MEDIA)] {
        std::fs::write(pdir.join(format!("{name}.toml")), body)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessel_core::config::WidgetKind;

    #[test]
    fn defaults_are_valid() {
        let d = tempfile::tempdir().unwrap();
        assert!(ensure(d.path()).unwrap());
        let cfg = tessel_core::load_dir(d.path()).unwrap();
        assert_eq!(cfg.profiles.keys().collect::<Vec<_>>(), ["coding", "home", "media"]);
        assert_eq!(cfg.global.context[0].profile, "coding");
        // Every widget kind shows up somewhere.
        let mut seen = std::collections::HashSet::new();
        for p in cfg.profiles.values() {
            for t in &p.tiles {
                if let Some(w) = &t.widget {
                    seen.insert(match w {
                        WidgetKind::NowPlaying => "now_playing",
                        WidgetKind::Clock { .. } => "clock",
                        WidgetKind::Visualizer { .. } => "visualizer",
                        WidgetKind::Volume => "volume",
                        WidgetKind::Gauge { .. } => "gauge",
                        WidgetKind::Timer { .. } => "timer",
                        WidgetKind::Lyrics { .. } => "lyrics",
                        WidgetKind::LifeWeeks { .. } => "life_weeks",
                    });
                }
            }
        }
        assert_eq!(seen.len(), 7);
        // Home shows CPU, RAM and GPU side by side.
        let metrics: Vec<_> = cfg.profiles["home"]
            .tiles
            .iter()
            .filter_map(|t| match &t.widget {
                Some(WidgetKind::Gauge { metric }) => Some((t.pos, *metric)),
                _ => None,
            })
            .collect();
        use tessel_core::config::Metric;
        assert_eq!(metrics, [(Some([1, 2]), Metric::Cpu), (Some([2, 2]), Metric::Ram), (Some([3, 2]), Metric::Gpu)]);
    }

    #[test]
    fn does_not_overwrite_existing_config() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tessel.toml"), "").unwrap();
        assert!(!ensure(d.path()).unwrap());
        assert!(!d.path().join("profiles").exists());
    }
}

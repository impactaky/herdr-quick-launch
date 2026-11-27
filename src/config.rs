use crate::launch::{Result, Selection};
use ratatui::style::Color;
use serde::Deserialize;
use std::{
    env, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

pub fn xdg(variable: &str, fallback: &str) -> PathBuf {
    env::var_os(variable)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(fallback))
}
pub fn state_dir() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join("herdr-quick-launch")
}

pub fn plugin_dir(variable: &str, plugin: bool) -> Result<Option<PathBuf>> {
    let path = plugin
        .then(|| env::var_os(variable))
        .flatten()
        .map(PathBuf::from);
    if let Some(dir) = &path {
        if !dir.is_absolute() {
            return Err(format!("{variable} must be an absolute directory"));
        }
        match fs::symlink_metadata(dir) {
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            _ if dir.is_dir() => {}
            _ => return Err(format!("{variable} is not an accessible directory")),
        }
    }
    Ok(path)
}

fn read_optional(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => match fs::symlink_metadata(path) {
            Err(probe) if probe.kind() == ErrorKind::NotFound => Ok(None),
            _ => Err(format!("{}: {e}", path.display())),
        },
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Models {
    pub claude: Vec<String>,
    pub codex: Vec<String>,
    #[serde(default)]
    pub suggest: crate::suggest::Config,
}
impl Models {
    pub fn load(path: Option<&Path>, plugin: bool) -> Result<Self> {
        let model_file = if let Some(path) = path {
            let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            Some((path.to_owned(), text))
        } else {
            let plugin_path =
                plugin_dir("HERDR_PLUGIN_CONFIG_DIR", plugin)?.map(|dir| dir.join("models.toml"));
            let legacy_path =
                xdg("XDG_CONFIG_HOME", ".config").join("herdr-quick-launch/models.toml");
            let mut found = None;
            for path in plugin_path.into_iter().chain([legacy_path]) {
                if let Some(text) = read_optional(&path)? {
                    found = Some((path, text));
                    break;
                }
            }
            found
        };
        let models: Self = match model_file {
            Some((path, text)) => {
                toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
            }
            None => toml::from_str(include_str!("../models.toml")).map_err(|e| e.to_string())?,
        };
        models.suggest.validate()?;
        for kind in ["claude", "codex"] {
            if models.for_kind(kind).is_empty() {
                return Err(format!("{kind}: model list is empty"));
            }
            for model in models.for_kind(kind) {
                Selection {
                    kind: kind.into(),
                    model: model.clone(),
                    effort: "high".into(),
                }
                .args()?;
            }
        }
        Ok(models)
    }
    pub fn for_kind(&self, kind: &str) -> &[String] {
        if kind == "codex" {
            &self.codex
        } else {
            &self.claude
        }
    }
    pub fn selection(&self, state: &Path, plugin_state: Option<&Path>) -> Result<Selection> {
        let legacy = || {
            fs::read(state.join("preferences.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Selection>(&bytes).ok())
        };
        let saved = if let Some(dir) = plugin_state {
            let path = dir.join("preferences.json");
            match read_optional(&path)? {
                Some(text) => Some(
                    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?,
                ),
                None => legacy(),
            }
        } else {
            legacy()
        };
        Ok(saved
            .filter(|s| s.args().is_ok() && self.for_kind(&s.kind).contains(&s.model))
            .unwrap_or_else(|| Selection {
                kind: "claude".into(),
                model: self.claude[0].clone(),
                effort: "medium".into(),
            }))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub background: Color,
    pub text: Color,
    pub accent: Color,
    pub menu: Color,
}
impl Palette {
    pub fn load() -> Result<Self> {
        let path = env::var_os("HERDR_CONFIG_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| xdg("XDG_CONFIG_HOME", ".config").join("herdr/config.toml"));
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        Self::from_toml(&text)
    }
    pub fn from_toml(text: &str) -> Result<Self> {
        let config: toml::Value = toml::from_str(text).map_err(|e| e.to_string())?;
        let theme = config.get("theme");
        let name = theme
            .and_then(|t| t.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("catppuccin");
        let mut palette = Self::named(name);
        if let Some(custom) = theme.and_then(|t| t.get("custom")) {
            for (key, target) in [
                ("panel_bg", &mut palette.background),
                ("text", &mut palette.text),
                ("accent", &mut palette.accent),
                ("surface0", &mut palette.menu),
            ] {
                if let Some(value) = custom.get(key).and_then(|v| v.as_str()) {
                    *target = parse_color(value)?;
                }
            }
        }
        Ok(palette)
    }
    fn named(name: &str) -> Self {
        // Herdr v0.9.5 src/app/state.rs: panel_bg, text, accent, surface0.
        let (background, text, accent, menu) =
            match name.to_lowercase().replace([' ', '_'], "-").as_str() {
                "catppuccin" | "catppuccin-mocha" => (
                    Color::Rgb(24, 24, 37),
                    Color::Rgb(205, 214, 244),
                    Color::Rgb(137, 180, 250),
                    Color::Rgb(49, 50, 68),
                ),
                "catppuccin-latte" | "latte" | "light" => (
                    Color::Rgb(239, 241, 245),
                    Color::Rgb(76, 79, 105),
                    Color::Rgb(30, 102, 245),
                    Color::Rgb(204, 208, 218),
                ),
                "terminal" => (Color::Reset, Color::Reset, Color::Blue, Color::Reset),
                "tokyo-night" | "tokyonight" => (
                    Color::Rgb(26, 27, 38),
                    Color::Rgb(192, 202, 245),
                    Color::Rgb(122, 162, 247),
                    Color::Rgb(36, 40, 59),
                ),
                "tokyo-night-day" | "tokyo-day" | "tokyonight-day" => (
                    Color::Rgb(225, 226, 231),
                    Color::Rgb(55, 96, 191),
                    Color::Rgb(46, 125, 233),
                    Color::Rgb(196, 200, 218),
                ),
                "dracula" => (
                    Color::Rgb(40, 42, 54),
                    Color::Rgb(248, 248, 242),
                    Color::Rgb(189, 147, 249),
                    Color::Rgb(68, 71, 90),
                ),
                "nord" => (
                    Color::Rgb(46, 52, 64),
                    Color::Rgb(236, 239, 244),
                    Color::Rgb(136, 192, 208),
                    Color::Rgb(59, 66, 82),
                ),
                "gruvbox" | "gruvbox-dark" => (
                    Color::Rgb(40, 40, 40),
                    Color::Rgb(235, 219, 178),
                    Color::Rgb(215, 153, 33),
                    Color::Rgb(60, 56, 54),
                ),
                "gruvbox-light" => (
                    Color::Rgb(251, 241, 199),
                    Color::Rgb(60, 56, 54),
                    Color::Rgb(7, 102, 120),
                    Color::Rgb(235, 219, 178),
                ),
                "one-dark" | "onedark" => (
                    Color::Rgb(40, 44, 52),
                    Color::Rgb(171, 178, 191),
                    Color::Rgb(97, 175, 239),
                    Color::Rgb(44, 49, 58),
                ),
                "one-light" | "onelight" => (
                    Color::Rgb(250, 250, 250),
                    Color::Rgb(56, 58, 66),
                    Color::Rgb(64, 120, 242),
                    Color::Rgb(240, 240, 241),
                ),
                "solarized" | "solarized-dark" => (
                    Color::Rgb(0, 43, 54),
                    Color::Rgb(147, 161, 161),
                    Color::Rgb(38, 139, 210),
                    Color::Rgb(7, 54, 66),
                ),
                "solarized-light" => (
                    Color::Rgb(253, 246, 227),
                    Color::Rgb(101, 123, 131),
                    Color::Rgb(38, 139, 210),
                    Color::Rgb(238, 232, 213),
                ),
                "kanagawa" => (
                    Color::Rgb(31, 31, 40),
                    Color::Rgb(220, 215, 186),
                    Color::Rgb(126, 156, 216),
                    Color::Rgb(42, 42, 55),
                ),
                "kanagawa-lotus" | "lotus" => (
                    Color::Rgb(242, 236, 188),
                    Color::Rgb(84, 84, 100),
                    Color::Rgb(77, 105, 155),
                    Color::Rgb(220, 213, 172),
                ),
                "rose-pine" | "rosepine" => (
                    Color::Rgb(25, 23, 36),
                    Color::Rgb(224, 222, 244),
                    Color::Rgb(196, 167, 231),
                    Color::Rgb(31, 29, 46),
                ),
                "rose-pine-dawn" | "rosepine-dawn" | "dawn" => (
                    Color::Rgb(250, 244, 237),
                    Color::Rgb(70, 66, 97),
                    Color::Rgb(144, 122, 169),
                    Color::Rgb(242, 233, 225),
                ),
                "vesper" => (
                    Color::Rgb(26, 26, 26),
                    Color::Rgb(255, 255, 255),
                    Color::Rgb(255, 199, 153),
                    Color::Rgb(35, 35, 35),
                ),
                _ => return Self::named("catppuccin"),
            };
        Self {
            background,
            text,
            accent,
            menu,
        }
    }
}

pub fn parse_color(value: &str) -> Result<Color> {
    let value = value.trim().to_lowercase();
    if matches!(value.as_str(), "reset" | "default" | "none" | "transparent") {
        return Ok(Color::Reset);
    }
    if let Some(inner) = value.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
        let values: Vec<u8> = inner
            .split(',')
            .map(|v| v.trim().parse::<u8>())
            .collect::<std::result::Result<_, _>>()
            .map_err(|e| e.to_string())?;
        if values.len() == 3 {
            return Ok(Color::Rgb(values[0], values[1], values[2]));
        }
    }
    if let Some(hex) = value
        .strip_prefix('#')
        .filter(|s| s.len() == 3 && s.is_ascii())
    {
        let full = hex.chars().flat_map(|c| [c, c]).collect::<String>();
        return format!("#{full}")
            .parse()
            .map_err(|_| format!("Invalid color: {value}"));
    }
    value.parse().map_err(|_| format!("Invalid color: {value}"))
}

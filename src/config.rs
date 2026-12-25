use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TrailColorMode {
    Rainbow,
    #[default]
    Random,
    Fixed,
}

pub const FILE_NAME: &str = "config.toml";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub theme: ThemeConfig,
    pub cursor: CursorConfig,
    pub trail: TrailConfig,
    pub motion: MotionConfig,
    pub effects: EffectsConfig,
    pub behavior: BehaviorConfig,
    pub hotkeys: HotkeysConfig,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ThemeConfig {
    pub glow_strength: f32,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            glow_strength: 0.18,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CursorConfig {
    pub size: f32,
    #[serde(skip_serializing)]
    opacity: Option<f32>,
    #[serde(default)]
    pub fill_color: String,
    #[serde(default)]
    pub rim_color: String,
    #[serde(default)]
    pub shadow_color: String,
    #[serde(skip_serializing)]
    rim_opacity: Option<f32>,
    #[serde(skip_serializing)]
    shadow_opacity: Option<f32>,
}

impl Default for CursorConfig {
    fn default() -> Self {
        Self {
            size: 44.0,
            opacity: None,
            fill_color: FILL_COLOR.into(),
            rim_color: RIM_COLOR.into(),
            shadow_color: SHADOW_COLOR.into(),
            rim_opacity: None,
            shadow_opacity: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct TrailConfig {
    pub width: f32,
    pub duration_ms: f32,
    #[serde(skip_serializing)]
    opacity: Option<f32>,
    pub max_nodes: i32,
    pub color_mode: TrailColorMode,
    #[serde(default)]
    pub fixed_color: String,
}

impl Default for TrailConfig {
    fn default() -> Self {
        Self {
            width: 32.0,
            duration_ms: 175.0,
            opacity: None,
            max_nodes: 128,
            color_mode: TrailColorMode::default(),
            fixed_color: TRAIL_COLOR.into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct MotionConfig {
    pub morph_start_speed: f32,
    pub morph_full_speed: f32,
    pub morph_in_ms: f32,
    pub morph_out_ms: f32,
    pub physics_motion_blur: bool,
}

impl Default for MotionConfig {
    fn default() -> Self {
        Self {
            morph_start_speed: 80.0,
            morph_full_speed: 950.0,
            morph_in_ms: 120.0,
            morph_out_ms: 50.0,
            physics_motion_blur: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct EffectsConfig {
    pub speed_colors: bool,
    pub slash_effect: bool,
    pub spark_particles: bool,
    pub click_pulse: bool,
}

impl Default for EffectsConfig {
    fn default() -> Self {
        Self {
            speed_colors: true,
            slash_effect: true,
            spark_particles: true,
            click_pulse: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct BehaviorConfig {
    pub pause_in_fullscreen: bool,
    pub shake_to_locate: bool,
    pub exclude_from_capture: bool,
    pub hide_tray_icon: bool,
    pub auto_hide_delay_sec: f32,
    pub disabled_processes: Vec<String>,
}

impl Default for BehaviorConfig {
    fn default() -> Self {
        Self {
            pause_in_fullscreen: true,
            shake_to_locate: false,
            exclude_from_capture: false,
            hide_tray_icon: false,
            auto_hide_delay_sec: 2.0,
            disabled_processes: vec![],
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct HotkeysConfig {
    pub enabled: bool,
    pub toggle: String,
    pub settings: String,
}

impl Default for HotkeysConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            toggle: "Ctrl+Alt+M".into(),
            settings: "Ctrl+Alt+S".into(),
        }
    }
}

const FILL_COLOR: &str = "#DCE4F0F0";
const RIM_COLOR: &str = "#7EC8FFCC";
const SHADOW_COLOR: &str = "#18243D61";
const TRAIL_COLOR: &str = "#7EC8FF6B";

fn color_bytes(text: &str, fallback_alpha: u8) -> Option<[u8; 4]> {
    let hex = text.trim().trim_start_matches('#');
    let (digits, step) = match hex.len() {
        3 => (3, 1),
        6 => (3, 2),
        8 => (4, 2),
        _ => return None,
    };
    let mut bytes = [0, 0, 0, fallback_alpha];
    for (i, channel) in bytes.iter_mut().take(digits).enumerate() {
        *channel = u8::from_str_radix(hex.get(i * step..(i + 1) * step)?, 16).ok()?;
        if step == 1 {
            *channel *= 17;
        }
    }
    Some(bytes)
}

fn normalize_color(color: &mut String, default: &str, legacy_opacity: Option<f32>) {
    let mut fallback = color_bytes(default, 255).unwrap();
    if let Some(opacity) = legacy_opacity.filter(|v| v.is_finite()) {
        fallback[3] = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    let [r, g, b, a] = color_bytes(color, fallback[3]).unwrap_or(fallback);
    *color = format!("#{r:02X}{g:02X}{b:02X}{a:02X}");
}

fn rgba(color: &str, default: &str) -> [f32; 4] {
    let fallback = color_bytes(default, 255).unwrap();
    color_bytes(color, fallback[3])
        .unwrap_or(fallback)
        .map(|v| v as f32 / 255.0)
}

impl Config {
    /// Only fall back to the old file when TOML is absent. A syntax error must
    /// never cause a user's TOML settings to be replaced with old values.
    pub fn open(path: &Path) -> io::Result<Self> {
        if path.try_exists()? {
            return Self::load(path);
        }
        let old = path.with_extension("json");
        if !old.try_exists()? {
            return Ok(Self::default());
        }
        Self::import_json(&old, path)?;
        Self::load(path)
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let text = fs::read_to_string(path)?;
        let mut config: Self =
            toml::from_str(text.trim_start_matches('\u{feff}')).map_err(|err| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{}\n{err}", path.display()),
                )
            })?;
        // TOML accepts nan and inf, but GPU geometry and clamp bounds must be finite.
        if ![
            config.theme.glow_strength,
            config.cursor.size,
            config.trail.width,
            config.trail.duration_ms,
            config.motion.morph_start_speed,
            config.motion.morph_full_speed,
            config.motion.morph_in_ms,
            config.motion.morph_out_ms,
            config.behavior.auto_hide_delay_sec,
        ]
        .into_iter()
        .all(f32::is_finite)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "配置中的数值必须是有限数字",
            ));
        }
        config.clamp();
        Ok(config)
    }

    fn encode(&self) -> io::Result<String> {
        toml::to_string_pretty(self).map_err(io::Error::other)
    }

    pub fn import_json(source: &Path, path: &Path) -> io::Result<()> {
        use std::io::Write;
        let data = Self::from_legacy_json(&fs::read_to_string(source)?)?.encode()?;
        match fs::File::create_new(path) {
            Ok(mut file) => file.write_all(data.as_bytes()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && path.is_file() => Ok(()),
            Err(e) => Err(e),
        }
    }

    fn from_legacy_json(text: &str) -> io::Result<Self> {
        let mut json: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
        for (key, default) in [
            ("preset", "mist"),
            ("cursorStyle", "skydive"),
            ("trailStyle", "comet"),
        ] {
            if let Some(value) = json.get_mut(key) {
                let normalized = value
                    .as_str()
                    .unwrap_or(default)
                    .trim()
                    .to_ascii_lowercase();
                let normalized = match (key, normalized.as_str()) {
                    ("preset", "adaptive") => "invert",
                    ("trailStyle", "osu") => "beads",
                    (
                        "preset",
                        v @ ("mist" | "skydive" | "obsidian" | "pure" | "invert" | "custom"),
                    )
                    | ("cursorStyle", v @ ("skydive" | "classic" | "osu" | "dot"))
                    | ("trailStyle", v @ ("comet" | "neon" | "beads" | "minimal" | "fluid")) => v,
                    _ => default,
                };
                *value = normalized.into();
            }
        }

        let mut sections = serde_json::json!({});
        for (old, section, key) in [
            ("glowStrength", "theme", "glow_strength"),
            ("cursorStyle", "cursor", "style"),
            ("arrowSize", "cursor", "size"),
            ("arrowOpacity", "cursor", "opacity"),
            ("customColor", "cursor", "fill_color"),
            ("customAccent", "cursor", "rim_color"),
            ("trailStyle", "trail", "style"),
            ("trailWidth", "trail", "width"),
            ("trailDurationMs", "trail", "duration_ms"),
            ("trailOpacity", "trail", "opacity"),
            ("customTrailColor", "trail", "fixed_color"),
            ("maxTrailNodes", "trail", "max_nodes"),
            ("morphStartSpeed", "motion", "morph_start_speed"),
            ("morphFullSpeed", "motion", "morph_full_speed"),
            ("morphInMs", "motion", "morph_in_ms"),
            ("morphOutMs", "motion", "morph_out_ms"),
            ("physicsMotionBlur", "motion", "physics_motion_blur"),
            ("speedColors", "effects", "speed_colors"),
            ("slashEffect", "effects", "slash_effect"),
            ("sparkParticles", "effects", "spark_particles"),
            ("clickPulse", "effects", "click_pulse"),
            ("pauseInFullscreen", "behavior", "pause_in_fullscreen"),
            ("shakeToLocate", "behavior", "shake_to_locate"),
            ("excludeFromCapture", "behavior", "exclude_from_capture"),
            ("hideTrayIcon", "behavior", "hide_tray_icon"),
            ("autoHideDelaySec", "behavior", "auto_hide_delay_sec"),
            ("disabledProcesses", "behavior", "disabled_processes"),
            ("enableHotkeys", "hotkeys", "enabled"),
            ("toggleHotkey", "hotkeys", "toggle"),
            ("settingsHotkey", "hotkeys", "settings"),
        ] {
            if let Some(value) = json.remove(old) {
                sections[section][key] = value;
            }
        }
        let mut cfg: Self = serde_json::from_value(sections)?;
        cfg.clamp();
        Ok(cfg)
    }

    pub fn clamp(&mut self) {
        normalize_color(
            &mut self.cursor.fill_color,
            FILL_COLOR,
            self.cursor.opacity.take(),
        );
        normalize_color(
            &mut self.cursor.rim_color,
            RIM_COLOR,
            self.cursor.rim_opacity.take(),
        );
        normalize_color(
            &mut self.cursor.shadow_color,
            SHADOW_COLOR,
            self.cursor.shadow_opacity.take(),
        );
        normalize_color(
            &mut self.trail.fixed_color,
            TRAIL_COLOR,
            self.trail.opacity.take(),
        );
        self.cursor.size = self.cursor.size.clamp(12.0, 56.0);
        self.trail.width = self.trail.width.clamp(3.0, 50.0);
        self.trail.duration_ms = self.trail.duration_ms.clamp(60.0, 600.0);
        self.motion.morph_start_speed = self.motion.morph_start_speed.clamp(1.0, 1200.0);
        self.motion.morph_full_speed = self
            .motion
            .morph_full_speed
            .clamp(self.motion.morph_start_speed + 120.0, 4000.0);
        self.motion.morph_in_ms = self.motion.morph_in_ms.clamp(15.0, 300.0);
        self.motion.morph_out_ms = self.motion.morph_out_ms.clamp(30.0, 500.0);
        self.theme.glow_strength = self.theme.glow_strength.clamp(0.0, 1.0);
        self.behavior.auto_hide_delay_sec = self.behavior.auto_hide_delay_sec.clamp(0.0, 300.0);
        self.trail.max_nodes = self.trail.max_nodes.clamp(12, 128);
    }
    pub fn radius(&self, dpi: f32) -> f32 {
        self.trail.width * 0.56 * dpi
    }
    pub fn palette(&self) -> ([[f32; 4]; 5], f32, f32) {
        let fill = rgba(&self.cursor.fill_color, FILL_COLOR);
        let rim = rgba(&self.cursor.rim_color, RIM_COLOR);
        let shadow = rgba(&self.cursor.shadow_color, SHADOW_COLOR);
        let [r, g, b, opacity] = rgba(&self.trail.fixed_color, TRAIL_COLOR);
        let rainbow = self.trail.color_mode == TrailColorMode::Rainbow;
        let core = if rainbow {
            [0.49, 0.78, 1.0, 1.0]
        } else {
            [r, g, b, 0.0]
        };
        let edge = if rainbow {
            [rim[0], rim[1], rim[2], 0.62]
        } else {
            [r, g, b, 0.62]
        };
        (
            [fill, rim, shadow, core, edge],
            opacity,
            self.theme.glow_strength.max(0.25),
        )
    }
}

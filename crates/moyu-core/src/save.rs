use crate::maps::{DisplayMode, Season, Weather};
use crate::sim::{Fish, PaintMark};
use crate::species::{
    KOI_SIZE_MAX, KOI_SIZE_MIN, LcgRng, PALETTES, TURTLE_LIMIT, TURTLE_SIZE_INITIAL,
    TURTLE_SIZE_MAX, TURTLE_SIZE_MIN, TURTLE_SPECIES, Temper, TurtleConfig, clamp, default_turtles,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QualityPreset {
    /// 60 FPS native resolution, full water simulation + caustics
    High,
    /// 30 FPS balanced native resolution, full visual effects
    Eco,
    /// 24 FPS ultra-low-power native (still 100% visual fidelity with zero-loss GPU optimizations)
    Ultra,
}

impl QualityPreset {
    pub fn target_fps(self) -> u32 {
        match self {
            QualityPreset::High => 60,
            QualityPreset::Eco => 30,
            QualityPreset::Ultra => 24,
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            QualityPreset::High => "细腻 · 60 帧",
            QualityPreset::Eco => "均衡 · 30 帧",
            QualityPreset::Ultra => "极省电 · 24 帧",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScreenMode {
    Single,
    Multi,
    Shared,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Location {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PondSettings {
    #[serde(default = "default_true")]
    pub follow_date: bool,
    #[serde(default = "default_season")]
    pub season: Season,
    #[serde(default = "default_weather")]
    pub weather: Weather,
    #[serde(default = "default_one")]
    pub speed: f64,
    #[serde(default = "default_true")]
    pub turtles: bool,
    #[serde(default = "default_turtles")]
    pub turtle_collection: Vec<TurtleConfig>,
    #[serde(default = "default_true")]
    pub crabs: bool,
    #[serde(default = "default_true")]
    pub butterflies: bool,
    #[serde(default)]
    pub names: bool,
    #[serde(default)]
    pub turtle_names: bool,
    #[serde(default)]
    pub chat: bool,
    #[serde(default = "default_quality")]
    pub quality: QualityPreset,
    #[serde(default = "default_display_mode")]
    pub display_mode: DisplayMode,
    #[serde(default = "default_screen_mode")]
    pub screen_mode: ScreenMode,
    #[serde(default)]
    pub screen_mode_set: bool,
    #[serde(default)]
    pub auto_weather: bool,
    #[serde(default)]
    pub location: Option<Location>,
    #[serde(default)]
    pub night: bool,
    #[serde(default = "default_true")]
    pub feed_mode: bool,
    #[serde(default = "default_true")]
    pub water: bool,
    #[serde(default = "default_water_vol")]
    pub water_vol: f64,
    #[serde(default = "default_true")]
    pub weather_sound: bool,
    #[serde(default = "default_weather_vol")]
    pub weather_vol: f64,
    #[serde(default = "default_true")]
    pub sfx: bool,
    #[serde(default = "default_volume")]
    pub volume: f64,
    #[serde(default = "default_half")]
    pub rain_amount: f64,
    #[serde(default = "default_half")]
    pub snow_amount: f64,
    #[serde(default)]
    pub sound_on: bool,
    #[serde(default)]
    pub card_collapsed: bool,
    #[serde(default = "default_soundscape_version")]
    pub soundscape_version: u32,
}

fn default_true() -> bool {
    true
}
fn default_season() -> Season {
    Season::Spring
}
fn default_weather() -> Weather {
    Weather::Sunny
}
fn default_one() -> f64 {
    1.0
}
fn default_half() -> f64 {
    0.5
}
fn default_quality() -> QualityPreset {
    QualityPreset::Eco
}
fn default_display_mode() -> DisplayMode {
    DisplayMode::Auto
}
fn default_screen_mode() -> ScreenMode {
    ScreenMode::Single
}
fn default_water_vol() -> f64 {
    0.2
}
fn default_weather_vol() -> f64 {
    0.8
}
fn default_volume() -> f64 {
    0.45
}
fn default_soundscape_version() -> u32 {
    2
}

impl Default for PondSettings {
    fn default() -> Self {
        Self {
            follow_date: true,
            season: Season::Spring,
            weather: Weather::Sunny,
            speed: 1.0,
            turtles: true,
            turtle_collection: default_turtles(),
            crabs: true,
            butterflies: true,
            names: false,
            turtle_names: false,
            chat: false,
            quality: QualityPreset::Eco,
            display_mode: DisplayMode::Auto,
            screen_mode: ScreenMode::Single,
            screen_mode_set: false,
            auto_weather: false,
            location: None,
            night: false,
            feed_mode: true,
            water: true,
            water_vol: 0.2,
            weather_sound: true,
            weather_vol: 0.8,
            sfx: true,
            volume: 0.45,
            rain_amount: 0.5,
            snow_amount: 0.5,
            sound_on: false,
            card_collapsed: false,
            soundscape_version: 2,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DailyStats {
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub count: u64,
    #[serde(default)]
    pub eaten: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedFish {
    pub id: String,
    pub name: String,
    pub palette: usize,
    pub temper: Temper,
    pub size: f64,
    pub base_size: f64,
    #[serde(default)]
    pub growth_base: u64,
    #[serde(default)]
    pub born: Option<i64>,
    #[serde(default)]
    pub last_meal: Option<i64>,
    #[serde(default)]
    pub friend: Option<String>,
    pub seed: u32,
    #[serde(default)]
    pub eaten: u64,
    #[serde(default)]
    pub marks: Vec<PaintMark>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveFile {
    #[serde(default)]
    pub rev: u64,
    pub fish: Vec<SavedFish>,
    #[serde(default)]
    pub settings: PondSettings,
    #[serde(default)]
    pub daily: DailyStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemorialEntry {
    pub name: String,
    pub palette: Option<usize>,
    pub temper: Option<Temper>,
    pub days: Option<u64>,
    pub eaten: u64,
    pub marks: bool,
    pub at: i64,
}

pub fn sanitize_turtles(list: &[TurtleConfig]) -> Vec<TurtleConfig> {
    let mut ids = HashSet::new();
    let mut out = Vec::new();
    for (i, t) in list.iter().take(TURTLE_LIMIT).enumerate() {
        if t.variant >= TURTLE_SPECIES.len() {
            continue;
        }
        let mut id = if t.id.is_empty() {
            format!("turtle-{}", i + 1)
        } else {
            t.id.chars().take(80).collect()
        };
        while !ids.insert(id.clone()) {
            id.push_str(&format!("-{i}"));
        }
        let trimmed: String = t.name.trim().chars().take(12).collect();
        let name = if trimmed.is_empty() {
            TURTLE_SPECIES[t.variant].name.to_string()
        } else {
            trimmed
        };
        let size = if t.size.is_finite() {
            clamp(t.size, TURTLE_SIZE_MIN, TURTLE_SIZE_MAX)
        } else {
            TURTLE_SIZE_INITIAL
        };
        out.push(TurtleConfig {
            id,
            variant: t.variant,
            name,
            size,
        });
    }
    out
}

pub fn fish_to_saved(f: &Fish) -> SavedFish {
    SavedFish {
        id: f.id.clone(),
        name: f.name.clone(),
        palette: f.palette,
        temper: f.temper,
        size: f.size,
        base_size: f.base_size,
        growth_base: f.growth_base,
        born: f.born,
        last_meal: f.last_meal,
        friend: f.friend.clone(),
        seed: f.seed,
        eaten: f.eaten,
        marks: f.marks.clone(),
    }
}

pub fn saved_to_fish(s: &SavedFish, index: usize, now_ms: i64) -> Fish {
    let mut rng = LcgRng::new((index as u32).wrapping_add(8));
    let mut f = Fish::create(index, &mut rng, now_ms);
    if !s.id.is_empty() {
        f.id = s.id.chars().take(80).collect();
    }
    let trimmed: String = s.name.trim().chars().take(12).collect();
    if !trimmed.is_empty() {
        f.name = trimmed;
    }
    f.palette = if s.palette < PALETTES.len() { s.palette } else { 0 };
    f.temper = s.temper;
    f.size = clamp(s.size, KOI_SIZE_MIN, KOI_SIZE_MAX);
    f.base_size = clamp(s.base_size, KOI_SIZE_MIN, KOI_SIZE_MAX);
    f.growth_base = s.growth_base.min(9_999_999);
    f.born = s.born;
    f.last_meal = s.last_meal;
    f.friend = s.friend.clone();
    f.seed = s.seed;
    f.eaten = s.eaten.min(9_999_999);
    f.marks = s
        .marks
        .iter()
        .take(400)
        .filter(|m| m.x.is_finite() && m.y.is_finite() && m.r.is_finite() && is_hex_color(&m.color))
        .map(|m| PaintMark {
            x: clamp(m.x, -32.0, 32.0),
            y: clamp(m.y, -16.0, 16.0),
            r: clamp(m.r, 1.0, 8.0),
            color: m.color.clone(),
        })
        .collect();
    f
}

fn is_hex_color(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
}

pub fn create_initial_fish(now_ms: i64) -> Vec<Fish> {
    (0..24)
        .map(|i| {
            let mut rng = LcgRng::new((i as u32) * 7 + 3);
            let mut f = Fish::create(i, &mut rng, now_ms);
            f.id = format!("koi-{}", i + 1);
            f
        })
        .collect()
}

pub fn parse_and_sanitize_save(raw: &str, now_ms: i64) -> Option<(u64, Vec<Fish>, PondSettings, DailyStats)> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let fish_arr = value.get("fish")?.as_array()?;
    if fish_arr.is_empty() {
        return None;
    }
    let rev = value.get("rev").and_then(|v| v.as_u64()).unwrap_or(0);
    let mut fish = Vec::new();
    for (i, item) in fish_arr.iter().take(60).enumerate() {
        let Ok(saved) = serde_json::from_value::<SavedFish>(item.clone()) else {
            continue;
        };
        fish.push(saved_to_fish(&saved, i, now_ms));
    }
    if fish.is_empty() {
        return None;
    }
    let mut settings: PondSettings = value
        .get("settings")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    settings.speed = clamp(settings.speed, 0.3, 2.0);
    settings.volume = clamp(settings.volume, 0.0, 1.0);
    settings.water_vol = clamp(settings.water_vol, 0.0, 1.0);
    settings.weather_vol = clamp(settings.weather_vol, 0.0, 1.0);
    settings.rain_amount = clamp(settings.rain_amount, 0.0, 1.0);
    settings.snow_amount = clamp(settings.snow_amount, 0.0, 1.0);
    settings.turtle_collection = sanitize_turtles(&settings.turtle_collection);
    if settings.soundscape_version != 2 {
        settings.water_vol = 0.2;
        settings.weather_vol = 0.8;
        settings.soundscape_version = 2;
    }
    if let Some(loc) = settings.location.as_mut() {
        loc.name = loc.name.chars().take(80).collect();
        loc.latitude = clamp(loc.latitude, -90.0, 90.0);
        loc.longitude = clamp(loc.longitude, -180.0, 180.0);
    }
    let daily: DailyStats = value
        .get("daily")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    Some((rev, fish, settings, daily))
}

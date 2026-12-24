use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

pub const BODY_NOSE: f64 = 34.0;
pub const BODY_TAIL: f64 = -58.0;
pub const BODY_LENGTH: f64 = 92.0;
pub const BODY_SEGMENTS: usize = 16;
pub const BODY_RIGID: usize = 5;
pub const BODY_LEFT: f64 = -60.0;
pub const BODY_WIDTH: f64 = 96.0;
pub const BODY_HALF: f64 = 14.0;

pub const KOI_SIZE_MIN: f64 = 0.45;
pub const KOI_SIZE_MAX: f64 = 1.0;
pub const KOI_SIZE_INITIAL: f64 = 1.0;

pub const TURTLE_SIZE_MIN: f64 = 0.6;
pub const TURTLE_SIZE_MAX: f64 = 1.2;
pub const TURTLE_SIZE_INITIAL: f64 = 0.9;
pub const TURTLE_LIMIT: usize = 8;

pub const INITIAL_PALETTE_COUNT: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FishSpeciesGroup {
    Koi,
    Goldfish,
    Medaka,
    Guppy,
    Dragon,
}

impl FishSpeciesGroup {
    pub const ALL: [FishSpeciesGroup; 5] = [
        FishSpeciesGroup::Koi,
        FishSpeciesGroup::Goldfish,
        FishSpeciesGroup::Medaka,
        FishSpeciesGroup::Guppy,
        FishSpeciesGroup::Dragon,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Koi => "锦鲤",
            Self::Goldfish => "金鱼",
            Self::Medaka => "青鳉",
            Self::Guppy => "孔雀鱼",
            Self::Dragon => "龙鱼",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FishShape {
    Koi,
    Fantail,
    Comet,
    Medaka,
    Guppy,
    Dragon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FinStyle {
    Koi,
    Round,
    Long,
    Small,
    Pointed,
    Dragon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FishKind {
    Kohaku,
    Sanke,
    Ogon,
    Utsuri,
    Tancho,
    Karasu,
    Benigoi,
    Ryukin,
    Comet,
    MedakaOrange,
    MedakaPlatinum,
    GuppyBlue,
    GuppyRed,
    DragonRed,
    DragonGold,
    DragonSilver,
}

#[derive(Debug, Clone, Copy)]
pub struct FishPalette {
    pub name: &'static str,
    pub base: &'static str,
    pub spot: &'static str,
    pub second: Option<&'static str>,
    pub fin: &'static str,
    pub kind: FishKind,
    pub species: FishSpeciesGroup,
    pub shape: FishShape,
    pub scale: f64,
    pub pace: f64,
    pub note: Option<&'static str>,
    pub is_starter_koi: bool,
}

pub const PALETTES: [FishPalette; 16] = [
    FishPalette {
        name: "红白",
        base: "#f5f0e2",
        spot: "#cc4a2c",
        second: None,
        fin: "#f3f0e6",
        kind: FishKind::Kohaku,
        species: FishSpeciesGroup::Koi,
        shape: FishShape::Koi,
        scale: 1.0,
        pace: 1.0,
        note: None,
        is_starter_koi: true,
    },
    FishPalette {
        name: "大正三色",
        base: "#f3eee1",
        spot: "#c8482c",
        second: Some("#1d2526"),
        fin: "#f0ede3",
        kind: FishKind::Sanke,
        species: FishSpeciesGroup::Koi,
        shape: FishShape::Koi,
        scale: 1.0,
        pace: 1.0,
        note: None,
        is_starter_koi: true,
    },
    FishPalette {
        name: "黄金",
        base: "#d9a23a",
        spot: "#d49a2e",
        second: None,
        fin: "#e2b458",
        kind: FishKind::Ogon,
        species: FishSpeciesGroup::Koi,
        shape: FishShape::Koi,
        scale: 1.0,
        pace: 1.0,
        note: None,
        is_starter_koi: true,
    },
    FishPalette {
        name: "白写",
        base: "#efeee5",
        spot: "#1e2727",
        second: None,
        fin: "#ecebe3",
        kind: FishKind::Utsuri,
        species: FishSpeciesGroup::Koi,
        shape: FishShape::Koi,
        scale: 1.0,
        pace: 1.0,
        note: None,
        is_starter_koi: true,
    },
    FishPalette {
        name: "丹顶",
        base: "#f6f3ea",
        spot: "#cf3f2b",
        second: None,
        fin: "#f2f1e9",
        kind: FishKind::Tancho,
        species: FishSpeciesGroup::Koi,
        shape: FishShape::Koi,
        scale: 1.0,
        pace: 1.0,
        note: None,
        is_starter_koi: true,
    },
    FishPalette {
        name: "墨鲤",
        base: "#2a3130",
        spot: "#161c1d",
        second: None,
        fin: "#444c49",
        kind: FishKind::Karasu,
        species: FishSpeciesGroup::Koi,
        shape: FishShape::Koi,
        scale: 1.0,
        pace: 1.0,
        note: None,
        is_starter_koi: true,
    },
    FishPalette {
        name: "纯红",
        base: "#cb3025",
        spot: "#cb3025",
        second: None,
        fin: "#c9382c",
        kind: FishKind::Benigoi,
        species: FishSpeciesGroup::Koi,
        shape: FishShape::Koi,
        scale: 1.0,
        pace: 1.0,
        note: None,
        is_starter_koi: true,
    },
    FishPalette {
        name: "琉金",
        base: "#e9792c",
        spot: "#e15d25",
        second: None,
        fin: "#ef9952",
        kind: FishKind::Ryukin,
        species: FishSpeciesGroup::Goldfish,
        shape: FishShape::Fantail,
        scale: 0.5,
        pace: 0.76,
        note: Some("圆润短身，宽大的双叶扇尾"),
        is_starter_koi: false,
    },
    FishPalette {
        name: "红白草金",
        base: "#f9cf87",
        spot: "#e05a24",
        second: None,
        fin: "#ffcd85",
        kind: FishKind::Comet,
        species: FishSpeciesGroup::Goldfish,
        shape: FishShape::Comet,
        scale: 0.5,
        pace: 1.0,
        note: Some("修长身形，明亮大眼，轻盈舒展的长尾"),
        is_starter_koi: false,
    },
    FishPalette {
        name: "橙红青鳉",
        base: "#e8a342",
        spot: "#dd852c",
        second: None,
        fin: "#e9ca8b",
        kind: FishKind::MedakaOrange,
        species: FishSpeciesGroup::Medaka,
        shape: FishShape::Medaka,
        scale: 0.44,
        pace: 1.2,
        note: Some("小巧纤细，橙金色背脊与透明尾鳍"),
        is_starter_koi: false,
    },
    FishPalette {
        name: "白金青鳉",
        base: "#cadde0",
        spot: "#e1edf0",
        second: None,
        fin: "#cbdfe3",
        kind: FishKind::MedakaPlatinum,
        species: FishSpeciesGroup::Medaka,
        shape: FishShape::Medaka,
        scale: 0.44,
        pace: 1.2,
        note: Some("银蓝色细身，背上闪着一道柔光"),
        is_starter_koi: false,
    },
    FishPalette {
        name: "蓝礼服孔雀",
        base: "#adbfc1",
        spot: "#258fbd",
        second: Some("#172e44"),
        fin: "#328dbb",
        kind: FishKind::GuppyBlue,
        species: FishSpeciesGroup::Guppy,
        shape: FishShape::Guppy,
        scale: 0.46,
        pace: 1.08,
        note: Some("雄鱼细身，深色后躯，蓝色三角扇尾带细斑"),
        is_starter_koi: false,
    },
    FishPalette {
        name: "红尾孔雀",
        base: "#c6c3a1",
        spot: "#dc6234",
        second: Some("#3d463a"),
        fin: "#df693d",
        kind: FishKind::GuppyRed,
        species: FishSpeciesGroup::Guppy,
        shape: FishShape::Guppy,
        scale: 0.46,
        pace: 1.08,
        note: Some("雄鱼银金色细身，橙黑体斑，红橙色大扇尾"),
        is_starter_koi: false,
    },
    FishPalette {
        name: "红龙",
        base: "#a83228",
        spot: "#e45b35",
        second: None,
        fin: "#c94432",
        kind: FishKind::DragonRed,
        species: FishSpeciesGroup::Dragon,
        shape: FishShape::Dragon,
        scale: 0.68,
        pace: 0.9,
        note: Some("赤红鳞光，长身大尾，游过荷叶下像一缕火"),
        is_starter_koi: false,
    },
    FishPalette {
        name: "金龙",
        base: "#b8872c",
        spot: "#f0c65d",
        second: None,
        fin: "#d2a846",
        kind: FishKind::DragonGold,
        species: FishSpeciesGroup::Dragon,
        shape: FishShape::Dragon,
        scale: 0.68,
        pace: 0.86,
        note: Some("金色鳞片层层叠光，尾鳍舒展"),
        is_starter_koi: false,
    },
    FishPalette {
        name: "银龙",
        base: "#aebfc1",
        spot: "#e0eeee",
        second: None,
        fin: "#b8d2d3",
        kind: FishKind::DragonSilver,
        species: FishSpeciesGroup::Dragon,
        shape: FishShape::Dragon,
        scale: 0.68,
        pace: 0.95,
        note: Some("银白长身带冷光，鳍尾轻盈透明"),
        is_starter_koi: false,
    },
];

#[derive(Debug, Clone, Copy)]
pub struct FishMotion {
    pub rigid: usize,
    pub bend: f64,
    pub start: f64,
    pub envelope: f64,
    pub amplitude: f64,
    pub wave: f64,
    pub base_hz: f64,
    pub speed_hz: f64,
    pub effort_hz: f64,
    pub max_hz: f64,
    pub preview_hz: f64,
    pub tail_joint: usize,
    pub pectoral: usize,
    pub pelvic: usize,
    pub fin_scale: f64,
    pub fin_style: FinStyle,
    pub speed_mul: f64,
    pub turn_gain: f64,
    pub max_turn: f64,
    pub response: f64,
    pub amp_floor: f64,
    pub amp_gain: f64,
    pub turn_amp: f64,
}

pub fn fish_motion_for(shape: FishShape) -> FishMotion {
    match shape {
        FishShape::Koi => FishMotion {
            rigid: 5,
            bend: 0.17,
            start: 0.27,
            envelope: 2.0,
            amplitude: 6.4,
            wave: 4.6,
            base_hz: 0.22,
            speed_hz: 2.0,
            effort_hz: 0.35,
            max_hz: 4.0,
            preview_hz: 1.1,
            tail_joint: 11,
            pectoral: 4,
            pelvic: 8,
            fin_scale: 1.0,
            fin_style: FinStyle::Koi,
            speed_mul: 1.0,
            turn_gain: 2.0,
            max_turn: 1.3,
            response: 4.0,
            amp_floor: 0.08,
            amp_gain: 0.82,
            turn_amp: 0.28,
        },
        FishShape::Fantail => FishMotion {
            rigid: 8,
            bend: 0.11,
            start: 0.5,
            envelope: 1.55,
            amplitude: 7.1,
            wave: 3.2,
            base_hz: 0.24,
            speed_hz: 1.55,
            effort_hz: 0.35,
            max_hz: 3.7,
            preview_hz: 1.05,
            tail_joint: 8,
            pectoral: 4,
            pelvic: 7,
            fin_scale: 1.0,
            fin_style: FinStyle::Round,
            speed_mul: 0.64,
            turn_gain: 1.45,
            max_turn: 1.0,
            response: 3.2,
            amp_floor: 0.06,
            amp_gain: 0.92,
            turn_amp: 0.22,
        },
        FishShape::Comet => FishMotion {
            rigid: 5,
            bend: 0.16,
            start: 0.3,
            envelope: 2.1,
            amplitude: 6.8,
            wave: 4.4,
            base_hz: 0.28,
            speed_hz: 2.35,
            effort_hz: 0.42,
            max_hz: 4.8,
            preview_hz: 1.25,
            tail_joint: 9,
            pectoral: 4,
            pelvic: 8,
            fin_scale: 0.9,
            fin_style: FinStyle::Round,
            speed_mul: 1.08,
            turn_gain: 2.35,
            max_turn: 1.7,
            response: 4.5,
            amp_floor: 0.09,
            amp_gain: 0.9,
            turn_amp: 0.3,
        },
        FishShape::Medaka => FishMotion {
            rigid: 6,
            bend: 0.13,
            start: 0.48,
            envelope: 2.35,
            amplitude: 3.5,
            wave: 5.6,
            base_hz: 0.62,
            speed_hz: 3.3,
            effort_hz: 0.7,
            max_hz: 6.8,
            preview_hz: 2.0,
            tail_joint: 11,
            pectoral: 4,
            pelvic: 8,
            fin_scale: 0.38,
            fin_style: FinStyle::Small,
            speed_mul: 1.18,
            turn_gain: 3.4,
            max_turn: 2.2,
            response: 5.4,
            amp_floor: 0.1,
            amp_gain: 0.58,
            turn_amp: 0.22,
        },
        FishShape::Guppy => FishMotion {
            rigid: 6,
            bend: 0.1,
            start: 0.54,
            envelope: 1.75,
            amplitude: 3.1,
            wave: 4.6,
            base_hz: 0.58,
            speed_hz: 3.1,
            effort_hz: 0.62,
            max_hz: 6.2,
            preview_hz: 1.8,
            tail_joint: 7,
            pectoral: 4,
            pelvic: 6,
            fin_scale: 0.36,
            fin_style: FinStyle::Pointed,
            speed_mul: 1.32,
            turn_gain: 3.8,
            max_turn: 2.8,
            response: 6.0,
            amp_floor: 0.12,
            amp_gain: 0.58,
            turn_amp: 0.25,
        },
        FishShape::Dragon => FishMotion {
            rigid: 8,
            bend: 0.055,
            start: 0.56,
            envelope: 1.7,
            amplitude: 2.35,
            wave: 2.8,
            base_hz: 0.18,
            speed_hz: 1.35,
            effort_hz: 0.22,
            max_hz: 2.7,
            preview_hz: 0.82,
            tail_joint: 9,
            pectoral: 4,
            pelvic: 7,
            fin_scale: 0.82,
            fin_style: FinStyle::Dragon,
            speed_mul: 0.72,
            turn_gain: 1.25,
            max_turn: 0.9,
            response: 2.8,
            amp_floor: 0.045,
            amp_gain: 0.52,
            turn_amp: 0.12,
        },
    }
}

pub fn palette_by_index(index: usize) -> &'static FishPalette {
    PALETTES.get(index).unwrap_or(&PALETTES[0])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Temper {
    Greedy,
    Timid,
    Loner,
    Tame,
}

impl Temper {
    pub const ALL: [Temper; 4] = [Temper::Greedy, Temper::Timid, Temper::Loner, Temper::Tame];

    pub fn from_index(i: usize) -> Self {
        Self::ALL[i % Self::ALL.len()]
    }

    pub fn traits(self) -> TemperTraits {
        match self {
            Temper::Greedy => TemperTraits {
                appetite: 0.95,
                react: 0.18,
                scatter: 0.85,
                company: 0.0,
            },
            Temper::Timid => TemperTraits {
                appetite: 0.66,
                react: 0.95,
                scatter: 1.45,
                company: 0.5,
            },
            Temper::Loner => TemperTraits {
                appetite: 0.78,
                react: 0.55,
                scatter: 1.1,
                company: -0.7,
            },
            Temper::Tame => TemperTraits {
                appetite: 0.84,
                react: 0.32,
                scatter: 0.7,
                company: 0.8,
            },
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Temper::Greedy => "贪",
            Temper::Timid => "怯",
            Temper::Loner => "独",
            Temper::Tame => "亲",
        }
    }

    pub fn full_label(self) -> &'static str {
        match self {
            Temper::Greedy => "贪吃 · 总第一个冲到食",
            Temper::Timid => "胆小 · 一点动静就躲开",
            Temper::Loner => "独行 · 喜欢自己待着",
            Temper::Tame => "亲人 · 爱凑在鱼群里",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TemperTraits {
    pub appetite: f64,
    pub react: f64,
    pub scatter: f64,
    pub company: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct TurtleSpecies {
    pub id: &'static str,
    pub name: &'static str,
    pub note: &'static str,
    pub shell: &'static str,
    pub light: &'static str,
    pub seam: &'static str,
    pub line: &'static str,
    pub skin: &'static str,
    pub stripe: &'static str,
    pub ear: Option<&'static str>,
    pub shell_width: f64,
    pub shell_rear: f64,
    pub serration: f64,
    pub is_slider: bool,
    pub keels: u8,
    pub head_width: f64,
    pub head_length: f64,
    pub tail_length: f64,
}

pub const TURTLE_SPECIES: [TurtleSpecies; 4] = [
    TurtleSpecies {
        id: "red-ear",
        name: "红耳龟",
        note: "橄榄绿椭圆背甲，眼后有横向红斑",
        shell: "#414c2d",
        light: "#849056",
        seam: "#29301d",
        line: "#b1ad65",
        skin: "#424e35",
        stripe: "#cec58a",
        ear: Some("#bd432f"),
        shell_width: 0.9,
        shell_rear: 0.06,
        serration: 0.33,
        is_slider: true,
        keels: 0,
        head_width: 1.0,
        head_length: 0.95,
        tail_length: 7.5,
    },
    TurtleSpecies {
        id: "reeves",
        name: "中华草龟",
        note: "深褐色长背甲、三条纵棱，灰黑头颈带浅黄细纹",
        shell: "#3f3627",
        light: "#78674c",
        seam: "#29251e",
        line: "#948369",
        skin: "#474b40",
        stripe: "#c0b78b",
        ear: None,
        shell_width: 0.8,
        shell_rear: 0.015,
        serration: 0.08,
        is_slider: false,
        keels: 3,
        head_width: 1.08,
        head_length: 0.88,
        tail_length: 10.5,
    },
    TurtleSpecies {
        id: "yellow-throat",
        name: "黄喉拟水龟",
        note: "黄褐背甲，灰色头顶，眼后乳黄色条纹",
        shell: "#827043",
        light: "#b2a074",
        seam: "#574c35",
        line: "#bcac7b",
        skin: "#76796a",
        stripe: "#e0d6ab",
        ear: None,
        shell_width: 0.86,
        shell_rear: 0.035,
        serration: 0.06,
        is_slider: false,
        keels: 0,
        head_width: 0.94,
        head_length: 1.0,
        tail_length: 7.0,
    },
    TurtleSpecies {
        id: "yellow-belly",
        name: "黄腹滑龟",
        note: "深橄榄色背甲带黄纹，眼后是宽的竖向黄斑",
        shell: "#39452e",
        light: "#75814b",
        seam: "#252e20",
        line: "#c4b862",
        skin: "#3b4832",
        stripe: "#d9cd80",
        ear: Some("#d5c66e"),
        shell_width: 0.94,
        shell_rear: 0.075,
        serration: 0.46,
        is_slider: true,
        keels: 0,
        head_width: 1.02,
        head_length: 0.94,
        tail_length: 7.5,
    },
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TurtleConfig {
    pub id: String,
    pub variant: usize,
    pub name: String,
    pub size: f64,
}

pub fn default_turtles() -> Vec<TurtleConfig> {
    vec![
        TurtleConfig {
            id: "turtle-1".into(),
            variant: 0,
            name: "小荷".into(),
            size: TURTLE_SIZE_INITIAL,
        },
        TurtleConfig {
            id: "turtle-2".into(),
            variant: 1,
            name: "慢慢".into(),
            size: TURTLE_SIZE_INITIAL,
        },
    ]
}

pub fn parse_hex_rgb(hex: &str) -> [u8; 3] {
    let s = hex.trim_start_matches('#');
    if s.len() >= 6 {
        let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(255);
        let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(255);
        let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(255);
        [r, g, b]
    } else {
        [255, 255, 255]
    }
}

pub fn parse_hex_rgb_f32(hex: &str) -> [f32; 3] {
    let [r, g, b] = parse_hex_rgb(hex);
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

#[inline]
pub fn clamp(x: f64, a: f64, b: f64) -> f64 {
    x.max(a).min(b)
}

#[inline]
pub fn wrap_angle(a: f64) -> f64 {
    a.sin().atan2(a.cos())
}

pub fn fish_fin_spread(thrust: f64, turn: f64, phase: f64, side: f64, pair: usize, body_speed: f64) -> f64 {
    let thrust = clamp(thrust, 0.0, 1.0);
    let turn = clamp(turn, -3.0, 3.0);
    let fan = 1.0 - thrust;
    let spread = 1.06 - 0.56 * clamp(body_speed / 1.3, 0.0, 1.0);
    let stroke = (phase * 0.7 + side * 0.35 - (pair as f64) * 0.8).sin() * 0.1 * fan;
    let turn_mul = if pair != 0 { 0.07 } else { 0.16 };
    let pair_mul = if pair != 0 { 0.55 } else { 0.95 };
    clamp(spread + stroke + side * turn * turn_mul, 0.3, 1.55) * pair_mul
}

/// Deterministic LCG matching `PondCore.randomSeed` in `core.js`.
#[derive(Debug, Clone)]
pub struct LcgRng {
    state: u32,
}

impl LcgRng {
    pub fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    pub fn next_f64(&mut self) -> f64 {
        self.state = self.state.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.state as f64) / 4294967296.0
    }

    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + self.next_f64() * (hi - lo)
    }

    pub fn angle(&mut self) -> f64 {
        self.next_f64() * TAU
    }
}

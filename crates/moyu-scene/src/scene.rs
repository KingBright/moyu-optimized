use crate::look::{LookEnv, MoonPhaseInfo, POND_DEEP, lerp_look, look_for, moon_phase, pond_tone_for, smoothstep};
use moyu_art::{DrifterCatalog, DrifterDef, FloaterDef, girth_of, half_width, seasonal_floaters, turtle_shell_half_width};
use moyu_core::{
    BODY_HALF, BODY_LENGTH, BODY_NOSE, BODY_SEGMENTS, BedFit, FinStyle, Fish, FishKind, FishPose,
    LcgRng, PALETTES, PondHabitat, PondSettings, PondSimulation, Season, TURTLE_SPECIES, Temper,
    TurtleConfig, Weather, clamp, design_to_screen, fish_fin_spread, fish_motion_for, fish_pose,
    palette_by_index, parse_hex_rgb_f32, pond_map, wrap_angle,
};
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const MOON_RISE_MS: f64 = 20.0 * 60.0 * 1000.0;
const LOTUS_BLOOM: f64 = 60.0;
const LOTUS_GROW: f64 = 40.0;
const TURTLE_CLEARANCE: f64 = 38.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Layer {
    Shadow = 0,
    Under = 1,
    Floaters = 2,
    Surface = 3,
    PlantShadow = 4,
    Plants = 5,
    AirShadow = 6,
    Air = 7,
    Glow = 8,
}

impl Layer {
    pub const ALL: [Layer; 9] = [
        Layer::Shadow,
        Layer::Under,
        Layer::Floaters,
        Layer::Surface,
        Layer::PlantShadow,
        Layer::Plants,
        Layer::AirShadow,
        Layer::Air,
        Layer::Glow,
    ];
}

#[derive(Debug, Clone, Copy)]
pub struct DropCmd {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub strength: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct FloaterCmd {
    pub ix: f32,
    pub iy: f32,
    pub irx: f32,
    pub iry: f32,
    pub rot: f32,
    pub angle: f32,
    pub dx: f32,
    pub dy: f32,
    pub push: f32,
    pub snow_k: f32,
    pub wet_kind: f32,
    pub pool: f32,
    pub seed: f32,
}

#[derive(Debug, Clone)]
pub struct SpriteCmd {
    pub layer: Layer,
    pub sprite: String,
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub sx: f32,
    pub sy: f32,
    pub color: [f32; 4],
    pub fog: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct PlantCmd {
    pub layer: Layer,
    pub sprite: String,
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub sx: f32,
    pub sy: f32,
    pub bend: f32,
    pub leaf: bool,
    pub unit: f32,
    pub color: [f32; 4],
    pub fog: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct BodyLight {
    pub widths: [f32; BODY_SEGMENTS + 1],
    pub metal: f32,
    pub gloss: f32,
}

#[derive(Debug, Clone)]
pub struct FishCmd {
    pub layer: Layer,
    pub cell: usize,
    pub pose: FishPose,
    pub s: f32,
    pub cx: f32,
    pub cy: f32,
    pub k: f32,
    pub color: [f32; 4],
    pub fog: [f32; 4],
    pub dx: f32,
    pub dy: f32,
    pub light: Option<BodyLight>,
}

/// Complete renderer-agnostic frame command buffer produced by `PondScene::draw`.
#[derive(Debug, Clone, Default)]
pub struct SceneFrame {
    pub drops: Vec<DropCmd>,
    pub floaters: Vec<FloaterCmd>,
    pub sprites: Vec<SpriteCmd>,
    pub plants: Vec<PlantCmd>,
    pub fish: Vec<FishCmd>,
}

impl SceneFrame {
    pub fn clear(&mut self) {
        self.drops.clear();
        self.floaters.clear();
        self.sprites.clear();
        self.plants.clear();
        self.fish.clear();
    }
}

#[derive(Debug, Clone)]
pub struct ThunderEvent {
    pub delay: f64,
    pub strength: f64,
}

#[derive(Debug, Clone)]
pub struct ChatBubble {
    pub fish_a: String,
    pub fish_b: String,
    pub text: &'static str,
    pub until: f64,
}

#[derive(Debug, Clone)]
pub struct TurtleEntity {
    pub id: String,
    pub name: String,
    pub variant: usize,
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub v: f64,
    pub turn: f64,
    pub stroke: f64,
    pub depth: f64,
    pub depth_goal: f64,
    pub goal: Option<[f64; 2]>,
    pub goal_time: f64,
    pub rest: f64,
    pub breath: f64,
    pub surfaced: f64,
    pub look: f64,
    pub look_goal: f64,
    pub neck: f64,
    pub size: f64,
    pub bubble: f64,
}

impl TurtleEntity {
    fn new(cfg: &TurtleConfig, rng: &mut LcgRng) -> Self {
        Self {
            id: cfg.id.clone(),
            name: cfg.name.clone(),
            variant: cfg.variant,
            x: 0.25 + rng.next_f64() * 0.5,
            y: 0.3 + rng.next_f64() * 0.45,
            angle: rng.angle(),
            v: 0.0,
            turn: 0.0,
            stroke: rng.angle(),
            depth: 0.5,
            depth_goal: 0.5,
            goal: None,
            goal_time: 0.0,
            rest: 2.0 + rng.next_f64() * 4.0,
            breath: 20.0 + rng.next_f64() * 30.0,
            surfaced: 0.0,
            look: 0.0,
            look_goal: 0.0,
            neck: 1.0,
            size: cfg.size,
            bubble: 0.0,
        }
    }

    fn head_pos(&self, w: f64, h: f64, scale: f64) -> [f64; 2] {
        let s = scale * self.size;
        let sp = &TURTLE_SPECIES[self.variant.min(TURTLE_SPECIES.len() - 1)];
        let d = (15.5 + 2.9 * self.neck + 15.0 * sp.head_length) * s;
        [self.x * w + self.angle.cos() * d, self.y * h + self.angle.sin() * d]
    }
}

#[derive(Debug, Clone)]
struct ButterflyEntity {
    species: usize,
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    heading: f64,
    alt: f64,
    flap: f64,
    phase: f64,
    resting: bool,
    target: Option<(f64, f64, bool)>,
    timer: f64,
    glide: f64,
    wander: f64,
    open: f64,
}

impl ButterflyEntity {
    fn new(species: usize, rng: &mut LcgRng) -> Self {
        Self {
            species,
            x: -1.0,
            y: -1.0,
            vx: 0.0,
            vy: 0.0,
            heading: rng.angle(),
            alt: 0.8,
            flap: 0.0,
            phase: rng.angle(),
            resting: false,
            target: None,
            timer: 0.0,
            glide: 0.0,
            wander: rng.angle(),
            open: 0.5,
        }
    }
}

#[derive(Debug, Clone)]
struct DragonflyEntity {
    species: usize,
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    heading: f64,
    alt: f64,
    state: u8, // 0=hover, 1=rest, 2=perch, 3=dip, 4=dart
    timer: f64,
    target: Option<[f64; 2]>,
    flap: f64,
    touched: bool,
}

impl DragonflyEntity {
    fn new(species: usize, rng: &mut LcgRng) -> Self {
        Self {
            species,
            x: -1.0,
            y: -1.0,
            vx: 0.0,
            vy: 0.0,
            heading: rng.angle(),
            alt: 0.7,
            state: 0,
            timer: 1.0,
            target: None,
            flap: 0.0,
            touched: false,
        }
    }
}

const CRAB_HOMES_SPRING: [[f64; 4]; 6] = [
    [110.0 * 1.25, 365.0 * 1.25, 78.0 * 1.25, 80.0 * 1.25],
    [981.0 * 1.25, 94.0 * 1.25, 65.0 * 1.25, 58.0 * 1.25],
    [1259.0 * 1.25, 106.0 * 1.25, 66.0 * 1.25, 68.0 * 1.25],
    [1638.0 * 1.25, 812.0 * 1.25, 62.0 * 1.25, 40.0 * 1.25],
    [1009.0 * 1.25, 1041.0 * 1.25, 30.0 * 1.25, 24.0 * 1.25],
    [1460.0 * 1.25, 982.0 * 1.25, 65.0 * 1.25, 42.0 * 1.25],
];

#[derive(Debug, Clone)]
struct CrabEntity {
    variant: usize,
    home: usize,
    u: f64,
    v: f64,
    heading: f64,
    state: u8, // 0=hidden, 1=idle, 2=walk, 3=flee, 4=dive
    timer: f64,
    walk: f64,
    speed: f64,
    target: [f64; 2],
    alpha: f64,
    wave_t: f64,
    size: f64,
    x: f64,
    y: f64,
}

impl CrabEntity {
    fn new(variant: usize, rng: &mut LcgRng) -> Self {
        Self {
            variant,
            home: 0,
            u: 0.0,
            v: 0.0,
            heading: rng.angle(),
            state: 0,
            timer: 1.0 + rng.next_f64() * 6.0,
            walk: 0.0,
            speed: 0.0,
            target: [0.0, 0.0],
            alpha: 0.0,
            wave_t: 0.0,
            size: 0.85 + rng.next_f64() * 0.35,
            x: 0.0,
            y: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
struct FloaterState {
    def: FloaterDef,
    p: [f64; 4],
    sp: f64,
    seed: f64,
    snow: f64,
    ja: f64,
    jv: f64,
    ox: f64,
    oy: f64,
    vx: f64,
    vy: f64,
    dx: f64,
    dy: f64,
}

#[derive(Debug, Clone)]
struct DrifterState {
    def: DrifterDef,
    ix: f64,
    iy: f64,
    x: f64,
    y: f64,
    a: f64,
    vx: f64,
    vy: f64,
    flow: f64,
    aim: f64,
    turn_in: f64,
    speed: f64,
    spin: f64,
    phase: f64,
    s: f64,
    r: f64,
    visible: bool,
}

#[derive(Debug, Clone)]
struct LotusPlant {
    sprite: &'static str,
    stage_gen: usize,
    x: f64,
    y: f64,
    s: f64,
    angle: f64,
    phase: f64,
    r: f64,
    leaf: bool,
    root_offset: f64,
    water: f64,
    pool: f64,
    ox: f64,
    oy: f64,
    vx: f64,
    vy: f64,
    ja: f64,
    jv: f64,
    bend: f64,
    bv: f64,
}

#[derive(Debug, Clone)]
struct PlantRipple {
    plant_idx: usize,
    at: f64,
    k: f64,
    nx: f64,
    ny: f64,
}

#[derive(Debug, Clone)]
struct PetalState {
    x: f64,
    y: f64,
    a: f64,
    spin: f64,
    vx: f64,
    vy: f64,
    life: f64,
    age: f64,
    s: f64,
    r: f64,
    flow: f64,
    aim: f64,
    turn_in: f64,
    speed: f64,
    phase: f64,
}

#[derive(Debug, Clone)]
struct FireflyState {
    x: f64,
    y: f64,
    a: f64,
    p: f64,
    s: f64,
    kick: f64,
}

#[derive(Debug, Clone)]
struct LureState {
    x: f64,
    y: f64,
    age: f64,
    life: f64,
}

#[derive(Debug, Clone)]
struct LanternState {
    x: f64,
    y: f64,
    a: f64,
    flow: f64,
    phase: f64,
    spin: f64,
    age: f64,
    life: f64,
    s: f64,
    r: f64,
    vx: f64,
    vy: f64,
    bump: f64,
}

#[derive(Debug, Clone)]
struct SparkleState {
    cx: f64,
    cy: f64,
    a: f64,
    r: f64,
    vr: f64,
    drift: f64,
    age: f64,
    life: f64,
    s: f64,
    ph: f64,
    fq: f64,
}

#[derive(Debug, Clone)]
struct RainDrop {
    z: f64,
    l: f64,
    v: f64,
    water: bool,
    hit_x: f64,
    hit_y: f64,
    lean: f64,
    x: f64,
    y: f64,
}

#[derive(Debug, Clone)]
struct SnowFlake {
    x: f64,
    y: f64,
    z: f64,
    life: f64,
    age: f64,
    melt: f64,
    p: f64,
}

#[derive(Debug, Clone)]
struct SplashState {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    s: f64,
    age: f64,
    life: f64,
    ring: bool,
    leaf: bool,
    rain: bool,
}

#[derive(Debug, Clone)]
struct MoteState {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    g: f64,
    age: f64,
    life: f64,
    s: f64,
    snow: bool,
}

#[derive(Debug, Clone, Copy)]
struct DriftBasis {
    x0: f64,
    y0: f64,
    ux: f64,
    uy: f64,
    vx: f64,
    vy: f64,
    k: f64,
    angle: f64,
}

const LOTUS_SPRING: &[(&str, f64, f64, f64, f64)] = &[
    ("lotusLeaf", -52.0, 10.0, 0.54, -0.4),
    ("lotusLeaf", 0.0, 28.0, 0.7, 0.35),
    ("lotusLeaf", 45.0, -9.0, 0.46, -0.9),
    ("lotusLeaf", -10.0, -25.0, 0.35, 0.8),
    ("lotusBud", -15.0, -8.0, 0.62, -0.12),
];
const LOTUS_SUMMER: &[(&str, f64, f64, f64, f64)] = &[
    ("lotusLeaf", -65.0, 13.0, 0.9, -0.4),
    ("lotusLeaf", 4.0, 35.0, 1.0, 0.35),
    ("lotusLeaf", 65.0, 7.0, 0.88, -0.8),
    ("lotusLeaf", 4.0, -29.0, 0.82, 0.8),
    ("lotusLeaf", -41.0, -32.0, 0.65, -1.0),
    ("lotusFlower", -13.0, 18.0, 0.82, 0.12),
    ("lotusBud", 58.0, -4.0, 0.75, 0.3),
];
const LOTUS_AUTUMN: &[(&str, f64, f64, f64, f64)] = &[
    ("lotusYellowLeaf", -57.0, 17.0, 0.9, -0.4),
    ("lotusYellowLeaf", 13.0, 33.0, 0.88, 0.35),
    ("lotusDryLeaf", 60.0, 4.0, 0.7, -0.8),
    ("lotusPod", -15.0, -4.0, 0.86, -0.14),
    ("lotusPod", 47.0, -19.0, 0.64, 0.25),
];
const LOTUS_WINTER: &[(&str, f64, f64, f64, f64)] = &[
    ("lotusDryLeaf", -53.0, 25.0, 0.7, -0.4),
    ("lotusDryLeaf", 32.0, 32.0, 0.54, 0.4),
    ("lotusStem", -22.0, 25.0, 0.95, -0.1),
    ("lotusStem", 55.0, 22.0, 0.73, 0.2),
    ("lotusDryPod", -24.0, 7.0, 0.74, -0.22),
    ("lotusDryPod", 35.0, 9.0, 0.62, 0.18),
];
const SUMMER_BUDS: &[(f64, f64, f64, f64)] = &[
    (-85.0, -10.0, 0.8, -0.2),
    (-45.0, 68.0, 0.76, 0.5),
    (110.0, -40.0, 0.7, 0.9),
];

fn chat_lines(t: Temper) -> &'static [&'static str] {
    match t {
        Temper::Greedy => &["那边好像又掉了一粒", "我先去看看", "今天的食不太够"],
        Temper::Timid => &["你听见什么了吗", "小声一点", "水里好像有动静"],
        Temper::Loner => &["……", "嗯", "别跟着我"],
        Temper::Tame => &["一起游吧", "你今天气色不错", "再待一会儿"],
    }
}

pub struct PondScene {
    pub season: Season,
    pub time: f64,
    pub w: f64,
    pub h: f64,
    pub scale: f64,
    pub prev_w: f64,
    pub prev_h: f64,
    pub bed: BedFit,
    pub look: LookEnv,
    pub calm: bool,
    pub turtles: Vec<TurtleEntity>,
    pub chats: Vec<ChatBubble>,
    pub thunder_events: Vec<ThunderEvent>,
    pub highlight: Option<(String, f64)>,
    pub pending_drops: Vec<DropCmd>,
    pub frame: SceneFrame,
    pub moon_at: [f64; 2],
    pub moon_home: [f64; 2],
    pub moon_fade: f64,
    pub night_window: Option<(i64, i64)>,

    rng: LcgRng,
    drifter_catalog: DrifterCatalog,
    butterflies: Vec<ButterflyEntity>,
    dragonflies: Vec<DragonflyEntity>,
    crabs: Vec<CrabEntity>,
    crab_home_defs: Vec<[f64; 4]>,
    crab_homes: Vec<usize>,
    floaters: Vec<FloaterState>,
    drifters: Vec<DrifterState>,
    lotus_plants: Vec<LotusPlant>,
    lotus_buds: Vec<LotusPlant>,
    plant_ripples: Vec<PlantRipple>,
    water_ripples: Vec<f64>,
    petals: Vec<PetalState>,
    flies: Vec<FireflyState>,
    lures: Vec<LureState>,
    lanterns: Vec<LanternState>,
    sparkles: Vec<SparkleState>,
    rain: Vec<RainDrop>,
    snow: Vec<SnowFlake>,
    splashes: Vec<SplashState>,
    motes: Vec<MoteState>,
    bolts: Vec<(f64, f64)>,
    next_bolt: f64,
    next_chat: f64,
    flower_inflow: f64,
    bloom_start: f64,
    highlight_tick: f64,
    snow_cover: f64,
    wet_cover: f64,
    rain_k: f64,
    caustic_cell: f64,
    spots: Vec<[f64; 2]>,
    buds: Vec<[f64; 2]>,
    targets: Vec<(f64, usize)>,
    target_area: f64,
    drift_basis: DriftBasis,
    wakes: HashMap<String, f64>,
    fin_tints: Vec<[f32; 4]>,
    phase_at: f64,
    moon_info: Option<MoonPhaseInfo>,
    body_lights: HashMap<(u32, usize), BodyLight>,
}

impl PondScene {
    pub fn new(drifter_catalog: DrifterCatalog, turtles_cfg: &[TurtleConfig], seed: u32) -> Self {
        let mut rng = LcgRng::new(seed);
        let turtles = turtles_cfg.iter().map(|c| TurtleEntity::new(c, &mut rng)).collect();
        let butterflies = (0..3).map(|s| ButterflyEntity::new(s, &mut rng)).collect();
        let dragonflies = (0..2).map(|s| DragonflyEntity::new(s, &mut rng)).collect();
        let crabs = [0usize, 1, 0].iter().map(|&v| CrabEntity::new(v, &mut rng)).collect();
        let fin_tints = PALETTES
            .iter()
            .map(|p| {
                let c = parse_hex_rgb_f32(p.fin);
                [c[0], c[1], c[2], 0.9]
            })
            .collect();
        let mut s = Self {
            season: Season::Spring,
            time: 0.0,
            w: 1280.0,
            h: 720.0,
            scale: 1.0,
            prev_w: 0.0,
            prev_h: 0.0,
            bed: BedFit {
                u: [1.0, 0.0, 0.0],
                v: [0.0, 1.0, 0.0],
                turn: 0,
            },
            look: look_for(Weather::Sunny, false, 0.5, 0.5),
            calm: false,
            turtles,
            chats: Vec::new(),
            thunder_events: Vec::new(),
            highlight: None,
            pending_drops: Vec::new(),
            frame: SceneFrame::default(),
            moon_at: [0.0, 0.0],
            moon_home: [0.0, 0.0],
            moon_fade: 1.0,
            night_window: None,
            rng,
            drifter_catalog,
            butterflies,
            dragonflies,
            crabs,
            crab_home_defs: Vec::new(),
            crab_homes: Vec::new(),
            floaters: Vec::new(),
            drifters: Vec::new(),
            lotus_plants: Vec::new(),
            lotus_buds: Vec::new(),
            plant_ripples: Vec::new(),
            water_ripples: Vec::new(),
            petals: Vec::new(),
            flies: Vec::new(),
            lures: Vec::new(),
            lanterns: Vec::new(),
            sparkles: Vec::new(),
            rain: Vec::new(),
            snow: Vec::new(),
            splashes: Vec::new(),
            motes: Vec::new(),
            bolts: Vec::new(),
            next_bolt: 15.0,
            next_chat: 6.0,
            flower_inflow: 18.0,
            bloom_start: 0.0,
            highlight_tick: 0.0,
            snow_cover: 0.0,
            wet_cover: 0.0,
            rain_k: 0.0,
            caustic_cell: 80.0,
            spots: Vec::new(),
            buds: Vec::new(),
            targets: Vec::new(),
            target_area: 0.0,
            drift_basis: DriftBasis {
                x0: 0.0,
                y0: 0.0,
                ux: 1.0,
                uy: 0.0,
                vx: 0.0,
                vy: 1.0,
                k: 1.0,
                angle: 0.0,
            },
            wakes: HashMap::new(),
            fin_tints,
            phase_at: -1000.0,
            moon_info: None,
            body_lights: HashMap::new(),
        };
        s.set_season(Season::Spring);
        s
    }

    #[inline]
    pub fn image_to_screen(&self, x: f64, y: f64) -> [f64; 2] {
        design_to_screen(&self.bed, x, y, self.w, self.h)
    }

    pub fn sync_turtles(&mut self, cfg: &[TurtleConfig], sim: &mut PondSimulation) {
        let mut old: HashMap<String, TurtleEntity> =
            self.turtles.drain(..).map(|t| (t.id.clone(), t)).collect();
        let w = self.w;
        let h = self.h;
        let sc = self.scale;
        for c in cfg {
            let mut t = old
                .remove(&c.id)
                .unwrap_or_else(|| TurtleEntity::new(c, &mut self.rng));
            t.variant = c.variant;
            t.name = c.name.clone();
            t.size = c.size;
            if let Some(hab) = sim.habitat.as_mut() {
                if let Some(safe) = hab.project(t.x * w, t.y * h, TURTLE_CLEARANCE * t.size * sc) {
                    t.x = safe[0] / w;
                    t.y = safe[1] / h;
                }
            }
            self.turtles.push(t);
        }
    }

    pub fn set_season(&mut self, season: Season) {
        self.season = season;
        for b in &mut self.butterflies {
            b.target = None;
            b.resting = false;
            b.vx = 0.0;
            b.vy = 0.0;
            b.alt = 0.8;
            b.timer = 0.0;
            b.glide = 0.0;
        }
        for d in &mut self.dragonflies {
            d.target = None;
            d.state = 0;
            d.vx = 0.0;
            d.vy = 0.0;
            d.alt = 0.7;
            d.timer = 1.0;
            d.touched = false;
        }
        self.flies.clear();

        let drift_defs = self.drifter_catalog.for_season(season).to_vec();
        let fdefs = seasonal_floaters(season, &drift_defs);
        self.flower_inflow = 12.0 + self.rng.next_f64() * 16.0;
        self.drifters = drift_defs
            .into_iter()
            .map(|def| DrifterState {
                ix: def.ix,
                iy: def.iy,
                def,
                x: 0.0,
                y: 0.0,
                a: 0.0,
                vx: 0.0,
                vy: 0.0,
                flow: self.rng.angle(),
                aim: self.rng.angle(),
                turn_in: 5.0 + self.rng.next_f64() * 9.0,
                speed: 2.8 + self.rng.next_f64() * 2.8,
                spin: (self.rng.next_f64() - 0.5) * 0.12,
                phase: self.rng.angle(),
                s: 1.0,
                r: 10.0,
                visible: false,
            })
            .collect();

        let rank = |f: &FloaterDef| -> u8 {
            match f.kind {
                'r' => 0,
                'l' => 1,
                'b' => 3,
                'f' => {
                    if f.rx > 25.0 {
                        4
                    } else {
                        2
                    }
                }
                _ => 2,
            }
        };
        let mut floaters: Vec<FloaterState> = fdefs
            .iter()
            .map(|&def| FloaterState {
                def,
                p: [self.rng.angle(), self.rng.angle(), self.rng.angle(), self.rng.angle()],
                sp: 0.8 + self.rng.next_f64() * 0.4,
                seed: self.rng.next_f64(),
                snow: 1.0,
                ja: 0.0,
                jv: 0.0,
                ox: 0.0,
                oy: 0.0,
                vx: 0.0,
                vy: 0.0,
                dx: 0.0,
                dy: 0.0,
            })
            .collect();
        floaters.sort_by(|a, b| {
            rank(&a.def)
                .cmp(&rank(&b.def))
                .then_with(|| b.def.rx.partial_cmp(&a.def.rx).unwrap_or(std::cmp::Ordering::Equal))
        });
        self.floaters = floaters;

        self.crab_home_defs = if season == Season::Spring {
            CRAB_HOMES_SPRING.to_vec()
        } else {
            fdefs
                .iter()
                .filter(|f| f.kind == 'r')
                .map(|f| [f.x, f.y, f.rx * 0.6, f.ry * 0.6])
                .collect()
        };
        for c in &mut self.crabs {
            c.home = 0;
            c.state = 0;
            c.alpha = 0.0;
            c.timer = 1.0 + self.rng.next_f64() * 5.0;
        }
        self.petals.clear();
        self.splashes.clear();
        self.rain.clear();
        self.wakes.clear();
        self.water_ripples.clear();
        self.snow_cover = 0.0;
        self.wet_cover = 0.0;
        self.bloom_start = self.time;
        self.lotus_buds.clear();
    }

    pub fn layout(&mut self, w: f64, h: f64, bed: BedFit, sim: &mut PondSimulation, now_ms: i64) {
        self.w = w;
        self.h = h;
        self.bed = bed;
        self.scale = clamp(w.min(h) / 800.0, 0.62, 1.12);
        self.rain.clear();
        self.splashes.retain(|p| !p.rain);

        let inside = |p: [f64; 2]| p[0] > 20.0 && p[0] < w - 20.0 && p[1] > 20.0 && p[1] < h - 20.0;
        self.spots = self
            .floaters
            .iter()
            .filter(|fl| fl.def.kind != 'r' && fl.def.rx > 25.0)
            .map(|fl| design_to_screen(&bed, fl.def.x, fl.def.y, w, h))
            .filter(|&p| inside(p))
            .collect();
        self.buds = self
            .floaters
            .iter()
            .filter(|fl| fl.def.kind == 'b')
            .map(|fl| {
                let f = fl.def;
                design_to_screen(&bed, f.x - f.rot.sin() * f.ry * 0.7, f.y - f.rot.cos() * f.ry * 0.7, w, h)
            })
            .filter(|&p| inside(p))
            .collect();
        for d in &mut self.dragonflies {
            d.x = -1.0;
            d.state = 0;
            d.timer = 1.0;
        }

        let [x0, y0] = design_to_screen(&bed, 0.0, 0.0, w, h);
        let [x1, y1] = design_to_screen(&bed, 1.0, 0.0, w, h);
        let [x2, y2] = design_to_screen(&bed, 0.0, 1.0, w, h);
        let k = (x1 - x0).hypot(y1 - y0);
        self.drift_basis = DriftBasis {
            x0,
            y0,
            ux: x1 - x0,
            uy: y1 - y0,
            vx: x2 - x0,
            vy: y2 - y0,
            k,
            angle: (y1 - y0).atan2(x1 - x0),
        };

        let map = pond_map(self.season);
        let hab = PondHabitat::new(w, h, |x, y| design_to_screen(&bed, x, y, w, h), &map);
        sim.width = w;
        sim.height = h;
        sim.scale = clamp(w.min(h) / 720.0, 0.66, 1.25);
        sim.obstacles.clear();
        sim.set_habitat(hab, now_ms);

        let sc = self.scale;
        for p in &mut self.drifters {
            let [px, py] = design_to_screen(&bed, p.ix, p.iy, w, h);
            p.x = px;
            p.y = py;
            p.s = k;
            p.r = (p.def.w as f64).hypot(p.def.h as f64) * k * 0.5 + 3.0 * sc;
            p.visible = p.x > p.r && p.x < w - p.r && p.y > p.r && p.y < h - p.r;
            if p.visible {
                if let Some(hab) = sim.habitat.as_mut() {
                    if let Some(safe) = hab.project(p.x, p.y, p.r) {
                        p.x = safe[0];
                        p.y = safe[1];
                        let det = self.drift_basis.ux * self.drift_basis.vy - self.drift_basis.uy * self.drift_basis.vx;
                        if det.abs() > 1e-9 {
                            p.ix = ((p.x - x0) * self.drift_basis.vy - (p.y - y0) * self.drift_basis.vx) / det;
                            p.iy = (self.drift_basis.ux * (p.y - y0) - self.drift_basis.uy * (p.x - x0)) / det;
                        }
                    } else {
                        p.visible = false;
                    }
                }
            }
        }

        for p in &mut self.petals {
            if self.prev_w > 0.0 && self.prev_h > 0.0 {
                p.x *= w / self.prev_w;
                p.y *= h / self.prev_h;
            }
            p.r = 12.0 * p.s * sc;
            if let Some(hab) = sim.habitat.as_mut() {
                if let Some(safe) = hab.project(p.x, p.y, p.r) {
                    p.x = safe[0];
                    p.y = safe[1];
                } else {
                    p.age = p.life;
                }
            }
        }
        for l in &mut self.lanterns {
            if let Some(hab) = sim.habitat.as_mut() {
                if let Some(safe) = hab.project(l.x, l.y, 12.0 * sc) {
                    l.x = safe[0];
                    l.y = safe[1];
                } else {
                    l.age = l.life;
                }
            }
        }

        self.plant_ripples.clear();
        let probe = design_to_screen(&bed, 1000.0, 1000.0, w, h);
        let p_scale = (probe[0] / 1000.0).min(probe[1] / 1000.0);
        let [ix, iy] = if p_scale < 0.5 {
            design_to_screen(&bed, map.width * 0.234, map.height * 0.625, w, h)
        } else {
            design_to_screen(&bed, 690.0, 930.0, w, h)
        };
        let defs = match self.season {
            Season::Spring => LOTUS_SPRING,
            Season::Summer => LOTUS_SUMMER,
            Season::Autumn => LOTUS_AUTUMN,
            Season::Winter => LOTUS_WINTER,
        };
        self.lotus_plants = defs
            .iter()
            .enumerate()
            .map(|(i, &(sprite, dx, dy, size, angle))| {
                let s = size * sc;
                let leaf = sprite.contains("Leaf");
                let r = (if leaf {
                    48.0
                } else if sprite == "lotusStem" {
                    82.0
                } else {
                    72.0
                }) * s;
                let margin = 50.0 * sc;
                let at = sim
                    .habitat
                    .as_mut()
                    .and_then(|hab| hab.project(ix + dx * sc, iy + dy * sc, r + margin))
                    .unwrap_or([ix + dx * sc, iy + dy * sc]);
                LotusPlant {
                    sprite,
                    stage_gen: 0,
                    x: at[0],
                    y: at[1],
                    s,
                    angle,
                    phase: i as f64 * 2.17,
                    r,
                    leaf,
                    root_offset: if sprite == "lotusFlower" { 30.0 * s } else { 0.0 },
                    water: if leaf { 0.35 } else { 0.0 },
                    pool: if leaf { 0.35 } else { 0.0 },
                    ox: 0.0,
                    oy: 0.0,
                    vx: 0.0,
                    vy: 0.0,
                    ja: 0.0,
                    jv: 0.0,
                    bend: 0.0,
                    bv: 0.0,
                }
            })
            .collect();
        for p in &self.lotus_plants {
            if p.sprite == "lotusFlower" || p.sprite == "lotusLeaf" {
                self.spots.push([p.x, p.y]);
            }
            if p.sprite == "lotusBud" {
                self.buds.push([p.x, p.y - 15.0 * p.s]);
            }
        }
        self.lotus_buds = if self.season == Season::Summer {
            SUMMER_BUDS
                .iter()
                .enumerate()
                .filter_map(|(i, &(dx, dy, size, angle))| {
                    let s = size * sc;
                    let r = 72.0 * s;
                    let at = sim
                        .habitat
                        .as_mut()
                        .and_then(|hab| hab.project(ix + dx * sc, iy + dy * sc, r + 20.0 * sc))?;
                    Some(LotusPlant {
                        sprite: "lotusBud",
                        stage_gen: i + 1,
                        x: at[0],
                        y: at[1],
                        s,
                        angle,
                        phase: (i + 2) as f64 * 2.17,
                        r,
                        leaf: false,
                        root_offset: 0.0,
                        water: 0.0,
                        pool: 0.0,
                        ox: 0.0,
                        oy: 0.0,
                        vx: 0.0,
                        vy: 0.0,
                        ja: 0.0,
                        jv: 0.0,
                        bend: 0.0,
                        bv: 0.0,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };

        self.targets.clear();
        self.target_area = 0.0;
        for (idx, fl) in self.floaters.iter().enumerate() {
            let f = fl.def;
            let [sx, sy] = design_to_screen(&bed, f.x, f.y, w, h);
            let r = f.rx.max(f.ry) * k;
            if sx + r < 0.0 || sx - r > w || sy + r < 0.0 || sy - r > h {
                continue;
            }
            self.target_area += PI * f.rx * f.ry * k * k;
            self.targets.push((self.target_area, idx));
        }

        self.crab_homes = self
            .crab_home_defs
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let [sx, sy] = design_to_screen(&bed, c[0], c[1], w, h);
                if sx > 30.0 && sx < w - 30.0 && sy > 30.0 && sy < h - 30.0 {
                    Some(i)
                } else {
                    None
                }
            })
            .collect();
        for c in &mut self.crabs {
            if !self.crab_homes.contains(&c.home) {
                c.state = 0;
                c.timer = 1.0 + self.rng.next_f64() * 5.0;
            }
        }

        self.caustic_cell = clamp(w.min(h) / 7.0, 70.0, 150.0);
        let [mx, my] = design_to_screen(&bed, 1000.0, 255.0, w, h);
        self.moon_home = [clamp(mx, w * 0.2, w * 0.8), clamp(my, h * 0.15, h * 0.5)];
        self.moon_at = self.moon_home;
        self.phase_at = -1000.0;
        for b in &mut self.butterflies {
            if b.x < 0.0 || self.prev_w <= 0.0 || self.prev_h <= 0.0 {
                b.x = self.rng.next_f64() * w;
                b.y = self.rng.next_f64() * h;
            } else {
                b.x *= w / self.prev_w;
                b.y *= h / self.prev_h;
            }
            b.target = None;
            b.resting = false;
        }
        self.prev_w = w;
        self.prev_h = h;
    }

    pub fn shelter_points(&self) -> Vec<[f64; 2]> {
        self.floaters
            .iter()
            .filter(|fl| fl.def.kind == 'l' && fl.def.rx >= 22.0)
            .map(|fl| self.image_to_screen(fl.def.x, fl.def.y))
            .collect()
    }

    pub fn set_look(&mut self, settings: &PondSettings, dt: Option<f64>, night_k: f32) {
        let day = look_for(settings.weather, false, settings.rain_amount as f32, settings.snow_amount as f32);
        let night = look_for(settings.weather, true, settings.rain_amount as f32, settings.snow_amount as f32);
        let mut target = day;
        if night_k > 0.0 {
            lerp_look(&mut target, &night, night_k.clamp(0.0, 1.0));
        }
        target.moon *= self.moon_fade as f32;
        if let Some(dt) = dt {
            let k = (1.0 - (-dt * 1.1).exp()) as f32;
            lerp_look(&mut self.look, &target, k);
        } else {
            let dir = self.look.shadow_dir;
            self.look = target;
            self.look.shadow_dir = dir;
        }
        if target.cloud_cover == 0.0 {
            self.look.cloud_cover = 0.0;
            self.look.cloud_shade = 0.0;
        }
        let span = self.w.max(self.h) as f32;
        self.look.sun = [-0.45, 0.45, 0.77];
        self.look.caustic_cell = self.caustic_cell as f32;
        self.look.cloud_wind = [0.021 * span, -0.007 * span];
        self.look.pond = pond_tone_for(&self.look, self.season);
        self.look.pond_deep = POND_DEEP;
    }

    pub fn drop(&mut self, x: f64, y: f64, r: f64, s: f64, rain: bool) {
        self.water_ripples.retain(|&until| until > self.time);
        if s > 0.05 && (rain || self.water_ripples.len() < 2) {
            if !rain {
                self.water_ripples.push(self.time + 1.8);
            }
            if self.pending_drops.len() < 96 {
                self.pending_drops.push(DropCmd {
                    x: x as f32,
                    y: y as f32,
                    r: r as f32,
                    strength: (s * 0.65) as f32,
                });
            }
        }
        for p in &mut self.petals {
            let dx = p.x - x;
            let dy = p.y - y;
            let d = dx.hypot(dy);
            if d < r * 8.0 && d > 0.0 {
                p.vx += dx / d * s * 40.0;
                p.vy += dy / d * s * 40.0;
            }
        }
        for p in &mut self.drifters {
            if !p.visible {
                continue;
            }
            let dx = p.x - x;
            let dy = p.y - y;
            let d = dx.hypot(dy);
            if d < r * 8.0 && d > 0.0 {
                p.vx += dx / d * s * 40.0;
                p.vy += dy / d * s * 40.0;
            }
        }
        if s <= 0.08 {
            return;
        }
        let sc = self.scale;
        for (idx, p) in self.lotus_plants.iter().enumerate() {
            let dx = p.x - x;
            let dy = p.y - y;
            let d = dx.hypot(dy);
            let reach = 280.0 * sc + r;
            if d > reach || self.plant_ripples.len() >= 96 {
                continue;
            }
            self.plant_ripples.push(PlantRipple {
                plant_idx: idx,
                at: self.time + (d - p.r - r).max(0.0) / (200.0 * sc),
                k: s * (-d / (140.0 * sc)).exp(),
                nx: if d > 0.0 { dx / d } else { 0.0 },
                ny: if d > 0.0 { dy / d } else { 1.0 },
            });
        }
    }

    pub fn splash(&mut self, x: f64, y: f64, s: f64, leaf: bool) {
        if self.splashes.len() > 260 {
            return;
        }
        let k = self.scale * s;
        self.splashes.push(SplashState {
            x,
            y,
            vx: 0.0,
            vy: 0.0,
            s: k,
            age: 0.0,
            life: if leaf { 0.3 } else { 0.38 },
            ring: true,
            leaf,
            rain: false,
        });
        let count = 2 + (self.rng.next_f64() * if leaf { 4.0 } else { 3.0 }).floor() as usize;
        for _ in 0..count {
            let a = self.rng.angle();
            let v = (28.0 + self.rng.next_f64() * 52.0) * k;
            self.splashes.push(SplashState {
                x,
                y,
                vx: a.cos() * v,
                vy: a.sin() * v,
                s: k * (0.6 + self.rng.next_f64() * 0.5),
                age: 0.0,
                life: 0.16 + self.rng.next_f64() * 0.16,
                ring: false,
                leaf: false,
                rain: false,
            });
        }
    }

    pub fn startle(&mut self, x: f64, y: f64, sim: &mut PondSimulation) {
        let sc = self.scale;
        let crab_r = 130.0 * sc;
        let [ox, oy] = self.image_to_screen(0.0, 0.0);
        let [xx, xy] = self.image_to_screen(1.0, 0.0);
        let [yx, yy] = self.image_to_screen(0.0, 1.0);
        let ax = xx - ox;
        let ay = xy - oy;
        let bx = yx - ox;
        let by = yy - oy;
        let det = (ax * by - ay * bx).max(1e-9);
        for c in &mut self.crabs {
            if c.state == 0 || c.state == 4 || (c.x - x).hypot(c.y - y) > crab_r {
                continue;
            }
            if let Some(home) = self.crab_home_defs.get(c.home) {
                let dx = c.x - x;
                let dy = c.y - y;
                let a = ((ax * dy - ay * dx) / det / home[3]).atan2((by * dx - bx * dy) / det / home[2]);
                c.state = 3;
                c.target = [a.cos() * 1.05, a.sin() * 1.05];
                c.timer = 2.0;
            }
        }
        let w = self.w;
        let h = self.h;
        let t_rad = 170.0 * sc;
        for t in &mut self.turtles {
            let px = t.x * w;
            let py = t.y * h;
            if (px - x).hypot(py - y) > t_rad {
                continue;
            }
            let mut tx = px + (px - x) * 1.8;
            let mut ty = py + (py - y) * 1.8;
            if let Some(hab) = sim.habitat.as_mut() {
                if let Some(safe) = hab.project(tx, ty, 42.0) {
                    tx = safe[0];
                    ty = safe[1];
                }
            }
            t.goal = Some([clamp(tx / w, 0.1, 0.9), clamp(ty / h, 0.12, 0.88)]);
            t.goal_time = 9.0 + self.rng.next_f64() * 5.0;
            t.depth_goal = 0.82;
            t.surfaced = 0.0;
            t.breath = 20.0 + self.rng.next_f64() * 15.0;
            t.rest = 1.6;
        }
    }

    pub fn disturb_flies(&mut self, x: f64, y: f64, radius: f64) {
        for f in &mut self.flies {
            let dx = f.x - x;
            let dy = f.y - y;
            let d = dx.hypot(dy);
            if d > radius {
                continue;
            }
            let k = 1.0 - d / radius;
            let d_safe = d.max(1.0);
            f.a = dy.atan2(dx) + (self.rng.next_f64() - 0.5) * 0.6;
            f.x += (dx / d_safe) * 22.0 * k;
            f.y += (dy / d_safe) * 22.0 * k;
            f.p += 0.9 * k;
            f.kick = f.kick.max(1.4 * k);
        }
    }

    pub fn touch_seasons(&mut self, x: f64, y: f64) -> bool {
        self.disturb_flies(x, y, 110.0 * self.scale);
        let mut hit_plant = None;
        for (idx, p) in self.lotus_plants.iter_mut().enumerate() {
            if (p.x - x).hypot(p.y - y) > p.r * 0.92 {
                continue;
            }
            let dx = x - p.x;
            let dy = y - p.y;
            p.vx += dx * 0.55;
            p.vy += dy * 0.55;
            p.jv += clamp(dx * 0.02, -0.3, 0.3);
            p.bv += 10.0;
            hit_plant = Some((idx, p.x, p.y, p.r, p.leaf, p.water, dx, dy));
            break;
        }
        if let Some((idx, px, py, pr, leaf, water, dx, dy)) = hit_plant {
            self.splash(px + dx * 0.25, py + dy * 0.25, 0.45, leaf);
            if leaf && water > 0.15 {
                let s = self.scale;
                let base = dy.atan2(dx);
                self.lotus_plants[idx].water = (water - 0.3).max(0.0);
                self.lotus_plants[idx].jv += base.cos() * 0.12;
                let mote_n = 5 + (water * 5.0).round() as usize;
                for _ in 0..mote_n {
                    let a = base + (self.rng.next_f64() - 0.5) * 1.9;
                    let ex = px + a.cos() * pr * 0.78;
                    let ey = py + a.sin() * pr * 0.58;
                    self.motes.push(MoteState {
                        x: ex,
                        y: ey,
                        vx: a.cos() * 30.0 * s,
                        vy: a.sin() * 30.0 * s + 18.0 * s,
                        g: 26.0 * s,
                        age: 0.0,
                        life: 0.6 + self.rng.next_f64() * 0.4,
                        s: (0.55 + self.rng.next_f64() * 0.35) * s,
                        snow: false,
                    });
                }
                let drop_n = 2 + (water * 2.0).round() as usize;
                for _ in 0..drop_n {
                    let a = base + (self.rng.next_f64() - 0.5) * 1.3;
                    self.drop(px + a.cos() * pr * 1.05, py + a.sin() * pr * 0.75, 5.0 * s, 0.3, false);
                }
            }
            return true;
        }

        let k = self.drift_basis.k;
        let mut hit_fl = None;
        for (idx, fl) in self.floaters.iter().enumerate() {
            let f = fl.def;
            let rx = f.rx * 1.08 * k;
            let ry = f.ry * 1.08 * k;
            let [sx, sy] = self.image_to_screen(f.x, f.y);
            let cx = sx + fl.dx;
            let cy = sy + fl.dy;
            let ca = (-f.rot).cos();
            let sa = (-f.rot).sin();
            let px = x - cx;
            let py = y - cy;
            let ex = px * ca - py * sa;
            let ey = px * sa + py * ca;
            if (ex * ex) / (rx * rx) + (ey * ey) / (ry * ry) <= 1.0 {
                hit_fl = Some((idx, f.kind, cx, cy));
                break;
            }
        }
        if let Some((idx, kind, cx, cy)) = hit_fl {
            self.splash(x, y, if kind == 'r' { 0.55 } else { 0.4 }, kind != 'r');
            if self.snow_cover > 0.06 && self.floaters[idx].snow > 0.25 && kind != 'b' {
                self.floaters[idx].snow = 0.0;
                for _ in 0..7 {
                    let a = self.rng.angle();
                    let v = (26.0 + self.rng.next_f64() * 46.0) * self.scale;
                    self.motes.push(MoteState {
                        x,
                        y,
                        vx: a.cos() * v,
                        vy: a.sin() * v - 18.0 * self.scale,
                        g: 40.0 * self.scale,
                        age: 0.0,
                        life: 0.6 + self.rng.next_f64() * 0.45,
                        s: (0.6 + self.rng.next_f64() * 0.4) * self.scale,
                        snow: true,
                    });
                }
            } else {
                let rnd_j = (self.rng.next_f64() - 0.5) * 0.35;
                let fl = &mut self.floaters[idx];
                fl.jv += rnd_j;
                fl.vx += (x - cx) * 0.35;
                fl.vy += (y - cy) * 0.35;
            }
            return true;
        }
        false
    }

    pub fn moon_lantern_spot(&self, x: f64, y: f64) -> bool {
        self.look.moon > 0.0 && (x - self.moon_at[0]).hypot(y - self.moon_at[1]) < (130.0 * self.scale).max(90.0)
    }

    pub fn release_lantern(&mut self, x: f64, y: f64, sim: &mut PondSimulation) -> bool {
        let safe = sim
            .habitat
            .as_mut()
            .and_then(|hab| hab.project(x, y, 14.0 * self.scale))
            .unwrap_or([x, y]);
        let s = (0.62 + self.rng.next_f64() * 0.1) * self.scale;
        self.lanterns.push(LanternState {
            x: safe[0],
            y: safe[1],
            a: self.rng.angle(),
            flow: self.rng.angle(),
            phase: self.rng.angle(),
            spin: (self.rng.next_f64() - 0.5) * 0.06,
            age: 0.0,
            life: 15.0 * 60.0,
            s,
            r: 22.0 * s,
            vx: 0.0,
            vy: 0.0,
            bump: 0.0,
        });
        if self.lanterns.len() > 5 {
            self.lanterns.remove(0);
        }
        self.drop(safe[0], safe[1], 8.0 * self.scale, 0.45, false);
        true
    }

    pub fn glimmer(&mut self, x: f64, y: f64, k: f64, sim: &mut PondSimulation) {
        if self.look.moon <= 0.0 || !sim.is_water(x, y, 4.0) {
            return;
        }
        let n = ((16.0 + self.rng.next_f64() * 12.0) * k).round() as usize;
        let s = self.scale;
        for _ in 0..n {
            self.sparkles.push(SparkleState {
                cx: x,
                cy: y,
                a: self.rng.angle(),
                r: (4.0 + self.rng.next_f64() * 22.0) * s,
                vr: 190.0 * (0.88 + self.rng.next_f64() * 0.24),
                drift: (self.rng.next_f64() - 0.5) * 0.5,
                age: 0.0,
                life: 1.15 + self.rng.next_f64(),
                s: (0.26 + self.rng.next_f64() * 0.7) * s * (0.85 + 0.3 * k),
                ph: self.rng.angle(),
                fq: 7.0 + self.rng.next_f64() * 11.0,
            });
        }
        if self.sparkles.len() > 260 {
            let cut = self.sparkles.len() - 260;
            self.sparkles.drain(0..cut);
        }
    }

    pub fn firefly_weather(&self, settings: &PondSettings) -> bool {
        self.season == Season::Summer
            && settings.butterflies
            && settings.night
            && matches!(settings.weather, Weather::Sunny | Weather::Cloudy)
    }

    pub fn butterfly_weather(&self, settings: &PondSettings) -> bool {
        self.season != Season::Winter && settings.butterflies && !settings.night && settings.weather == Weather::Sunny
    }

    pub fn dragonfly_weather(&self, settings: &PondSettings) -> bool {
        self.season != Season::Winter
            && settings.butterflies
            && !settings.night
            && matches!(settings.weather, Weather::Sunny | Weather::Cloudy)
    }

    pub fn summon_lure(&mut self, x: f64, y: f64, settings: &PondSettings) -> bool {
        if !self.firefly_weather(settings) {
            return false;
        }
        if let Some(l) = self.lures.first_mut() {
            l.x = x;
            l.y = y;
            l.age = 0.0;
        } else {
            self.lures.push(LureState {
                x,
                y,
                age: 0.0,
                life: 10.0,
            });
        }
        true
    }

    fn update_moon_path(&mut self, now_ms: i64, local_seconds_since_midnight: f64) {
        let (start_ms, end_ms) = if let Some((s, e)) = self.night_window {
            (s as f64, e as f64)
        } else {
            let now_f = now_ms as f64;
            let midnight = now_f - local_seconds_since_midnight * 1000.0;
            let dawn = midnight + 6.0 * 3_600_000.0;
            let dusk = midnight + 18.0 * 3_600_000.0;
            if now_f < dawn {
                (dusk - 86_400_000.0, dawn)
            } else {
                (dusk, dusk + 12.0 * 3_600_000.0)
            }
        };
        let now_f = now_ms as f64;
        self.moon_fade = clamp((now_f - start_ms).min(end_ms - now_f) / MOON_RISE_MS, 0.0, 1.0);
        let t = clamp((now_f - start_ms) / (end_ms - start_ms).max(1.0), 0.0, 1.0);
        self.moon_at[0] = self.w * 0.2 + self.w * 0.6 * t;
        self.moon_at[1] = self.moon_home[1];
    }

    fn reset_rain_drop(&mut self, d: &mut RainDrop, initial: bool, sim: &mut PondSimulation) {
        let lean = 0.12 + self.rain_k * 0.06;
        let x = self.rng.next_f64() * self.w;
        let y = self.rng.next_f64() * self.h;
        let on_lotus = self.lotus_plants.iter().any(|p| (p.x - x).hypot(p.y - y) < p.r);
        d.water = self.rng.next_f64() < 0.42 && !on_lotus && sim.is_water(x, y, 22.0 * self.scale);
        d.hit_x = if d.water { x } else { self.rng.next_f64() * (self.w + 80.0) - 60.0 };
        d.hit_y = if d.water { y } else { self.h + 60.0 };
        d.lean = lean;
        d.y = if initial {
            -60.0 + self.rng.next_f64() * (d.hit_y + 60.0)
        } else {
            -60.0 - self.rng.next_f64() * 60.0
        };
        d.x = d.hit_x - (d.hit_y - d.y) * lean;
    }

    pub fn update(
        &mut self,
        dt: f64,
        settings: &PondSettings,
        sim: &mut PondSimulation,
        now_ms: i64,
        local_secs_since_midnight: f64,
    ) {
        self.time += dt;
        self.thunder_events.clear();

        // Lotus plant ripples & spring settle
        let time_now = self.time;
        let mut remaining_ripples = Vec::new();
        for hit in self.plant_ripples.drain(..) {
            if hit.at > time_now {
                remaining_ripples.push(hit);
            } else if let Some(p) = self.lotus_plants.get_mut(hit.plant_idx) {
                p.vx += hit.nx * hit.k * 16.0;
                p.vy += hit.ny * hit.k * 13.0;
                p.jv += (hit.nx - hit.ny * 0.5) * hit.k * 0.32;
                p.bv += hit.k * 19.0;
            }
        }
        self.plant_ripples = remaining_ripples;
        let e = dt.min(0.05);
        for p in &mut self.lotus_plants {
            p.vx += (-18.0 * p.ox - 3.8 * p.vx) * e;
            p.vy += (-18.0 * p.oy - 3.8 * p.vy) * e;
            p.ox = clamp(p.ox + p.vx * e, -4.0, 4.0);
            p.oy = clamp(p.oy + p.vy * e, -4.0, 4.0);
            p.jv += (-24.0 * p.ja - 3.8 * p.jv) * e;
            p.ja = clamp(p.ja + p.jv * e, -0.08, 0.08);
            p.bv += (-28.0 * p.bend - 4.5 * p.bv) * e;
            p.bend = clamp(p.bend + p.bv * e, -4.0, 4.0);
        }

        // Chat bubbles
        self.chats.retain(|c| c.until > self.time);
        if !settings.chat {
            self.chats.clear();
            self.next_chat = 5.0;
        } else {
            self.next_chat -= dt;
            if self.next_chat <= 0.0 {
                let mut spawned = false;
                for a in &sim.fish {
                    if let Some(bid) = sim.best_friend_id(&a.id) {
                        if a.id < bid {
                            if let Some(b) = sim.fish.iter().find(|o| o.id == bid) {
                                if ((a.x - b.x) * self.w).hypot((a.y - b.y) * self.h) <= 130.0 {
                                    let pool = chat_lines(a.temper);
                                    let idx = (self.rng.next_f64() * pool.len() as f64).floor() as usize;
                                    self.chats.push(ChatBubble {
                                        fish_a: a.id.clone(),
                                        fish_b: b.id.clone(),
                                        text: pool[idx.min(pool.len() - 1)],
                                        until: self.time + 5.5,
                                    });
                                    spawned = true;
                                    break;
                                }
                            }
                        }
                    }
                }
                self.next_chat = if spawned {
                    15.0 + self.rng.next_f64() * 18.0
                } else {
                    4.0 + self.rng.next_f64() * 6.0
                };
            }
        }

        // Highlight ring
        if let Some((ref id, until)) = self.highlight.clone() {
            if until > self.time {
                self.highlight_tick -= dt;
                if self.highlight_tick <= 0.0 {
                    self.highlight_tick = 0.45;
                    if let Some(f) = sim.fish.iter().find(|o| &o.id == id) {
                        self.drop(f.x * self.w, f.y * self.h, 24.0 * self.scale, 0.55, false);
                    }
                }
            } else {
                self.highlight = None;
            }
        }

        // Moon phase & crossing
        if self.time - self.phase_at > 60.0 || self.moon_info.is_none() {
            self.phase_at = self.time;
            self.moon_info = Some(moon_phase(now_ms));
        }
        self.update_moon_path(now_ms, local_secs_since_midnight);
        let phase_angle = self.moon_info.map(|m| m.angle).unwrap_or(0.0);
        self.look.moon_disc = [
            self.moon_at[0] as f32,
            (self.h - self.moon_at[1]) as f32,
            (26.0 * self.scale) as f32,
            phase_angle as f32,
        ];

        // Snow & rain wetness accumulation
        let rain_k = clamp(settings.rain_amount, 0.0, 1.0);
        let snow_k = clamp(settings.snow_amount, 0.0, 1.0);
        self.snow_cover = if settings.weather == Weather::Snow {
            (self.snow_cover + dt * (0.004 + 0.02 * snow_k)).min(snow_k * 0.9)
        } else {
            (self.snow_cover - dt * 0.012).max(0.0)
        };
        self.look.snow_cover = self.snow_cover as f32;

        self.wet_cover = if settings.weather == Weather::Rain {
            (self.wet_cover + dt * (0.04 + 0.1 * rain_k)).min(1.0)
        } else {
            (self.wet_cover - dt * 0.02).max(0.0)
        };
        self.look.wet_cover = self.wet_cover as f32;

        for p in &mut self.lotus_plants {
            if p.leaf {
                p.water = if settings.weather == Weather::Rain {
                    (p.water + dt * (0.12 + 0.22 * rain_k)).min(1.0)
                } else {
                    (p.water - dt * 0.006).max(0.0)
                };
                p.pool += (p.water - p.pool) * (dt * 2.2).min(1.0);
            }
        }

        // Turtles
        let w = self.w;
        let h = self.h;
        let sc = self.scale;
        if settings.turtles {
            let mut turtle_drops = Vec::new();
            let positions: Vec<[f64; 2]> = self.turtles.iter().map(|t| [t.x * w, t.y * h]).collect();
            for i in 0..self.turtles.len() {
                let t = &mut self.turtles[i];
                let s = sc * t.size;
                let l = 60.0 * s;
                let mut x = t.x * w;
                let mut y = t.y * h;
                t.breath -= dt;
                if t.breath <= 0.0 && t.surfaced <= 0.0 {
                    t.depth_goal = 0.0;
                    if t.depth < 0.05 {
                        t.surfaced = 4.0 + self.rng.next_f64() * 4.0;
                        t.breath = 40.0 + self.rng.next_f64() * 40.0;
                        let hp = t.head_pos(w, h, sc);
                        turtle_drops.push((hp[0], hp[1], 6.0 * sc, 0.45));
                    }
                }
                if t.surfaced > 0.0 {
                    t.surfaced -= dt;
                    t.bubble -= dt;
                    if t.bubble <= 0.0 {
                        t.bubble = 0.8 + self.rng.next_f64() * 1.4;
                        let hp = t.head_pos(w, h, sc);
                        turtle_drops.push((hp[0], hp[1], 3.5 * sc, 0.12));
                    }
                    if t.surfaced <= 0.0 {
                        t.depth_goal = 0.4 + self.rng.next_f64() * 0.35;
                        turtle_drops.push((x, y, 12.0 * sc, 0.35));
                    }
                }
                t.rest -= dt;
                if t.rest < -8.0 - self.rng.next_f64() * 10.0 {
                    t.rest = 3.0 + self.rng.next_f64() * 6.0;
                }
                let resting = t.rest > 0.0 || t.surfaced > 0.0;
                t.goal_time -= dt;
                let need_g = match t.goal {
                    None => true,
                    Some(g) => t.goal_time <= 0.0 || (g[0] * w - x).hypot(g[1] * h - y) < l,
                };
                if need_g {
                    t.goal = Some([0.18 + self.rng.next_f64() * 0.64, 0.2 + self.rng.next_f64() * 0.6]);
                    t.goal_time = 15.0 + self.rng.next_f64() * 15.0;
                }
                let g = t.goal.unwrap();
                let mut gx = g[0] * w - x;
                let mut gy = g[1] * h - y;
                let m = w.min(h) * 0.1;
                let lx = x + t.angle.cos() * l;
                let ly = y + t.angle.sin() * l;
                if lx < m || lx > w - m {
                    gx += (w * 0.5 - x) * 2.0;
                }
                if ly < m || ly > h - m {
                    gy += (h * 0.5 - y) * 2.0;
                }
                for (j, op) in positions.iter().enumerate() {
                    if j == i {
                        continue;
                    }
                    let dx = x - op[0];
                    let dy = y - op[1];
                    let d = dx.hypot(dy);
                    if d < l * 1.3 && d > 0.0 {
                        gx += dx / d * l * 3.0;
                        gy += dy / d * l * 3.0;
                    }
                }
                let want = gy.atan2(gx) + (self.time * 0.13 + t.variant as f64 * 3.0).sin() * 0.3;
                t.turn += (clamp(wrap_angle(want - t.angle) * 0.8, -0.45, 0.45) * if resting { 0.15 } else { 1.0 }
                    - t.turn)
                    * (dt * 2.0).min(1.0);
                t.angle = wrap_angle(t.angle + t.turn * dt);
                t.stroke += dt * TAU * if resting { 0.12 } else { 0.62 };
                t.v += t.stroke.sin().max(0.0) * if resting { 0.0 } else { l * 0.5 } * dt;
                t.v *= (-dt * 0.9).exp();
                x += t.angle.cos() * t.v * dt;
                y += t.angle.sin() * t.v * dt;
                if let Some(hab) = sim.habitat.as_mut() {
                    if let Some(safe) = hab.project(x, y, TURTLE_CLEARANCE * s) {
                        x = safe[0];
                        y = safe[1];
                    }
                }
                t.x = clamp(x / w, 0.05, 0.95);
                t.y = clamp(y / h, 0.06, 0.94);
                t.depth += (t.depth_goal - t.depth) * (dt * 0.45).min(1.0);
                if self.rng.next_f64() < dt * 0.25 {
                    t.look_goal = (self.rng.next_f64() - 0.5) * if resting { 1.1 } else { 0.5 };
                }
                t.look += (t.look_goal - t.look) * (dt * 1.5).min(1.0);
                let neck_goal = if t.surfaced > 0.0 {
                    1.25
                } else if resting {
                    0.75
                } else {
                    1.0
                };
                t.neck += (neck_goal - t.neck) * (dt * 1.5).min(1.0);
            }
            for (dx, dy, dr, ds) in turtle_drops {
                self.drop(dx, dy, dr, ds, false);
            }
        }

        // Crabs
        let crabs_out = settings.crabs && settings.weather != Weather::Snow;
        let mut crab_drops = Vec::new();
        for i in 0..self.crabs.len() {
            let taken: Vec<usize> = self
                .crabs
                .iter()
                .enumerate()
                .filter(|&(j, o)| j != i && o.state != 0)
                .map(|(_, o)| o.home)
                .collect();
            let c = &mut self.crabs[i];
            if !crabs_out && c.state != 0 && c.state != 4 && c.state != 3 {
                let a = c.v.atan2(c.u + 0.01);
                c.state = 3;
                c.target = [a.cos() * 1.05, a.sin() * 1.05];
                c.timer = 2.0;
            }
            if c.state == 0 {
                c.timer -= dt;
                if c.timer <= 0.0 && crabs_out && !self.crab_homes.is_empty() {
                    let free: Vec<usize> = self
                        .crab_homes
                        .iter()
                        .copied()
                        .filter(|h_id| !taken.contains(h_id))
                        .collect();
                    let pool = if free.is_empty() { &self.crab_homes } else { &free };
                    let pick = (self.rng.next_f64() * pool.len() as f64).floor() as usize;
                    c.home = pool[pick.min(pool.len() - 1)];
                    let a = self.rng.angle();
                    let d = self.rng.next_f64().sqrt() * 0.7;
                    c.u = a.cos() * d;
                    c.v = a.sin() * d;
                    c.state = 1;
                    c.timer = 1.0 + self.rng.next_f64() * 3.0;
                    c.alpha = 0.0;
                }
                continue;
            }
            if c.state == 4 {
                c.alpha -= dt * 1.6;
                if c.alpha <= 0.0 {
                    c.state = 0;
                    c.timer = 12.0 + self.rng.next_f64() * 25.0;
                }
                continue;
            }
            c.alpha = (c.alpha + dt * 1.2).min(1.0);
            let Some(&hdef) = self.crab_home_defs.get(c.home) else {
                c.state = 0;
                continue;
            };
            if c.state == 1 {
                c.timer -= dt;
                c.speed *= (-dt * 8.0).exp();
                if c.wave_t <= 0.0 && self.rng.next_f64() < dt * 0.12 {
                    c.wave_t = 1.2;
                }
                if c.timer <= 0.0 {
                    let a = self.rng.angle();
                    if self.rng.next_f64() < 0.1 {
                        c.state = 3;
                        c.target = [a.cos() * 1.05, a.sin() * 1.05];
                    } else {
                        let d = self.rng.next_f64().sqrt() * 0.8;
                        c.target = [a.cos() * d, a.sin() * d];
                        c.state = 2;
                        c.timer = 6.0;
                    }
                }
            }
            if c.state == 2 || c.state == 3 {
                let [x0, y0] = design_to_screen(&self.bed, hdef[0] + c.u * hdef[2], hdef[1] + c.v * hdef[3], w, h);
                let [x1, y1] = design_to_screen(
                    &self.bed,
                    hdef[0] + c.target[0] * hdef[2],
                    hdef[1] + c.target[1] * hdef[3],
                    w,
                    h,
                );
                let dx = x1 - x0;
                let dy = y1 - y0;
                let d = dx.hypot(dy);
                let dir = dy.atan2(dx);
                let w1 = dir - FRAC_PI_2;
                let w2 = dir + FRAC_PI_2;
                let want = if wrap_angle(w1 - c.heading).abs() <= wrap_angle(w2 - c.heading).abs() {
                    w1
                } else {
                    w2
                };
                c.heading += clamp(wrap_angle(want - c.heading), -dt * 2.4, dt * 2.4);
                let go = (if c.state == 3 { 80.0 } else { 24.0 }) * sc * c.size;
                let aligned = if wrap_angle(want - c.heading).abs() < 0.6 { 1.0 } else { 0.25 };
                c.speed += (go * aligned - c.speed) * (dt * 6.0).min(1.0);
                let step = d.min(c.speed * dt);
                if d > 0.5 {
                    let t = step / d;
                    c.u += (c.target[0] - c.u) * t;
                    c.v += (c.target[1] - c.v) * t;
                }
                c.walk += c.speed * dt / (3.6 * sc);
                c.timer -= dt;
                if d < 1.5 || c.timer <= 0.0 {
                    if c.state == 3 {
                        c.state = 4;
                        let [dxp, dyp] =
                            design_to_screen(&self.bed, hdef[0] + c.u * hdef[2], hdef[1] + c.v * hdef[3], w, h);
                        crab_drops.push((dxp, dyp, 4.0 * sc, 0.3));
                    } else {
                        c.state = 1;
                        c.timer = 2.0 + self.rng.next_f64() * 7.0;
                    }
                }
            }
            if c.wave_t > 0.0 {
                c.wave_t -= dt;
            }
            let [cx, cy] = design_to_screen(&self.bed, hdef[0] + c.u * hdef[2], hdef[1] + c.v * hdef[3], w, h);
            c.x = cx;
            c.y = cy;
        }
        for (dx, dy, dr, ds) in crab_drops {
            self.drop(dx, dy, dr, ds, false);
        }

        // Butterflies
        let bf_active: &[usize] = match self.season {
            Season::Spring => &[0, 1],
            Season::Summer => &[0, 1, 2],
            Season::Autumn => &[1],
            Season::Winter => &[],
        };
        if self.butterfly_weather(settings) {
            for &si in bf_active {
                let b = &mut self.butterflies[si];
                if b.target.is_none() {
                    if !self.spots.is_empty() && self.rng.next_f64() < 0.45 {
                        let s = self.spots[(self.rng.next_f64() * self.spots.len() as f64).floor() as usize % self.spots.len()];
                        b.target = Some((
                            s[0] + (self.rng.next_f64() - 0.5) * 8.0,
                            s[1] + (self.rng.next_f64() - 0.5) * 8.0,
                            true,
                        ));
                    } else {
                        b.target = Some((
                            w * (0.12 + self.rng.next_f64() * 0.76),
                            h * (0.14 + self.rng.next_f64() * 0.72),
                            false,
                        ));
                    }
                    b.timer = 6.0 + self.rng.next_f64() * 8.0;
                }
                if b.resting {
                    b.timer -= dt;
                    b.alt += (0.0 - b.alt) * (dt * 3.0).min(1.0);
                    let open_goal = if (self.time * 1.3 + b.phase).sin() > -0.2 { 0.05 } else { 1.2 };
                    b.open += (open_goal - b.open) * (dt * 1.8).min(1.0);
                    b.flap = b.open;
                    b.heading += (self.time * 0.7 + b.phase).sin() * dt * 0.15;
                    if b.timer <= 0.0 {
                        b.resting = false;
                        b.target = None;
                        b.vy -= 30.0;
                    }
                    continue;
                }
                let (tx, ty, land) = b.target.unwrap();
                let dx = tx - b.x;
                let dy = ty - b.y;
                let d = dx.hypot(dy);
                b.timer -= dt;
                if land && d < 10.0 {
                    b.resting = true;
                    b.timer = 4.0 + self.rng.next_f64() * 8.0;
                    b.vx = 0.0;
                    b.vy = 0.0;
                    continue;
                }
                if (!land && d < 40.0) || b.timer <= 0.0 {
                    b.target = None;
                }
                b.wander += (self.rng.next_f64() - 0.5) * dt * 9.0;
                let sp = (if land { clamp(d / 70.0, 0.35, 1.0) } else { 1.0 }) * 95.0 * sc;
                let d_safe = d.max(1.0);
                let ax = dx / d_safe * sp + b.wander.cos() * 45.0 * sc;
                let ay = dy / d_safe * sp + b.wander.sin() * 45.0 * sc;
                b.vx += (ax - b.vx) * (dt * 2.2).min(1.0);
                b.vy += (ay - b.vy) * (dt * 2.2).min(1.0);
                b.x += b.vx * dt;
                b.y += b.vy * dt;
                let want = b.vy.atan2(b.vx);
                b.heading += clamp(wrap_angle(want - b.heading), -dt * 6.0, dt * 6.0);
                b.glide -= dt;
                if b.glide <= 0.0 && self.rng.next_f64() < dt * 0.35 {
                    b.glide = 0.25 + self.rng.next_f64() * 0.45;
                }
                if b.glide > 0.0 {
                    b.flap += (0.05 - b.flap) * (dt * 10.0).min(1.0);
                } else {
                    b.phase += dt * TAU * if b.species == 2 { 6.5 } else { 9.0 };
                    let s = 0.5 + 0.5 * b.phase.sin();
                    b.flap = -0.12 + 1.45 * s.powf(0.7);
                }
                let alt_goal = if land {
                    clamp(d / 120.0, 0.05, 0.8)
                } else {
                    0.75 + 0.12 * (self.time * 1.1 + b.phase * 0.1).sin()
                };
                b.alt += (alt_goal - b.alt) * (dt * 1.5).min(1.0);
                b.x = clamp(b.x, -20.0, w + 20.0);
                b.y = clamp(b.y, -20.0, h + 20.0);
            }
        }

        // Dragonflies
        let df_active: &[usize] = match self.season {
            Season::Spring | Season::Autumn => &[0],
            Season::Summer => &[0, 1],
            Season::Winter => &[],
        };
        if self.dragonfly_weather(settings) {
            let mut df_drops = Vec::new();
            let perches = if !self.buds.is_empty() { &self.buds } else { &self.spots };
            for &si in df_active {
                let d = &mut self.dragonflies[si];
                if d.x < 0.0 {
                    d.x = w * (0.2 + self.rng.next_f64() * 0.6);
                    d.y = h * (0.2 + self.rng.next_f64() * 0.6);
                }
                d.flap += dt;
                if d.state == 0 || d.state == 1 {
                    d.timer -= dt;
                    d.vx *= (-dt * 6.0).exp();
                    d.vy *= (-dt * 6.0).exp();
                    if d.state == 0 {
                        d.x += d.vx * dt + (self.time * 2.3 + d.species as f64).sin() * 5.0 * sc * dt;
                        d.y += d.vy * dt + (self.time * 3.1).cos() * 4.0 * sc * dt;
                        d.alt += (0.6 - d.alt) * (dt * 2.0).min(1.0);
                    }
                    if d.timer <= 0.0 {
                        let roll = self.rng.next_f64();
                        let a = self.rng.angle();
                        if roll < 0.22 && !perches.is_empty() {
                            let p = perches[(self.rng.next_f64() * perches.len() as f64).floor() as usize % perches.len()];
                            d.state = 2;
                            d.target = Some(p);
                            d.timer = 4.0 + self.rng.next_f64() * 9.0;
                        } else if roll < 0.45 {
                            let dist = (50.0 + self.rng.next_f64() * 130.0) * sc;
                            d.state = 3;
                            d.touched = false;
                            d.target = Some([
                                clamp(d.x + a.cos() * dist, w * 0.15, w * 0.85),
                                clamp(d.y + a.sin() * dist, h * 0.15, h * 0.85),
                            ]);
                        } else {
                            let dist = (120.0 + self.rng.next_f64() * 260.0) * sc;
                            d.state = 4;
                            d.target = Some([
                                clamp(d.x + a.cos() * dist, w * 0.08, w * 0.92),
                                clamp(d.y + a.sin() * dist, h * 0.1, h * 0.9),
                            ]);
                        }
                    }
                    continue;
                }
                if let Some(t) = d.target {
                    let dx = t[0] - d.x;
                    let dy = t[1] - d.y;
                    let dist = dx.hypot(dy);
                    let want = ((if d.state == 4 { 320.0 } else { 170.0 }) * sc).min(dist * 5.0);
                    let ds = dist.max(1.0);
                    d.vx += (dx / ds * want - d.vx) * (dt * 8.0).min(1.0);
                    d.vy += (dy / ds * want - d.vy) * (dt * 8.0).min(1.0);
                    d.x += d.vx * dt;
                    d.y += d.vy * dt;
                    if dist > 4.0 {
                        d.heading += clamp(wrap_angle(dy.atan2(dx) - d.heading), -dt * 14.0, dt * 14.0);
                    }
                    if d.state == 3 {
                        d.alt += (if dist < 25.0 * sc { 0.02 } else { 0.45 } - d.alt) * (dt * 5.0).min(1.0);
                        if dist < 4.0 && !d.touched {
                            d.touched = true;
                            df_drops.push((d.x, d.y, 3.5 * sc, 0.5));
                            d.state = 0;
                            d.timer = 0.4 + self.rng.next_f64() * 0.8;
                        }
                    } else if d.state == 2 {
                        d.alt += (if dist < 30.0 * sc { 0.0 } else { 0.5 } - d.alt) * (dt * 3.0).min(1.0);
                        if dist < 2.0 {
                            d.state = 1;
                            d.vx = 0.0;
                            d.vy = 0.0;
                            d.alt = 0.0;
                        }
                    } else {
                        d.alt += (0.7 - d.alt) * (dt * 2.0).min(1.0);
                        if dist < 6.0 {
                            d.state = 0;
                            d.timer = 0.5 + self.rng.next_f64() * 2.2;
                        }
                    }
                }
            }
            for (dx, dy, dr, ds) in df_drops {
                self.drop(dx, dy, dr, ds, false);
            }
        }

        // Fireflies & lures
        let want_flies = if self.firefly_weather(settings) { 60 } else { 0 };
        while self.flies.len() < want_flies {
            self.flies.push(FireflyState {
                x: self.rng.next_f64() * w,
                y: self.rng.next_f64() * h,
                a: self.rng.angle(),
                p: self.rng.angle(),
                s: 0.7 + self.rng.next_f64() * 0.6,
                kick: 0.0,
            });
        }
        self.flies.truncate(want_flies);
        for l in &mut self.lures {
            l.age += dt;
        }
        if !self.firefly_weather(settings) {
            self.lures.clear();
        }
        self.lures.retain(|l| l.age < l.life);
        let lure_opt = self.lures.first().cloned();
        let lure_glow = lure_opt
            .as_ref()
            .map(|l| {
                let t = clamp(l.age / l.life, 0.0, 1.0);
                (l.age / 0.7).min(1.0) * (1.0 - t) * (1.0 - t * 0.35)
            })
            .unwrap_or(0.0);
        let reach = lure_opt
            .as_ref()
            .map(|l| 460.0 * sc * (1.0 - 0.45 * l.age / l.life))
            .unwrap_or(0.0);
        for f in &mut self.flies {
            let kick = 1.0 + f.kick * 3.2;
            let mut speed = 14.0;
            let mut noise = 2.0;
            if let Some(ref lure) = lure_opt {
                if lure_glow > 0.01 {
                    let dx = lure.x - f.x;
                    let dy = lure.y - f.y;
                    let d = dx.hypot(dy);
                    if d < reach {
                        let want = dy.atan2(dx) + if d < 30.0 * sc { FRAC_PI_2 } else { 0.0 };
                        let turn = wrap_angle(want - f.a);
                        f.a += turn * (dt * (1.4 + 4.0 * lure_glow)).min(1.0);
                        speed += 42.0 * lure_glow * (0.35 + 0.65 * (d / (reach * 0.5)).min(1.0));
                        noise *= 0.35;
                    }
                }
            }
            f.a += (self.rng.next_f64() - 0.5) * dt * noise;
            f.x += f.a.cos() * speed * dt * kick;
            f.y += f.a.sin() * speed * dt * kick;
            f.p += dt;
            if f.kick > 0.0 {
                f.kick = (f.kick - dt * 1.6).max(0.0);
            }
            if f.x < 0.0 || f.x > w || f.y < 0.0 || f.y > h {
                f.a += PI;
            }
        }

        // Drifters
        if dt > 0.0 {
            let gust = 0.8 + self.look.wave as f64 * 0.3;
            let breeze = self.time * 0.035;
            let basis = self.drift_basis;
            let det = basis.ux * basis.vy - basis.uy * basis.vx;
            for p in &mut self.drifters {
                if !p.visible {
                    continue;
                }
                let unit = p.s;
                p.turn_in -= dt;
                if p.turn_in <= 0.0 {
                    p.aim = p.flow + (self.rng.next_f64() - 0.5) * 2.4;
                    p.turn_in = 6.0 + self.rng.next_f64() * 12.0;
                }
                p.flow += wrap_angle(p.aim - p.flow) * (1.0 - (-dt * 0.18).exp());
                if let Some(hab) = sim.habitat.as_mut() {
                    let room = hab.sample(p.x, p.y);
                    let speed = p.speed * unit * gust;
                    let mut vx = (p.flow.cos() + breeze.sin() * 0.35) * speed;
                    let mut vy = (p.flow.sin() + (breeze * 0.73).cos() * 0.22) * speed;
                    let near = clamp(1.0 - (room.distance - p.r) / (24.0 * unit), 0.0, 1.0);
                    vx += room.nx * speed * near * 2.0;
                    vy += room.ny * speed * near * 2.0;
                    let sm = 1.0 - (-dt * 0.55).exp();
                    p.vx += (vx - p.vx) * sm;
                    p.vy += (vy - p.vy) * sm;
                    let v = p.vx.hypot(p.vy);
                    let max_v = (36.0 * unit).max(16.0);
                    if v > max_v {
                        p.vx *= max_v / v;
                        p.vy *= max_v / v;
                    }
                    let steps = (p.vx.hypot(p.vy) * dt / 2.0).ceil().max(1.0) as usize;
                    for _ in 0..steps {
                        let nx = p.x + p.vx * dt / steps as f64;
                        let ny = p.y + p.vy * dt / steps as f64;
                        if hab.contains(nx, ny, p.r) {
                            p.x = nx;
                            p.y = ny;
                        } else {
                            let edge = hab.sample(nx, ny);
                            let out = p.vx * edge.nx + p.vy * edge.ny;
                            if out < 0.0 {
                                p.vx -= edge.nx * out * 1.4;
                                p.vy -= edge.ny * out * 1.4;
                            }
                            p.aim = edge.ny.atan2(edge.nx) + (self.rng.next_f64() - 0.5) * 0.8;
                            p.turn_in = 4.0 + self.rng.next_f64() * 6.0;
                            break;
                        }
                    }
                }
                p.a = wrap_angle(p.a + (p.spin + (self.time * 0.17 + p.phase).sin() * 0.025) * dt);
                if det.abs() > 1e-9 {
                    p.ix = ((p.x - basis.x0) * basis.vy - (p.y - basis.y0) * basis.vx) / det;
                    p.iy = (basis.ux * (p.y - basis.y0) - basis.uy * (p.x - basis.x0)) / det;
                }
            }
        }

        // Inlet flower inflow
        self.flower_inflow -= dt;
        if self.flower_inflow <= 0.0 {
            self.flower_inflow = 26.0 + self.rng.next_f64() * 30.0;
            let defs = self.drifter_catalog.for_season(self.season);
            if !defs.is_empty() && !sim.food.iter().any(|p| p.flower) {
                let d = &defs[(self.rng.next_f64() * defs.len() as f64).floor() as usize % defs.len()];
                let sprite_name = d.sprite.clone();
                let rx = 59.0 + (self.rng.next_f64() - 0.5) * 36.0;
                let ry = 785.0 + (self.rng.next_f64() - 0.5) * 170.0;
                let [mut fx, mut fy] = self.image_to_screen(rx, ry);
                if let Some(hab) = sim.habitat.as_mut() {
                    if let Some(safe) = hab.project(fx, fy, 8.0 * sc) {
                        fx = safe[0];
                        fy = safe[1];
                    }
                }
                let bite_at = if self.rng.next_f64() < 0.7 {
                    12.0 + self.rng.next_f64() * 24.0
                } else {
                    f64::INFINITY
                };
                let drift = self.rng.angle();
                sim.feed_flower(fx, fy, sprite_name, self.drift_basis.k, 80.0, bite_at, drift);
            }
        }

        // Petals
        if self.petals.len() < 2 && self.rng.next_f64() < dt * 0.015 {
            let lotus_pts: Vec<[f64; 2]> = self
                .floaters
                .iter()
                .filter(|fl| fl.def.kind == 'f' && fl.def.rx > 25.0)
                .map(|fl| self.image_to_screen(fl.def.x, fl.def.y))
                .filter(|p| p[0] > -40.0 && p[0] < w + 40.0 && p[1] > -40.0 && p[1] < h + 40.0)
                .collect();
            let p0 = if !lotus_pts.is_empty() {
                lotus_pts[(self.rng.next_f64() * lotus_pts.len() as f64).floor() as usize % lotus_pts.len()]
            } else {
                [self.rng.next_f64() * w, self.rng.next_f64() * h]
            };
            let s = 0.8 + self.rng.next_f64() * 0.5;
            let r = 12.0 * s * sc;
            if let Some(hab) = sim.habitat.as_mut() {
                if let Some(safe) = hab.project(
                    p0[0] + (self.rng.next_f64() - 0.5) * 60.0,
                    p0[1] + (self.rng.next_f64() - 0.5) * 60.0,
                    r,
                ) {
                    self.petals.push(PetalState {
                        x: safe[0],
                        y: safe[1],
                        a: self.rng.angle(),
                        spin: (self.rng.next_f64() - 0.5) * 0.12,
                        vx: 0.0,
                        vy: 0.0,
                        life: 60.0 + self.rng.next_f64() * 60.0,
                        age: 0.0,
                        s,
                        r,
                        flow: self.rng.angle(),
                        aim: self.rng.angle(),
                        turn_in: 5.0 + self.rng.next_f64() * 9.0,
                        speed: 2.8 + self.rng.next_f64() * 2.8,
                        phase: self.rng.angle(),
                    });
                }
            }
        }
        let gust = 0.8 + self.look.wave as f64 * 0.3;
        let breeze = self.time * 0.035;
        for p in &mut self.petals {
            p.age += dt;
            p.turn_in -= dt;
            if p.turn_in <= 0.0 {
                p.aim = p.flow + (self.rng.next_f64() - 0.5) * 2.4;
                p.turn_in = 6.0 + self.rng.next_f64() * 12.0;
            }
            p.flow += wrap_angle(p.aim - p.flow) * (1.0 - (-dt * 0.18).exp());
            if let Some(hab) = sim.habitat.as_mut() {
                let room = hab.sample(p.x, p.y);
                let speed = p.speed * sc * gust;
                let mut vx = (p.flow.cos() + breeze.sin() * 0.35) * speed;
                let mut vy = (p.flow.sin() + (breeze * 0.73).cos() * 0.22) * speed;
                let near = clamp(1.0 - (room.distance - p.r) / (24.0 * sc), 0.0, 1.0);
                vx += room.nx * speed * near * 2.0;
                vy += room.ny * speed * near * 2.0;
                let sm = 1.0 - (-dt * 0.55).exp();
                p.vx += (vx - p.vx) * sm;
                p.vy += (vy - p.vy) * sm;
                let nx = p.x + p.vx * dt;
                let ny = p.y + p.vy * dt;
                if hab.contains(nx, ny, p.r) {
                    p.x = nx;
                    p.y = ny;
                }
            }
            p.a = wrap_angle(p.a + (p.spin + (self.time * 0.17 + p.phase).sin() * 0.025) * dt);
        }
        self.petals.retain(|p| p.age < p.life);

        // River lanterns
        let moon_on = self.look.moon > 0.0;
        for l in &mut self.lanterns {
            l.age += dt;
            l.phase += dt;
            l.a += l.spin * dt;
            l.flow += (self.rng.next_f64() - 0.5) * dt * 0.6;
            l.vx *= (-dt * 1.8).exp();
            l.vy *= (-dt * 1.8).exp();
            let nx = l.x + (l.flow.cos() * 7.0 * sc + l.vx) * dt;
            let ny = l.y + ((l.flow * 0.8).sin() * 6.0 * sc + l.vy) * dt;
            if sim.is_water(nx, ny, 12.0 * sc) {
                l.x = nx;
                l.y = ny;
            } else {
                l.flow += PI * (0.5 + self.rng.next_f64() * 0.5);
                l.vx *= -0.35;
                l.vy *= -0.35;
            }
            if !moon_on {
                l.age += dt * 6.0;
            }
        }
        self.lanterns.retain(|l| l.age < l.life);
        if !self.lanterns.is_empty() {
            let mut bump_drops = Vec::new();
            for i in 0..self.lanterns.len() {
                for j in (i + 1)..self.lanterns.len() {
                    let dx = self.lanterns[j].x - self.lanterns[i].x;
                    let dy = self.lanterns[j].y - self.lanterns[i].y;
                    let d = dx.hypot(dy);
                    let min_d = self.lanterns[i].r + self.lanterns[j].r;
                    if d < min_d {
                        let a = if d > 0.01 { dy.atan2(dx) } else { self.rng.angle() };
                        let nx = a.cos();
                        let ny = a.sin();
                        let push = (min_d - d) * 0.5;
                        self.lanterns[i].x -= nx * push;
                        self.lanterns[i].y -= ny * push;
                        self.lanterns[j].x += nx * push;
                        self.lanterns[j].y += ny * push;
                        self.lanterns[i].vx -= nx * 22.0 * sc;
                        self.lanterns[i].vy -= ny * 22.0 * sc;
                        self.lanterns[j].vx += nx * 22.0 * sc;
                        self.lanterns[j].vy += ny * 22.0 * sc;
                    }
                }
                for p in &mut self.drifters {
                    if !p.visible {
                        continue;
                    }
                    let l = &mut self.lanterns[i];
                    let dx = p.x - l.x;
                    let dy = p.y - l.y;
                    let d = dx.hypot(dy);
                    let min_d = l.r + p.r * 0.78;
                    if d < min_d {
                        let a = if d > 0.01 { dy.atan2(dx) } else { self.rng.angle() };
                        let nx = a.cos();
                        let ny = a.sin();
                        let push = min_d - d;
                        l.x -= nx * push * 0.55;
                        l.y -= ny * push * 0.55;
                        p.x += nx * push * 0.45;
                        p.y += ny * push * 0.45;
                        l.vx -= nx * 24.0 * sc;
                        l.vy -= ny * 24.0 * sc;
                        p.vx += nx * 30.0 * sc;
                        p.vy += ny * 30.0 * sc;
                        if self.time > l.bump {
                            l.bump = self.time + 0.7;
                            bump_drops.push(((l.x + p.x) * 0.5, (l.y + p.y) * 0.5, 6.0 * sc, 0.2));
                        }
                    }
                }
            }
            for (dx, dy, dr, ds) in bump_drops {
                self.drop(dx, dy, dr, ds, false);
            }
        }

        // Sparkles
        for p in &mut self.sparkles {
            p.age += dt;
            p.r += p.vr * dt;
            p.a += p.drift * dt;
            let x = p.cx + p.a.cos() * p.r;
            let y = p.cy + p.a.sin() * p.r;
            if !sim.is_water(x, y, 2.0) {
                p.age = p.life;
            }
        }
        self.sparkles.retain(|p| p.age < p.life);

        // Rain
        let rain_n = if settings.weather == Weather::Rain {
            ((30.0 + 190.0 * rain_k) * (w * h / 1.2e6).min(1.0) + 20.0).round() as usize
        } else {
            0
        };
        self.rain_k = rain_k;
        self.look.rain_k = if settings.weather == Weather::Rain { rain_k as f32 } else { 0.0 };
        while self.rain.len() < rain_n {
            let z = self.rng.next_f64().powf(1.8);
            let mut d = RainDrop {
                z,
                l: 0.5 + z * 0.9 + self.rng.next_f64() * 0.2,
                v: 600.0 + z * 700.0 + self.rng.next_f64() * 200.0,
                water: false,
                hit_x: 0.0,
                hit_y: 0.0,
                lean: 0.15,
                x: 0.0,
                y: 0.0,
            };
            self.reset_rain_drop(&mut d, true, sim);
            self.rain.push(d);
        }
        self.rain.truncate(rain_n);
        let mut rain_list = std::mem::take(&mut self.rain);
        for d in &mut rain_list {
            d.y += d.v * dt;
            d.x = d.hit_x - (d.hit_y - d.y) * d.lean;
            if d.y >= d.hit_y {
                if d.water && sim.is_water(d.hit_x, d.hit_y, 22.0 * sc) {
                    self.drop(
                        d.hit_x,
                        d.hit_y,
                        (3.0 + d.z * 2.0) * sc,
                        (0.22 + d.z * 0.2) * (0.7 + 0.5 * rain_k),
                        true,
                    );
                    if self.splashes.len() < 260 {
                        self.splashes.push(SplashState {
                            x: d.hit_x,
                            y: d.hit_y,
                            vx: 0.0,
                            vy: 0.0,
                            s: (1.7 + d.z) * sc,
                            age: 0.0,
                            life: 0.58 + d.z * 0.18,
                            ring: true,
                            leaf: false,
                            rain: true,
                        });
                    }
                }
                self.reset_rain_drop(d, false, sim);
            }
        }
        self.rain = rain_list;

        if settings.weather == Weather::Rain && !self.targets.is_empty() {
            let mut m = dt * (14.0 + 90.0 * rain_k) * self.target_area / 1e6;
            while m > 0.0 {
                if self.rng.next_f64() < m {
                    let pick = self.rng.next_f64() * self.target_area;
                    if let Some(&(_, fl_idx)) = self.targets.iter().find(|&&(a, _)| a >= pick) {
                        let f = self.floaters[fl_idx].def;
                        let a = self.rng.angle();
                        let r = self.rng.next_f64().sqrt() * 0.85;
                        let ex = a.cos() * f.rx * r;
                        let ey = a.sin() * f.ry * r;
                        let [sx, sy] = self.image_to_screen(
                            f.x + ex * f.rot.cos() - ey * f.rot.sin(),
                            f.y + ex * f.rot.sin() + ey * f.rot.cos(),
                        );
                        let dx = self.floaters[fl_idx].dx;
                        let dy = self.floaters[fl_idx].dy;
                        self.splash(
                            sx + dx,
                            sy + dy,
                            if f.kind == 'r' { 0.8 } else { 0.65 + 0.25 * rain_k },
                            true,
                        );
                        if f.kind != 'r' {
                            let light = if f.kind == 'b' {
                                3.0
                            } else if f.kind == 'f' {
                                if f.rx > 25.0 { 1.2 } else { 2.0 }
                            } else {
                                clamp(22.0 / f.rx, 0.25, 1.6)
                            };
                            let side = (if self.rng.next_f64() < 0.5 { -1.0 } else { 1.0 }) * (0.4 + r);
                            let fl = &mut self.floaters[fl_idx];
                            fl.jv += side * 0.045 * light * 8.0;
                            fl.vx -= a.cos() * r * light * 9.0;
                            fl.vy -= a.sin() * r * light * 9.0;
                        }
                    }
                }
                m -= 1.0;
            }
        }

        // Floater springs
        for fl in &mut self.floaters {
            if fl.jv == 0.0 && fl.ja == 0.0 && fl.vx == 0.0 && fl.vy == 0.0 && fl.ox == 0.0 && fl.oy == 0.0 {
                continue;
            }
            fl.jv += (-60.0 * fl.ja - 6.0 * fl.jv) * e;
            fl.ja += fl.jv * e;
            fl.vx += (-45.0 * fl.ox - 5.0 * fl.vx) * e;
            fl.vy += (-45.0 * fl.oy - 5.0 * fl.vy) * e;
            fl.ox += fl.vx * e;
            fl.oy += fl.vy * e;
            if fl.ja.abs() + fl.jv.abs() + fl.ox.abs() + fl.oy.abs() + fl.vx.abs() + fl.vy.abs() < 1e-3 {
                fl.ja = 0.0;
                fl.jv = 0.0;
                fl.ox = 0.0;
                fl.oy = 0.0;
                fl.vx = 0.0;
                fl.vy = 0.0;
            }
        }

        for p in &mut self.splashes {
            p.age += dt;
            if !p.ring {
                p.x += p.vx * dt;
                p.y += p.vy * dt;
                let k = (-dt * 7.0).exp();
                p.vx *= k;
                p.vy *= k;
            }
        }
        self.splashes.retain(|p| p.age < p.life);

        for p in &mut self.motes {
            p.age += dt;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.vy += p.g * dt;
            p.vx *= (-dt * 1.6).exp();
        }
        self.motes.retain(|p| p.age < p.life);

        if settings.weather == Weather::Snow {
            for fl in &mut self.floaters {
                if fl.snow < 1.0 {
                    fl.snow = (fl.snow + dt * 0.05).min(1.0);
                }
            }
        }

        // Lightning & thunder
        if settings.weather == Weather::Rain && rain_k > 0.45 && !self.calm {
            self.next_bolt -= dt;
            if self.next_bolt <= 0.0 {
                let k = 0.6 + self.rng.next_f64() * 0.4;
                let t0 = self.time;
                self.bolts.push((t0, k));
                self.bolts.push((t0 + 0.09 + self.rng.next_f64() * 0.06, k * 0.45));
                if self.rng.next_f64() < 0.6 {
                    self.bolts.push((t0 + 0.28 + self.rng.next_f64() * 0.25, k * 0.75));
                }
                self.thunder_events.push(ThunderEvent {
                    delay: 1.0 + self.rng.next_f64() * 2.5,
                    strength: k,
                });
                self.next_bolt = 22.0 + self.rng.next_f64() * 48.0;
            }
        } else {
            self.next_bolt = self.next_bolt.max(8.0 + self.rng.next_f64() * 12.0);
        }
        let mut flash = 0.0;
        for &(t0, k) in &self.bolts {
            let t = self.time - t0;
            if t >= 0.0 {
                flash += k * (t / 0.025).min(1.0) * (-t * 14.0).exp();
            }
        }
        self.bolts.retain(|&(t0, _)| self.time - t0 < 1.2);
        self.look.flash = (flash * 0.3) as f32;

        // Snow
        let snow_n = if settings.weather == Weather::Snow {
            ((50.0 + 330.0 * snow_k) * (w * h / 1e6).min(1.5) + 20.0).round() as usize
        } else {
            0
        };
        let wind = (6.0 + 16.0 * snow_k) * sc;
        while self.snow.len() < snow_n {
            self.snow.push(SnowFlake {
                x: self.rng.next_f64() * (w + 80.0) - 80.0,
                y: self.rng.next_f64() * h * 0.95,
                z: self.rng.next_f64().powf(1.6),
                life: 2.0 + self.rng.next_f64() * 10.0,
                age: 0.0,
                melt: 0.0,
                p: self.rng.angle(),
            });
        }
        self.snow.truncate(snow_n);
        let mut snow_drops = Vec::new();
        for f in &mut self.snow {
            if f.melt > 0.0 {
                f.melt -= dt;
                if f.melt <= 0.0 {
                    f.x = self.rng.next_f64() * (w + 80.0) - 80.0;
                    f.y = self.rng.next_f64() * h * 0.95;
                    f.z = self.rng.next_f64().powf(1.6);
                    f.life = 2.0 + self.rng.next_f64() * 10.0;
                    f.age = 0.0;
                    f.melt = 0.0;
                    f.p = self.rng.angle();
                }
                continue;
            }
            f.life -= dt;
            f.age += dt;
            f.y += (8.0 + f.z * 34.0) * (0.8 + snow_k * 0.4) * sc * dt;
            f.x += (wind * (0.4 + f.z) + (self.time * 0.7 + f.p).sin() * (6.0 + f.z * 10.0) * sc) * dt;
            if f.x > w + 30.0 {
                f.x -= w + 60.0;
            }
            if f.life <= 0.0 {
                f.melt = 0.6;
                if self.rng.next_f64() < 0.5 {
                    snow_drops.push((f.x, f.y, (2.0 + f.z * 2.0) * sc, 0.04 + f.z * 0.05));
                }
            }
        }
        for (dx, dy, dr, ds) in snow_drops {
            self.drop(dx, dy, dr, ds, false);
        }

        // Shallow fish wakes
        let mut wake_drops = Vec::new();
        for f in &sim.fish {
            if !f.awake {
                continue;
            }
            let s = f.effective_size() * sim.scale;
            let l = BODY_LENGTH * s;
            let bl = f.v / l;
            if f.depth < 0.22 && bl > 0.45 {
                let entry = self.wakes.entry(f.id.clone()).or_insert(0.0);
                *entry -= dt;
                if *entry <= 0.0 {
                    wake_drops.push((
                        f.x * w + f.angle.cos() * BODY_NOSE * s,
                        f.y * h + f.angle.sin() * BODY_NOSE * s,
                        3.2 * sc,
                        0.04 * (1.0 - f.depth / 0.22) * bl.min(2.0),
                    ));
                    *entry = 0.14;
                }
            }
        }
        for (dx, dy, dr, ds) in wake_drops {
            self.drop(dx, dy, dr, ds, false);
        }
    }

    fn body_light_for(&mut self, f: &Fish) -> BodyLight {
        let key = (f.seed, f.palette);
        self.body_lights
            .entry(key)
            .or_insert_with(|| {
                let girth = girth_of(f.seed);
                let pal = palette_by_index(f.palette);
                let mut widths = [0.0f32; BODY_SEGMENTS + 1];
                for (i, w_slot) in widths.iter_mut().enumerate() {
                    let x = BODY_NOSE - (i as f64) * BODY_LENGTH / (BODY_SEGMENTS as f64);
                    *w_slot = (half_width(x, girth, pal.shape) / BODY_HALF) as f32;
                }
                let metal = if pal.kind == FishKind::Ogon { 1.0 } else { 0.0 };
                let gloss = match pal.kind {
                    FishKind::Ogon => 0.28,
                    FishKind::Karasu => 0.14,
                    _ => 0.32,
                };
                BodyLight { widths, metal, gloss }
            })
            .clone()
    }

    fn lotus_stage(&self, stage_gen: usize) -> Option<(f64, f64)> {
        let t = self.time - self.bloom_start;
        if stage_gen == 0 {
            return Some((1.0, clamp(t / LOTUS_BLOOM, 0.0, 1.0)));
        }
        let start = (stage_gen as f64) * LOTUS_BLOOM + ((stage_gen - 1) as f64) * LOTUS_GROW;
        if t < start {
            return None;
        }
        Some((
            0.15 + 0.85 * smoothstep(0.0, 1.0, clamp((t - start) / LOTUS_GROW, 0.0, 1.0)),
            clamp((t - start - LOTUS_GROW) / LOTUS_BLOOM, 0.0, 1.0),
        ))
    }

    fn push_plant_sprite(
        frame: &mut SceneFrame,
        look: &LookEnv,
        scale: f64,
        sprite: &str,
        x: f64,
        y: f64,
        angle: f64,
        sx: f64,
        sy: f64,
        bend: f64,
        leaf: bool,
        off: f64,
        alpha: f64,
    ) {
        if alpha <= 0.01 {
            return;
        }
        frame.plants.push(PlantCmd {
            layer: Layer::PlantShadow,
            sprite: sprite.to_string(),
            x: (x + look.shadow_dir[0] as f64 * off) as f32,
            y: (y + look.shadow_dir[1] as f64 * off) as f32,
            angle: angle as f32,
            sx: sx as f32,
            sy: sy as f32,
            bend: bend as f32,
            leaf,
            unit: scale as f32,
            color: [0.0, 0.0, 0.0, ((if leaf { 0.36 } else { 0.22 }) * alpha) as f32],
            fog: [if leaf { 0.35 } else { 0.7 }, 0.0, 0.0, 0.0],
        });
        frame.plants.push(PlantCmd {
            layer: Layer::Plants,
            sprite: sprite.to_string(),
            x: x as f32,
            y: y as f32,
            angle: angle as f32,
            sx: sx as f32,
            sy: sy as f32,
            bend: bend as f32,
            leaf,
            unit: scale as f32,
            color: [1.0, 1.0, 1.0, alpha as f32],
            fog: [0.0; 4],
        });
    }

    pub fn draw(&mut self, settings: &PondSettings, sim: &PondSimulation) -> &SceneFrame {
        self.frame.clear();
        self.frame.drops.append(&mut self.pending_drops);

        let look = self.look;
        let w = self.w;
        let h = self.h;
        let sc = self.scale;

        // 1. Underwater creatures sorted deepest first
        enum UnderwaterItem {
            Fish(usize, f64),
            Turtle(usize, f64),
        }
        let mut items = Vec::with_capacity(sim.fish.len() + self.turtles.len());
        for (i, f) in sim.fish.iter().enumerate() {
            items.push(UnderwaterItem::Fish(i, f.depth));
        }
        if settings.turtles {
            for (i, t) in self.turtles.iter().enumerate() {
                items.push(UnderwaterItem::Turtle(i, t.depth + 0.02));
            }
        }
        items.sort_by(|a, b| {
            let da = match a {
                UnderwaterItem::Fish(_, d) | UnderwaterItem::Turtle(_, d) => *d,
            };
            let db = match b {
                UnderwaterItem::Fish(_, d) | UnderwaterItem::Turtle(_, d) => *d,
            };
            db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
        });

        for item in items {
            match item {
                UnderwaterItem::Fish(i, _) => {
                    let f = &sim.fish[i];
                    if f.spine.is_none() {
                        continue;
                    }
                    let s = f.effective_size() * sim.scale;
                    let pose = fish_pose(f, s);
                    let cx = f.x * w;
                    let cy = f.y * h;
                    let k = 1.0 - f.depth * 0.09;
                    let fog_a = (0.09 + f.depth * 0.42) as f32;
                    let fog = [look.water[0], look.water[1], look.water[2], fog_a];
                    let off = (6.0 + (1.0 - f.depth) * 30.0) * sc;
                    let dx = look.shadow_dir[0] as f64 * off;
                    let dy = look.shadow_dir[1] as f64 * off;
                    let sh = [0.0, 0.0, 0.0, (0.72 - (1.0 - f.depth) * 0.18) as f32];
                    let blur = [((1.0 - f.depth) * 1.1) as f32, 0.0, 0.0, 0.0];
                    let l = BODY_LENGTH * s;
                    let bl = f.v / l;
                    let pal = palette_by_index(f.palette);
                    let tint = if pal.kind == FishKind::Utsuri {
                        [1.0, 1.0, 1.0, 0.92]
                    } else {
                        self.fin_tints[f.palette.min(self.fin_tints.len() - 1)]
                    };
                    let motion = fish_motion_for(pal.shape);
                    let fin_name = if pal.kind == FishKind::Utsuri {
                        "finMoto"
                    } else {
                        match motion.fin_style {
                            FinStyle::Round => "finRound",
                            FinStyle::Long => "finLong",
                            FinStyle::Small => "finSmall",
                            FinStyle::Pointed => "finPointed",
                            FinStyle::Dragon => "finDragon",
                            FinStyle::Koi => "fin",
                        }
                    };
                    let girth = girth_of(f.seed);
                    for &(seg_i, pair, size_m) in &[(motion.pectoral, 0usize, 1.0f64), (motion.pelvic, 1usize, 0.58)] {
                        let px = pose[seg_i][0];
                        let py = pose[seg_i][1];
                        let nx = pose[seg_i][2];
                        let ny = pose[seg_i][3];
                        let heading = (-nx).atan2(ny);
                        let hw = half_width(
                            BODY_NOSE - (seg_i as f64) * BODY_LENGTH / (BODY_SEGMENTS as f64),
                            girth,
                            pal.shape,
                        ) * s
                            * 0.8;
                        for side in [1.0f64, -1.0] {
                            let spread = fish_fin_spread(f.thrust, f.turn, f.phase, side, pair, bl);
                            let ang = heading + side * (PI - spread);
                            let fx = cx + (px + nx * hw * side - cx) * k;
                            let fy = cy + (py + ny * hw * side - cy) * k;
                            let fs = s * k * 0.85 * size_m * motion.fin_scale;
                            self.frame.sprites.push(SpriteCmd {
                                layer: Layer::Under,
                                sprite: fin_name.to_string(),
                                x: fx as f32,
                                y: fy as f32,
                                angle: ang as f32,
                                sx: fs as f32,
                                sy: (side * fs) as f32,
                                color: tint,
                                fog,
                            });
                            if pair == 0 {
                                self.frame.sprites.push(SpriteCmd {
                                    layer: Layer::Shadow,
                                    sprite: fin_name.to_string(),
                                    x: (fx + dx) as f32,
                                    y: (fy + dy) as f32,
                                    angle: ang as f32,
                                    sx: fs as f32,
                                    sy: (side * fs) as f32,
                                    color: [0.0, 0.0, 0.0, sh[3] * 0.6],
                                    fog: blur,
                                });
                            }
                        }
                    }
                    let light = self.body_light_for(f);
                    self.frame.fish.push(FishCmd {
                        layer: Layer::Shadow,
                        cell: i,
                        pose,
                        s: s as f32,
                        cx: cx as f32,
                        cy: cy as f32,
                        k: k as f32,
                        color: sh,
                        fog: blur,
                        dx: dx as f32,
                        dy: dy as f32,
                        light: None,
                    });
                    self.frame.fish.push(FishCmd {
                        layer: Layer::Under,
                        cell: i,
                        pose,
                        s: s as f32,
                        cx: cx as f32,
                        cy: cy as f32,
                        k: k as f32,
                        color: [1.0, 1.0, 1.0, 1.0],
                        fog,
                        dx: 0.0,
                        dy: 0.0,
                        light: Some(light),
                    });
                }
                UnderwaterItem::Turtle(i, _) => {
                    let t = &self.turtles[i];
                    let v = t.variant;
                    let s = sc * t.size * (1.0 + (0.5 - t.depth) * 0.08);
                    let x = t.x * w;
                    let y = t.y * h;
                    let a = t.angle;
                    let c = a.cos();
                    let si = a.sin();
                    let fog_a = (0.06 + t.depth * 0.4) as f32;
                    let fog = [look.water[0], look.water[1], look.water[2], fog_a];
                    let off = (6.0 + (1.0 - t.depth) * 26.0) * sc;
                    let dx = look.shadow_dir[0] as f64 * off;
                    let dy = look.shadow_dir[1] as f64 * off;
                    let sh = [0.0, 0.0, 0.0, (0.7 - (1.0 - t.depth) * 0.18) as f32];
                    let blur = [((1.0 - t.depth) * 1.1) as f32, 0.0, 0.0, 0.0];
                    let swim = if t.rest > 0.0 || t.surfaced > 0.0 { 0.25 } else { 1.0 };
                    let st = t.stroke;
                    let mut emit_part = |name: &str, lx: f64, ly: f64, ang: f64, flip: bool| {
                        let px = x + (lx * c - ly * si) * s;
                        let py = y + (lx * si + ly * c) * s;
                        let key = format!("turtle{v}_{name}");
                        self.frame.sprites.push(SpriteCmd {
                            layer: Layer::Under,
                            sprite: key.clone(),
                            x: px as f32,
                            y: py as f32,
                            angle: (a + ang) as f32,
                            sx: s as f32,
                            sy: (if flip { -s } else { s }) as f32,
                            color: [1.0; 4],
                            fog,
                        });
                        self.frame.sprites.push(SpriteCmd {
                            layer: Layer::Shadow,
                            sprite: key,
                            x: (px + dx) as f32,
                            y: (py + dy) as f32,
                            angle: (a + ang) as f32,
                            sx: s as f32,
                            sy: (if flip { -s } else { s }) as f32,
                            color: sh,
                            fog: blur,
                        });
                    };
                    for side in [1.0f64, -1.0] {
                        let ph = if side > 0.0 { 0.0 } else { PI };
                        emit_part(
                            "back",
                            -12.0,
                            side * turtle_shell_half_width(-12.0, v) * 0.78,
                            side * (2.3 + (st + ph + PI).sin() * 0.32 * swim),
                            side < 0.0,
                        );
                        emit_part(
                            "front",
                            11.0,
                            side * turtle_shell_half_width(11.0, v) * 0.8,
                            side * (0.5 + (0.5 - 0.5 * (st + ph).cos()) * 0.8 * swim),
                            side < 0.0,
                        );
                    }
                    emit_part("tail", -20.5, 0.0, PI + (st * 0.5).sin() * 0.25, false);
                    emit_part("head", 15.5 + 2.9 * t.neck, 0.0, t.look, false);
                    emit_part("shell", 0.0, 0.0, 0.0, false);
                }
            }
        }

        // 2. Floaters (emergent rocks, flowers, pads from bed painting)
        let t = self.time;
        let gust = 0.8 + look.wave as f64 * 0.45;
        for fl in &mut self.floaters {
            let f = fl.def;
            let gr = match f.kind {
                'f' | 'b' => 1.1,
                'l' => 1.02,
                _ => 1.0,
            };
            if f.kind == 'r' {
                self.frame.floaters.push(FloaterCmd {
                    ix: f.x as f32,
                    iy: f.y as f32,
                    irx: f.rx as f32,
                    iry: f.ry as f32,
                    rot: f.rot as f32,
                    angle: 0.0,
                    dx: 0.0,
                    dy: 0.0,
                    push: 0.0,
                    snow_k: fl.snow as f32,
                    wet_kind: 0.0,
                    pool: 0.0,
                    seed: fl.seed as f32,
                });
                continue;
            }
            let big = f.kind == 'l' && f.rx > 30.0;
            let petal = f.kind == 'f' && f.rx <= 25.0;
            let turn = if big {
                0.032
            } else if f.kind == 'b' {
                0.13
            } else if f.kind == 'f' && !petal {
                0.085
            } else {
                0.075
            };
            let mv = (if big { 1.6 } else if f.kind == 'b' { 3.2 } else { 2.4 }) * sc * gust;
            let angle = (turn * (t * 0.33 * fl.sp + fl.p[0]).sin()
                + turn * 0.4 * (t * 0.91 * fl.sp + fl.p[1]).sin())
                * gust;
            fl.dx = mv * (t * 0.29 * fl.sp + fl.p[2]).sin() + fl.ox * sc;
            fl.dy = mv * (t * 0.23 * fl.sp + fl.p[3]).cos() + fl.oy * sc;
            self.frame.floaters.push(FloaterCmd {
                ix: f.x as f32,
                iy: f.y as f32,
                irx: (f.rx * gr) as f32,
                iry: (f.ry * gr) as f32,
                rot: f.rot as f32,
                angle: (angle + fl.ja) as f32,
                dx: fl.dx as f32,
                dy: fl.dy as f32,
                push: ((if big { 1.8 } else if petal { 3.5 } else { 2.6 }) * sc) as f32,
                snow_k: ((if big { 1.0 } else if f.kind == 'l' { 0.6 } else { 0.32 }) * fl.snow) as f32,
                wet_kind: if f.kind == 'l' { 1.0 } else { 0.45 },
                pool: if big { 1.0 } else { 0.0 },
                seed: fl.seed as f32,
            });
        }

        // 3. Drifting flowers & leaves
        for p in &self.drifters {
            if !p.visible {
                continue;
            }
            let a = (p.a + self.drift_basis.angle) as f32;
            let off = 2.0 * sc;
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::PlantShadow,
                sprite: p.def.sprite.clone(),
                x: (p.x + look.shadow_dir[0] as f64 * off) as f32,
                y: (p.y + look.shadow_dir[1] as f64 * off) as f32,
                angle: a,
                sx: p.s as f32,
                sy: p.s as f32,
                color: [0.0, 0.0, 0.0, 0.24],
                fog: [0.0; 4],
            });
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Plants,
                sprite: p.def.sprite.clone(),
                x: p.x as f32,
                y: p.y as f32,
                angle: a,
                sx: p.s as f32,
                sy: p.s as f32,
                color: [1.0; 4],
                fog: [0.0; 4],
            });
        }

        // 4. Lotus patch & summer relay buds
        let calm_mul = if self.calm { 0.3 } else { 1.0 };
        let plant_wind = (0.75 + look.wave as f64 * 0.8 + look.rain_k as f64 * 0.45) * calm_mul;
        for p in self.lotus_plants.iter().chain(self.lotus_buds.iter()) {
            let g_wave = (t * 0.88 - p.x * 0.002 + p.phase * 0.12).sin() + 0.32 * (t * 1.71 + p.phase).sin();
            let bob = (t * 1.3 + p.phase).sin() + 0.28 * (t * 2.1 + p.phase * 0.7).sin();
            let px = p.x + ((if p.leaf { 2.8 } else { 0.7 }) * g_wave * plant_wind + p.ox) * sc;
            let py = p.y + p.root_offset + ((if p.leaf { 1.6 } else { 0.5 }) * bob * calm_mul + p.oy) * sc;
            let ang = p.angle + (if p.leaf { 0.043 } else { 0.07 }) * g_wave * plant_wind + p.ja;
            let sy = p.s * (1.0 + (if p.leaf { 0.018 } else { 0.008 }) * bob * calm_mul);
            let bend = ((if p.leaf { 1.7 } else { 3.8 }) * g_wave * plant_wind + p.bend) * sc;
            let off = (if p.leaf { 2.0 } else { 6.0 }) * sc;
            if p.sprite == "lotusBud" {
                if let Some((grow_k, open)) = self.lotus_stage(p.stage_gen) {
                    let bud_a = 1.0 - smoothstep(0.15, 0.6, open);
                    if open > 0.0 {
                        let k = (0.35 + 0.65 * smoothstep(0.0, 1.0, open)) * grow_k;
                        Self::push_plant_sprite(
                            &mut self.frame,
                            &look,
                            sc,
                            "lotusFlower",
                            px,
                            py,
                            ang,
                            p.s * k,
                            sy * k,
                            bend,
                            p.leaf,
                            off,
                            1.0,
                        );
                    }
                    if bud_a > 0.01 {
                        Self::push_plant_sprite(
                            &mut self.frame,
                            &look,
                            sc,
                            "lotusBud",
                            px,
                            py,
                            ang,
                            p.s * grow_k,
                            sy * grow_k,
                            bend,
                            p.leaf,
                            off,
                            bud_a,
                        );
                    }
                }
                continue;
            }
            Self::push_plant_sprite(&mut self.frame, &look, sc, p.sprite, px, py, ang, p.s, sy, bend, p.leaf, off, 1.0);
            if p.leaf && p.pool > 0.02 {
                let lw = p.s * (0.5 + 0.16 * p.pool);
                self.frame.sprites.push(SpriteCmd {
                    layer: Layer::Plants,
                    sprite: "leafWater".into(),
                    x: px as f32,
                    y: (py - 1.2 * sc) as f32,
                    angle: ang as f32,
                    sx: lw as f32,
                    sy: (lw * 0.75) as f32,
                    color: [1.0, 1.0, 1.0, (0.32 + 0.55 * p.pool) as f32],
                    fog: [0.0; 4],
                });
            }
        }

        // 5. Petals & food
        let lit = [
            look.bright * look.tint[0],
            look.bright * look.tint[1],
            look.bright * look.tint[2],
        ];
        for p in &self.petals {
            let fade = (p.age / 3.0).min((p.life - p.age) / 4.0).min(1.0) as f32;
            let s = (sc * p.s) as f32;
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Shadow,
                sprite: "petal".into(),
                x: (p.x + look.shadow_dir[0] as f64 * 14.0 * sc) as f32,
                y: (p.y + look.shadow_dir[1] as f64 * 14.0 * sc) as f32,
                angle: p.a as f32,
                sx: s,
                sy: s,
                color: [0.0, 0.0, 0.0, 0.35 * fade],
                fog: [0.0; 4],
            });
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Surface,
                sprite: "petal".into(),
                x: p.x as f32,
                y: p.y as f32,
                angle: p.a as f32,
                sx: s,
                sy: s,
                color: [lit[0], lit[1], lit[2], fade],
                fog: [0.0; 4],
            });
        }
        for p in &sim.food {
            let fade = (p.life / 2.0).min(1.0) as f32;
            if p.flower {
                if let Some(ref sp) = p.sprite {
                    let s = p.scale as f32;
                    let off = 2.0 * sc;
                    self.frame.sprites.push(SpriteCmd {
                        layer: Layer::PlantShadow,
                        sprite: sp.clone(),
                        x: (p.x + look.shadow_dir[0] as f64 * off) as f32,
                        y: (p.y + look.shadow_dir[1] as f64 * off) as f32,
                        angle: p.drift as f32,
                        sx: s,
                        sy: s,
                        color: [0.0, 0.0, 0.0, 0.24 * fade],
                        fog: [0.0; 4],
                    });
                    self.frame.sprites.push(SpriteCmd {
                        layer: Layer::Surface,
                        sprite: sp.clone(),
                        x: p.x as f32,
                        y: p.y as f32,
                        angle: p.drift as f32,
                        sx: s,
                        sy: s,
                        color: [lit[0], lit[1], lit[2], fade],
                        fog: [0.0; 4],
                    });
                    continue;
                }
            }
            let pop = 1.0 + (0.25 - p.age).max(0.0) * 1.6;
            let s = (sc * 0.72 * pop * (1.0 + (t * 2.0 + p.drift).sin() * 0.04)) as f32;
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Shadow,
                sprite: "dot".into(),
                x: (p.x + look.shadow_dir[0] as f64 * 9.0 * sc) as f32,
                y: (p.y + look.shadow_dir[1] as f64 * 9.0 * sc) as f32,
                angle: 0.0,
                sx: s * 0.45,
                sy: s * 0.45,
                color: [0.0, 0.0, 0.0, 0.5 * fade],
                fog: [0.0; 4],
            });
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Surface,
                sprite: "pellet".into(),
                x: p.x as f32,
                y: p.y as f32,
                angle: p.drift as f32,
                sx: s,
                sy: s,
                color: [lit[0], lit[1], lit[2], fade],
                fog: [0.0; 4],
            });
        }

        // 6. Lanterns & moonlight sparkles
        for l in &self.lanterns {
            let fade = (l.age / 1.2).min((l.life - l.age) / 4.0).min(1.0) as f32;
            if fade <= 0.01 {
                continue;
            }
            let bob = (t * 1.5 + l.phase).sin() * 0.9 * sc;
            let s = (l.s * (1.0 + 0.02 * (t * 1.1 + l.phase).sin())) as f32;
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Surface,
                sprite: "dot".into(),
                x: l.x as f32,
                y: (l.y + bob) as f32,
                angle: 0.0,
                sx: 13.0 * s,
                sy: 10.0 * s,
                color: [0.92, 0.6, 0.32, fade * 0.55],
                fog: [0.0; 4],
            });
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Surface,
                sprite: "lantern".into(),
                x: l.x as f32,
                y: (l.y + bob) as f32,
                angle: l.a as f32,
                sx: s,
                sy: s,
                color: [1.18, 1.08, 1.0, fade],
                fog: [0.0; 4],
            });
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Glow,
                sprite: "dot".into(),
                x: l.x as f32,
                y: (l.y + bob) as f32,
                angle: 0.0,
                sx: 5.0 * s,
                sy: 5.0 * s,
                color: [1.0, 0.62, 0.3, fade * 0.2],
                fog: [0.0; 4],
            });
        }
        for p in &self.sparkles {
            let fade = 1.0 - p.age / p.life;
            let tw = 0.45 + 0.55 * (p.age * p.fq + p.ph).sin();
            let a = (fade * tw).max(0.0) as f32 * look.moon;
            if a < 0.02 {
                continue;
            }
            let x = (p.cx + p.a.cos() * p.r) as f32;
            let y = (p.cy + p.a.sin() * p.r) as f32;
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Glow,
                sprite: "dot".into(),
                x,
                y,
                angle: 0.0,
                sx: p.s as f32,
                sy: p.s as f32,
                color: [0.6, 0.74, 1.0, a * 0.85],
                fog: [0.0; 4],
            });
        }

        // 7. Crabs
        for c in &self.crabs {
            if c.state == 0 || c.alpha <= 0.0 {
                continue;
            }
            let v = c.variant;
            let s = sc * 1.05 * c.size;
            let a = c.heading;
            let ca = a.cos();
            let sa = a.sin();
            let al = c.alpha as f32;
            let clit = [lit[0] * al, lit[1] * al, lit[2] * al, al];
            let sh = [0.0, 0.0, 0.0, 0.34 * al];
            let od = 3.4 * sc;
            let moving = c.speed > 2.0 * sc;
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Surface,
                sprite: format!("crab{v}_body"),
                x: (c.x + look.shadow_dir[0] as f64 * od) as f32,
                y: (c.y + look.shadow_dir[1] as f64 * od) as f32,
                angle: a as f32,
                sx: (s * 1.08) as f32,
                sy: (s * 1.08) as f32,
                color: sh,
                fog: [0.0; 4],
            });
            for side in [1.0f64, -1.0] {
                for leg_i in 0..4 {
                    let lx = 1.9 - leg_i as f64 * 1.35;
                    let ly = side * 3.6;
                    let px = c.x + (lx * ca - ly * sa) * s;
                    let py = c.y + (lx * sa + ly * ca) * s;
                    let swing = if moving {
                        (c.walk + ((leg_i % 2) as f64) * PI + if side > 0.0 { 0.0 } else { FRAC_PI_2 }).sin() * 0.32
                    } else {
                        (sc + leg_i as f64).sin() * 0.03
                    };
                    let ang = a + side * (FRAC_PI_2 + (leg_i as f64 - 1.3) * 0.36 + swing);
                    self.frame.sprites.push(SpriteCmd {
                        layer: Layer::Surface,
                        sprite: format!("crab{v}_leg"),
                        x: (px + look.shadow_dir[0] as f64 * od * 0.6) as f32,
                        y: (py + look.shadow_dir[1] as f64 * od * 0.6) as f32,
                        angle: ang as f32,
                        sx: s as f32,
                        sy: (side * s) as f32,
                        color: [0.0, 0.0, 0.0, 0.22 * al],
                        fog: [0.0; 4],
                    });
                    self.frame.sprites.push(SpriteCmd {
                        layer: Layer::Surface,
                        sprite: format!("crab{v}_leg"),
                        x: px as f32,
                        y: py as f32,
                        angle: ang as f32,
                        sx: s as f32,
                        sy: (side * s) as f32,
                        color: clit,
                        fog: [0.0; 4],
                    });
                }
                let lx = 4.4;
                let ly = side * 2.5;
                let px = c.x + (lx * ca - ly * sa) * s;
                let py = c.y + (lx * sa + ly * ca) * s;
                let raise = if side > 0.0 && c.wave_t > 0.0 {
                    ((1.2 - c.wave_t) * 9.0).sin() * 0.5 * (c.wave_t * 3.0).min(1.0)
                } else {
                    0.0
                };
                self.frame.sprites.push(SpriteCmd {
                    layer: Layer::Surface,
                    sprite: format!("crab{v}_claw"),
                    x: px as f32,
                    y: py as f32,
                    angle: (a + side * (0.55 + raise)) as f32,
                    sx: (s * (1.0 + raise.abs() * 0.15)) as f32,
                    sy: (side * s) as f32,
                    color: clit,
                    fog: [0.0; 4],
                });
            }
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Surface,
                sprite: format!("crab{v}_body"),
                x: c.x as f32,
                y: c.y as f32,
                angle: a as f32,
                sx: s as f32,
                sy: s as f32,
                color: clit,
                fog: [0.0; 4],
            });
        }

        // 8. Firefly lure, butterflies, dragonflies, fireflies
        for l in &self.lures {
            let tt = clamp(l.age / l.life, 0.0, 1.0);
            let g = ((l.age / 0.7).min(1.0) * (1.0 - tt) * (1.0 - tt * 0.35)) as f32;
            if g <= 0.01 {
                continue;
            }
            let s = ((5.0 + 4.0 * g as f64) * sc) as f32;
            if sim.is_water_readonly(l.x, l.y, 4.0) {
                self.frame.sprites.push(SpriteCmd {
                    layer: Layer::Surface,
                    sprite: "dot".into(),
                    x: l.x as f32,
                    y: l.y as f32,
                    angle: 0.0,
                    sx: 6.0 * s,
                    sy: 5.0 * s,
                    color: [1.0, 0.78, 0.42, 0.22 * g],
                    fog: [0.0; 4],
                });
            }
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Glow,
                sprite: "dot".into(),
                x: l.x as f32,
                y: l.y as f32,
                angle: 0.0,
                sx: s,
                sy: s,
                color: [1.0, 0.8, 0.45, 0.45 * g],
                fog: [0.0; 4],
            });
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Glow,
                sprite: "dot".into(),
                x: l.x as f32,
                y: l.y as f32,
                angle: 0.0,
                sx: 0.9,
                sy: 0.9,
                color: [1.0, 0.92, 0.68, 0.85 * g],
                fog: [0.0; 4],
            });
        }

        let bf_active: &[usize] = match self.season {
            Season::Spring => &[0, 1],
            Season::Summer => &[0, 1, 2],
            Season::Autumn => &[1],
            Season::Winter => &[],
        };
        if self.butterfly_weather(settings) {
            for &si in bf_active {
                let b = &self.butterflies[si];
                let s = sc * 0.55 * (0.9 + b.alt * 0.35);
                let a = (b.heading + FRAC_PI_2) as f32;
                let k = clamp(b.flap, -0.3, 1.5).cos();
                let shade = (0.82 + 0.18 * k) as f32;
                let col = [shade, shade, shade, 1.0];
                let bob = if b.resting { 0.0 } else { b.phase.sin() * 1.2 };
                let off = (3.0 + b.alt * 70.0) * sc;
                let dx = look.shadow_dir[0] as f64 * off;
                let dy = look.shadow_dir[1] as f64 * off + bob;
                let sa = [0.0, 0.0, 0.0, ((0.28 - b.alt * 0.12) * look.shadow as f64 * 2.0) as f32];
                for side in [1.0f64, -1.0] {
                    self.frame.sprites.push(SpriteCmd {
                        layer: Layer::AirShadow,
                        sprite: format!("bf{}_wing", b.species),
                        x: (b.x + dx) as f32,
                        y: (b.y + dy) as f32,
                        angle: a,
                        sx: (side * s * k.max(0.08)) as f32,
                        sy: s as f32,
                        color: sa,
                        fog: [0.0; 4],
                    });
                    self.frame.sprites.push(SpriteCmd {
                        layer: Layer::Air,
                        sprite: format!("bf{}_wing", b.species),
                        x: b.x as f32,
                        y: (b.y + bob) as f32,
                        angle: a,
                        sx: (side * s * k.max(0.06)) as f32,
                        sy: s as f32,
                        color: col,
                        fog: [0.0; 4],
                    });
                }
                self.frame.sprites.push(SpriteCmd {
                    layer: Layer::AirShadow,
                    sprite: format!("bf{}_body", b.species),
                    x: (b.x + dx) as f32,
                    y: (b.y + dy) as f32,
                    angle: a,
                    sx: (s * 0.9) as f32,
                    sy: (s * 0.9) as f32,
                    color: sa,
                    fog: [0.0; 4],
                });
                self.frame.sprites.push(SpriteCmd {
                    layer: Layer::Air,
                    sprite: format!("bf{}_body", b.species),
                    x: b.x as f32,
                    y: (b.y + bob) as f32,
                    angle: a,
                    sx: (s * 0.9) as f32,
                    sy: (s * 0.9) as f32,
                    color: [1.0; 4],
                    fog: [0.0; 4],
                });
            }
        }

        let df_active: &[usize] = match self.season {
            Season::Spring | Season::Autumn => &[0],
            Season::Summer => &[0, 1],
            Season::Winter => &[],
        };
        if self.dragonfly_weather(settings) {
            for &si in df_active {
                let d = &self.dragonflies[si];
                let s = sc * 0.7 * (0.9 + d.alt * 0.3);
                let ca = d.heading.cos();
                let sa_sin = d.heading.sin();
                let off = (3.0 + d.alt * 60.0) * sc;
                let dx = look.shadow_dir[0] as f64 * off;
                let dy = look.shadow_dir[1] as f64 * off;
                let sh = [0.0, 0.0, 0.0, ((0.3 - d.alt * 0.12) * look.shadow as f64 * 2.0) as f32];
                let resting = d.state == 1;
                for &(fwd, sweep) in &[(1.2f64, -0.16f64), (-0.6, 0.2)] {
                    for side in [1.0f64, -1.0] {
                        let x = d.x + ca * fwd * s;
                        let y = d.y + sa_sin * fwd * s;
                        let ang = d.heading + side * (FRAC_PI_2 + sweep);
                        self.frame.sprites.push(SpriteCmd {
                            layer: Layer::AirShadow,
                            sprite: format!("df{}_wing", d.species),
                            x: (x + dx) as f32,
                            y: (y + dy) as f32,
                            angle: ang as f32,
                            sx: s as f32,
                            sy: (side * s) as f32,
                            color: sh,
                            fog: [0.0; 4],
                        });
                        if resting {
                            self.frame.sprites.push(SpriteCmd {
                                layer: Layer::Air,
                                sprite: format!("df{}_wing", d.species),
                                x: x as f32,
                                y: y as f32,
                                angle: ang as f32,
                                sx: s as f32,
                                sy: (side * s) as f32,
                                color: [1.0, 1.0, 1.0, 0.95],
                                fog: [0.0; 4],
                            });
                        } else {
                            for k in [-1.0f64, 1.0] {
                                self.frame.sprites.push(SpriteCmd {
                                    layer: Layer::Air,
                                    sprite: format!("df{}_wing", d.species),
                                    x: x as f32,
                                    y: y as f32,
                                    angle: (ang + side * k * 0.18) as f32,
                                    sx: (s * (0.8 + 0.2 * (d.flap * 60.0 + k).sin())) as f32,
                                    sy: (side * s) as f32,
                                    color: [1.0, 1.0, 1.0, 0.45],
                                    fog: [0.0; 4],
                                });
                            }
                        }
                    }
                }
                self.frame.sprites.push(SpriteCmd {
                    layer: Layer::AirShadow,
                    sprite: format!("df{}_body", d.species),
                    x: (d.x + dx) as f32,
                    y: (d.y + dy) as f32,
                    angle: (d.heading + FRAC_PI_2) as f32,
                    sx: s as f32,
                    sy: s as f32,
                    color: sh,
                    fog: [0.0; 4],
                });
                self.frame.sprites.push(SpriteCmd {
                    layer: Layer::Air,
                    sprite: format!("df{}_body", d.species),
                    x: d.x as f32,
                    y: d.y as f32,
                    angle: (d.heading + FRAC_PI_2) as f32,
                    sx: s as f32,
                    sy: s as f32,
                    color: [1.0; 4],
                    fog: [0.0; 4],
                });
            }
        }

        if self.firefly_weather(settings) {
            for f in &self.flies {
                let glow = (f.p * 1.3 * f.s).sin().max(0.0).powi(3) as f32;
                self.frame.sprites.push(SpriteCmd {
                    layer: Layer::Glow,
                    sprite: "dot".into(),
                    x: f.x as f32,
                    y: f.y as f32,
                    angle: 0.0,
                    sx: (0.9 * f.s) as f32,
                    sy: (0.9 * f.s) as f32,
                    color: [0.75 * glow, glow, 0.45 * glow, 1.0],
                    fog: [0.0; 4],
                });
                self.frame.sprites.push(SpriteCmd {
                    layer: Layer::Glow,
                    sprite: "dot".into(),
                    x: f.x as f32,
                    y: f.y as f32,
                    angle: 0.0,
                    sx: 0.25,
                    sy: 0.25,
                    color: [0.9 * glow, glow, 0.7 * glow, 1.0],
                    fog: [0.0; 4],
                });
            }
        }

        // 9. Rain, splashes, motes, snow
        let rk = self.rain_k;
        for d in &self.rain {
            let a = ((0.07 + 0.2 * d.z) * (0.75 + 0.5 * rk)) as f32;
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Air,
                sprite: "streak".into(),
                x: d.x as f32,
                y: d.y as f32,
                angle: (-d.lean.atan()) as f32,
                sx: (0.7 + 0.7 * d.z) as f32,
                sy: (d.l * (0.4 + 0.25 * rk) * sc) as f32,
                color: [0.9 * a, 0.95 * a, a, a],
                fog: [0.0; 4],
            });
        }
        for p in &self.splashes {
            let tt = p.age / p.life;
            if p.rain {
                let r = (p.s * (0.2 + 0.8 * tt.sqrt())) as f32;
                let a = ((1.0 - tt).powf(1.3) * 0.6) as f32;
                self.frame.sprites.push(SpriteCmd {
                    layer: Layer::Surface,
                    sprite: "ring".into(),
                    x: p.x as f32,
                    y: (p.y + 0.8 * sc) as f32,
                    angle: 0.0,
                    sx: r,
                    sy: r * 0.86,
                    color: [0.08, 0.16, 0.18, a * 0.3],
                    fog: [0.0; 4],
                });
                self.frame.sprites.push(SpriteCmd {
                    layer: Layer::Surface,
                    sprite: "ring".into(),
                    x: p.x as f32,
                    y: p.y as f32,
                    angle: 0.0,
                    sx: r,
                    sy: r * 0.86,
                    color: [0.76, 0.88, 0.93, a],
                    fog: [0.0; 4],
                });
            } else if p.ring {
                let r = (p.s * (0.25 + 0.75 * tt.sqrt())) as f32;
                let a = ((1.0 - tt).powf(1.6) * if p.leaf { 0.75 } else { 0.45 }) as f32;
                self.frame.sprites.push(SpriteCmd {
                    layer: Layer::Surface,
                    sprite: "ring".into(),
                    x: p.x as f32,
                    y: p.y as f32,
                    angle: 0.0,
                    sx: r,
                    sy: r * 0.9,
                    color: [lit[0] * a, lit[1] * a, lit[2] * a, a],
                    fog: [0.0; 4],
                });
            } else {
                let a = ((1.0 - tt) * 0.8) as f32;
                let r = (p.s * 0.16 * (1.0 - tt * 0.4)) as f32;
                self.frame.sprites.push(SpriteCmd {
                    layer: Layer::Air,
                    sprite: "dot".into(),
                    x: p.x as f32,
                    y: p.y as f32,
                    angle: 0.0,
                    sx: r,
                    sy: r,
                    color: [a, a, a, a],
                    fog: [0.0; 4],
                });
            }
        }
        for p in &self.motes {
            let a = (((p.life - p.age) * 4.0).min(1.0) * if p.snow { 0.95 } else { 0.58 }) as f32;
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Air,
                sprite: "dot".into(),
                x: p.x as f32,
                y: p.y as f32,
                angle: 0.0,
                sx: p.s as f32,
                sy: p.s as f32,
                color: [1.0, 1.0, 1.0, a],
                fog: [0.0; 4],
            });
        }
        for f in &self.snow {
            let m = if f.melt > 0.0 { f.melt / 0.6 } else { 1.0 };
            let s = ((0.28 + f.z * 1.25) * sc * if f.melt > 0.0 { 0.4 + 0.6 * m } else { 1.0 }) as f32;
            let a = ((f.age * 2.0).min(1.0) * m * (0.55 + 0.4 * f.z)) as f32;
            let near = f.z > 0.82;
            if f.z > 0.4 {
                self.frame.sprites.push(SpriteCmd {
                    layer: Layer::AirShadow,
                    sprite: "flake".into(),
                    x: (f.x + (4.0 + 18.0 * f.z) * sc) as f32,
                    y: (f.y + (4.0 + 18.0 * f.z) * sc) as f32,
                    angle: 0.0,
                    sx: s,
                    sy: s,
                    color: [0.0, 0.0, 0.0, 0.16 * a],
                    fog: [0.0; 4],
                });
            }
            self.frame.sprites.push(SpriteCmd {
                layer: Layer::Air,
                sprite: if near { "dot".into() } else { "flake".into() },
                x: f.x as f32,
                y: f.y as f32,
                angle: 0.0,
                sx: if near { s * 1.5 } else { s },
                sy: if near { s * 1.5 } else { s },
                color: [1.0, 1.0, 1.0, if near { a * 0.7 } else { a }],
                fog: [0.0; 4],
            });
        }

        &self.frame
    }
}

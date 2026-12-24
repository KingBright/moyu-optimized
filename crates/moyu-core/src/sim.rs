use crate::maps::PondHabitat;
use crate::species::{
    BODY_HALF, BODY_LENGTH, BODY_NOSE, BODY_SEGMENTS, BODY_TAIL, INITIAL_PALETTE_COUNT,
    KOI_SIZE_MAX, LcgRng, Temper, clamp, fish_motion_for, palette_by_index, wrap_angle,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

const SLIDE_FRACTIONS: [f64; 3] = [1.0, 0.5, 0.25];

const DEFAULT_FISH_NAMES: [&str; 24] = [
    "锦时", "小满", "丹朱", "听雨", "白露", "金盏", "青禾", "望舒", "知秋", "浮玉", "映月", "点绛",
    "云游", "春水", "琥珀", "松墨", "桃夭", "长安", "涟漪", "拾光", "朝露", "小暑", "如意", "团团",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaintMark {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub color: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KoiAgeStage {
    Young,
    Adult,
    Old,
}

impl KoiAgeStage {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Young => "幼鱼 · 刚来不久，还在熟悉水草",
            Self::Adult => "成鱼 · 正是自在的时候",
            Self::Old => "老鱼 · 陪你很久了，游得比从前慢一点",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct KoiAge {
    pub days: u64,
    pub stage: KoiAgeStage,
}

pub fn koi_age(born_ms: Option<i64>, now_ms: i64) -> Option<KoiAge> {
    let born = born_ms?;
    let days_f = ((now_ms - born).max(0) as f64) / 86_400_000.0;
    let stage = if days_f < 7.0 {
        KoiAgeStage::Young
    } else if days_f < 90.0 {
        KoiAgeStage::Adult
    } else {
        KoiAgeStage::Old
    };
    Some(KoiAge {
        days: days_f.ceil().max(1.0) as u64,
        stage,
    })
}

#[derive(Debug, Clone)]
pub struct Fish {
    // Persisted fields
    pub id: String,
    pub name: String,
    pub palette: usize,
    pub temper: Temper,
    pub size: f64,
    pub base_size: f64,
    pub growth_base: u64,
    pub born: Option<i64>,
    pub last_meal: Option<i64>,
    pub friend: Option<String>,
    pub seed: u32,
    pub eaten: u64,
    pub marks: Vec<PaintMark>,

    // Runtime fields
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub phase: f64,
    pub speed: f64,
    pub v: f64,
    pub turn: f64,
    pub thrust: f64,
    pub amp: f64,
    pub beating: bool,
    pub idle: f64,
    pub depth: f64,
    pub depth_goal: f64,
    pub goal: Option<[f64; 2]>,
    pub goal_time: f64,
    pub rest: f64,
    pub flee: f64,
    pub flee_angle: f64,
    pub cruise: f64,
    pub react: f64,
    pub appetite: f64,
    pub scatter: f64,
    pub company: f64,
    pub food_cooldown: f64,
    pub bank_hold: f64,
    pub bank_side: f64,
    pub awake: bool,
    pub spine: Option<[[f64; 2]; BODY_SEGMENTS + 1]>,
    pub spine_seg: f64,
    pub spine_x: f64,
    pub spine_y: f64,
    pub sprite_ready: bool,
    pub sprite_cell: Option<usize>,
}

impl Fish {
    pub fn create(index: usize, rng: &mut LcgRng, now_ms: i64) -> Self {
        let size = (0.62 + rng.next_f64() * 0.4).min(KOI_SIZE_MAX);
        let seed = (rng.next_f64() * 100000.0).floor() as u32;
        Self {
            id: format!("koi-{now_ms}-{index}"),
            name: DEFAULT_FISH_NAMES[index % DEFAULT_FISH_NAMES.len()].to_string(),
            palette: index % INITIAL_PALETTE_COUNT,
            temper: Temper::from_index(index),
            size,
            base_size: size,
            growth_base: 0,
            born: Some(now_ms),
            last_meal: None,
            friend: None,
            seed,
            eaten: 0,
            marks: Vec::new(),
            x: 0.17 + rng.next_f64() * 0.66,
            y: 0.18 + rng.next_f64() * 0.62,
            angle: rng.angle(),
            phase: rng.next_f64() * 10.0,
            speed: 0.85 + rng.next_f64() * 0.3,
            v: 0.0,
            turn: 0.0,
            thrust: 0.0,
            amp: 0.25,
            beating: false,
            idle: 0.0,
            depth: 0.5,
            depth_goal: 0.5,
            goal: None,
            goal_time: 0.0,
            rest: 0.0,
            flee: 0.0,
            flee_angle: 0.0,
            cruise: 0.4,
            react: 0.5,
            appetite: 0.8,
            scatter: 1.0,
            company: 0.0,
            food_cooldown: 0.0,
            bank_hold: 0.0,
            bank_side: 0.0,
            awake: false,
            spine: None,
            spine_seg: 0.0,
            spine_x: f64::NAN,
            spine_y: f64::NAN,
            sprite_ready: false,
            sprite_cell: None,
        }
    }

    pub fn effective_size(&self) -> f64 {
        self.size * palette_by_index(self.palette).scale
    }

    pub fn wake(&mut self, rng: &mut LcgRng, now_ms: i64) {
        if self.awake {
            return;
        }
        self.awake = true;
        self.v = 0.0;
        self.turn = 0.0;
        self.thrust = 0.0;
        self.amp = 0.25;
        self.beating = false;
        self.idle = 0.0;
        self.depth = 0.25 + rng.next_f64() * 0.55;
        self.depth_goal = self.depth;
        self.goal = None;
        self.goal_time = 0.0;
        self.rest = 0.0;
        self.flee = 0.0;
        self.flee_angle = 0.0;
        let pal = palette_by_index(self.palette);
        self.cruise = (0.3 + rng.next_f64() * 0.22) * clamp(self.speed, 0.5, 1.5) * pal.pace;
        if let Some(age) = koi_age(self.born, now_ms) {
            if age.stage == KoiAgeStage::Old {
                self.cruise *= 0.92;
            }
        }
        let traits = self.temper.traits();
        self.react = clamp(0.15 + rng.next_f64() * 0.9 + (traits.react - 0.5) * 0.35, 0.08, 1.25);
        self.appetite = clamp(
            0.55 + rng.next_f64() * 0.45 + (traits.appetite - 0.8) * 0.3,
            0.45,
            1.05,
        );
        self.scatter = traits.scatter;
        self.company = traits.company;
        self.spine = None;
        self.spine_seg = 0.0;
    }

    pub fn restore_build(&mut self) {
        self.size = self.base_size;
        self.growth_base = self.eaten;
    }

    pub fn marks_hash(&self) -> i32 {
        let mut h: i32 = self.marks.len() as i32;
        for m in &self.marks {
            let color_val = u32::from_str_radix(m.color.trim_start_matches('#'), 16).unwrap_or(0) as i32;
            h = h
                .wrapping_mul(31)
                .wrapping_add(((m.x * 10.0).round() as i32).wrapping_mul(7))
                .wrapping_add(((m.y * 10.0).round() as i32).wrapping_mul(13))
                .wrapping_add((m.r as i32).wrapping_mul(17))
                .wrapping_add(color_val);
        }
        h
    }
}

pub fn update_spine(f: &mut Fish, s: f64, w: f64, h: f64) {
    let motion = fish_motion_for(palette_by_index(f.palette).shape);
    let rigid = motion.rigid;
    let n = BODY_SEGMENTS;
    let seg = BODY_LENGTH / (n as f64) * s;
    let x = f.x * w;
    let y = f.y * h;
    let c = f.angle.cos();
    let si = f.angle.sin();
    let nx = x + c * BODY_NOSE * s;
    let ny = y + si * BODY_NOSE * s;

    let relocated = f.spine_x.is_finite()
        && f.spine_y.is_finite()
        && (x - f.spine_x).hypot(y - f.spine_y) > BODY_LENGTH * s * 0.75;
    if f.spine.is_none() || (f.spine_seg - seg).abs() > seg * 0.3 || relocated {
        let mut pts = [[0.0; 2]; BODY_SEGMENTS + 1];
        for (i, pt) in pts.iter_mut().enumerate() {
            pt[0] = nx - c * seg * (i as f64);
            pt[1] = ny - si * seg * (i as f64);
        }
        f.spine = Some(pts);
    }
    f.spine_seg = seg;
    f.spine_x = x;
    f.spine_y = y;

    let pts = f.spine.as_mut().unwrap();
    for (i, pt) in pts.iter_mut().enumerate().take(rigid + 1) {
        pt[0] = nx - c * seg * (i as f64);
        pt[1] = ny - si * seg * (i as f64);
    }
    let mut prev = f.angle;
    for i in (rigid + 1)..=n {
        let px = pts[i - 1][0];
        let py = pts[i - 1][1];
        let lim = 0.08 + motion.bend * (i as f64) / (n as f64);
        let a = prev + clamp(wrap_angle((py - pts[i][1]).atan2(px - pts[i][0]) - prev), -lim, lim);
        pts[i][0] = px - a.cos() * seg;
        pts[i][1] = py - a.sin() * seg;
        prev = a;
    }
}

/// Posed spine points: `[x, y, normal_x, normal_y]` for each of `BODY_SEGMENTS + 1` nodes.
pub type FishPose = [[f64; 4]; BODY_SEGMENTS + 1];

pub fn fish_pose(f: &Fish, s: f64) -> FishPose {
    let mut out = [[0.0; 4]; BODY_SEGMENTS + 1];
    let Some(p) = f.spine else {
        return out;
    };
    let n = BODY_SEGMENTS;
    let motion = fish_motion_for(palette_by_index(f.palette).shape);
    let amp = f.amp * motion.amplitude * s;
    let seg = BODY_LENGTH / (n as f64) * s;

    out[0][0] = p[0][0];
    out[0][1] = p[0][1];
    let mut previous_wave = 0.0;
    for i in 1..=n {
        let u = (i as f64) / (n as f64);
        let progress = ((u - motion.start) / (1.0 - motion.start)).max(0.0);
        let wave = amp * progress.powf(motion.envelope) * (f.phase - u * motion.wave).sin();
        let mut tx = p[i][0] - p[i - 1][0];
        let mut ty = p[i][1] - p[i - 1][1];
        let len = tx.hypot(ty);
        let len = if len == 0.0 { 1.0 } else { len };
        tx /= len;
        ty /= len;
        let slope = (wave - previous_wave) / if seg == 0.0 { 1.0 } else { seg };
        let norm = 1.0 / (1.0 + slope * slope).sqrt();
        out[i][0] = out[i - 1][0] + (tx - ty * slope) * norm * seg;
        out[i][1] = out[i - 1][1] + (ty + tx * slope) * norm * seg;
        previous_wave = wave;
    }
    for i in 0..=n {
        let a = i.saturating_sub(1);
        let b = (i + 1).min(n);
        let tx = out[a][0] - out[b][0];
        let ty = out[a][1] - out[b][1];
        let l = tx.hypot(ty);
        let l = if l == 0.0 { 1.0 } else { l };
        out[i][2] = -ty / l;
        out[i][3] = tx / l;
    }
    out
}

#[derive(Debug, Clone)]
pub struct FoodPellet {
    pub x: f64,
    pub y: f64,
    pub life: f64,
    pub age: f64,
    pub drift: f64,
    pub vx: f64,
    pub vy: f64,
    pub eaten: bool,
    pub flower: bool,
    pub sprite: Option<String>,
    pub scale: f64,
    pub bite_at: f64,
    pub feed_goal: Option<[f64; 2]>,
    pub cached_dist: Option<(f64, f64, f64)>,
}

#[derive(Debug, Clone)]
pub struct Obstacle {
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

#[derive(Debug, Clone)]
pub struct SimEatEvent {
    pub x: f64,
    pub y: f64,
    pub flower: bool,
}

pub struct PondSimulation {
    pub fish: Vec<Fish>,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
    pub time: f64,
    pub food: Vec<FoodPellet>,
    pub total_eaten: u64,
    pub day_eaten: u64,
    pub obstacles: Vec<Obstacle>,
    pub events: Vec<SimEatEvent>,
    pub habitat: Option<PondHabitat>,
    pub shelters: Vec<[f64; 2]>,
    pub bonds: HashMap<String, u32>,
    pub tick: u64,
    pub rng: LcgRng,
}

impl PondSimulation {
    pub fn new(fish: Vec<Fish>, width: f64, height: f64, seed: u32) -> Self {
        Self {
            fish,
            width,
            height,
            scale: clamp(width.min(height) / 720.0, 0.66, 1.25),
            time: 0.0,
            food: Vec::new(),
            total_eaten: 0,
            day_eaten: 0,
            obstacles: Vec::new(),
            events: Vec::new(),
            habitat: None,
            shelters: Vec::new(),
            bonds: HashMap::new(),
            tick: 0,
            rng: LcgRng::new(seed),
        }
    }

    pub fn is_water(&mut self, x: f64, y: f64, margin: f64) -> bool {
        if let Some(hab) = self.habitat.as_mut() {
            hab.contains(x, y, margin)
        } else {
            x >= margin && x <= self.width - margin && y >= margin && y <= self.height - margin
        }
    }

    pub fn is_water_readonly(&self, x: f64, y: f64, margin: f64) -> bool {
        if let Some(hab) = self.habitat.as_ref() {
            hab.contains_readonly(x, y, margin)
        } else {
            x >= margin && x <= self.width - margin && y >= margin && y <= self.height - margin
        }
    }

    pub fn fish_margin(&self, f: &Fish) -> f64 {
        (BODY_TAIL.abs() + BODY_HALF + 7.0) * f.effective_size() * self.scale + 5.0
    }

    pub fn feeding_margin(&self) -> f64 {
        let mut margin = f64::INFINITY;
        for f in &self.fish {
            let s = f.effective_size() * self.scale;
            margin = margin.min(self.fish_margin(f) + BODY_NOSE * s * 0.4 + 8.0);
        }
        if margin.is_finite() {
            margin.max(4.0)
        } else {
            4.0
        }
    }

    pub fn confine_fish(&mut self, idx: usize) {
        let margin = self.fish_margin(&self.fish[idx]);
        let fx = self.fish[idx].x * self.width;
        let fy = self.fish[idx].y * self.height;
        if self.habitat.is_none() || self.is_water(fx, fy, margin) {
            return;
        }
        let proj = self.habitat.as_mut().unwrap().project(fx, fy, margin);
        if let Some([px, py]) = proj {
            let l = BODY_LENGTH * self.fish[idx].effective_size() * self.scale;
            let w = self.width;
            let h = self.height;
            self.fish[idx].x = px / w;
            self.fish[idx].y = py / h;
            self.fish[idx].spine = None;
            self.fish[idx].goal = None;
            self.fish[idx].v = self.fish[idx].v.min(l * 0.2);
            let busy = self
                .food
                .iter()
                .any(|q| !q.eaten && (q.x - px).hypot(q.y - py) < l * 1.6);
            if busy {
                self.fish[idx].food_cooldown = 0.6;
            } else {
                let s = self.habitat.as_ref().unwrap().sample(px, py);
                if s.nx.is_finite() && s.ny.is_finite() {
                    self.fish[idx].goal = Some([(px + s.nx * l * 3.0) / w, (py + s.ny * l * 3.0) / h]);
                    self.fish[idx].goal_time = 2.0 + self.rng.next_f64() * 2.0;
                }
            }
        }
    }

    pub fn set_habitat(&mut self, habitat: PondHabitat, now_ms: i64) {
        self.habitat = Some(habitat);
        for i in 0..self.fish.len() {
            self.fish[i].wake(&mut self.rng, now_ms);
            self.confine_fish(i);
            self.fish[i].goal = None;
            self.fish[i].spine = None;
            self.fish[i].bank_hold = 0.0;
            self.fish[i].bank_side = 0.0;
        }
        let mut kept = Vec::with_capacity(self.food.len());
        let old = std::mem::take(&mut self.food);
        for mut p in old {
            if self.is_water(p.x, p.y, 4.0) {
                p.feed_goal = None;
                p.cached_dist = None;
                kept.push(p);
            }
        }
        self.food = kept;
    }

    pub fn set_shelters(&mut self, pts: Vec<[f64; 2]>) {
        self.shelters = pts;
    }

    pub fn feed(&mut self, x: f64, y: f64, count: usize) -> bool {
        if self.food.len() >= 180 || !self.is_water(x, y, 4.0) {
            return false;
        }
        let before = self.food.len();
        for _ in 0..count {
            if self.food.len() >= 180 {
                break;
            }
            let a = self.rng.angle();
            let r = self.rng.next_f64().sqrt() * 24.0;
            let mut px = clamp(x + a.cos() * r, 4.0, self.width - 4.0);
            let mut py = clamp(y + a.sin() * r, 4.0, self.height - 4.0);
            if !self.is_water(px, py, 4.0) {
                px = x;
                py = y;
            }
            let drift = self.rng.next_f64() * 6.0;
            self.food.push(FoodPellet {
                x: px,
                y: py,
                life: 25.0,
                age: 0.0,
                drift,
                vx: a.cos() * r * 0.8,
                vy: a.sin() * r * 0.8,
                eaten: false,
                flower: false,
                sprite: None,
                scale: 1.0,
                bite_at: 0.0,
                feed_goal: None,
                cached_dist: None,
            });
        }
        self.food.len() > before
    }

    pub fn feed_flower(
        &mut self,
        x: f64,
        y: f64,
        sprite: String,
        scale: f64,
        life: f64,
        bite_at: f64,
        drift: f64,
    ) -> bool {
        if self.food.len() >= 180 || !self.is_water(x, y, 4.0) {
            return false;
        }
        self.food.push(FoodPellet {
            x,
            y,
            life,
            age: 0.0,
            drift,
            vx: 0.0,
            vy: 0.0,
            eaten: false,
            flower: true,
            sprite: Some(sprite),
            scale,
            bite_at,
            feed_goal: None,
            cached_dist: None,
        });
        true
    }

    pub fn scare(&mut self, x: f64, y: f64, radius: f64, strength: f64, now_ms: i64) {
        let w = self.width;
        let h = self.height;
        let sc_global = self.scale;
        for f in &mut self.fish {
            f.wake(&mut self.rng, now_ms);
            let dx = f.x * w - x;
            let dy = f.y * h - y;
            let d = dx.hypot(dy);
            if d >= radius {
                continue;
            }
            let sc = (strength * f.scatter).min(1.5);
            f.flee = (0.45 + (1.0 - d / radius) * 0.7) * sc;
            f.flee_angle = dy.atan2(dx) + (self.rng.next_f64() - 0.5) * 0.9;
            f.beating = true;
            f.v = f.v.max(BODY_LENGTH * f.effective_size() * sc_global * 0.6 * sc);
            f.depth_goal = (f.depth + 0.35 * sc).min(0.95);
        }
    }

    pub fn dive(&mut self, now_ms: i64) {
        let sc = self.scale;
        for f in &mut self.fish {
            f.wake(&mut self.rng, now_ms);
            f.depth_goal = 0.86 + self.rng.next_f64() * 0.12;
            f.v = f.v.max(BODY_LENGTH * f.effective_size() * sc * 0.3);
            f.rest = 0.0;
        }
    }

    fn pick_goal(&mut self, idx: usize) {
        let w = self.width;
        let h = self.height;
        let m = 0.15;
        let span = w.min(h);
        let margin = if self.habitat.is_some() {
            self.fish_margin(&self.fish[idx])
        } else {
            0.0
        };
        if !self.shelters.is_empty() && self.rng.next_f64() < 0.55 {
            let si = (self.rng.next_f64() * self.shelters.len() as f64).floor() as usize;
            let s = self.shelters[si.min(self.shelters.len() - 1)];
            if self.is_water(s[0], s[1], margin) {
                self.fish[idx].goal = Some([s[0] / w, s[1] / h]);
                self.fish[idx].goal_time = 6.0 + self.rng.next_f64() * 8.0;
                return;
            }
        }
        let fx = self.fish[idx].x;
        let fy = self.fish[idx].y;
        let fangle = self.fish[idx].angle;
        let attempts = if self.habitat.is_some() { 16 } else { 8 };
        let mut best = None;
        let mut score = f64::NEG_INFINITY;
        for _ in 0..attempts {
            let gx = m + self.rng.next_f64() * (1.0 - 2.0 * m);
            let gy = m + self.rng.next_f64() * (1.0 - 2.0 * m);
            let dx = (gx - fx) * w;
            let dy = (gy - fy) * h;
            let d = dx.hypot(dy);
            if !self.is_water(gx * w, gy * h, margin) {
                continue;
            }
            if self
                .obstacles
                .iter()
                .any(|o| (gx * w - o.x).hypot(gy * h - o.y) < o.r + 40.0)
            {
                continue;
            }
            let sc = -wrap_angle(dy.atan2(dx) - fangle).abs() * 1.2
                + (d.min(span * 0.6)) / span * 2.0
                + self.rng.next_f64() * 0.6;
            if sc > score {
                score = sc;
                best = Some([gx, gy]);
            }
        }
        self.fish[idx].goal = Some(best.unwrap_or([fx, fy]));
        self.fish[idx].goal_time = 7.0 + self.rng.next_f64() * 12.0;
    }

    pub fn step(&mut self, dt: f64, speed_factor: f64, now_ms: i64) {
        let dt = clamp(dt, 0.0, 0.05);
        self.time += dt;
        let w = self.width;
        let h = self.height;
        let feeding_margin = self.feeding_margin();
        let sc = self.scale;
        let sim_time = self.time;

        // Update food pellets
        let mut foods = std::mem::take(&mut self.food);
        for p in &mut foods {
            p.life -= dt;
            p.age += dt;
            let k = (-dt * 1.8).exp();
            p.vx *= k;
            p.vy *= k;
            let mut vx = p.vx + (sim_time * 0.35 + p.drift).sin() * 1.2;
            let mut vy = p.vy + (sim_time * 0.29 + p.drift * 1.3).cos() * 1.2;
            if p.flower {
                vx += 10.0 * sc;
                vy += (sim_time * 0.2 + p.drift).sin() * 1.6 * sc;
            }
            if let Some(hab) = self.habitat.as_mut() {
                if !hab.contains(p.x, p.y, feeding_margin) {
                    if let Some(fg) = p.feed_goal {
                        if (fg[0] - p.x).hypot(fg[1] - p.y) < 3.0 {
                            p.feed_goal = None;
                        }
                    }
                    if p.feed_goal.is_none() {
                        p.feed_goal = hab.feeding_target(p.x, p.y, feeding_margin);
                    }
                    if let Some(target) = p.feed_goal {
                        let dx = target[0] - p.x;
                        let dy = target[1] - p.y;
                        let d = dx.hypot(dy).max(1e-9);
                        let speed = (45.0 * sc).min(d * 3.0);
                        vx += dx / d * speed;
                        vy += dy / d * speed;
                    }
                } else {
                    p.feed_goal = None;
                }
            }
            let px = clamp(p.x + vx * dt, 4.0, w - 4.0);
            let py = clamp(p.y + vy * dt, 4.0, h - 4.0);
            let in_water = if let Some(hab) = self.habitat.as_mut() {
                hab.contains(px, py, 4.0)
            } else {
                px >= 4.0 && px <= w - 4.0 && py >= 4.0 && py <= h - 4.0
            };
            if in_water {
                p.x = px;
                p.y = py;
            } else {
                if let Some(hab) = self.habitat.as_mut() {
                    if let Some(safe) = hab.project(px, py, 4.5) {
                        if (safe[0] - p.x).hypot(safe[1] - p.y) <= (vx.hypot(vy) * dt * 2.0).max(2.0) {
                            p.x = safe[0];
                            p.y = safe[1];
                        }
                    }
                }
                p.vx = 0.0;
                p.vy = 0.0;
                p.feed_goal = None;
            }
            p.cached_dist = None;
        }
        foods.retain(|p| p.life > 0.0 && !p.eaten && self.is_water_readonly(p.x, p.y, 4.0));
        self.food = foods;

        let sdt = dt * clamp(speed_factor, 0.1, 3.0);
        for i in 0..self.fish.len() {
            self.fish[i].wake(&mut self.rng, now_ms);
            // Grow fish
            let f = &mut self.fish[i];
            let gain = (((f.eaten.saturating_sub(f.growth_base)) as f64).ln_1p() * 0.055).min(0.42);
            let want = (f.base_size * (1.0 + gain)).min(KOI_SIZE_MAX);
            if want > f.size + 0.0005 {
                f.size += (want - f.size) * (dt * 0.45).min(1.0);
            }
            self.confine_fish(i);
        }

        let steps = (sdt / (1.0 / 30.0)).ceil().max(1.0) as usize;
        let sub_dt = sdt / (steps as f64);
        for _ in 0..steps {
            for i in 0..self.fish.len() {
                self.swim(i, sub_dt, now_ms);
            }
        }
        self.food.retain(|p| !p.eaten);
        self.tick += 1;
        if self.tick % 30 == 0 {
            self.track_bonds();
        }
    }

    fn track_bonds(&mut self) {
        let ids: HashSet<&str> = self.fish.iter().map(|f| f.id.as_str()).collect();
        self.bonds.retain(|key, _| {
            if let Some((a, b)) = key.split_once('|') {
                ids.contains(a) && ids.contains(b)
            } else {
                false
            }
        });
        let w = self.width;
        let h = self.height;
        let len = self.fish.len();
        for i in 0..len {
            for j in (i + 1)..len {
                let a = &self.fish[i];
                let b = &self.fish[j];
                if (a.depth - b.depth).abs() > 0.3 {
                    continue;
                }
                let dx = (a.x - b.x) * w;
                let dy = (a.y - b.y) * h;
                if dx * dx + dy * dy > 8100.0 {
                    continue;
                }
                let key = if a.id < b.id {
                    format!("{}|{}", a.id, b.id)
                } else {
                    format!("{}|{}", b.id, a.id)
                };
                *self.bonds.entry(key).or_insert(0) += 1;
            }
        }
    }

    pub fn best_friend_id(&self, fish_id: &str) -> Option<String> {
        let mut best: Option<&str> = None;
        let mut top = 0u32;
        for (key, &n) in &self.bonds {
            if n <= top {
                continue;
            }
            if let Some((a, b)) = key.split_once('|') {
                if a == fish_id {
                    best = Some(b);
                    top = n;
                } else if b == fish_id {
                    best = Some(a);
                    top = n;
                }
            }
        }
        if top < 6 {
            return None;
        }
        let target = best?;
        if self.fish.iter().any(|o| o.id == target) {
            Some(target.to_string())
        } else {
            None
        }
    }

    fn food_is_water(&mut self, food_idx: usize, margin: f64) -> bool {
        let (px, py) = (self.food[food_idx].x, self.food[food_idx].y);
        if !px.is_finite() || !py.is_finite() {
            return false;
        }
        let Some(hab) = self.habitat.as_ref() else {
            return px >= margin && px <= self.width - margin && py >= margin && py <= self.height - margin;
        };
        if let Some((cx, cy, dist)) = self.food[food_idx].cached_dist {
            if (cx - px).abs() < 1e-12 && (cy - py).abs() < 1e-12 {
                return dist >= margin - 1e-6;
            }
        }
        let dist = hab.sample(px, py).distance;
        self.food[food_idx].cached_dist = Some((px, py, dist));
        dist >= margin - 1e-6
    }

    fn swim(&mut self, idx: usize, dt: f64, now_ms: i64) {
        let w = self.width;
        let h = self.height;
        let f_eff_size = self.fish[idx].effective_size();
        let s = f_eff_size * self.scale;
        let l = BODY_LENGTH * s;
        let motion = fish_motion_for(palette_by_index(self.fish[idx].palette).shape);
        let mut x = self.fish[idx].x * w;
        let mut y = self.fish[idx].y * h;
        let angle = self.fish[idx].angle;
        let cos = angle.cos();
        let sin = angle.sin();
        let mx = x + cos * BODY_NOSE * s;
        let my = y + sin * BODY_NOSE * s;

        let reach = w.max(h) * self.fish[idx].appetite;
        let mouth_room = self.fish_margin(&self.fish[idx]) - BODY_NOSE * s - (7.0 * s).max(6.0);
        let f_react = self.fish[idx].react;

        let mut food_idx: Option<usize> = None;
        let mut fd = f64::INFINITY;
        for fi in 0..self.food.len() {
            if self.food[fi].eaten {
                continue;
            }
            if self.habitat.is_some() && !self.food_is_water(fi, mouth_room) {
                continue;
            }
            let p = &self.food[fi];
            let d = (p.x - mx).hypot(p.y - my);
            let rch = if p.flower { reach * 0.42 } else { reach };
            let wait = if p.flower { p.bite_at } else { 0.0 };
            if d < fd && d < rch && p.age > f_react + wait + d / 650.0 {
                fd = d;
                food_idx = Some(fi);
            }
        }

        self.fish[idx].food_cooldown = (self.fish[idx].food_cooldown - dt).max(0.0);
        if self.fish[idx].food_cooldown > 0.0 {
            food_idx = None;
        }

        self.fish[idx].flee = (self.fish[idx].flee - dt).max(0.0);
        let f_flee = self.fish[idx].flee;
        let mut gx;
        let mut gy;
        let mut want;
        let mut turn_gain = motion.turn_gain;
        let mut max_turn = motion.max_turn;
        let mut sep_w = 2.4;
        let mut bound_w: f64 = 3.0;

        if f_flee > 0.0 {
            gx = self.fish[idx].flee_angle.cos();
            gy = self.fish[idx].flee_angle.sin();
            want = 1.9 * l;
            turn_gain = 9.0;
            max_turn = 7.0;
        } else if let Some(fi) = food_idx {
            let fx_food = self.food[fi].x;
            let fy_food = self.food[fi].y;
            let dx = fx_food - x;
            let dy = fy_food - y;
            let d = dx.hypot(dy).max(1e-9);
            let err = wrap_angle(dy.atan2(dx) - angle).abs();
            gx = dx / d;
            gy = dy / d;
            want = clamp(fd / l * 1.3, 0.25, 2.2)
                * l
                * (err.min(std::f64::consts::FRAC_PI_2).cos().powi(2)).max(0.12);
            if d < BODY_NOSE * s * 1.15 && err > 0.6 {
                gx = cos;
                gy = sin;
                want = 0.7 * l;
            }
            turn_gain = 4.5;
            max_turn = 3.4;
            sep_w = 1.5;
            bound_w = 0.8;
            self.fish[idx].depth_goal = 0.04;
            if fd < (7.0 * s).max(6.0) {
                self.food[fi].eaten = true;
                let flower = self.food[fi].flower;
                self.fish[idx].eaten += 1;
                self.fish[idx].last_meal = Some(now_ms);
                self.total_eaten += 1;
                self.day_eaten += 1;
                self.events.push(SimEatEvent {
                    x: fx_food,
                    y: fy_food,
                    flower,
                });
            }
        } else {
            self.fish[idx].goal_time -= dt;
            let need_goal = match self.fish[idx].goal {
                None => true,
                Some(g) => {
                    self.fish[idx].goal_time <= 0.0
                        || (g[0] * w - x).hypot(g[1] * h - y) < l * 1.3
                }
            };
            if need_goal {
                self.pick_goal(idx);
            }
            let g = self.fish[idx].goal.unwrap_or([self.fish[idx].x, self.fish[idx].y]);
            let f_seed = self.fish[idx].seed as f64;
            let a = (g[1] * h - y).atan2(g[0] * w - x)
                + (self.time * 0.21 + f_seed).sin() * 0.45
                + (self.time * 0.53 + f_seed * 1.7).sin() * 0.2;
            gx = a.cos();
            gy = a.sin();
            self.fish[idx].rest = (self.fish[idx].rest - dt).max(0.0);
            if self.fish[idx].rest <= 0.0 && self.rng.next_f64() < dt * 0.02 {
                self.fish[idx].rest = 2.0 + self.rng.next_f64() * 4.0;
            }
            let rest_target = if self.fish[idx].rest > 0.0 { 1.0 } else { 0.0 };
            self.fish[idx].idle += (rest_target - self.fish[idx].idle) * (dt * 1.4).min(1.0);
            want = self.fish[idx].cruise * l * motion.speed_mul * (1.0 - 0.88 * self.fish[idx].idle);
            if self.rng.next_f64() < dt * 0.015 {
                self.fish[idx].depth_goal = 0.15 + self.rng.next_f64() * 0.75;
            }
        }

        // Neighbours separation / alignment / cohesion
        let f_depth = self.fish[idx].depth;
        let f_company = self.fish[idx].company;
        let mut sx = 0.0;
        let mut sy = 0.0;
        let mut ax = 0.0;
        let mut ay = 0.0;
        let mut cx = 0.0;
        let mut cy = 0.0;
        let mut companions = 0usize;
        for (oi, o) in self.fish.iter().enumerate() {
            if oi == idx {
                continue;
            }
            let ox = o.x * w - x;
            let oy = o.y * h - y;
            let d = ox.hypot(oy);
            if d < 1e-6 {
                continue;
            }
            let r_pair = (l + BODY_LENGTH * o.effective_size() * self.scale) * 0.52;
            let near = 1.0 - ((o.depth - f_depth).abs() * 1.6).min(1.0);
            if d < r_pair {
                let k = (1.0 - d / r_pair).powi(2) * near;
                sx -= ox / d * k;
                sy -= oy / d * k;
            }
            if (ox * cos + oy * sin) / d > 0.8 && d < l * 1.6 && near > 0.3 {
                let side = if (oy * cos - ox * sin) > 0.0 { -1.0 } else { 1.0 };
                let k = 0.35 * (1.0 - d / (l * 1.6));
                sx -= sin * side * k;
                sy += cos * side * k;
            }
            if food_idx.is_none() && d < l * 2.5 {
                ax += o.angle.cos();
                ay += o.angle.sin();
            }
            if f_company > 0.0 && d < l * 3.6 {
                cx += ox;
                cy += oy;
                companions += 1;
            }
        }
        if companions > 0 && f_flee <= 0.0 {
            let d = cx.hypot(cy);
            let pull = 0.22 * f_company;
            if d > l && pull > 0.0 {
                gx += cx / d * pull;
                gy += cy / d * pull;
            }
        }
        let al = ax.hypot(ay);
        if al > 0.0 {
            ax /= al;
            ay /= al;
        }

        // Look ahead edges & obstacles
        let m_x = (w * 0.1 + l * 0.3).min(w * 0.3);
        let m_y = (h * 0.1 + l * 0.3).min(h * 0.3);
        let lx = x + cos * l * 1.2;
        let ly = y + sin * l * 1.2;
        let mut bx = 0.0;
        let mut by = 0.0;
        if lx < m_x {
            bx = (m_x - lx) / m_x;
        } else if lx > w - m_x {
            bx = (w - m_x - lx) / m_x;
        }
        if ly < m_y {
            by = (m_y - ly) / m_y;
        } else if ly > h - m_y {
            by = (h - m_y - ly) / m_y;
        }
        for ob in &self.obstacles {
            let r1 = ob.r + l * 0.4;
            let dx1 = lx - ob.x;
            let dy1 = ly - ob.y;
            let d1 = dx1.hypot(dy1).max(1e-9);
            if d1 < r1 {
                let k = (1.0 - d1 / r1) * 2.5;
                bx += dx1 / d1 * k;
                by += dy1 / d1 * k;
            }
            let r2 = ob.r + l * 0.2;
            let dx2 = x - ob.x;
            let dy2 = y - ob.y;
            let d2 = dx2.hypot(dy2).max(1e-9);
            if d2 < r2 {
                let k = (1.0 - d2 / r2) * 2.5;
                bx += dx2 / d2 * k;
                by += dy2 / d2 * k;
            }
        }

        let mut has_bank = false;
        let mut bank_urgency = 0.0;
        let mut bank_angle = 0.0;
        if let Some(hab) = self.habitat.as_ref() {
            let margin = self.fish_margin(&self.fish[idx]);
            let edge = hab.sample(x, y);
            let look_dist = l.max(self.fish[idx].v * 0.5);
            let ahead = hab.sample(x + cos * look_dist, y + sin * look_dist);
            let near = clamp((margin + l * 0.8 - edge.distance) / (l * 0.8), 0.0, 1.0);
            let risk = clamp((margin + l * 0.4 - ahead.distance) / l, 0.0, 2.0);
            let approaching = food_idx.is_some() && f_flee <= 0.0;
            let avoid = if approaching { 0.18 } else { 1.0 };
            bx += (edge.nx * near * 2.0 + ahead.nx * risk * 2.0) * avoid;
            by += (edge.ny * near * 2.0 + ahead.ny * risk * 2.0) * avoid;
            bound_w = bound_w.max(if approaching { 0.8 } else { 3.0 });

            let outward = -(cos * edge.nx + sin * edge.ny);
            let tight = clamp((margin + l * 0.45 - edge.distance) / (l * 0.45), 0.0, 1.0);
            bank_urgency = tight * clamp((outward + 0.25) / 0.65, 0.0, 1.0);
            self.fish[idx].bank_hold = (self.fish[idx].bank_hold - dt).max(0.0);
            if bank_urgency > 0.08 {
                if self.fish[idx].bank_hold == 0.0 {
                    let tangent = cos * (-edge.ny) + sin * edge.nx;
                    let goal_tangent = gx * (-edge.ny) + gy * edge.nx;
                    self.fish[idx].bank_side = if tangent.abs() > 0.15 {
                        tangent.signum()
                    } else if goal_tangent.abs() > 0.1 {
                        goal_tangent.signum()
                    } else if self.fish[idx].turn < 0.0 {
                        -1.0
                    } else {
                        1.0
                    };
                }
                self.fish[idx].bank_hold = 0.65;
                let tx = -edge.ny * self.fish[idx].bank_side;
                let ty = edge.nx * self.fish[idx].bank_side;
                bank_angle = (ty + edge.ny * 0.55).atan2(tx + edge.nx * 0.55);
                has_bank = true;
                turn_gain = turn_gain.max(7.0);
                max_turn = max_turn.max(4.5);
                want = (want * (1.0 - bank_urgency * 0.25)).max(l * 0.24);
            } else if near > 0.5 {
                turn_gain = turn_gain.max(6.0);
                max_turn = max_turn.max(4.0);
                want *= if approaching { 0.8 } else { 0.7 };
            }
        }

        let sep_mul = if f_company < 0.0 {
            1.35
        } else if f_company > 0.0 {
            0.8
        } else {
            1.0
        };
        let mut desired = (gy + sy * sep_w * sep_mul + ay * 0.15 + by * bound_w)
            .atan2(gx + sx * sep_w * sep_mul + ax * 0.15 + bx * bound_w);
        if has_bank {
            desired = wrap_angle(desired + wrap_angle(bank_angle - desired) * bank_urgency);
        }
        let response = if f_flee > 0.0 {
            14.0
        } else {
            motion.response + bank_urgency * 10.0
        };
        let f = &mut self.fish[idx];
        f.turn += (clamp(wrap_angle(desired - f.angle) * turn_gain, -max_turn, max_turn) - f.turn)
            * (1.0 - (-dt * response).exp());
        f.angle = wrap_angle(f.angle + f.turn * dt);

        let need = clamp((want - f.v) / (want * 0.55 + 1e-3), 0.0, 1.0);
        f.thrust += (need - f.thrust) * (dt * if need > f.thrust { 7.0 } else { 4.0 }).min(1.0);
        f.beating = f.thrust > 0.3;
        if f.v < want {
            f.v += (want * 1.28 - f.v) * (1.0 - (-dt * 2.4 * f.thrust.max(0.06)).exp());
        } else {
            f.v *= (-dt * if f.v > want * 1.6 { 1.6 } else { 0.5 }).exp();
        }
        f.v *= (-dt * f.turn.abs() * 0.25).exp();
        let bl = f.v / l;
        let stroke_hz = clamp(
            motion.base_hz + bl * motion.speed_hz + f.thrust * motion.effort_hz + f.turn.abs() * 0.16,
            motion.base_hz,
            motion.max_hz,
        );
        f.phase = (f.phase + dt * TAU * stroke_hz) % (TAU * 1000.0);
        let stroke_amp = motion.amp_floor
            + motion.amp_gain * f.thrust * (0.5 + bl * 0.55).min(1.0)
            + (f.turn.abs() * 0.16).min(motion.turn_amp);
        f.amp += (stroke_amp - f.amp) * (1.0 - (-dt * 5.0).exp());

        x += f.angle.cos() * f.v * dt;
        y += f.angle.sin() * f.v * dt;

        let margin = self.fish_margin(&self.fish[idx]);
        if self.habitat.is_some() && !self.is_water(x, y, margin) {
            let old_x = self.fish[idx].x * w;
            let old_y = self.fish[idx].y * h;
            let edge = self.habitat.as_ref().unwrap().sample(old_x, old_y);
            let dx = x - old_x;
            let dy = y - old_y;
            let into = (dx * edge.nx + dy * edge.ny).min(0.0);
            let slide_x = old_x + dx - edge.nx * into;
            let slide_y = old_y + dy - edge.ny * into;
            x = old_x;
            y = old_y;
            for fraction in SLIDE_FRACTIONS {
                let px = old_x + (slide_x - old_x) * fraction;
                let py = old_y + (slide_y - old_y) * fraction;
                let safe = if self.is_water(px, py, margin) {
                    Some([px, py])
                } else {
                    self.habitat.as_mut().unwrap().project(px, py, margin + 0.05)
                };
                if let Some([sx_safe, sy_safe]) = safe {
                    if (sx_safe - old_x).hypot(sy_safe - old_y) <= dx.hypot(dy) * 1.25 + 0.1 {
                        let mid_x = (old_x + sx_safe) * 0.5;
                        let mid_y = (old_y + sy_safe) * 0.5;
                        if self.is_water(mid_x, mid_y, margin - 0.05) {
                            x = sx_safe;
                            y = sy_safe;
                            break;
                        }
                    }
                }
            }
            self.fish[idx].v *= (-dt * 0.8).exp();
            self.fish[idx].goal = None;
            self.fish[idx].rest = 0.0;
            if food_idx.is_some() {
                self.fish[idx].food_cooldown = 0.5 + self.rng.next_f64() * 0.4;
            }
        }

        let has_hab = self.habitat.is_some();
        {
            let f = &mut self.fish[idx];
            f.x = if has_hab { x / w } else { clamp(x / w, 0.03, 0.97) };
            f.y = if has_hab { y / h } else { clamp(y / h, 0.035, 0.965) };
            f.depth += (f.depth_goal - f.depth) * (dt * if food_idx.is_some() { 1.2 } else { 0.35 }).min(1.0);
            update_spine(f, s, w, h);
        }

        if has_hab {
            let padding = BODY_HALF * s + 5.0;
            let length = BODY_LENGTH * s;
            let rounding = (w.max(h) + length) * (BODY_SEGMENTS as f64) * 2.0_f64.powi(-22);
            if let Some(spine) = self.fish[idx].spine {
                if self.is_water(spine[0][0], spine[0][1], padding + length + rounding) {
                    return;
                }
                let pose = fish_pose(&self.fish[idx], s);
                for pt in &pose {
                    if !self.is_water(pt[0], pt[1], padding) {
                        self.fish[idx].spine = None;
                        update_spine(&mut self.fish[idx], s, w, h);
                        break;
                    }
                }
            }
        }
    }
}

use crate::synth::{
    SoftReverb, synth_cicadas, synth_lapping, synth_leaves, synth_night, synth_rain, synth_spray,
    synth_thunder_rumble,
};
use crate::wav::{StereoBuffer, load_wav_file};
use moyu_core::{LcgRng, PondSettings, Season, Weather};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_4, TAU};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BusKind {
    Water,
    Weather,
    Wildlife,
    Sfx,
}

struct LoopLayer {
    buf: Arc<StereoBuffer>,
    pos: usize,
    gain: f32,
    target_gain: f32,
    bus: BusKind,
}

struct ToneVoice {
    delay_samples: usize,
    sample_idx: usize,
    total_samples: usize,
    attack_samples: usize,
    f0: f32,
    f1: f32,
    phase: f32,
    gain: f32,
    gl: f32,
    gr: f32,
    bus: BusKind,
}

struct OneShotVoice {
    buf: Arc<StereoBuffer>,
    delay_samples: usize,
    pos: f64,
    rate: f64,
    gain: f32,
    gl: f32,
    gr: f32,
    fade_in_samples: f32,
    fade_out_start: f32,
    bus: BusKind,
}

struct MixerState {
    sample_rate: u32,
    rng: LcgRng,
    active: bool,
    master_gain: f32,
    master_target: f32,
    water_gain: f32,
    water_target: f32,
    weather_gain: f32,
    weather_target: f32,
    wildlife_gain: f32,
    wildlife_target: f32,
    sfx_on: bool,
    weather_sound_on: bool,
    season: Season,
    weather: Weather,
    night: bool,
    rain: f32,

    loops: HashMap<&'static str, LoopLayer>,
    tones: Vec<ToneVoice>,
    oneshots: Vec<OneShotVoice>,
    reverb: SoftReverb,

    // Event scheduling timers (in seconds)
    event_clock: f64,
    next_drop_at: Option<f64>,
    next_bird_at: Option<f64>,

    // Shared decoded/synthesized buffers
    buffers: HashMap<&'static str, Arc<StereoBuffer>>,
}

impl MixerState {
    fn new(sample_rate: u32, assets_dir: Option<&Path>) -> Self {
        let mut buffers: HashMap<&'static str, Arc<StereoBuffer>> = HashMap::new();

        // Try loading field recordings from assets/audio/
        let load_rec = |file: &str| -> Option<Arc<StereoBuffer>> {
            let p = assets_dir?.join("audio").join(file);
            let raw = load_wav_file(&p)?;
            Some(Arc::new(raw.resample(sample_rate)))
        };

        let lapping = load_rec("pond-water.wav")
            .unwrap_or_else(|| Arc::new(synth_lapping(sample_rate, 101)));
        let leaves = load_rec("leaves-wind.wav")
            .unwrap_or_else(|| Arc::new(synth_leaves(sample_rate, 202)));
        if let Some(bird) = load_rec("garden-bird.wav") {
            buffers.insert("bird", bird);
        }
        buffers.insert("lapping", lapping);
        buffers.insert("leaves", leaves);
        buffers.insert("rainLight", Arc::new(synth_rain(sample_rate, 0.25, 303)));
        buffers.insert("rainHeavy", Arc::new(synth_rain(sample_rate, 1.0, 404)));
        buffers.insert("night", Arc::new(synth_night(sample_rate, 505)));
        buffers.insert("cicadas", Arc::new(synth_cicadas(sample_rate, 606)));
        buffers.insert("rumble", Arc::new(synth_thunder_rumble(sample_rate, 707)));
        buffers.insert("spray", Arc::new(synth_spray(sample_rate, 808)));

        Self {
            sample_rate,
            rng: LcgRng::new(4242),
            active: false,
            master_gain: 0.0,
            master_target: 0.45,
            water_gain: 0.0,
            water_target: 0.14,
            weather_gain: 0.0,
            weather_target: 0.68,
            wildlife_gain: 1.0,
            wildlife_target: 1.0,
            sfx_on: true,
            weather_sound_on: true,
            season: Season::Spring,
            weather: Weather::Sunny,
            night: false,
            rain: 0.5,
            loops: HashMap::new(),
            tones: Vec::with_capacity(64),
            oneshots: Vec::with_capacity(16),
            reverb: SoftReverb::new(sample_rate),
            event_clock: 0.0,
            next_drop_at: None,
            next_bird_at: None,
            buffers,
        }
    }

    fn rand_f32(&mut self, a: f32, b: f32) -> f32 {
        a + self.rng.next_f64() as f32 * (b - a)
    }

    fn season_profile(season: Season) -> (f32, f32, Option<(f32, f32)>) {
        match season {
            Season::Spring => (0.40, 0.20, Some((9.0, 18.0))),
            Season::Summer => (0.30, 0.55, Some((14.0, 26.0))),
            Season::Autumn => (0.68, 0.12, Some((20.0, 38.0))),
            Season::Winter => (0.18, 0.0, None),
        }
    }

    fn refresh_loops(&mut self, water_on: bool, weather_on: bool) {
        let mut want: HashMap<&'static str, (f32, BusKind)> = HashMap::new();
        if self.active {
            if water_on {
                let lvl = if self.weather == Weather::Rain || self.season == Season::Winter {
                    0.65
                } else {
                    1.0
                };
                want.insert("lapping", (lvl, BusKind::Water));
            }
            if weather_on {
                let (wind, insects, _) = Self::season_profile(self.season);
                match self.weather {
                    Weather::Rain => {
                        want.insert("leaves", (wind * 0.6, BusKind::Weather));
                        want.insert("rainLight", (0.65 - 0.4 * self.rain, BusKind::Weather));
                        want.insert("rainHeavy", (0.08 + 0.55 * self.rain, BusKind::Weather));
                    }
                    Weather::Snow => {
                        want.insert("leaves", (0.14, BusKind::Weather));
                    }
                    Weather::Sunny | Weather::Cloudy => {
                        want.insert("leaves", (wind * if self.night { 0.75 } else { 1.0 }, BusKind::Weather));
                        if self.night && insects > 0.0 {
                            want.insert("night", (insects, BusKind::Weather));
                        }
                        if !self.night && self.season == Season::Summer {
                            want.insert("cicadas", (0.38, BusKind::Weather));
                        }
                    }
                }
            }
        }

        // Update existing loops
        for (name, layer) in self.loops.iter_mut() {
            if let Some(&(lvl, bus)) = want.get(name) {
                layer.target_gain = lvl;
                layer.bus = bus;
            } else {
                layer.target_gain = 0.0;
            }
        }
        // Start newly wanted loops
        for (name, (lvl, bus)) in want {
            if !self.loops.contains_key(name) {
                if let Some(buf) = self.buffers.get(name).cloned() {
                    let start_pos = ((self.rng.next_f64() * buf.len() as f64) as usize) % buf.len().max(1);
                    self.loops.insert(
                        name,
                        LoopLayer { buf, pos: start_pos, gain: 0.0, target_gain: lvl, bus },
                    );
                }
            }
        }
    }

    fn push_tone(
        &mut self,
        delay_sec: f32,
        f0: f32,
        f1: f32,
        dur: f32,
        gain: f32,
        pan: f32,
        bus: BusKind,
        attack: f32,
    ) {
        if self.tones.len() >= 96 {
            return;
        }
        let ang = (pan + 1.0) * FRAC_PI_4;
        self.tones.push(ToneVoice {
            delay_samples: (delay_sec.max(0.0) * self.sample_rate as f32) as usize,
            sample_idx: 0,
            total_samples: ((dur * self.sample_rate as f32) as usize).max(1),
            attack_samples: ((attack * self.sample_rate as f32) as usize).max(1),
            f0,
            f1,
            phase: 0.0,
            gain,
            gl: ang.cos(),
            gr: ang.sin(),
            bus,
        });
    }

    fn push_drop(&mut self, delay: f32, f: f32, gain: f32, pan: f32, rise: f32) {
        let dur = ((22.0 / f + 0.02).min(0.12)) * 1.6;
        self.push_tone(delay, f, f * (1.0 + rise), dur, gain, pan, BusKind::Sfx, 0.002);
    }

    fn schedule_weather_events(&mut self, block_secs: f64) {
        self.event_clock += block_secs;
        if !self.active || !self.weather_sound_on {
            return;
        }
        let now = self.event_clock;
        if self.weather == Weather::Rain {
            if self.next_drop_at.map_or(true, |t| t < now - 1.0) {
                self.next_drop_at = Some(now + self.rand_f32(0.0, 0.3) as f64);
            }
            while let Some(at) = self.next_drop_at {
                if at > now + 0.1 {
                    break;
                }
                let f = self.rand_f32(650.0, 1700.0);
                let f1 = f * self.rand_f32(1.5, 2.3);
                let dur = self.rand_f32(0.035, 0.07);
                let g = self.rand_f32(0.03, 0.09) * (0.6 + 0.5 * self.rain);
                let pan = self.rand_f32(-0.9, 0.9);
                self.push_tone((at - now).max(0.0) as f32, f, f1, dur, g, pan, BusKind::Weather, 0.002);
                let u = (1.0 - self.rng.next_f64()).max(1e-6);
                self.next_drop_at = Some(at + (-u.ln()) / (2.0 + 14.0 * self.rain as f64));
            }
        } else if self.weather == Weather::Snow || self.season == Season::Winter || self.night {
            return;
        } else if let (_, _, Some((bmin, bmax))) = Self::season_profile(self.season) {
            if self.next_bird_at.map_or(true, |t| t < now - 1.0) {
                self.next_bird_at = Some(now + self.rand_f32(2.0, 5.0) as f64);
            }
            if let Some(at) = self.next_bird_at {
                if at <= now + 0.1 {
                    self.spawn_bird((at - now).max(0.0) as f32);
                    let factor = if self.weather == Weather::Cloudy { 1.4 } else { 1.0 };
                    self.next_bird_at = Some(at + (self.rand_f32(bmin, bmax) * factor) as f64);
                }
            }
        }
    }

    fn spawn_bird(&mut self, delay: f32) {
        if let Some(buf) = self.buffers.get("bird").cloned() {
            let gain = self.rand_f32(0.36, 0.48);
            let rate = self.rand_f32(0.97, 1.03) as f64;
            let pan = self.rand_f32(-0.75, 0.75);
            let ang = (pan + 1.0) * FRAC_PI_4;
            self.oneshots.push(OneShotVoice {
                buf,
                delay_samples: (delay * self.sample_rate as f32) as usize,
                pos: 0.0,
                rate,
                gain,
                gl: ang.cos(),
                gr: ang.sin(),
                fade_in_samples: 64.0,
                fade_out_start: f32::MAX,
                bus: BusKind::Wildlife,
            });
            return;
        }
        let kind = (self.rng.next_f64() * 3.0) as u32;
        let pan = self.rand_f32(-0.85, 0.85);
        let gain = self.rand_f32(0.07, 0.12);
        if kind == 0 {
            let f = self.rand_f32(3200.0, 4300.0);
            let mut s = delay;
            let count = 3 + (self.rng.next_f64() * 4.0) as usize;
            for _ in 0..count {
                let f0 = f * self.rand_f32(0.92, 1.06);
                let f1 = f * self.rand_f32(1.2, 1.38);
                let dur = self.rand_f32(0.05, 0.08);
                self.push_tone(s, f0, f1, dur, gain, pan, BusKind::Wildlife, 0.008);
                s += self.rand_f32(0.09, 0.15);
            }
        } else if kind == 1 {
            let f = self.rand_f32(1700.0, 2300.0);
            self.push_tone(delay, f, f * 1.12, 0.22, gain * 1.2, pan, BusKind::Wildlife, 0.008);
            self.push_tone(delay + 0.29, f * 1.22, f * 0.95, 0.30, gain * 1.2, pan, BusKind::Wildlife, 0.008);
        } else {
            let f = self.rand_f32(4300.0, 5300.0);
            for k in 0..10 {
                self.push_tone(delay + k as f32 * 0.045, f, f * 0.84, 0.035, gain * 0.8, pan, BusKind::Wildlife, 0.008);
            }
        }
    }

    fn render_interleaved(&mut self, out: &mut [f32], channels: usize) {
        let frames = out.len() / channels.max(1);
        let sr = self.sample_rate as f32;
        self.schedule_weather_events(frames as f64 / sr as f64);

        let k_fast = 1.0 - (-1.0 / (0.10 * sr)).exp();
        let k_med = 1.0 - (-1.0 / (0.30 * sr)).exp();
        let k_slow = 1.0 - (-1.0 / (0.80 * sr)).exp();

        for frame in 0..frames {
            self.master_gain += (self.master_target - self.master_gain) * k_fast;
            self.water_gain += (self.water_target - self.water_gain) * k_med;
            self.weather_gain += (self.weather_target - self.weather_gain) * k_med;
            self.wildlife_gain += (self.wildlife_target - self.wildlife_gain) * k_slow;

            let (mut wl, mut wr) = (0.0f32, 0.0f32);
            let (mut el, mut er) = (0.0f32, 0.0f32);
            let (mut sl, mut sr_s) = (0.0f32, 0.0f32);

            for layer in self.loops.values_mut() {
                layer.gain += (layer.target_gain - layer.gain) * k_slow;
                if layer.gain > 1e-5 {
                    let l = layer.buf.left[layer.pos] * layer.gain;
                    let r = layer.buf.right[layer.pos] * layer.gain;
                    match layer.bus {
                        BusKind::Water => {
                            wl += l;
                            wr += r;
                        }
                        BusKind::Weather => {
                            el += l;
                            er += r;
                        }
                        BusKind::Wildlife => {
                            el += l * self.wildlife_gain;
                            er += r * self.wildlife_gain;
                        }
                        BusKind::Sfx => {
                            sl += l;
                            sr_s += r;
                        }
                    }
                }
                layer.pos += 1;
                if layer.pos >= layer.buf.len() {
                    layer.pos = 0;
                }
            }

            // Active synth tone voices
            for v in &mut self.tones {
                if v.delay_samples > 0 {
                    v.delay_samples -= 1;
                    continue;
                }
                if v.sample_idx >= v.total_samples {
                    continue;
                }
                let t = v.sample_idx as f32 / v.total_samples as f32;
                let freq = v.f0 * (v.f1 / v.f0).powf(t);
                v.phase += TAU * freq / sr;
                let env = if v.sample_idx < v.attack_samples {
                    v.sample_idx as f32 / v.attack_samples as f32
                } else {
                    (0.0003f32).powf((v.sample_idx - v.attack_samples) as f32 / (v.total_samples - v.attack_samples).max(1) as f32)
                };
                let s = v.phase.sin() * env * v.gain;
                let l = s * v.gl;
                let r = s * v.gr;
                match v.bus {
                    BusKind::Weather => {
                        el += l;
                        er += r;
                    }
                    BusKind::Wildlife => {
                        el += l * self.wildlife_gain;
                        er += r * self.wildlife_gain;
                    }
                    BusKind::Sfx => {
                        sl += l;
                        sr_s += r;
                    }
                    BusKind::Water => {
                        wl += l;
                        wr += r;
                    }
                }
                v.sample_idx += 1;
            }

            // One-shot buffer voices (bird recordings, thunder rumble, spray)
            for v in &mut self.oneshots {
                if v.delay_samples > 0 {
                    v.delay_samples -= 1;
                    continue;
                }
                let idx = v.pos.floor() as usize;
                if idx >= v.buf.len() {
                    continue;
                }
                let next = (idx + 1).min(v.buf.len() - 1);
                let frac = (v.pos - idx as f64) as f32;
                let sl_raw = v.buf.left[idx] + (v.buf.left[next] - v.buf.left[idx]) * frac;
                let sr_raw = v.buf.right[idx] + (v.buf.right[next] - v.buf.right[idx]) * frac;
                let mut env = 1.0f32;
                if (v.pos as f32) < v.fade_in_samples {
                    env = (v.pos as f32) / v.fade_in_samples.max(1.0);
                } else if (v.pos as f32) > v.fade_out_start {
                    let rem = (v.buf.len() as f32 - v.fade_out_start).max(1.0);
                    let u = ((v.pos as f32 - v.fade_out_start) / rem).clamp(0.0, 1.0);
                    env = (0.001f32).powf(u);
                }
                let l = sl_raw * env * v.gain * v.gl;
                let r = sr_raw * env * v.gain * v.gr;
                match v.bus {
                    BusKind::Weather => {
                        el += l;
                        er += r;
                    }
                    BusKind::Wildlife => {
                        el += l * self.wildlife_gain;
                        er += r * self.wildlife_gain;
                    }
                    BusKind::Sfx => {
                        sl += l;
                        sr_s += r;
                    }
                    BusKind::Water => {
                        wl += l;
                        wr += r;
                    }
                }
                v.pos += v.rate;
            }

            let water_l = wl * self.water_gain;
            let water_r = wr * self.water_gain;
            let weath_l = el * self.weather_gain;
            let weath_r = er * self.weather_gain;
            let sfx_l = sl * 0.8;
            let sfx_r = sr_s * 0.8;

            let rev_in_l = weath_l * 0.18 + sfx_l * 0.12;
            let rev_in_r = weath_r * 0.18 + sfx_r * 0.12;
            let (rl, rr) = self.reverb.process(rev_in_l, rev_in_r);

            let raw_l = (water_l + weath_l + sfx_l + rl * 0.55) * self.master_gain;
            let raw_r = (water_r + weath_r + sfx_r + rr * 0.55) * self.master_gain;

            // Soft limiter (prevents clipping while preserving warmth)
            let fl = raw_l.tanh();
            let fr = raw_r.tanh();

            let base = frame * channels;
            if channels == 1 {
                out[base] = (fl + fr) * 0.5;
            } else {
                out[base] = fl;
                out[base + 1] = fr;
                for c in 2..channels {
                    out[base + c] = 0.0;
                }
            }
        }

        // Prune finished voices & silent loops
        self.tones.retain(|v| v.sample_idx < v.total_samples);
        self.oneshots.retain(|v| (v.pos as usize) < v.buf.len());
        self.loops.retain(|_, l| l.target_gain > 0.0 || l.gain > 1e-4);
    }
}

pub struct PondAudio {
    assets_dir: Option<PathBuf>,
    state: Option<Arc<Mutex<MixerState>>>,
    #[cfg(not(target_arch = "wasm32"))]
    stream: Option<cpal::Stream>,
    active: bool,
    suspended: bool,
    last_settings: PondSettings,
}

impl PondAudio {
    pub fn new(assets_dir: Option<PathBuf>) -> Self {
        Self {
            assets_dir,
            state: None,
            #[cfg(not(target_arch = "wasm32"))]
            stream: None,
            active: false,
            suspended: false,
            last_settings: PondSettings::default(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn configure(&mut self, settings: &PondSettings) {
        self.last_settings = settings.clone();
        self.apply_settings_to_mixer();
    }

    fn apply_settings_to_mixer(&mut self) {
        let Some(state) = &self.state else {
            return;
        };
        let Ok(mut m) = state.lock() else {
            return;
        };
        let s = &self.last_settings;
        let scene_changed = m.season != s.season
            || m.weather != s.weather
            || m.night != s.night
            || m.weather_sound_on != s.weather_sound;
        m.season = s.season;
        m.weather = s.weather;
        m.night = s.night;
        m.rain = s.rain_amount.clamp(0.0, 1.0) as f32;
        m.sfx_on = s.sfx;
        m.weather_sound_on = s.weather_sound;
        m.master_target = if self.active && !self.suspended {
            s.volume.clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        m.water_target = if s.water {
            (s.water_vol.clamp(0.0, 1.0) as f32) * 0.7
        } else {
            0.0
        };
        m.weather_target = if s.weather_sound {
            (s.weather_vol.clamp(0.0, 1.0) as f32) * 0.85
        } else {
            0.0
        };
        m.wildlife_target = if matches!(s.weather, Weather::Rain | Weather::Snow) || s.season == Season::Winter {
            0.0
        } else {
            1.0
        };
        m.active = self.active && !self.suspended;
        if scene_changed {
            m.next_drop_at = None;
            m.next_bird_at = None;
        }
        m.refresh_loops(s.water, s.weather_sound);
    }

    /// Enable or disable sound. Dropping the stream when off guarantees 0% audio CPU usage.
    pub fn set_active(&mut self, on: bool) {
        if self.active == on {
            return;
        }
        self.active = on;
        self.sync_stream();
    }

    /// Suspend audio completely when wallpaper is occluded / screen off / paused.
    pub fn set_suspended(&mut self, suspended: bool) {
        if self.suspended == suspended {
            return;
        }
        self.suspended = suspended;
        self.sync_stream();
    }

    fn sync_stream(&mut self) {
        let should_run = self.active && !self.suspended;
        if !should_run {
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.stream = None; // Hardware audio thread stopped -> 0% CPU!
            }
            self.apply_settings_to_mixer();
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.stream.is_none() {
            if let Err(e) = self.start_cpal_stream() {
                eprintln!("[moyu-audio] failed to start audio device: {e}");
                return;
            }
        }
        self.apply_settings_to_mixer();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn start_cpal_stream(&mut self) -> Result<(), String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "no default output audio device".to_string())?;
        let supported = device
            .default_output_config()
            .map_err(|e| format!("default_output_config: {e}"))?;
        let sample_rate = supported.sample_rate().0;
        let channels = supported.channels() as usize;

        if self.state.is_none() {
            self.state = Some(Arc::new(Mutex::new(MixerState::new(
                sample_rate,
                self.assets_dir.as_deref(),
            ))));
        }
        let state = self.state.clone().unwrap();

        let err_fn = |err| eprintln!("[moyu-audio] stream error: {err}");
        let config: cpal::StreamConfig = supported.clone().into();
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => device.build_output_stream(
                &config,
                move |data: &mut [f32], _| {
                    if let Ok(mut m) = state.lock() {
                        m.render_interleaved(data, channels);
                    } else {
                        data.fill(0.0);
                    }
                },
                err_fn,
                None,
            ),
            cpal::SampleFormat::I16 => {
                let mut scratch = Vec::new();
                device.build_output_stream(
                    &config,
                    move |data: &mut [i16], _| {
                        scratch.resize(data.len(), 0.0f32);
                        if let Ok(mut m) = state.lock() {
                            m.render_interleaved(&mut scratch, channels);
                        } else {
                            scratch.fill(0.0);
                        }
                        for (o, &s) in data.iter_mut().zip(scratch.iter()) {
                            *o = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
                        }
                    },
                    err_fn,
                    None,
                )
            }
            cpal::SampleFormat::U16 => {
                let mut scratch = Vec::new();
                device.build_output_stream(
                    &config,
                    move |data: &mut [u16], _| {
                        scratch.resize(data.len(), 0.0f32);
                        if let Ok(mut m) = state.lock() {
                            m.render_interleaved(&mut scratch, channels);
                        } else {
                            scratch.fill(0.0);
                        }
                        for (o, &s) in data.iter_mut().zip(scratch.iter()) {
                            *o = ((s.clamp(-1.0, 1.0) * 0.5 + 0.5) * 65535.0) as u16;
                        }
                    },
                    err_fn,
                    None,
                )
            }
            other => return Err(format!("unsupported sample format: {other:?}")),
        }
        .map_err(|e| format!("build_output_stream: {e}"))?;

        stream.play().map_err(|e| format!("stream.play: {e}"))?;
        self.stream = Some(stream);
        Ok(())
    }

    pub fn thunder_after(&mut self, delay: f64, strength: f64) {
        if !self.active || self.suspended || !self.last_settings.weather_sound {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        if let Ok(mut m) = state.lock() {
            if let Some(buf) = m.buffers.get("rumble").cloned() {
                let fade_in = m.rand_f32(0.8, 2.0) * m.sample_rate as f32;
                let sr = m.sample_rate as f32;
                m.oneshots.push(OneShotVoice {
                    buf,
                    delay_samples: (delay.max(0.0) as f32 * sr) as usize,
                    pos: 0.0,
                    rate: 1.0,
                    gain: 0.55 * (0.6 + 0.4 * strength as f32),
                    gl: 0.707,
                    gr: 0.707,
                    fade_in_samples: fade_in,
                    fade_out_start: fade_in,
                    bus: BusKind::Weather,
                });
            }
        }
    }

    pub fn plop(&mut self) {
        if !self.active || self.suspended || !self.last_settings.sfx {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        if let Ok(mut m) = state.lock() {
            for k in 0..4 {
                let dt = k as f32 * m.rand_f32(0.015, 0.05);
                let f = m.rand_f32(700.0, 1300.0);
                let g = m.rand_f32(0.12, 0.22);
                let p = m.rand_f32(-0.4, 0.4);
                m.push_drop(dt, f, g, p, 0.9);
            }
            if let Some(buf) = m.buffers.get("spray").cloned() {
                m.oneshots.push(OneShotVoice {
                    buf,
                    delay_samples: 0,
                    pos: 0.0,
                    rate: 1.0,
                    gain: 0.05,
                    gl: 0.707,
                    gr: 0.707,
                    fade_in_samples: 16.0,
                    fade_out_start: 16.0,
                    bus: BusKind::Sfx,
                });
            }
        }
    }

    pub fn gulp(&mut self) {
        if !self.active || self.suspended || !self.last_settings.sfx {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        if let Ok(mut m) = state.lock() {
            let f = m.rand_f32(260.0, 380.0);
            let p = m.rand_f32(-0.3, 0.3);
            m.push_drop(0.0, f, 0.16, p, 0.5);
        }
    }

    pub fn tap(&mut self) {
        if !self.active || self.suspended || !self.last_settings.sfx {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        if let Ok(mut m) = state.lock() {
            let f = m.rand_f32(520.0, 700.0);
            m.push_drop(0.0, f, 0.20, 0.0, 1.2);
        }
    }

    /// Headless mix test helper (used by unit tests without touching OS audio hardware).
    pub fn test_render_offline(assets_dir: Option<&Path>, settings: &PondSettings, frames: usize) -> Vec<f32> {
        let mut m = MixerState::new(44100, assets_dir);
        m.active = true;
        m.master_gain = 0.45;
        m.master_target = 0.45;
        m.water_gain = 0.14;
        m.water_target = 0.14;
        m.weather_gain = 0.68;
        m.weather_target = 0.68;
        m.season = settings.season;
        m.weather = settings.weather;
        m.night = settings.night;
        m.rain = settings.rain_amount as f32;
        m.refresh_loops(true, true);
        m.push_drop(0.0, 620.0, 0.2, 0.0, 1.0);
        let mut out = vec![0.0f32; frames * 2];
        m.render_interleaved(&mut out, 2);
        out
    }
}

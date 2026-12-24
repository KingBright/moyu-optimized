use crate::canvas::{IconKind, Rect, TextStyle, UiCanvas, hex_rgba, rgba};
use crate::weather::{WeatherClient, WeatherEvent};
use chrono::{Datelike, Local, Timelike};
use cosmic_text::Align;
use moyu_art::{Sprite, fish_sprite, turtle_sprites};
use moyu_core::{
    BODY_HALF, BODY_LEFT, BODY_WIDTH, DisplayMode, Fish, FishSpeciesGroup, KOI_SIZE_MAX,
    KOI_SIZE_MIN, LcgRng, Location, PALETTES, PaintMark, PondSettings, PondSimulation,
    QualityPreset, ScreenMode, Season, TURTLE_LIMIT, TURTLE_SIZE_MAX, TURTLE_SIZE_MIN,
    TURTLE_SPECIES, TurtleConfig, Weather, parse_hex_rgb,
};
use moyu_scene::PondScene;
use std::collections::HashMap;
use std::path::Path;
use tiny_skia::Pixmap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTab {
    Fish,
    Turtles,
    Weather,
    Settings,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UiAction {
    ToggleFeed,
    ToggleSound,
    ToggleZen,
    SeasonChanged(Season),
    WeatherChanged,
    SettingsChanged,
    FishSpriteChanged(usize),
    FishCollectionChanged,
    TurtlesChanged,
    SaveNow,
}

#[derive(Debug, Clone, PartialEq)]
enum HitId {
    CardFeed,
    CardPanel(PanelTab),
    CardSound,
    CardZen,
    CardToggle,
    ExitZen,
    PanelScrim,
    PanelBody,
    PanelClose,
    PanelTabBtn(PanelTab),
    // Fish panel
    FishPreviewCanvas,
    FishBrushColor(usize),
    FishBrushClear,
    FishPalette(usize),
    FishNameInput,
    FishSizeSlider,
    FishRandomSeed,
    FishSubmit,
    FishSelectItem(usize),
    FishReleaseItem(usize),
    // Turtles panel
    TurtleSpecies(usize),
    TurtleShowToggle,
    TurtleAdd,
    TurtleRemove(usize),
    TurtleSizeSlider(usize),
    // Weather panel
    SeasonCard(Season),
    WeatherBtn(Weather),
    NightToggle,
    RainSlider,
    SnowSlider,
    CityInput,
    CitySearchBtn,
    CityPick(usize),
    ManualWeatherBtn,
    // Settings panel
    QualityBtn(QualityPreset),
    ScreenModeBtn(ScreenMode),
    DisplayModeBtn(DisplayMode),
    SpeedSlider,
    ToggleSetting(&'static str),
    VolumeSlider(&'static str),
}

struct HitTarget {
    rect: Rect,
    id: HitId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextFocus {
    None,
    FishName,
    CityQuery,
}

const BRUSH_COLORS: [(&str, &str); 5] = [
    ("朱砂", "#c8462c"),
    ("墨黑", "#202728"),
    ("鎏金", "#d89c32"),
    ("月白", "#f5f1e4"),
    ("苍青", "#3b6b68"),
];

pub struct PondUi {
    canvas: UiCanvas,
    pub wallpaper_only: bool,
    pub zen_mode: bool,
    pub open_panel: Option<PanelTab>,
    pub card_collapsed: bool,
    fold_t: f32, // 0.0 = expanded card, 1.0 = folded capsule pill
    idle_secs: f32,

    // Toast
    toast_text: String,
    toast_ttl: f32,

    // Pointer & interaction state
    pointer: [f32; 2],
    hovered: Option<HitId>,
    dragging_slider: Option<(HitId, Rect)>,
    painting_fish: bool,
    scroll_y: f32,
    max_scroll: f32,
    focus: TextFocus,

    // Fish editor draft
    editing_fish_idx: Option<usize>,
    draft_name: String,
    draft_palette: usize,
    draft_size: f64,
    draft_seed: u32,
    draft_marks: Vec<PaintMark>,
    brush_idx: usize,
    armed_release_idx: Option<usize>,
    preview_pixmap: Option<Pixmap>,
    preview_dirty: bool,
    fish_thumbs: HashMap<(usize, u32, usize), Pixmap>,

    // Turtle preview cache
    turtle_previews: Vec<Pixmap>,

    // Season thumbnails (loaded from assets/pond-*-thumb.jpg)
    season_thumbs: HashMap<Season, Pixmap>,

    // Weather sync
    pub weather_client: WeatherClient,
    city_query: String,

    // Hit targets generated on last draw
    hits: Vec<HitTarget>,
    preview_rect: Rect,

    // Dirty tracking for zero-CPU idle retention
    dirty: bool,
    last_minute_key: (u32, u32, usize, usize),
    pub anim_time: f32,
    pub daily_fed: u32,
}

impl PondUi {
    pub fn new(width: f32, height: f32, scale: f32, assets_dir: Option<&Path>, wallpaper_only: bool) -> Self {
        let mut season_thumbs = HashMap::new();
        if let Some(dir) = assets_dir {
            for (s, file) in [
                (Season::Spring, "pond-spring-thumb.jpg"),
                (Season::Summer, "pond-summer-thumb.jpg"),
                (Season::Autumn, "pond-autumn-thumb.jpg"),
                (Season::Winter, "pond-winter-thumb.jpg"),
            ] {
                if let Ok(img) = image::open(dir.join(file)) {
                    let rgba_img = img.to_rgba8();
                    let (w, h) = rgba_img.dimensions();
                    if let Some(pm) = pixmap_from_straight_rgba(w, h, &rgba_img.into_raw()) {
                        season_thumbs.insert(s, pm);
                    }
                }
            }
        }

        // Pre-render the 4 turtle species thumbnails once
        let mut turtle_previews = Vec::with_capacity(4);
        for v in 0..4 {
            let turtle_map = turtle_sprites(v, 3.0);
            let key = format!("turtle{v}_shell");
            if let Some(sp) = turtle_map.get(&key) {
                if let Some(pm) = pixmap_from_sprite(sp) {
                    turtle_previews.push(pm);
                }
            }
        }

        Self {
            canvas: UiCanvas::new(width, height, scale),
            wallpaper_only,
            zen_mode: false,
            open_panel: None,
            card_collapsed: false,
            fold_t: 0.0,
            idle_secs: 0.0,
            toast_text: String::new(),
            toast_ttl: 0.0,
            pointer: [-1000.0, -1000.0],
            hovered: None,
            dragging_slider: None,
            painting_fish: false,
            scroll_y: 0.0,
            max_scroll: 0.0,
            focus: TextFocus::None,
            editing_fish_idx: None,
            draft_name: "新鲤".into(),
            draft_palette: 0,
            draft_size: 0.86,
            draft_seed: 202604,
            draft_marks: Vec::new(),
            brush_idx: 0,
            armed_release_idx: None,
            preview_pixmap: None,
            preview_dirty: true,
            fish_thumbs: HashMap::new(),
            turtle_previews,
            season_thumbs,
            weather_client: WeatherClient::new(),
            city_query: String::new(),
            hits: Vec::with_capacity(96),
            preview_rect: Rect::default(),
            dirty: true,
            last_minute_key: (99, 99, 0, 0),
            anim_time: 0.0,
            daily_fed: 0,
        }
    }

    pub fn resize(&mut self, width: f32, height: f32, scale: f32) {
        if (self.canvas.width - width).abs() > 0.5
            || (self.canvas.height - height).abs() > 0.5
            || (self.canvas.scale - scale).abs() > 0.01
        {
            self.canvas.resize(width, height, scale);
            self.dirty = true;
        }
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast_text = msg.into();
        self.toast_ttl = 2.6;
        self.dirty = true;
    }

    pub fn open_panel(&mut self, tab: PanelTab, sim: &PondSimulation) {
        self.open_panel = Some(tab);
        self.scroll_y = 0.0;
        self.armed_release_idx = None;
        self.focus = TextFocus::None;
        if tab == PanelTab::Fish {
            if self.editing_fish_idx.is_none() && !sim.fish.is_empty() {
                self.load_draft_new();
            }
            self.preview_dirty = true;
        }
        self.dirty = true;
    }

    pub fn close_panel(&mut self) {
        if self.open_panel.is_some() {
            self.open_panel = None;
            self.focus = TextFocus::None;
            self.dragging_slider = None;
            self.painting_fish = false;
            self.dirty = true;
        }
    }

    fn load_draft_new(&mut self) {
        self.editing_fish_idx = None;
        self.draft_name = "锦鲤".into();
        self.draft_palette = 0;
        self.draft_size = 0.85;
        self.draft_seed = self.draft_seed.wrapping_mul(1664525).wrapping_add(1013904223);
        self.draft_marks.clear();
        self.preview_dirty = true;
    }

    fn load_draft_from_fish(&mut self, idx: usize, f: &Fish) {
        self.editing_fish_idx = Some(idx);
        self.draft_name = f.name.clone();
        self.draft_palette = f.palette;
        self.draft_size = f.size;
        self.draft_seed = f.seed;
        self.draft_marks = f.marks.clone();
        self.preview_dirty = true;
    }

    fn ensure_preview_sprite(&mut self) {
        if !self.preview_dirty && self.preview_pixmap.is_some() {
            return;
        }
        let mut rng = LcgRng::new(self.draft_seed.max(1));
        let mut dummy = Fish::create(0, &mut rng, 0);
        dummy.name = self.draft_name.clone();
        dummy.palette = self.draft_palette;
        dummy.size = self.draft_size;
        dummy.base_size = self.draft_size;
        dummy.seed = self.draft_seed;
        dummy.marks = self.draft_marks.clone();
        let sp = fish_sprite(&dummy, 4.0);
        self.preview_pixmap = pixmap_from_sprite(&sp);
        self.preview_dirty = false;
    }

    /// Per-frame tick (advances smooth fold morph, toast fade, weather sync polling).
    pub fn tick(
        &mut self,
        dt: f32,
        now_secs: f64,
        settings: &mut PondSettings,
        actions: &mut Vec<UiAction>,
    ) {
        self.anim_time += dt;

        // Poll async Open-Meteo results
        if let Some(ev) = self.weather_client.poll() {
            self.dirty = true;
            match ev {
                WeatherEvent::Cities(Ok(list)) => {
                    if list.is_empty() {
                        self.show_toast("未找到匹配城市");
                    }
                }
                WeatherEvent::Cities(Err(e)) => self.show_toast(e),
                WeatherEvent::Report(Ok(rep)) => {
                    if settings.auto_weather {
                        settings.weather = rep.weather;
                        settings.night = !rep.is_day;
                        if rep.weather == Weather::Rain {
                            settings.rain_amount = rep.rain_intensity as f64;
                        } else if rep.weather == Weather::Snow {
                            settings.snow_amount = rep.snow_intensity as f64;
                        }
                        actions.push(UiAction::WeatherChanged);
                        actions.push(UiAction::SaveNow);
                    }
                    self.show_toast(format!("已同步 {} 天气 · {:.0}°C", rep.city, rep.temp_c));
                }
                WeatherEvent::Report(Err(e)) => self.show_toast(e),
            }
        }

        // Auto-sync weather every 15 minutes when configured
        if settings.auto_weather {
            if let Some(loc) = &settings.location {
                if self.weather_client.should_auto_sync(now_secs) {
                    self.weather_client.sync_city(&loc.name, loc.latitude, loc.longitude, now_secs);
                }
            }
        }

        // Idle auto-fold after 30s when no panel is open
        if !self.wallpaper_only && !self.zen_mode && self.open_panel.is_none() && !self.card_collapsed {
            self.idle_secs += dt;
            if self.idle_secs >= 30.0 {
                self.card_collapsed = true;
                settings.card_collapsed = true;
                self.dirty = true;
            }
        }

        // Smooth morph between expanded card (0.0) and capsule pill (1.0)
        let target_fold = if self.card_collapsed { 1.0 } else { 0.0 };
        if (self.fold_t - target_fold).abs() > 0.002 {
            let speed = if self.card_collapsed { 6.0 } else { 5.2 };
            self.fold_t += (target_fold - self.fold_t) * (dt * speed).min(1.0);
            if (self.fold_t - target_fold).abs() <= 0.004 {
                self.fold_t = target_fold;
            }
            self.dirty = true;
        }

        // Toast fade-out
        if self.toast_ttl > 0.0 {
            self.toast_ttl = (self.toast_ttl - dt).max(0.0);
            if self.toast_ttl < 0.35 || self.toast_ttl == 0.0 {
                self.dirty = true;
            }
        }

        // Check if clock minute or fish/fed count changed
        let now = Local::now();
        let mkey = (now.hour(), now.minute(), self.daily_fed as usize, settings.season as usize);
        if mkey != self.last_minute_key {
            self.last_minute_key = mkey;
            self.dirty = true;
        }
    }

    pub fn has_visible_content(&self, settings: &PondSettings, scene: &PondScene) -> bool {
        if self.wallpaper_only {
            return settings.names || settings.turtle_names || (settings.chat && !scene.chats.is_empty());
        }
        true
    }

    /// Re-renders UI Pixmap ONLY when dirty (or on-pond labels/chat move).
    /// Returns `Some((px_w, px_h, premul_rgba_bytes))` when GPU overlay texture should be uploaded.
    pub fn render_if_dirty(
        &mut self,
        settings: &PondSettings,
        sim: &PondSimulation,
        scene: &PondScene,
    ) -> Option<(u32, u32, &[u8])> {
        let has_dynamic_labels =
            settings.names || settings.turtle_names || (settings.chat && !scene.chats.is_empty());
        if !self.dirty && !has_dynamic_labels {
            return None;
        }
        self.dirty = false;
        self.render_now(settings, sim, scene);
        let (w, h) = self.canvas.pixel_size();
        Some((w, h, self.canvas.bytes()))
    }

    /// Force an immediate full UI rasterization (used by tests & screenshot verification).
    pub fn render_now(&mut self, settings: &PondSettings, sim: &PondSimulation, scene: &PondScene) {
        self.canvas.clear();
        self.hits.clear();

        // 1. On-pond labels (fish names, turtle names, friend chat bubble)
        self.draw_pond_labels(settings, sim, scene);

        if self.wallpaper_only {
            return;
        }

        // 2. Zen mode vs Corner Card/Pill
        if self.zen_mode {
            self.draw_zen_exit(settings.night);
        } else {
            self.draw_corner_widget(settings, sim);
        }

        // 3. Toast notification
        if self.toast_ttl > 0.0 && !self.toast_text.is_empty() {
            self.draw_toast();
        }

        // 4. Open modal rice-paper panel
        if let Some(tab) = self.open_panel {
            self.draw_modal_panel(tab, settings, sim);
        }
    }

    // ==================== Input Handling ====================

    pub fn handle_pointer_move(
        &mut self,
        x: f32,
        y: f32,
        settings: &mut PondSettings,
        sim: &mut PondSimulation,
        actions: &mut Vec<UiAction>,
    ) -> bool {
        self.pointer = [x, y];

        if let Some((id, rect)) = self.dragging_slider.clone() {
            self.apply_slider_drag(&id, rect, x, settings, actions);
            self.dirty = true;
            return true;
        }

        if self.painting_fish && self.preview_rect.contains(x, y) {
            self.paint_mark_at(x, y, sim, actions);
            return true;
        }

        let new_hover = self.hit_test(x, y);
        if new_hover != self.hovered {
            self.hovered = new_hover.clone();
            self.dirty = true;
        }
        self.open_panel.is_some() || new_hover.is_some()
    }

    pub fn handle_pointer_down(
        &mut self,
        x: f32,
        y: f32,
        now_secs: f64,
        settings: &mut PondSettings,
        sim: &mut PondSimulation,
        actions: &mut Vec<UiAction>,
    ) -> bool {
        self.pointer = [x, y];
        self.idle_secs = 0.0;

        let Some(hit) = self.hit_test(x, y) else {
            if self.open_panel.is_some() {
                self.close_panel();
                return true;
            }
            return false;
        };

        let hit_rect = self
            .hits
            .iter()
            .rev()
            .find(|h| h.id == hit)
            .map(|h| h.rect)
            .unwrap_or_default();

        self.focus = TextFocus::None;

        match hit {
            HitId::CardFeed => {
                settings.feed_mode = !settings.feed_mode;
                actions.push(UiAction::ToggleFeed);
                self.show_toast(if settings.feed_mode { "已切换为投喂模式" } else { "已切换为戏水模式" });
            }
            HitId::CardPanel(tab) => {
                if self.open_panel == Some(tab) {
                    self.close_panel();
                } else {
                    self.open_panel(tab, sim);
                }
            }
            HitId::CardSound => {
                settings.sound_on = !settings.sound_on;
                actions.push(UiAction::ToggleSound);
                actions.push(UiAction::SaveNow);
                self.show_toast(if settings.sound_on { "池畔风声已开启" } else { "已静音" });
            }
            HitId::CardZen => {
                self.zen_mode = true;
                self.open_panel = None;
                actions.push(UiAction::ToggleZen);
                self.dirty = true;
            }
            HitId::ExitZen => {
                self.zen_mode = false;
                actions.push(UiAction::ToggleZen);
                self.dirty = true;
            }
            HitId::CardToggle => {
                self.card_collapsed = !self.card_collapsed;
                settings.card_collapsed = self.card_collapsed;
                actions.push(UiAction::SaveNow);
                self.dirty = true;
            }
            HitId::PanelScrim | HitId::PanelClose => {
                self.close_panel();
            }
            HitId::PanelBody => {}
            HitId::PanelTabBtn(tab) => {
                self.open_panel(tab, sim);
            }

            // ---- Fish panel ----
            HitId::FishPreviewCanvas => {
                self.painting_fish = true;
                self.paint_mark_at(x, y, sim, actions);
            }
            HitId::FishBrushColor(i) => {
                self.brush_idx = i;
                self.dirty = true;
            }
            HitId::FishBrushClear => {
                self.draft_marks.clear();
                self.preview_dirty = true;
                if let Some(idx) = self.editing_fish_idx {
                    if let Some(f) = sim.fish.get_mut(idx) {
                        f.marks.clear();
                        actions.push(UiAction::FishSpriteChanged(idx));
                        actions.push(UiAction::SaveNow);
                    }
                }
                self.dirty = true;
            }
            HitId::FishPalette(p) => {
                self.draft_palette = p;
                self.preview_dirty = true;
                self.dirty = true;
            }
            HitId::FishNameInput => {
                self.focus = TextFocus::FishName;
                self.dirty = true;
            }
            HitId::FishSizeSlider => {
                self.dragging_slider = Some((HitId::FishSizeSlider, hit_rect));
                self.apply_slider_drag(&HitId::FishSizeSlider, hit_rect, x, settings, actions);
                self.dirty = true;
            }
            HitId::FishRandomSeed => {
                self.draft_seed = self.draft_seed.wrapping_mul(1664525).wrapping_add(1013904223);
                self.preview_dirty = true;
                self.dirty = true;
            }
            HitId::FishSubmit => {
                let name = if self.draft_name.trim().is_empty() {
                    PALETTES[self.draft_palette].name.to_string()
                } else {
                    self.draft_name.trim().to_string()
                };
                if let Some(idx) = self.editing_fish_idx {
                    if let Some(f) = sim.fish.get_mut(idx) {
                        f.name = name.clone();
                        f.palette = self.draft_palette;
                        f.size = self.draft_size;
                        f.base_size = self.draft_size;
                        f.seed = self.draft_seed;
                        f.marks = self.draft_marks.clone();
                        self.fish_thumbs.clear();
                        actions.push(UiAction::FishSpriteChanged(idx));
                        actions.push(UiAction::SaveNow);
                        self.show_toast(format!("已更新锦鲤「{name}」"));
                    }
                } else if sim.fish.len() < 60 {
                    let now_ms = Local::now().timestamp_millis();
                    let mut rng = LcgRng::new(self.draft_seed.max(1));
                    let mut new_fish = Fish::create(sim.fish.len(), &mut rng, now_ms);
                    new_fish.id = format!("koi-{now_ms}");
                    new_fish.name = name.clone();
                    new_fish.palette = self.draft_palette;
                    new_fish.size = self.draft_size;
                    new_fish.base_size = self.draft_size;
                    new_fish.seed = self.draft_seed;
                    new_fish.marks = self.draft_marks.clone();
                    sim.fish.push(new_fish);
                    self.fish_thumbs.clear();
                    actions.push(UiAction::FishCollectionChanged);
                    actions.push(UiAction::SaveNow);
                    self.show_toast(format!("已放入新锦鲤「{name}」"));
                    self.load_draft_new();
                } else {
                    self.show_toast("池塘已满 60 尾锦鲤");
                }
                self.dirty = true;
            }
            HitId::FishSelectItem(idx) => {
                if let Some(f) = sim.fish.get(idx).cloned() {
                    self.load_draft_from_fish(idx, &f);
                    self.armed_release_idx = None;
                    self.dirty = true;
                }
            }
            HitId::FishReleaseItem(idx) => {
                if sim.fish.len() <= 1 {
                    self.show_toast("池塘里至少留一尾锦鲤作伴吧");
                } else if self.armed_release_idx == Some(idx) {
                    if idx < sim.fish.len() {
                        let name = sim.fish.remove(idx).name;
                        self.editing_fish_idx = None;
                        self.armed_release_idx = None;
                        self.fish_thumbs.clear();
                        actions.push(UiAction::FishCollectionChanged);
                        actions.push(UiAction::SaveNow);
                        self.show_toast(format!("「{name}」已游向远方"));
                    }
                } else {
                    self.armed_release_idx = Some(idx);
                    self.show_toast("再点一次确认放生");
                }
                self.dirty = true;
            }

            // ---- Turtles panel ----
            HitId::TurtleShowToggle => {
                settings.turtles = !settings.turtles;
                actions.push(UiAction::TurtlesChanged);
                actions.push(UiAction::SaveNow);
                self.dirty = true;
            }
            HitId::TurtleSpecies(v) => {
                if let Some(first) = settings.turtle_collection.first_mut() {
                    first.variant = v;
                    actions.push(UiAction::TurtlesChanged);
                    actions.push(UiAction::SaveNow);
                    self.dirty = true;
                }
            }
            HitId::TurtleAdd => {
                if settings.turtle_collection.len() < TURTLE_LIMIT {
                    let v = settings.turtle_collection.len() % TURTLE_SPECIES.len();
                    let idx = settings.turtle_collection.len() + 1;
                    settings.turtle_collection.push(TurtleConfig {
                        id: format!("turtle-{}", Local::now().timestamp_millis()),
                        variant: v,
                        name: format!("小龟{idx}"),
                        size: 0.9,
                    });
                    actions.push(UiAction::TurtlesChanged);
                    actions.push(UiAction::SaveNow);
                    self.show_toast("池塘迎来了一只新小龟");
                } else {
                    self.show_toast("池塘里小龟已经够热闹啦");
                }
                self.dirty = true;
            }
            HitId::TurtleRemove(i) => {
                if i < settings.turtle_collection.len() {
                    settings.turtle_collection.remove(i);
                    actions.push(UiAction::TurtlesChanged);
                    actions.push(UiAction::SaveNow);
                    self.dirty = true;
                }
            }
            HitId::TurtleSizeSlider(i) => {
                let id = HitId::TurtleSizeSlider(i);
                self.dragging_slider = Some((id.clone(), hit_rect));
                self.apply_slider_drag(&id, hit_rect, x, settings, actions);
                self.dirty = true;
            }

            // ---- Weather panel ----
            HitId::SeasonCard(season) => {
                if settings.season != season {
                    settings.season = season;
                    settings.follow_date = false;
                    actions.push(UiAction::SeasonChanged(season));
                    actions.push(UiAction::SaveNow);
                }
                self.dirty = true;
            }
            HitId::WeatherBtn(w) => {
                settings.weather = w;
                settings.auto_weather = false;
                actions.push(UiAction::WeatherChanged);
                actions.push(UiAction::SaveNow);
                self.dirty = true;
            }
            HitId::NightToggle => {
                settings.night = !settings.night;
                settings.auto_weather = false;
                actions.push(UiAction::WeatherChanged);
                actions.push(UiAction::SaveNow);
                self.dirty = true;
            }
            HitId::RainSlider => {
                self.dragging_slider = Some((HitId::RainSlider, hit_rect));
                self.apply_slider_drag(&HitId::RainSlider, hit_rect, x, settings, actions);
                self.dirty = true;
            }
            HitId::SnowSlider => {
                self.dragging_slider = Some((HitId::SnowSlider, hit_rect));
                self.apply_slider_drag(&HitId::SnowSlider, hit_rect, x, settings, actions);
                self.dirty = true;
            }
            HitId::CityInput => {
                self.focus = TextFocus::CityQuery;
                self.dirty = true;
            }
            HitId::CitySearchBtn => {
                if !self.city_query.trim().is_empty() {
                    self.weather_client.search_city(&self.city_query.clone());
                    self.dirty = true;
                }
            }
            HitId::CityPick(idx) => {
                if let Some(c) = self.weather_client.results.get(idx).cloned() {
                    settings.location = Some(Location {
                        name: c.name.clone(),
                        latitude: c.lat,
                        longitude: c.lon,
                    });
                    settings.auto_weather = true;
                    self.weather_client.sync_city(&c.name, c.lat, c.lon, now_secs);
                    actions.push(UiAction::SaveNow);
                    self.show_toast(format!("正在同步 {} 实时天气...", c.name));
                    self.dirty = true;
                }
            }
            HitId::ManualWeatherBtn => {
                settings.auto_weather = false;
                actions.push(UiAction::SaveNow);
                self.show_toast("已切回随心天气");
                self.dirty = true;
            }

            // ---- Settings panel ----
            HitId::QualityBtn(q) => {
                settings.quality = q;
                actions.push(UiAction::SettingsChanged);
                actions.push(UiAction::SaveNow);
                self.dirty = true;
            }
            HitId::ScreenModeBtn(m) => {
                settings.screen_mode = m;
                settings.screen_mode_set = true;
                actions.push(UiAction::SettingsChanged);
                actions.push(UiAction::SaveNow);
                self.dirty = true;
            }
            HitId::DisplayModeBtn(d) => {
                settings.display_mode = d;
                actions.push(UiAction::SettingsChanged);
                actions.push(UiAction::SaveNow);
                self.dirty = true;
            }
            HitId::SpeedSlider => {
                self.dragging_slider = Some((HitId::SpeedSlider, hit_rect));
                self.apply_slider_drag(&HitId::SpeedSlider, hit_rect, x, settings, actions);
                self.dirty = true;
            }
            HitId::ToggleSetting(key) => {
                match key {
                    "crabs" => settings.crabs = !settings.crabs,
                    "butterflies" => settings.butterflies = !settings.butterflies,
                    "names" => settings.names = !settings.names,
                    "turtle_names" => settings.turtle_names = !settings.turtle_names,
                    "chat" => settings.chat = !settings.chat,
                    "water" => settings.water = !settings.water,
                    "weather_sound" => settings.weather_sound = !settings.weather_sound,
                    "sfx" => settings.sfx = !settings.sfx,
                    _ => {}
                }
                actions.push(UiAction::SettingsChanged);
                actions.push(UiAction::SaveNow);
                self.dirty = true;
            }
            HitId::VolumeSlider(key) => {
                let id = HitId::VolumeSlider(key);
                self.dragging_slider = Some((id.clone(), hit_rect));
                self.apply_slider_drag(&id, hit_rect, x, settings, actions);
                self.dirty = true;
            }
        }
        true
    }

    pub fn handle_pointer_up(&mut self) {
        self.dragging_slider = None;
        self.painting_fish = false;
    }

    pub fn handle_scroll(&mut self, delta_y: f32) -> bool {
        if self.open_panel.is_some() {
            self.scroll_y = (self.scroll_y - delta_y).clamp(0.0, self.max_scroll);
            self.dirty = true;
            return true;
        }
        false
    }

    pub fn handle_text_input(&mut self, text: &str) -> bool {
        match self.focus {
            TextFocus::FishName => {
                for ch in text.chars() {
                    if !ch.is_control() && self.draft_name.chars().count() < 12 {
                        self.draft_name.push(ch);
                    }
                }
                self.dirty = true;
                true
            }
            TextFocus::CityQuery => {
                for ch in text.chars() {
                    if !ch.is_control() && self.city_query.chars().count() < 24 {
                        self.city_query.push(ch);
                    }
                }
                self.dirty = true;
                true
            }
            TextFocus::None => false,
        }
    }

    pub fn handle_key_special(&mut self, key: &str) -> bool {
        match key {
            "Escape" => {
                if self.open_panel.is_some() {
                    self.close_panel();
                    return true;
                }
                if self.zen_mode {
                    self.zen_mode = false;
                    self.dirty = true;
                    return true;
                }
                false
            }
            "Backspace" => match self.focus {
                TextFocus::FishName => {
                    self.draft_name.pop();
                    self.dirty = true;
                    true
                }
                TextFocus::CityQuery => {
                    self.city_query.pop();
                    self.dirty = true;
                    true
                }
                TextFocus::None => false,
            },
            "Enter" => {
                if self.focus == TextFocus::CityQuery && !self.city_query.trim().is_empty() {
                    self.weather_client.search_city(&self.city_query.clone());
                    self.dirty = true;
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    fn hit_test(&self, x: f32, y: f32) -> Option<HitId> {
        for h in self.hits.iter().rev() {
            if h.rect.contains(x, y) {
                return Some(h.id.clone());
            }
        }
        None
    }

    fn apply_slider_drag(
        &mut self,
        id: &HitId,
        rect: Rect,
        x: f32,
        settings: &mut PondSettings,
        actions: &mut Vec<UiAction>,
    ) {
        let t = ((x - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0) as f64;
        match id {
            HitId::FishSizeSlider => {
                self.draft_size = KOI_SIZE_MIN + t * (KOI_SIZE_MAX - KOI_SIZE_MIN);
                self.preview_dirty = true;
            }
            HitId::TurtleSizeSlider(i) => {
                if let Some(tc) = settings.turtle_collection.get_mut(*i) {
                    tc.size = TURTLE_SIZE_MIN + t * (TURTLE_SIZE_MAX - TURTLE_SIZE_MIN);
                    actions.push(UiAction::TurtlesChanged);
                }
            }
            HitId::RainSlider => {
                settings.rain_amount = t;
                actions.push(UiAction::WeatherChanged);
            }
            HitId::SnowSlider => {
                settings.snow_amount = t;
                actions.push(UiAction::WeatherChanged);
            }
            HitId::SpeedSlider => {
                settings.speed = 0.4 + t * 1.4;
                actions.push(UiAction::SettingsChanged);
            }
            HitId::VolumeSlider("master") => {
                settings.volume = t;
                actions.push(UiAction::SettingsChanged);
            }
            HitId::VolumeSlider("water") => {
                settings.water_vol = t;
                actions.push(UiAction::SettingsChanged);
            }
            HitId::VolumeSlider("weather") => {
                settings.weather_vol = t;
                actions.push(UiAction::SettingsChanged);
            }
            _ => {}
        }
    }

    fn paint_mark_at(&mut self, x: f32, y: f32, sim: &mut PondSimulation, actions: &mut Vec<UiAction>) {
        // Map preview canvas coordinates to fish body local coordinates (BODY_LEFT..BODY_LEFT+BODY_WIDTH, -BODY_HALF..BODY_HALF)
        let r = self.preview_rect;
        if r.w <= 1.0 || r.h <= 1.0 {
            return;
        }
        let scale = ((r.w - 40.0) / BODY_WIDTH as f32).min((r.h - 24.0) / (BODY_HALF as f32 * 2.0));
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        let bx = (x - cx) / scale + (BODY_LEFT + BODY_WIDTH * 0.5) as f32;
        let by = (y - cy) / scale;
        if bx < BODY_LEFT as f32 || bx > (BODY_LEFT + BODY_WIDTH) as f32 || by.abs() > BODY_HALF as f32 {
            return;
        }
        // Avoid duplicate very-close points
        if let Some(last) = self.draft_marks.last() {
            if ((last.x as f32 - bx).hypot(last.y as f32 - by)) < 1.8 {
                return;
            }
        }
        if self.draft_marks.len() < 120 {
            let color = BRUSH_COLORS[self.brush_idx % BRUSH_COLORS.len()].1.to_string();
            self.draft_marks.push(PaintMark { x: bx as f64, y: by as f64, r: 3.4, color });
            self.preview_dirty = true;
            if let Some(idx) = self.editing_fish_idx {
                if let Some(f) = sim.fish.get_mut(idx) {
                    f.marks = self.draft_marks.clone();
                    actions.push(UiAction::FishSpriteChanged(idx));
                }
            }
            self.dirty = true;
        }
    }

    // ==================== Drawing Components ====================

    fn draw_pond_labels(&mut self, settings: &PondSettings, sim: &PondSimulation, scene: &PondScene) {
        let shadow = rgba(24, 46, 38, 175);
        let text_col = rgba(246, 248, 238, 235);
        if settings.names {
            for f in &sim.fish {
                let x = (f.x * self.canvas.width as f64) as f32;
                let y = (f.y * self.canvas.height as f64) as f32 - 22.0;
                self.canvas.draw_text_shadow(
                    &f.name,
                    Rect::new(x - 45.0, y, 90.0, 18.0),
                    11.0,
                    TextStyle::Sans,
                    Align::Center,
                    text_col,
                    shadow,
                );
            }
        }
        if settings.turtle_names && settings.turtles {
            for t in &scene.turtles {
                let tx = (t.x * self.canvas.width as f64) as f32;
                let ty = (t.y * self.canvas.height as f64) as f32;
                self.canvas.draw_text_shadow(
                    &t.name,
                    Rect::new(tx - 42.0, ty - 24.0, 84.0, 18.0),
                    10.5,
                    TextStyle::Sans,
                    Align::Center,
                    text_col,
                    shadow,
                );
            }
        }
        if settings.chat {
            for chat in &scene.chats {
                if let Some(fa) = sim.fish.iter().find(|f| f.id == chat.fish_a) {
                    let bx = ((fa.x * self.canvas.width as f64) as f32 - 64.0)
                        .clamp(16.0, self.canvas.width - 144.0);
                    let by = ((fa.y * self.canvas.height as f64) as f32 - 52.0).max(16.0);
                    let rect = Rect::new(bx, by, 128.0, 28.0);
                    self.canvas.shadow_rounded_rect(rect, 14.0, 10.0, 3.0, 48);
                    self.canvas.fill_rounded_rect(rect, 14.0, rgba(246, 244, 234, 235), None);
                    self.canvas.stroke_rounded_rect(rect, 14.0, 1.0, rgba(114, 131, 101, 55), None);
                    self.canvas.draw_text(
                        chat.text,
                        Rect::new(rect.x + 8.0, rect.y + 6.0, rect.w - 16.0, 18.0),
                        11.0,
                        TextStyle::Sans,
                        Align::Center,
                        hex_rgba(0x344b40, 255),
                        None,
                    );
                }
            }
        }
    }

    fn draw_zen_exit(&mut self, night: bool) {
        let r = Rect::new(self.canvas.width - 116.0, self.canvas.height - 54.0, 92.0, 32.0);
        let hov = self.hovered == Some(HitId::ExitZen);
        let bg = if night {
            rgba(217, 226, 218, if hov { 225 } else { 145 })
        } else {
            rgba(235, 240, 224, if hov { 235 } else { 150 })
        };
        self.canvas.fill_rounded_rect(r, 9.0, bg, None);
        self.canvas.stroke_rounded_rect(r, 9.0, 1.0, rgba(255, 255, 255, 110), None);
        self.canvas.draw_text(
            "退出沉浸 Esc",
            Rect::new(r.x, r.y + 8.0, r.w, 18.0),
            11.0,
            TextStyle::Sans,
            Align::Center,
            hex_rgba(0x344b40, 255),
            None,
        );
        self.hits.push(HitTarget { rect: r, id: HitId::ExitZen });
    }

    fn draw_toast(&mut self) {
        let alpha = if self.toast_ttl < 0.3 {
            (self.toast_ttl / 0.3).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let tw = (self.toast_text.chars().count() as f32 * 13.0 + 44.0).clamp(140.0, 360.0);
        let r = Rect::new((self.canvas.width - tw) * 0.5, 28.0, tw, 36.0);
        self.canvas.shadow_rounded_rect(r, 11.0, 14.0, 5.0, (52.0 * alpha) as u8);
        self.canvas.fill_rounded_rect(r, 11.0, rgba(246, 244, 232, (242.0 * alpha) as u8), None);
        self.canvas.stroke_rounded_rect(r, 11.0, 1.0, rgba(114, 131, 101, (65.0 * alpha) as u8), None);
        self.canvas.draw_text(
            &self.toast_text,
            Rect::new(r.x + 12.0, r.y + 10.0, r.w - 24.0, 20.0),
            12.0,
            TextStyle::Sans,
            Align::Center,
            hex_rgba(0x344b40, (255.0 * alpha) as u8),
            None,
        );
    }

    fn draw_corner_widget(&mut self, settings: &PondSettings, sim: &PondSimulation) {
        let right = self.canvas.width - 30.0;
        let top = 28.0;
        let now = Local::now();
        let time_str = format!("{:02}:{:02}", now.hour(), now.minute());
        let wd = match now.weekday() {
            chrono::Weekday::Mon => "星期一",
            chrono::Weekday::Tue => "星期二",
            chrono::Weekday::Wed => "星期三",
            chrono::Weekday::Thu => "星期四",
            chrono::Weekday::Fri => "星期五",
            chrono::Weekday::Sat => "星期六",
            chrono::Weekday::Sun => "星期日",
        };
        let date_str = format!("{}月{}日 {}", now.month(), now.day(), wd);

        // Top-right pond meta line (fades out when card collapses)
        if self.fold_t < 0.85 {
            let ma = ((1.0 - self.fold_t / 0.85) * 242.0) as u8;
            let meta_text = format!("{} 尾锦鲤，悠然自得  |  今日投喂 {} 次", sim.fish.len(), self.daily_fed);
            let pill = Rect::new(right - 224.0, 5.0, 224.0, 20.0);
            self.canvas.fill_rounded_rect(pill, 10.0, rgba(24, 46, 38, (ma as f32 * 0.42) as u8), None);
            self.canvas.fill_circle(pill.x + 11.0, pill.y + 10.0, 2.6, rgba(154, 212, 134, ma), None);
            self.canvas.draw_text(
                &meta_text,
                Rect::new(pill.x + 18.0, pill.y + 3.0, pill.w - 26.0, 16.0),
                10.5,
                TextStyle::Sans,
                Align::Right,
                rgba(246, 250, 240, ma),
                None,
            );
        }

        // Smooth morph interpolation between expanded card (282x252, r=14) and capsule pill (250x48, r=24)
        let t = smooth_ease(self.fold_t);
        let card_w = lerp(282.0, 250.0, t);
        let card_h = lerp(252.0, 48.0, t);
        let radius = lerp(14.0, 24.0, t);
        let rect = Rect::new(right - card_w, top, card_w, card_h);

        self.canvas.draw_rice_paper_card(rect, radius, settings.night, true, false);
        let clip = self.canvas.make_clip(rect, radius);

        let w_icon = match settings.weather {
            Weather::Sunny => if settings.night { IconKind::Moon } else { IconKind::Sun },
            Weather::Cloudy => IconKind::Cloud,
            Weather::Rain => IconKind::Rain,
            Weather::Snow => IconKind::Snow,
        };
        let w_label = match (settings.weather, settings.night) {
            (Weather::Sunny, true) => "晴夜",
            (Weather::Sunny, false) => "晴日",
            (Weather::Cloudy, _) => "多云",
            (Weather::Rain, _) => "细雨",
            (Weather::Snow, _) => "落雪",
        };

        if self.fold_t < 0.55 {
            // ---- Expanded Rice-Paper Card ----
            let a = ((1.0 - self.fold_t / 0.55) * 255.0) as u8;
            let ink = hex_rgba(0x344b40, a);
            let muted = hex_rgba(0x6d7f6b, a);
            let icon_c = hex_rgba(0x5e7660, a);
            let pad_x = rect.x + 15.0;
            let inner_w = rect.w - 30.0;

            // Row of 8 crisp circular icon buttons
            let btns: [(IconKind, HitId, bool); 8] = [
                (IconKind::Feed, HitId::CardFeed, settings.feed_mode),
                (IconKind::Fish, HitId::CardPanel(PanelTab::Fish), self.open_panel == Some(PanelTab::Fish)),
                (IconKind::Turtle, HitId::CardPanel(PanelTab::Turtles), self.open_panel == Some(PanelTab::Turtles)),
                (w_icon, HitId::CardPanel(PanelTab::Weather), self.open_panel == Some(PanelTab::Weather)),
                (
                    if settings.sound_on { IconKind::SoundOn } else { IconKind::SoundOff },
                    HitId::CardSound,
                    settings.sound_on,
                ),
                (IconKind::Zen, HitId::CardZen, false),
                (IconKind::Collapse, HitId::CardToggle, false),
                (IconKind::Sliders, HitId::CardPanel(PanelTab::Settings), self.open_panel == Some(PanelTab::Settings)),
            ];
            let step = inner_w / 8.0;
            let row_y = rect.y + 13.0;
            for (i, (ic, id, active)) in btns.into_iter().enumerate() {
                let bx = pad_x + i as f32 * step;
                let br = Rect::new(bx + (step - 28.0) * 0.5, row_y, 28.0, 28.0);
                let hov = self.hovered.as_ref() == Some(&id);
                if active {
                    self.canvas.fill_circle(br.x + 14.0, br.y + 14.0, 13.5, hex_rgba(0x58715c, a), clip.as_ref());
                    self.canvas.draw_icon(ic, br.x + 14.0, br.y + 14.0, 15.5, hex_rgba(0xfffef1, a), clip.as_ref());
                } else {
                    if hov {
                        self.canvas.fill_circle(br.x + 14.0, br.y + 14.0, 13.5, rgba(83, 107, 70, 28), clip.as_ref());
                    }
                    self.canvas.draw_icon(ic, br.x + 14.0, br.y + 14.0, 15.5, icon_c, clip.as_ref());
                }
                self.hits.push(HitTarget { rect: br, id });
            }

            // Large light-weight clock
            self.canvas.draw_text(
                &time_str,
                Rect::new(pad_x, rect.y + 46.0, inner_w, 52.0),
                42.0,
                TextStyle::SansLight,
                Align::Left,
                ink,
                Some(rect),
            );
            // Date & weekday
            self.canvas.draw_text(
                &date_str,
                Rect::new(pad_x + 2.0, rect.y + 102.0, inner_w, 18.0),
                11.0,
                TextStyle::Sans,
                Align::Left,
                muted,
                Some(rect),
            );

            // Season poetic title in Songti serif
            let season_poetic = match settings.season {
                Season::Spring => "春暖花开 · 桃源碧潭",
                Season::Summer => "夏荷映日 · 莲影摇风",
                Season::Autumn => "秋枫落水 · 霜叶浮波",
                Season::Winter => "冬雪寒潭 · 静水观鱼",
            };
            self.canvas.draw_text(
                season_poetic,
                Rect::new(pad_x + 2.0, rect.y + 125.0, inner_w, 20.0),
                12.0,
                TextStyle::SerifMedium,
                Align::Left,
                hex_rgba(0x4c6853, a),
                Some(rect),
            );

            // Weather line
            let wy = rect.y + 153.0;
            self.canvas.draw_icon(w_icon, pad_x + 10.0, wy + 8.0, 17.0, icon_c, clip.as_ref());
            self.canvas.draw_text(
                w_label,
                Rect::new(pad_x + 25.0, wy + 1.0, 90.0, 18.0),
                12.5,
                TextStyle::SansMedium,
                Align::Left,
                ink,
                Some(rect),
            );
            let right_weather = if let Some(rep) = &self.weather_client.last_report {
                if settings.auto_weather {
                    format!("{} · {:.0}°C", rep.city, rep.temp_c)
                } else {
                    "随心天气".into()
                }
            } else {
                "随心天气".into()
            };
            self.canvas.draw_text(
                &right_weather,
                Rect::new(pad_x + 90.0, wy + 2.0, inner_w - 90.0, 18.0),
                11.0,
                TextStyle::Sans,
                Align::Right,
                muted,
                Some(rect),
            );

            // Hairline divider + status foot
            let fy = rect.y + 184.0;
            self.canvas.draw_line(pad_x, fy, pad_x + inner_w, fy, 1.0, rgba(114, 131, 101, 42), clip.as_ref());
            self.canvas.fill_circle(pad_x + 4.0, fy + 18.0, 2.8, hex_rgba(0x749265, a), clip.as_ref());
            let note = match (settings.weather, settings.night) {
                (Weather::Rain, _) => "细雨打荷，青蟹登石",
                (Weather::Snow, _) => "琼芳初落，鱼沉暖水",
                (_, true) => "月照澄潭，星影微摇",
                (Weather::Cloudy, _) => "云影徐移，水色清润",
                _ => "风轻水暖，正宜观鱼",
            };
            self.canvas.draw_text(
                note,
                Rect::new(pad_x + 14.0, fy + 11.0, inner_w - 14.0, 18.0),
                10.5,
                TextStyle::Sans,
                Align::Left,
                muted,
                Some(rect),
            );

            // Bottom subtle hint
            self.canvas.draw_text(
                "轻点水面投喂 · 长按唤鱼 · 双击惊散",
                Rect::new(pad_x, rect.y + 225.0, inner_w, 16.0),
                9.5,
                TextStyle::Sans,
                Align::Center,
                hex_rgba(0x7b8d77, a),
                Some(rect),
            );
        } else {
            // ---- Folded Capsule Pill ----
            let a = (((self.fold_t - 0.55) / 0.45).clamp(0.0, 1.0) * 255.0) as u8;
            let ink = hex_rgba(0x3f564a, a);
            let sub = hex_rgba(0x4d6553, a);
            let ic_c = hex_rgba(0x617a67, a);
            let sep = rgba(114, 131, 101, (48.0 * (a as f32 / 255.0)) as u8);

            let c_clock = Rect::new(rect.x + 6.0, rect.y + 3.0, 62.0, 42.0);
            let c_weath = Rect::new(rect.x + 70.0, rect.y + 3.0, 72.0, 42.0);
            let c_fish = Rect::new(rect.x + 144.0, rect.y + 3.0, 64.0, 42.0);
            let c_exp = Rect::new(rect.x + 208.0, rect.y + 3.0, 38.0, 42.0);

            for (r, id) in [
                (c_clock, HitId::CardToggle),
                (c_weath, HitId::CardPanel(PanelTab::Weather)),
                (c_fish, HitId::CardPanel(PanelTab::Fish)),
                (c_exp, HitId::CardToggle),
            ] {
                if self.hovered.as_ref() == Some(&id) {
                    self.canvas.fill_rounded_rect(r.inset(2.0, 4.0), 14.0, rgba(83, 107, 70, 24), clip.as_ref());
                }
                self.hits.push(HitTarget { rect: r, id });
            }

            // Hairlines
            self.canvas.draw_line(c_weath.x, rect.y + 13.0, c_weath.x, rect.y + 35.0, 1.0, sep, clip.as_ref());
            self.canvas.draw_line(c_fish.x, rect.y + 13.0, c_fish.x, rect.y + 35.0, 1.0, sep, clip.as_ref());

            self.canvas.draw_text(
                &time_str,
                Rect::new(c_clock.x, rect.y + 14.0, c_clock.w, 22.0),
                14.0,
                TextStyle::SansMedium,
                Align::Center,
                ink,
                Some(rect),
            );

            self.canvas.draw_icon(w_icon, c_weath.x + 18.0, rect.y + 24.0, 15.0, ic_c, clip.as_ref());
            self.canvas.draw_text(
                w_label,
                Rect::new(c_weath.x + 28.0, rect.y + 16.0, 40.0, 18.0),
                11.5,
                TextStyle::Sans,
                Align::Left,
                sub,
                Some(rect),
            );

            self.canvas.draw_icon(IconKind::Fish, c_fish.x + 16.0, rect.y + 24.0, 15.0, ic_c, clip.as_ref());
            let fish_txt = format!("{} 尾", sim.fish.len());
            self.canvas.draw_text(
                &fish_txt,
                Rect::new(c_fish.x + 26.0, rect.y + 16.0, 38.0, 18.0),
                11.5,
                TextStyle::Sans,
                Align::Left,
                sub,
                Some(rect),
            );

            self.canvas.draw_icon(IconKind::ChevronDown, c_exp.x + 19.0, rect.y + 24.0, 16.5, ic_c, clip.as_ref());
        }
    }

    // ==================== Modal Rice-Paper Panel ====================

    fn draw_modal_panel(&mut self, tab: PanelTab, settings: &PondSettings, sim: &PondSimulation) {
        let full = Rect::new(0.0, 0.0, self.canvas.width, self.canvas.height);
        // Subtle ink scrim (zero blur GPU cost!)
        self.canvas.fill_rect(full, rgba(25, 59, 52, 88), None);
        self.hits.push(HitTarget { rect: full, id: HitId::PanelScrim });

        let pw = 532.0f32.min(self.canvas.width - 36.0);
        let ph = 640.0f32.min(self.canvas.height - 48.0);
        let panel = Rect::new((self.canvas.width - pw) * 0.5, (self.canvas.height - ph) * 0.5, pw, ph);

        self.canvas.draw_rice_paper_card(panel, 20.0, false, false, true);
        self.hits.push(HitTarget { rect: panel, id: HitId::PanelBody });

        let ink = hex_rgba(0x344b40, 255);
        let muted = hex_rgba(0x85917e, 255);

        // Header
        let (eyebrow, title) = match tab {
            PanelTab::Fish => ("MY KOI COLLECTION", "我的锦鲤"),
            PanelTab::Turtles => ("POND COMPANIONS", "我的乌龟"),
            PanelTab::Weather => ("SEASON & WEATHER", "池塘天气"),
            PanelTab::Settings => ("POND SETTINGS", "池塘设置"),
        };
        let hx = panel.x + 26.0;
        self.canvas.draw_text(eyebrow, Rect::new(hx, panel.y + 20.0, 220.0, 14.0), 8.5, TextStyle::SansMedium, Align::Left, hex_rgba(0x99a08d, 255), None);
        self.canvas.draw_text(title, Rect::new(hx, panel.y + 34.0, 240.0, 34.0), 24.0, TextStyle::SerifMedium, Align::Left, ink, None);

        // Close button
        let close_r = Rect::new(panel.x + panel.w - 52.0, panel.y + 24.0, 30.0, 30.0);
        if self.hovered == Some(HitId::PanelClose) {
            self.canvas.fill_circle(close_r.x + 15.0, close_r.y + 15.0, 15.0, rgba(83, 107, 70, 26), None);
        }
        self.canvas.draw_icon(IconKind::Close, close_r.x + 15.0, close_r.y + 15.0, 17.0, hex_rgba(0x69806a, 255), None);
        self.hits.push(HitTarget { rect: close_r, id: HitId::PanelClose });

        // Top tab switcher bar
        let tabs = [
            (PanelTab::Fish, "锦鲤"),
            (PanelTab::Turtles, "乌龟"),
            (PanelTab::Weather, "天气"),
            (PanelTab::Settings, "设置"),
        ];
        let tab_y = panel.y + 74.0;
        let tab_w = (panel.w - 52.0 - 21.0) / 4.0;
        for (i, (tb, label)) in tabs.into_iter().enumerate() {
            let tr = Rect::new(hx + i as f32 * (tab_w + 7.0), tab_y, tab_w, 30.0);
            let sel = tb == tab;
            let hov = self.hovered == Some(HitId::PanelTabBtn(tb));
            let bg = if sel {
                hex_rgba(0xe3e9d9, 255)
            } else if hov {
                hex_rgba(0xf0f2e6, 255)
            } else {
                rgba(255, 254, 246, 130)
            };
            let bd = if sel { hex_rgba(0x6f8669, 255) } else { hex_rgba(0xdce0d1, 255) };
            self.canvas.fill_rounded_rect(tr, 8.0, bg, None);
            self.canvas.stroke_rounded_rect(tr, 8.0, 1.0, bd, None);
            self.canvas.draw_text(
                label,
                Rect::new(tr.x, tr.y + 7.0, tr.w, 18.0),
                11.5,
                if sel { TextStyle::SansMedium } else { TextStyle::Sans },
                Align::Center,
                if sel { hex_rgba(0x405b48, 255) } else { muted },
                None,
            );
            self.hits.push(HitTarget { rect: tr, id: HitId::PanelTabBtn(tb) });
        }

        // Divider below tabs
        let body_top = panel.y + 114.0;
        self.canvas.draw_line(panel.x + 20.0, body_top, panel.x + panel.w - 20.0, body_top, 1.0, rgba(217, 221, 205, 160), None);

        let content_clip_rect = Rect::new(panel.x + 12.0, body_top + 2.0, panel.w - 24.0, panel.h - (body_top - panel.y) - 16.0);
        let body_x = panel.x + 26.0;
        let body_w = panel.w - 52.0;
        let start_y = body_top + 14.0 - self.scroll_y;

        let content_end_y = match tab {
            PanelTab::Fish => self.draw_fish_panel(body_x, start_y, body_w, content_clip_rect, sim),
            PanelTab::Turtles => self.draw_turtles_panel(body_x, start_y, body_w, content_clip_rect, settings),
            PanelTab::Weather => self.draw_weather_panel(body_x, start_y, body_w, content_clip_rect, settings),
            PanelTab::Settings => self.draw_settings_panel(body_x, start_y, body_w, content_clip_rect, settings),
        };
        let total_h = content_end_y - start_y;
        self.max_scroll = (total_h - content_clip_rect.h + 24.0).max(0.0);
        if self.scroll_y > self.max_scroll {
            self.scroll_y = self.max_scroll;
        }
        // Subtle slim scrollbar indicator when content overflows
        if self.max_scroll > 4.0 {
            let track_h = content_clip_rect.h - 16.0;
            let ratio = (content_clip_rect.h / (total_h + 24.0)).clamp(0.15, 0.9);
            let thumb_h = (track_h * ratio).max(26.0);
            let frac = (self.scroll_y / self.max_scroll).clamp(0.0, 1.0);
            let ty = content_clip_rect.y + 8.0 + frac * (track_h - thumb_h);
            let sb = Rect::new(panel.x + panel.w - 11.0, ty, 3.5, thumb_h);
            self.canvas.fill_rounded_rect(sb, 1.75, rgba(132, 148, 128, 120), None);
        }
    }

    fn draw_fish_panel(
        &mut self,
        x: f32,
        mut y: f32,
        w: f32,
        clip_r: Rect,
        sim: &PondSimulation,
    ) -> f32 {
        let clip = self.canvas.make_clip(clip_r, 8.0);
        let ink = hex_rgba(0x344b40, 255);
        let muted = hex_rgba(0x7c8a76, 255);

        // 1. Live Pond Preview with hand-painting canvas
        self.ensure_preview_sprite();
        let prev = Rect::new(x, y, w, 128.0);
        self.preview_rect = prev;
        self.canvas.fill_radial_pond_preview(prev, 12.0, clip.as_ref());
        if let Some(pm) = self.preview_pixmap.clone() {
            let inset = Rect::new(prev.x + 36.0, prev.y + 12.0, prev.w - 72.0, prev.h - 24.0);
            self.canvas.draw_pixmap_fit(&pm, inset, 0.0, false, clip.as_ref());
        }
        let pal = &PALETTES[self.draft_palette.min(PALETTES.len() - 1)];
        self.canvas.draw_text(
            &format!("{} · 直接在鱼身上拖动落墨手绘", pal.name),
            Rect::new(prev.x + 12.0, prev.y + prev.h - 22.0, prev.w - 24.0, 16.0),
            9.5,
            TextStyle::Sans,
            Align::Left,
            rgba(242, 246, 236, 230),
            Some(clip_r),
        );
        if prev.y + prev.h > clip_r.y && prev.y < clip_r.y + clip_r.h {
            self.hits.push(HitTarget { rect: prev, id: HitId::FishPreviewCanvas });
        }
        y += 138.0;

        // 2. Hand-painting brush palette bar
        self.canvas.draw_text("鱼身手绘", Rect::new(x, y + 4.0, 62.0, 18.0), 11.0, TextStyle::Sans, Align::Left, ink, Some(clip_r));
        for (i, &(_label, hex)) in BRUSH_COLORS.iter().enumerate() {
            let [r, g, b] = parse_hex_rgb(hex);
            let cx = x + 76.0 + i as f32 * 32.0;
            let cy = y + 12.0;
            self.canvas.fill_circle(cx, cy, 10.0, rgba(r, g, b, 255), clip.as_ref());
            let ring_c = if self.brush_idx == i { hex_rgba(0x526e5e, 255) } else { hex_rgba(0xd5dacb, 255) };
            self.canvas.stroke_circle(cx, cy, 12.0, if self.brush_idx == i { 2.0 } else { 1.0 }, ring_c, clip.as_ref());
            self.hits.push(HitTarget {
                rect: Rect::new(cx - 13.0, cy - 13.0, 26.0, 26.0),
                id: HitId::FishBrushColor(i),
            });
        }
        let clear_r = Rect::new(x + w - 72.0, y, 72.0, 25.0);
        self.draw_button(clear_r, "清空手绘", false, HitId::FishBrushClear, clip_r);
        y += 34.0;

        // 3. Name input + Size slider + Random + Save/Add
        self.canvas.draw_text("名号", Rect::new(x, y + 7.0, 44.0, 18.0), 11.0, TextStyle::Sans, Align::Left, ink, Some(clip_r));
        let name_r = Rect::new(x + 48.0, y, 165.0, 30.0);
        self.draw_text_input(name_r, &self.draft_name.clone(), "输入鱼名", self.focus == TextFocus::FishName, HitId::FishNameInput, clip_r);

        self.canvas.draw_text("体长", Rect::new(x + 225.0, y + 7.0, 36.0, 18.0), 11.0, TextStyle::Sans, Align::Left, ink, Some(clip_r));
        let sz_r = Rect::new(x + 264.0, y + 6.0, w - 264.0, 18.0);
        let sz_t = ((self.draft_size - KOI_SIZE_MIN) / (KOI_SIZE_MAX - KOI_SIZE_MIN)).clamp(0.0, 1.0) as f32;
        self.draw_slider(sz_r, sz_t, HitId::FishSizeSlider, clip_r);
        y += 40.0;

        let rnd_r = Rect::new(x, y, 96.0, 32.0);
        self.draw_button(rnd_r, "随机花纹", false, HitId::FishRandomSeed, clip_r);
        let submit_label = if self.editing_fish_idx.is_some() { "保存修改" } else { "放进池塘" };
        let sub_r = Rect::new(x + w - 112.0, y, 112.0, 32.0);
        self.draw_button(sub_r, submit_label, true, HitId::FishSubmit, clip_r);
        y += 44.0;

        // 4. All 16 varieties grouped cleanly by species
        for group in FishSpeciesGroup::ALL {
            let items: Vec<(usize, &moyu_core::FishPalette)> = PALETTES
                .iter()
                .enumerate()
                .filter(|(_, p)| p.species == group)
                .collect();
            if items.is_empty() {
                continue;
            }
            self.canvas.draw_text(group.label(), Rect::new(x, y + 6.0, 48.0, 18.0), 10.5, TextStyle::SansMedium, Align::Left, muted, Some(clip_r));
            let gx = x + 52.0;
            let gw = w - 52.0;
            let cols = 3usize;
            let cw = (gw - 14.0) / cols as f32;
            let mut row_y = y;
            for (k, (pidx, p)) in items.iter().enumerate() {
                let col = k % cols;
                let row = k / cols;
                let rx = gx + col as f32 * (cw + 7.0);
                let ry = y + row as f32 * 35.0;
                row_y = ry + 35.0;
                let cell = Rect::new(rx, ry, cw, 30.0);
                if cell.y + cell.h >= clip_r.y && cell.y <= clip_r.y + clip_r.h {
                    let sel = self.draft_palette == *pidx;
                    let bg = if sel { hex_rgba(0xe4eadc, 255) } else { hex_rgba(0xfcfbf4, 255) };
                    let bd = if sel { hex_rgba(0x657f65, 255) } else { hex_rgba(0xd9dfce, 255) };
                    self.canvas.fill_rounded_rect(cell, 7.0, bg, clip.as_ref());
                    self.canvas.stroke_rounded_rect(cell, 7.0, 1.0, bd, clip.as_ref());
                    let [br, bgc, bb] = parse_hex_rgb(p.base);
                    let [sr, sg, sb] = parse_hex_rgb(p.spot);
                    self.canvas.fill_circle(cell.x + 14.0, cell.y + 15.0, 6.5, rgba(br, bgc, bb, 255), clip.as_ref());
                    self.canvas.fill_circle(cell.x + 16.5, cell.y + 16.5, 4.0, rgba(sr, sg, sb, 255), clip.as_ref());
                    self.canvas.stroke_circle(cell.x + 14.0, cell.y + 15.0, 6.8, 0.8, rgba(114, 131, 101, 75), clip.as_ref());
                    self.canvas.draw_text(
                        p.name,
                        Rect::new(cell.x + 26.0, cell.y + 8.0, cell.w - 30.0, 16.0),
                        10.5,
                        TextStyle::Sans,
                        Align::Left,
                        if sel { hex_rgba(0x405b48, 255) } else { hex_rgba(0x63735f, 255) },
                        Some(clip_r),
                    );
                    self.hits.push(HitTarget { rect: cell, id: HitId::FishPalette(*pidx) });
                }
            }
            y = row_y + 6.0;
        }

        // 5. Current Pond Fish Collection Grid
        y += 8.0;
        self.canvas.draw_text(
            &format!("池中锦鲤（{} 尾 · 点击编辑）", sim.fish.len()),
            Rect::new(x, y, w, 20.0),
            12.0,
            TextStyle::SansMedium,
            Align::Left,
            ink,
            Some(clip_r),
        );
        y += 26.0;
        let cols = 3usize;
        let cw = (w - 16.0) / cols as f32;
        let ch = 84.0f32;
        for (idx, f) in sim.fish.iter().enumerate() {
            let col = idx % cols;
            let row = idx / cols;
            let tile = Rect::new(x + col as f32 * (cw + 8.0), y + row as f32 * (ch + 8.0), cw, ch);
            if tile.y + tile.h >= clip_r.y && tile.y <= clip_r.y + clip_r.h {
                let sel = self.editing_fish_idx == Some(idx);
                self.canvas.fill_rounded_rect(tile, 9.0, hex_rgba(0xfbfbf1, 255), clip.as_ref());
                self.canvas.stroke_rounded_rect(
                    tile,
                    9.0,
                    if sel { 1.5 } else { 1.0 },
                    if sel { hex_rgba(0x577363, 255) } else { hex_rgba(0xd9dfd1, 255) },
                    clip.as_ref(),
                );
                let thumb_r = Rect::new(tile.x + 1.0, tile.y + 1.0, tile.w - 2.0, 52.0);
                self.canvas.fill_radial_pond_preview(thumb_r, 8.0, clip.as_ref());

                let tkey = (f.palette, f.seed, f.marks.len());
                if !self.fish_thumbs.contains_key(&tkey) {
                    let sp = fish_sprite(f, 1.6);
                    if let Some(pm) = pixmap_from_sprite(&sp) {
                        self.fish_thumbs.insert(tkey, pm);
                    }
                }
                if let Some(pm) = self.fish_thumbs.get(&tkey).cloned() {
                    self.canvas.draw_pixmap_fit(&pm, thumb_r.inset(8.0, 4.0), 0.0, false, clip.as_ref());
                }
                // Growth bar
                let grow_pct = ((f.eaten as f32 / 60.0).clamp(0.05, 1.0)) * (tile.w - 2.0);
                self.canvas.fill_rect(Rect::new(tile.x + 1.0, tile.y + 53.0, tile.w - 2.0, 2.5), hex_rgba(0xe9ecdc, 255), clip.as_ref());
                self.canvas.fill_rect(Rect::new(tile.x + 1.0, tile.y + 53.0, grow_pct, 2.5), hex_rgba(0x6f8f70, 255), clip.as_ref());

                self.canvas.draw_text(
                    &f.name,
                    Rect::new(tile.x + 8.0, tile.y + 62.0, tile.w - 44.0, 16.0),
                    10.5,
                    TextStyle::Sans,
                    Align::Left,
                    ink,
                    Some(clip_r),
                );
                let rel_r = Rect::new(tile.x + tile.w - 38.0, tile.y + 60.0, 32.0, 18.0);
                let armed = self.armed_release_idx == Some(idx);
                if armed {
                    self.canvas.fill_rounded_rect(rel_r, 4.0, hex_rgba(0xa9684f, 255), clip.as_ref());
                }
                self.canvas.draw_text(
                    if armed { "确认" } else { "放生" },
                    Rect::new(rel_r.x, rel_r.y + 2.0, rel_r.w, 14.0),
                    9.5,
                    TextStyle::Sans,
                    Align::Center,
                    if armed { hex_rgba(0xfffaf0, 255) } else { hex_rgba(0xa7876f, 255) },
                    Some(clip_r),
                );
                self.hits.push(HitTarget { rect: tile, id: HitId::FishSelectItem(idx) });
                self.hits.push(HitTarget { rect: rel_r, id: HitId::FishReleaseItem(idx) });
            }
        }
        let rows = (sim.fish.len() + cols - 1) / cols;
        y + rows as f32 * (ch + 8.0) + 12.0
    }

    fn draw_turtles_panel(&mut self, x: f32, mut y: f32, w: f32, clip_r: Rect, settings: &PondSettings) -> f32 {
        let clip = self.canvas.make_clip(clip_r, 8.0);
        let ink = hex_rgba(0x344b40, 255);
        let muted = hex_rgba(0x85917e, 255);

        self.canvas.draw_text(
            "池畔小龟，慢悠悠爬石晒背、潜游戏水。",
            Rect::new(x, y, w, 18.0),
            11.0,
            TextStyle::Sans,
            Align::Left,
            muted,
            Some(clip_r),
        );
        y += 28.0;

        // Show turtles toggle + Add turtle button
        self.draw_toggle_row(x, y, w, "在池塘中显示乌龟", settings.turtles, HitId::TurtleShowToggle, clip_r);
        y += 42.0;

        // 4 species cards
        let cw = (w - 10.0) * 0.5;
        for (i, sp) in TURTLE_SPECIES.iter().enumerate() {
            let col = i % 2;
            let row = i / 2;
            let card = Rect::new(x + col as f32 * (cw + 10.0), y + row as f32 * 102.0, cw, 92.0);
            let sel = settings.turtle_collection.first().map_or(false, |t| t.variant == i);
            self.canvas.fill_rounded_rect(card, 10.0, if sel { hex_rgba(0xe4eadc, 255) } else { hex_rgba(0xfcfbf4, 255) }, clip.as_ref());
            self.canvas.stroke_rounded_rect(card, 10.0, 1.0, if sel { hex_rgba(0x657f65, 255) } else { hex_rgba(0xd9dfce, 255) }, clip.as_ref());
            if let Some(pm) = self.turtle_previews.get(i).cloned() {
                self.canvas.draw_pixmap_fit(&pm, Rect::new(card.x + 12.0, card.y + 8.0, card.w - 24.0, 56.0), 0.0, false, clip.as_ref());
            }
            self.canvas.draw_text(sp.name, Rect::new(card.x, card.y + 68.0, card.w, 18.0), 11.0, TextStyle::Sans, Align::Center, ink, Some(clip_r));
            self.hits.push(HitTarget { rect: card, id: HitId::TurtleSpecies(i) });
        }
        y += 216.0;

        // Active turtles list
        let add_r = Rect::new(x + w - 98.0, y, 98.0, 28.0);
        self.canvas.draw_text(
            &format!("已养小龟（{} / {}）", settings.turtle_collection.len(), TURTLE_LIMIT),
            Rect::new(x, y + 6.0, 180.0, 18.0),
            12.0,
            TextStyle::SansMedium,
            Align::Left,
            ink,
            Some(clip_r),
        );
        self.draw_button(add_r, "+ 添一只小龟", true, HitId::TurtleAdd, clip_r);
        y += 38.0;

        for (i, tc) in settings.turtle_collection.iter().enumerate() {
            let row_r = Rect::new(x, y, w, 46.0);
            self.canvas.fill_rounded_rect(row_r, 9.0, hex_rgba(0xfcfbf4, 255), clip.as_ref());
            self.canvas.stroke_rounded_rect(row_r, 9.0, 1.0, hex_rgba(0xd9dfce, 255), clip.as_ref());
            let sp_name = TURTLE_SPECIES.get(tc.variant).map(|s| s.name).unwrap_or("草龟");
            self.canvas.draw_text(
                &format!("{} · {}", tc.name, sp_name),
                Rect::new(x + 12.0, y + 14.0, 140.0, 18.0),
                11.5,
                TextStyle::Sans,
                Align::Left,
                ink,
                Some(clip_r),
            );
            let sl_r = Rect::new(x + 160.0, y + 14.0, w - 236.0, 18.0);
            let t = ((tc.size - TURTLE_SIZE_MIN) / (TURTLE_SIZE_MAX - TURTLE_SIZE_MIN)).clamp(0.0, 1.0) as f32;
            self.draw_slider(sl_r, t, HitId::TurtleSizeSlider(i), clip_r);
            let rm_r = Rect::new(x + w - 64.0, y + 10.0, 54.0, 26.0);
            self.draw_button(rm_r, "送走", false, HitId::TurtleRemove(i), clip_r);
            y += 54.0;
        }
        y + 10.0
    }

    fn draw_weather_panel(&mut self, x: f32, mut y: f32, w: f32, clip_r: Rect, settings: &PondSettings) -> f32 {
        let clip = self.canvas.make_clip(clip_r, 8.0);
        let ink = hex_rgba(0x344b40, 255);
        let muted = hex_rgba(0x7c8974, 255);

        // 1. Four Season Photo Cards
        self.canvas.draw_text("四时池色", Rect::new(x, y, 120.0, 18.0), 12.0, TextStyle::SansMedium, Align::Left, ink, Some(clip_r));
        y += 24.0;

        let seasons = [
            (Season::Spring, "春", "桃源碧潭"),
            (Season::Summer, "夏", "莲影荷风"),
            (Season::Autumn, "秋", "霜叶浮波"),
            (Season::Winter, "冬", "琼雪寒潭"),
        ];
        let cw = (w - 27.0) / 4.0;
        for (i, (season, kanji, sub)) in seasons.into_iter().enumerate() {
            let card = Rect::new(x + i as f32 * (cw + 9.0), y, cw, 118.0);
            let sel = settings.season == season;
            self.canvas.fill_rounded_rect(card, 10.0, if sel { hex_rgba(0xe3e9d9, 255) } else { hex_rgba(0xfcfbf4, 255) }, clip.as_ref());
            let img_r = Rect::new(card.x + 1.0, card.y + 1.0, card.w - 2.0, 62.0);
            if let Some(pm) = self.season_thumbs.get(&season).cloned() {
                self.canvas.draw_pixmap_fit(&pm, img_r, 9.0, true, clip.as_ref());
            } else {
                self.canvas.fill_radial_pond_preview(img_r, 9.0, clip.as_ref());
            }
            self.canvas.stroke_rounded_rect(
                card,
                10.0,
                if sel { 1.5 } else { 1.0 },
                if sel { hex_rgba(0x59715a, 255) } else { hex_rgba(0xd9dfce, 255) },
                clip.as_ref(),
            );
            if sel {
                self.canvas.fill_circle(card.x + card.w - 14.0, card.y + 14.0, 9.0, hex_rgba(0x526e5e, 255), clip.as_ref());
                self.canvas.draw_icon(IconKind::Check, card.x + card.w - 14.0, card.y + 14.0, 12.0, hex_rgba(0xffffff, 255), clip.as_ref());
            }
            self.canvas.draw_text(kanji, Rect::new(card.x, card.y + 69.0, card.w, 24.0), 18.0, TextStyle::SerifMedium, Align::Center, ink, Some(clip_r));
            self.canvas.draw_text(sub, Rect::new(card.x, card.y + 96.0, card.w, 15.0), 9.5, TextStyle::Sans, Align::Center, muted, Some(clip_r));
            self.hits.push(HitTarget { rect: card, id: HitId::SeasonCard(season) });
        }
        y += 134.0;

        // 2. Weather Buttons
        self.canvas.draw_text("随心天象", Rect::new(x, y, 120.0, 18.0), 12.0, TextStyle::SansMedium, Align::Left, ink, Some(clip_r));
        y += 24.0;
        let weathers = [
            (Weather::Sunny, IconKind::Sun, "晴日"),
            (Weather::Cloudy, IconKind::Cloud, "多云"),
            (Weather::Rain, IconKind::Rain, "下雨"),
            (Weather::Snow, IconKind::Snow, "下雪"),
        ];
        let ww = (w - 21.0) / 4.0;
        for (i, (wt, ic, label)) in weathers.into_iter().enumerate() {
            let r = Rect::new(x + i as f32 * (ww + 7.0), y, ww, 68.0);
            let sel = settings.weather == wt;
            self.canvas.fill_rounded_rect(r, 9.0, if sel { hex_rgba(0xe3e9d9, 255) } else { hex_rgba(0xfcfbf4, 255) }, clip.as_ref());
            self.canvas.stroke_rounded_rect(r, 9.0, 1.0, if sel { hex_rgba(0x6f8669, 255) } else { hex_rgba(0xdce0d1, 255) }, clip.as_ref());
            let fg = if sel { hex_rgba(0x466241, 255) } else { hex_rgba(0x5e745e, 255) };
            self.canvas.draw_icon(ic, r.x + r.w * 0.5, r.y + 24.0, 21.0, fg, clip.as_ref());
            self.canvas.draw_text(label, Rect::new(r.x, r.y + 44.0, r.w, 16.0), 11.0, TextStyle::Sans, Align::Center, fg, Some(clip_r));
            self.hits.push(HitTarget { rect: r, id: HitId::WeatherBtn(wt) });
        }
        y += 80.0;

        // Night toggle + Rain/Snow intensity
        self.draw_toggle_row(x, y, w, "夜色观月（实相月影与星光）", settings.night, HitId::NightToggle, clip_r);
        y += 38.0;

        if settings.weather == Weather::Rain {
            self.canvas.draw_text("雨势大小", Rect::new(x, y + 2.0, 76.0, 18.0), 11.5, TextStyle::Sans, Align::Left, ink, Some(clip_r));
            self.draw_slider(Rect::new(x + 84.0, y + 2.0, w - 84.0, 18.0), settings.rain_amount as f32, HitId::RainSlider, clip_r);
            y += 32.0;
        } else if settings.weather == Weather::Snow {
            self.canvas.draw_text("雪势大小", Rect::new(x, y + 2.0, 76.0, 18.0), 11.5, TextStyle::Sans, Align::Left, ink, Some(clip_r));
            self.draw_slider(Rect::new(x + 84.0, y + 2.0, w - 84.0, 18.0), settings.snow_amount as f32, HitId::SnowSlider, clip_r);
            y += 32.0;
        }

        // 3. Real-time City Weather Sync (Open-Meteo)
        y += 8.0;
        self.canvas.draw_text("城市实况联动（Open-Meteo）", Rect::new(x, y, 220.0, 18.0), 12.0, TextStyle::SansMedium, Align::Left, ink, Some(clip_r));
        y += 24.0;
        let input_r = Rect::new(x, y, w - 88.0, 32.0);
        self.draw_text_input(input_r, &self.city_query.clone(), "输入城市名，如 杭州 / 上海 / 北京", self.focus == TextFocus::CityQuery, HitId::CityInput, clip_r);
        let search_r = Rect::new(x + w - 80.0, y, 80.0, 32.0);
        self.draw_button(search_r, if self.weather_client.searching { "搜索中" } else { "搜索" }, true, HitId::CitySearchBtn, clip_r);
        y += 40.0;

        for (i, c) in self.weather_client.results.clone().iter().enumerate().take(4) {
            let rr = Rect::new(x, y, w, 32.0);
            let hov = self.hovered == Some(HitId::CityPick(i));
            self.canvas.fill_rounded_rect(rr, 7.0, if hov { hex_rgba(0xdde4d2, 255) } else { hex_rgba(0xe7ebde, 255) }, clip.as_ref());
            self.canvas.draw_text(&c.display_name(), Rect::new(rr.x + 12.0, rr.y + 8.0, rr.w - 24.0, 18.0), 11.5, TextStyle::Sans, Align::Left, ink, Some(clip_r));
            self.hits.push(HitTarget { rect: rr, id: HitId::CityPick(i) });
            y += 37.0;
        }

        if let Some(loc) = &settings.location {
            let info_r = Rect::new(x, y + 4.0, w, 46.0);
            self.canvas.fill_rounded_rect(info_r, 9.0, hex_rgba(0xe7ebde, 255), clip.as_ref());
            let txt = if let Some(rep) = &self.weather_client.last_report {
                format!("当前联动：{} · {:.0}°C · {}", rep.city, rep.temp_c, rep.summary)
            } else {
                format!("当前城市：{}（每 15 分钟静默同步）", loc.name)
            };
            self.canvas.draw_text(&txt, Rect::new(info_r.x + 12.0, info_r.y + 14.0, info_r.w - 92.0, 18.0), 11.0, TextStyle::Sans, Align::Left, hex_rgba(0x5b6e56, 255), Some(clip_r));
            self.draw_button(Rect::new(info_r.x + info_r.w - 80.0, info_r.y + 9.0, 70.0, 28.0), "切回随心", false, HitId::ManualWeatherBtn, clip_r);
            y += 58.0;
        }
        y + 8.0
    }

    fn draw_settings_panel(&mut self, x: f32, mut y: f32, w: f32, clip_r: Rect, settings: &PondSettings) -> f32 {
        let clip = self.canvas.make_clip(clip_r, 8.0);
        let ink = hex_rgba(0x344b40, 255);
        let muted = hex_rgba(0x889481, 255);

        // 1. Quality / FPS (all lossless visual fidelity!)
        self.canvas.draw_text("节能帧率（原生渲染 · 全档位零画质损失）", Rect::new(x, y, w, 18.0), 12.0, TextStyle::SansMedium, Align::Left, ink, Some(clip_r));
        y += 24.0;
        let q_opts = [QualityPreset::High, QualityPreset::Eco, QualityPreset::Ultra];
        let qw = (w - 14.0) / 3.0;
        for (i, q) in q_opts.into_iter().enumerate() {
            let r = Rect::new(x + i as f32 * (qw + 7.0), y, qw, 34.0);
            let sel = settings.quality == q;
            self.canvas.fill_rounded_rect(r, 8.0, if sel { hex_rgba(0xe3e9d9, 255) } else { hex_rgba(0xfcfbf4, 255) }, clip.as_ref());
            self.canvas.stroke_rounded_rect(r, 8.0, 1.0, if sel { hex_rgba(0x5e785c, 255) } else { hex_rgba(0xd9dfce, 255) }, clip.as_ref());
            self.canvas.draw_text(q.label_zh(), Rect::new(r.x, r.y + 9.0, r.w, 16.0), 11.0, TextStyle::Sans, Align::Center, ink, Some(clip_r));
            self.hits.push(HitTarget { rect: r, id: HitId::QualityBtn(q) });
        }
        y += 46.0;

        // 2. Screen Mode
        self.canvas.draw_text("多屏壁纸模式", Rect::new(x, y, w, 18.0), 12.0, TextStyle::SansMedium, Align::Left, ink, Some(clip_r));
        y += 24.0;
        for (i, (m, label)) in [
            (ScreenMode::Single, "仅主屏"),
            (ScreenMode::Multi, "多屏独立"),
            (ScreenMode::Shared, "跨屏一整池"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::new(x + i as f32 * (qw + 7.0), y, qw, 32.0);
            let sel = settings.screen_mode == m;
            self.canvas.fill_rounded_rect(r, 8.0, if sel { hex_rgba(0xe3e9d9, 255) } else { hex_rgba(0xfcfbf4, 255) }, clip.as_ref());
            self.canvas.stroke_rounded_rect(r, 8.0, 1.0, if sel { hex_rgba(0x5e785c, 255) } else { hex_rgba(0xd9dfce, 255) }, clip.as_ref());
            self.canvas.draw_text(label, Rect::new(r.x, r.y + 8.0, r.w, 16.0), 11.0, TextStyle::Sans, Align::Center, ink, Some(clip_r));
            self.hits.push(HitTarget { rect: r, id: HitId::ScreenModeBtn(m) });
        }
        y += 44.0;

        // Display layout
        self.canvas.draw_text("画面构图", Rect::new(x, y, w, 18.0), 12.0, TextStyle::SansMedium, Align::Left, ink, Some(clip_r));
        y += 24.0;
        for (i, (d, label)) in [
            (DisplayMode::Auto, "自适应"),
            (DisplayMode::Dual, "宽屏横景"),
            (DisplayMode::Portrait, "竖屏全景"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::new(x + i as f32 * (qw + 7.0), y, qw, 32.0);
            let sel = settings.display_mode == d;
            self.canvas.fill_rounded_rect(r, 8.0, if sel { hex_rgba(0xe3e9d9, 255) } else { hex_rgba(0xfcfbf4, 255) }, clip.as_ref());
            self.canvas.stroke_rounded_rect(r, 8.0, 1.0, if sel { hex_rgba(0x5e785c, 255) } else { hex_rgba(0xd9dfce, 255) }, clip.as_ref());
            self.canvas.draw_text(label, Rect::new(r.x, r.y + 8.0, r.w, 16.0), 11.0, TextStyle::Sans, Align::Center, ink, Some(clip_r));
            self.hits.push(HitTarget { rect: r, id: HitId::DisplayModeBtn(d) });
        }
        y += 46.0;

        // Swim speed
        self.canvas.draw_text("鱼群游速", Rect::new(x, y + 2.0, 88.0, 18.0), 11.5, TextStyle::Sans, Align::Left, ink, Some(clip_r));
        let sp_t = ((settings.speed - 0.4) / 1.4).clamp(0.0, 1.0) as f32;
        self.draw_slider(Rect::new(x + 96.0, y + 2.0, w - 96.0, 18.0), sp_t, HitId::SpeedSlider, clip_r);
        y += 34.0;

        // Toggles
        for (label, val, key) in [
            ("显示雨天小蟹", settings.crabs, "crabs"),
            ("显示蝶蜓与萤火", settings.butterflies, "butterflies"),
            ("池面显示锦鲤名号", settings.names, "names"),
            ("显示乌龟名号", settings.turtle_names, "turtle_names"),
            ("显示锦鲤悄悄话", settings.chat, "chat"),
        ] {
            self.draw_toggle_row(x, y, w, label, val, HitId::ToggleSetting(key), clip_r);
            y += 36.0;
        }

        // Audio section
        y += 8.0;
        self.canvas.draw_text("池畔原声（关闭或遮挡时 0 占用）", Rect::new(x, y, w, 18.0), 12.0, TextStyle::SansMedium, Align::Left, ink, Some(clip_r));
        y += 26.0;

        for (label, val, key) in [
            ("总音量", settings.volume as f32, "master"),
            ("水波拍岸", settings.water_vol as f32, "water"),
            ("风雨虫鸟", settings.weather_vol as f32, "weather"),
        ] {
            self.canvas.draw_text(label, Rect::new(x, y + 2.0, 88.0, 18.0), 11.5, TextStyle::Sans, Align::Left, muted, Some(clip_r));
            self.draw_slider(Rect::new(x + 96.0, y + 2.0, w - 96.0, 18.0), val, HitId::VolumeSlider(key), clip_r);
            y += 30.0;
        }
        self.draw_toggle_row(x, y, w, "池水潺潺声", settings.water, HitId::ToggleSetting("water"), clip_r);
        y += 34.0;
        self.draw_toggle_row(x, y, w, "天气与风鸟虫鸣", settings.weather_sound, HitId::ToggleSetting("weather_sound"), clip_r);
        y += 34.0;
        self.draw_toggle_row(x, y, w, "投喂与点水音效", settings.sfx, HitId::ToggleSetting("sfx"), clip_r);
        y + 42.0
    }

    // ==================== Reusable Primitives ====================

    fn draw_button(&mut self, rect: Rect, label: &str, primary: bool, id: HitId, clip_r: Rect) {
        if rect.y + rect.h < clip_r.y || rect.y > clip_r.y + clip_r.h {
            return;
        }
        let clip = self.canvas.make_clip(clip_r, 8.0);
        let hov = self.hovered.as_ref() == Some(&id);
        let (bg, bd, fg) = if primary {
            (
                if hov { hex_rgba(0x3d5a4c, 255) } else { hex_rgba(0x526e5e, 255) },
                hex_rgba(0x526e5e, 255),
                hex_rgba(0xfffcf0, 255),
            )
        } else {
            (
                if hov { hex_rgba(0xebefe2, 255) } else { hex_rgba(0xfcfbf4, 255) },
                hex_rgba(0xced6c4, 255),
                hex_rgba(0x526e5e, 255),
            )
        };
        self.canvas.fill_rounded_rect(rect, 8.0, bg, clip.as_ref());
        self.canvas.stroke_rounded_rect(rect, 8.0, 1.0, bd, clip.as_ref());
        self.canvas.draw_text(
            label,
            Rect::new(rect.x, rect.y + (rect.h - 14.0) * 0.5, rect.w, 18.0),
            11.0,
            TextStyle::Sans,
            Align::Center,
            fg,
            Some(clip_r),
        );
        self.hits.push(HitTarget { rect, id });
    }

    fn draw_text_input(&mut self, rect: Rect, value: &str, placeholder: &str, focused: bool, id: HitId, clip_r: Rect) {
        if rect.y + rect.h < clip_r.y || rect.y > clip_r.y + clip_r.h {
            return;
        }
        let clip = self.canvas.make_clip(clip_r, 8.0);
        self.canvas.fill_rounded_rect(rect, 7.0, hex_rgba(0xfcfbf4, 255), clip.as_ref());
        self.canvas.stroke_rounded_rect(
            rect,
            7.0,
            if focused { 1.5 } else { 1.0 },
            if focused { hex_rgba(0x577363, 255) } else { hex_rgba(0xd9dfce, 255) },
            clip.as_ref(),
        );
        let disp = if value.is_empty() {
            placeholder.to_string()
        } else if focused {
            format!("{value}|")
        } else {
            value.to_string()
        };
        let col = if value.is_empty() { hex_rgba(0x9ea898, 255) } else { hex_rgba(0x3f5547, 255) };
        self.canvas.draw_text(&disp, Rect::new(rect.x + 10.0, rect.y + 8.0, rect.w - 20.0, 18.0), 11.5, TextStyle::Sans, Align::Left, col, Some(clip_r));
        self.hits.push(HitTarget { rect, id });
    }

    fn draw_slider(&mut self, rect: Rect, t: f32, id: HitId, clip_r: Rect) {
        if rect.y + rect.h < clip_r.y || rect.y > clip_r.y + clip_r.h {
            return;
        }
        let clip = self.canvas.make_clip(clip_r, 8.0);
        let cy = rect.y + rect.h * 0.5;
        let track = Rect::new(rect.x, cy - 2.5, rect.w, 5.0);
        self.canvas.fill_rounded_rect(track, 2.5, hex_rgba(0xdde2d2, 255), clip.as_ref());
        let filled = Rect::new(rect.x, cy - 2.5, rect.w * t.clamp(0.0, 1.0), 5.0);
        self.canvas.fill_rounded_rect(filled, 2.5, hex_rgba(0x657f65, 255), clip.as_ref());
        let kx = rect.x + rect.w * t.clamp(0.0, 1.0);
        self.canvas.fill_circle(kx, cy, 7.5, hex_rgba(0xfaf8ee, 255), clip.as_ref());
        self.canvas.stroke_circle(kx, cy, 7.5, 1.8, hex_rgba(0x577363, 255), clip.as_ref());
        self.hits.push(HitTarget { rect, id });
    }

    fn draw_toggle_row(&mut self, x: f32, y: f32, w: f32, label: &str, on: bool, id: HitId, clip_r: Rect) {
        let row = Rect::new(x, y, w, 30.0);
        if row.y + row.h < clip_r.y || row.y > clip_r.y + clip_r.h {
            return;
        }
        let clip = self.canvas.make_clip(clip_r, 8.0);
        self.canvas.draw_text(label, Rect::new(x, y + 6.0, w - 52.0, 18.0), 11.5, TextStyle::Sans, Align::Left, hex_rgba(0x344b40, 255), Some(clip_r));
        let sw = Rect::new(x + w - 42.0, y + 4.0, 40.0, 22.0);
        self.canvas.fill_rounded_rect(sw, 11.0, if on { hex_rgba(0x58715c, 255) } else { hex_rgba(0xd4dac9, 255) }, clip.as_ref());
        let kx = if on { sw.x + sw.w - 11.0 } else { sw.x + 11.0 };
        self.canvas.fill_circle(kx, sw.y + 11.0, 8.5, hex_rgba(0xfffef4, 255), clip.as_ref());
        self.hits.push(HitTarget { rect: row, id });
    }
}

fn smooth_ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn pixmap_from_sprite(sp: &Sprite) -> Option<Pixmap> {
    let mut pm = Pixmap::new(sp.width, sp.height)?;
    if pm.data().len() == sp.data.len() {
        pm.data_mut().copy_from_slice(&sp.data);
    }
    Some(pm)
}

fn pixmap_from_straight_rgba(w: u32, h: u32, src: &[u8]) -> Option<Pixmap> {
    let mut pm = Pixmap::new(w, h)?;
    let dst = pm.data_mut();
    for i in (0..dst.len()).step_by(4) {
        let a = src[i + 3] as u16;
        dst[i] = ((src[i] as u16 * a + 127) / 255) as u8;
        dst[i + 1] = ((src[i + 1] as u16 * a + 127) / 255) as u8;
        dst[i + 2] = ((src[i + 2] as u16 * a + 127) / 255) as u8;
        dst[i + 3] = a as u8;
    }
    Some(pm)
}

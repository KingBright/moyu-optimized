#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod assets;
mod platform;
mod tray;

use assets::{
    load_drifter_catalog_and_atlas, load_or_create_state, load_season_bed, persist_state,
    resolve_assets_dir, save_file_path,
};
use chrono::{Local, Timelike};
use moyu_art::{DrifterCatalog, FISH_PPU, fish_sprite, render_fish_batch};
use moyu_audio::PondAudio;
use moyu_core::{
    DailyStats, DisplayMode, PondHabitat, PondSettings, PondSimulation, QualityPreset, Season,
    Weather, create_initial_fish, default_turtles, design_to_screen, pond_map,
};
use moyu_render::{PondRenderer, create_headless_device, preferred_backends, preferred_surface_format};
use moyu_scene::PondScene;
use moyu_ui::{PanelTab, PondUi, UiAction};
use platform::{DesktopPointerEvent, PlatformWallpaper, SingleInstanceGuard, acquire_single_instance};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tray::{AppTray, TrayCommand};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowAttributes, WindowId};

enum LaunchMode {
    Run { wallpaper: bool, initial_tab: Option<PanelTab> },
    Benchmark { frames: usize, width: u32, height: u32 },
    Screenshot { out_dir: PathBuf },
}

fn parse_args() -> LaunchMode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    let default_wallpaper = cfg!(target_os = "windows");
    let mut wallpaper = default_wallpaper;
    let mut initial_tab = None;
    while i < args.len() {
        match args[i].as_str() {
            "--wallpaper" => wallpaper = true,
            "--window" => wallpaper = false,
            "--tab" => {
                if let Some(t) = args.get(i + 1) {
                    initial_tab = match t.as_str() {
                        "fish" => Some(PanelTab::Fish),
                        "turtles" => Some(PanelTab::Turtles),
                        "weather" => Some(PanelTab::Weather),
                        "settings" => Some(PanelTab::Settings),
                        _ => None,
                    };
                    i += 1;
                }
            }
            "--benchmark" => {
                let frames = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(120);
                let width = args.get(i + 2).and_then(|s| s.parse().ok()).unwrap_or(1920);
                let height = args.get(i + 3).and_then(|s| s.parse().ok()).unwrap_or(1080);
                return LaunchMode::Benchmark { frames, width, height };
            }
            "--screenshot" => {
                let dir = args
                    .get(i + 1)
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("./moyu-screenshots"));
                return LaunchMode::Screenshot { out_dir: dir };
            }
            "--help" | "-h" => {
                println!(
                    "MoYu Native (Rust + wgpu)\n\
                     用法:\n\
                       moyu                   默认启动（Windows 桌面壁纸模式，macOS/Linux 互动窗口模式）\n\
                       moyu --wallpaper       原生桌面壁纸模式（含真遮挡 0% GPU 休眠）\n\
                       moyu --window          互动桌面窗口模式（含自研宣纸矢量面板）\n\
                       moyu --benchmark [帧数] [宽] [高]   原生 GPU 性能与节能基准测试\n\
                       moyu --screenshot <目录>            输出全四季/天气/夜景/宣纸UI实机截图"
                );
                std::process::exit(0);
            }
            _ => {}
        }
        i += 1;
    }
    LaunchMode::Run { wallpaper, initial_tab }
}

fn main() {
    let mode = parse_args();
    let assets_dir = match resolve_assets_dir() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("[MoYu] {e}");
            std::process::exit(1);
        }
    };

    match mode {
        LaunchMode::Benchmark { frames, width, height } => {
            run_benchmark(&assets_dir, frames, width, height);
        }
        LaunchMode::Screenshot { out_dir } => {
            run_screenshots(&assets_dir, &out_dir);
        }
        LaunchMode::Run { wallpaper, initial_tab } => {
            let _guard: SingleInstanceGuard = match acquire_single_instance(wallpaper) {
                Some(g) => g,
                None => {
                    eprintln!("[MoYu] 已有实例在运行，自动退出。");
                    return;
                }
            };
            let event_loop = EventLoop::new().expect("create winit EventLoop");
            let mut app = DesktopApp::new(assets_dir, wallpaper, initial_tab);
            event_loop.run_app(&mut app).expect("run event loop");
        }
    }
}

// ==================== Headless Benchmark & Visual Verification ====================

fn run_benchmark(assets_dir: &PathBuf, frames: usize, width: u32, height: u32) {
    let (_inst, adapter, device, queue) = create_headless_device().expect("headless GPU");
    let info = adapter.get_info();
    println!("=== MoYu Native Rust + wgpu Benchmark ===");
    println!("GPU Adapter : {} ({:?}, {:?})", info.name, info.device_type, info.backend);
    println!("Resolution  : {}x{} (lossless native, LowPower adapter)", width, height);

    let now_ms = 1_700_000_000_000i64;
    let fish = create_initial_fish(now_ms);
    let (catalog, atlas) = load_drifter_catalog_and_atlas(assets_dir, &fish).expect("load atlas");
    let bed_data = load_season_bed(assets_dir, Season::Spring, &catalog).expect("load spring bed");

    let mut renderer = PondRenderer::new(
        &device,
        &queue,
        wgpu::TextureFormat::Rgba8Unorm,
        &atlas,
        &bed_data.bed_rgba,
        bed_data.bed_w,
        bed_data.bed_h,
        &bed_data.mask_rgba,
        bed_data.mask_w,
        bed_data.mask_h,
        width as f32,
        height as f32,
        1.0,
        QualityPreset::High,
        DisplayMode::Auto,
    );

    let settings = PondSettings::default();
    let mut sim = PondSimulation::new(fish, width as f64, height as f64, 42);
    let bed_fit = renderer.bed_fit();
    let map = pond_map(Season::Spring);
    sim.set_habitat(
        PondHabitat::new(
            width as f64,
            height as f64,
            |x, y| design_to_screen(&bed_fit, x, y, width as f64, height as f64),
            &map,
        ),
        now_ms,
    );
    let mut scene = PondScene::new(catalog, &default_turtles(), 42);
    scene.set_season(Season::Spring);
    scene.layout(width as f64, height as f64, bed_fit, &mut sim, now_ms);
    scene.set_look(&settings, None, 0.0);

    // Reusable offscreen color target (no per-frame CPU readback stall, measures pure GPU+CPU render cost)
    let out_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("bench-target"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let out_view = out_tex.create_view(&Default::default());

    // Warmup 10 frames (includes initial ripple wake)
    scene.drop(width as f64 * 0.5, height as f64 * 0.5, 20.0, 0.3, false);
    for i in 0..10 {
        sim.step(1.0 / 30.0, 1.0, now_ms + i * 33);
        scene.update(1.0 / 30.0, &settings, &mut sim, now_ms + i * 33, 14.0 * 3600.0);
        let scene_time = scene.time as f32;
        let scene_look = scene.look;
        let frame = scene.draw(&settings, &sim);
        let mut enc = device.create_command_encoder(&Default::default());
        renderer.render(&device, &queue, &mut enc, &out_view, scene_time, 1.0 / 30.0, &scene_look, frame);
        queue.submit(Some(enc.finish()));
    }
    device.poll(wgpu::Maintain::Wait);

    // Active-ripple benchmark + calm-water ripple-sleep benchmark
    let mut active_ms = Vec::with_capacity(frames);
    let mut calm_ms = Vec::with_capacity(frames);

    // Phase 1: Active ripples (drop every 15 frames)
    for i in 0..frames {
        let t0 = Instant::now();
        if i % 15 == 0 {
            scene.drop(width as f64 * 0.45, height as f64 * 0.52, 18.0, 0.25, false);
        }
        sim.step(1.0 / 30.0, 1.0, now_ms + (i as i64) * 33);
        scene.update(1.0 / 30.0, &settings, &mut sim, now_ms + (i as i64) * 33, 14.0 * 3600.0);
        let scene_time = scene.time as f32;
        let scene_look = scene.look;
        let frame = scene.draw(&settings, &sim);
        let mut enc = device.create_command_encoder(&Default::default());
        renderer.render(&device, &queue, &mut enc, &out_view, scene_time, 1.0 / 30.0, &scene_look, frame);
        queue.submit(Some(enc.finish()));
        device.poll(wgpu::Maintain::Wait);
        active_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }

    // Advance 8s without drops so ripple auto-sleep activates
    for i in 0..260 {
        let frame = moyu_scene::SceneFrame::default();
        let mut enc = device.create_command_encoder(&Default::default());
        renderer.render(&device, &queue, &mut enc, &out_view, (i as f32) * 0.033, 0.033, &scene.look, &frame);
        queue.submit(Some(enc.finish()));
    }
    device.poll(wgpu::Maintain::Wait);

    // Phase 2: Calm water (ripple simulation auto-slept -> 0 ripple GPU passes)
    for i in 0..frames {
        let t0 = Instant::now();
        sim.step(1.0 / 30.0, 1.0, now_ms + 20_000 + (i as i64) * 33);
        scene.update(1.0 / 30.0, &settings, &mut sim, now_ms + 20_000 + (i as i64) * 33, 14.0 * 3600.0);
        let mut frame = scene.draw(&settings, &sim).clone();
        frame.drops.clear();
        let mut enc = device.create_command_encoder(&Default::default());
        renderer.render(&device, &queue, &mut enc, &out_view, scene.time as f32, 1.0 / 30.0, &scene.look, &frame);
        queue.submit(Some(enc.finish()));
        device.poll(wgpu::Maintain::Wait);
        calm_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }

    let report = |label: &str, mut v: Vec<f64>| {
        v.sort_by(|a, b| a.total_cmp(b));
        let mean = v.iter().sum::<f64>() / v.len().max(1) as f64;
        let p50 = v[v.len() / 2];
        let p95 = v[(v.len() * 95 / 100).min(v.len() - 1)];
        println!(
            "{label:<22} mean={mean:.2} ms | p50={p50:.2} ms | p95={p95:.2} ms | duty@30fps={:.1}% | duty@24fps={:.1}%",
            mean / 33.333 * 100.0,
            mean / 41.667 * 100.0
        );
    };
    report("Active Ripples (GPU)", active_ms);
    report("Calm Auto-Sleep (GPU)", calm_ms);
    println!("Last calm stats       : {:?}", renderer.last_stats);
}

fn run_screenshots(assets_dir: &PathBuf, out_dir: &PathBuf) {
    let _ = std::fs::create_dir_all(out_dir);
    let (_inst, adapter, device, queue) = create_headless_device().expect("headless GPU");
    println!("[MoYu --screenshot] GPU: {:?}", adapter.get_info().name);

    // Full-moon timestamp (14.7 days after new moon 2023-11-13)
    let full_moon_ms = 1_701_100_000_000i64;
    let fish = create_initial_fish(full_moon_ms);
    let (catalog, atlas) = load_drifter_catalog_and_atlas(assets_dir, &fish).expect("atlas");
    let mut bed_data = load_season_bed(assets_dir, Season::Spring, &catalog).expect("spring bed");

    let w = 1280u32;
    let h = 720u32;
    let mut renderer = PondRenderer::new(
        &device,
        &queue,
        wgpu::TextureFormat::Rgba8Unorm,
        &atlas,
        &bed_data.bed_rgba,
        bed_data.bed_w,
        bed_data.bed_h,
        &bed_data.mask_rgba,
        bed_data.mask_w,
        bed_data.mask_h,
        w as f32,
        h as f32,
        1.0,
        QualityPreset::High,
        DisplayMode::Auto,
    );

    let mut settings = PondSettings::default();
    let mut sim = PondSimulation::new(fish, w as f64, h as f64, 42);
    let mut scene = PondScene::new(catalog.clone(), &default_turtles(), 42);
    let mut ui = PondUi::new(w as f32, h as f32, 1.0, Some(assets_dir), false);

    let cases = [
        ("01-spring-sunny-ui", Season::Spring, Weather::Sunny, false, true, None),
        ("02-summer-full-moon", Season::Summer, Weather::Sunny, true, false, None),
        ("03-autumn-rain", Season::Autumn, Weather::Rain, false, false, None),
        ("04-winter-snow", Season::Winter, Weather::Snow, false, false, None),
        ("05-spring-fish-panel", Season::Spring, Weather::Sunny, false, true, Some(PanelTab::Fish)),
        ("06-autumn-weather-panel", Season::Autumn, Weather::Cloudy, false, true, Some(PanelTab::Weather)),
    ];

    let mut cur_season = Season::Spring;
    for (name, season, weather, night, show_ui, panel) in cases {
        if season != cur_season {
            bed_data = load_season_bed(assets_dir, season, &catalog).expect("season bed");
            renderer.set_background(
                &device,
                &queue,
                &bed_data.bed_rgba,
                bed_data.bed_w,
                bed_data.bed_h,
                &bed_data.mask_rgba,
                bed_data.mask_w,
                bed_data.mask_h,
            );
            cur_season = season;
        }
        settings.season = season;
        settings.weather = weather;
        settings.night = night;
        let bed_fit = renderer.bed_fit();
        let map = pond_map(season);
        sim.set_habitat(
            PondHabitat::new(
                w as f64,
                h as f64,
                |x, y| design_to_screen(&bed_fit, x, y, w as f64, h as f64),
                &map,
            ),
            full_moon_ms,
        );
        scene.set_season(season);
        scene.layout(w as f64, h as f64, bed_fit, &mut sim, full_moon_ms);
        scene.set_look(&settings, None, if night { 1.0 } else { 0.0 });
        scene.drop(w as f64 * 0.42, h as f64 * 0.48, 20.0, 0.32, false);
        if night {
            scene.release_lantern(w as f64 * 0.56, h as f64 * 0.55, &mut sim);
        }

        let secs = if night { 22.5 * 3600.0 } else { 14.0 * 3600.0 };
        for step in 0..50 {
            sim.step(1.0 / 30.0, 1.0, full_moon_ms + step * 33);
            scene.update(1.0 / 30.0, &settings, &mut sim, full_moon_ms + step * 33, secs);
        }
        let frame = scene.draw(&settings, &sim).clone();

        if show_ui {
            ui.close_panel();
            if let Some(tab) = panel {
                ui.open_panel(tab, &sim);
            }
            ui.mark_dirty();
            if let Some((uw, uh, bytes)) = ui.render_if_dirty(&settings, &sim, &scene) {
                renderer.set_ui_overlay(&device, &queue, uw, uh, bytes);
            }
        } else {
            renderer.clear_ui_overlay();
        }

        let (rw, rh, rgba) =
            renderer.render_to_rgba(&device, &queue, scene.time as f32, 1.0 / 30.0, &scene.look, &frame);
        let out_path = out_dir.join(format!("{name}.png"));
        image::RgbaImage::from_raw(rw, rh, rgba).unwrap().save(&out_path).unwrap();
        println!("Saved {}", out_path.display());
    }
}

// ==================== Interactive & Wallpaper Runtime ====================

struct ActiveRuntime {
    window: Arc<Window>,
    platform: PlatformWallpaper,
    tray: Option<AppTray>,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: PondRenderer,
    catalog: DrifterCatalog,
    sim: PondSimulation,
    scene: PondScene,
    ui: PondUi,
    audio: PondAudio,
    settings: PondSettings,
    daily: DailyStats,
    save_rev: u64,
    paused: bool,
    occluded: bool,
    start_instant: Instant,
    last_frame: Instant,
    next_frame: Instant,
    last_occlusion_check: Instant,
    last_save_sync: Instant,
    last_save_mtime: Option<std::time::SystemTime>,
    pointer_pos: [f32; 2],
    pointer_down_at: Option<(Instant, [f32; 2])>,
    last_click_at: Option<(Instant, [f32; 2])>,
}

struct DesktopApp {
    assets_dir: PathBuf,
    wallpaper_mode: bool,
    initial_tab: Option<PanelTab>,
    rt: Option<ActiveRuntime>,
}

impl DesktopApp {
    fn new(assets_dir: PathBuf, wallpaper_mode: bool, initial_tab: Option<PanelTab>) -> Self {
        Self { assets_dir, wallpaper_mode, initial_tab, rt: None }
    }
}

impl ApplicationHandler for DesktopApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.rt.is_some() {
            return;
        }
        let mut attrs = WindowAttributes::default()
            .with_title("MoYu · 一方碧潭")
            .with_decorations(!self.wallpaper_mode)
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        if self.wallpaper_mode {
            if let Some(mon) = event_loop.primary_monitor() {
                attrs = attrs
                    .with_inner_size(mon.size())
                    .with_position(mon.position());
            }
        }
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let platform = PlatformWallpaper::attach(&window, self.wallpaper_mode)
            .unwrap_or_else(|e| {
                eprintln!("[MoYu] wallpaper attach warning: {e}");
                PlatformWallpaper::attach(&window, false).expect("fallback window host")
            });
        let tray = if self.initial_tab.is_some() {
            None
        } else {
            AppTray::build(&self.assets_dir).ok()
        };

        let (save_rev, fish, settings, daily) = load_or_create_state();
        let (catalog, atlas) =
            load_drifter_catalog_and_atlas(&self.assets_dir, &fish).expect("load atlas");
        let bed_data =
            load_season_bed(&self.assets_dir, settings.season, &catalog).expect("load bed");

        let backends = preferred_backends();
        let (surface, adapter) = {
            let inst = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends,
                ..Default::default()
            });
            let surf = inst.create_surface(window.clone()).expect("create wgpu surface");
            match pollster::block_on(inst.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surf),
                force_fallback_adapter: false,
            })) {
                Some(a) => (surf, a),
                None => {
                    drop(surf);
                    let inst2 = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                        backends: wgpu::Backends::PRIMARY,
                        ..Default::default()
                    });
                    let surf2 = inst2.create_surface(window.clone()).expect("create wgpu surface fallback");
                    let a2 = pollster::block_on(inst2.request_adapter(&wgpu::RequestAdapterOptions {
                        power_preference: wgpu::PowerPreference::LowPower,
                        compatible_surface: Some(&surf2),
                        force_fallback_adapter: false,
                    }))
                    .expect("no compatible GPU adapter");
                    (surf2, a2)
                }
            }
        };

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("moyu-desktop-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
            },
            None,
        ))
        .expect("request_device");

        let caps = surface.get_capabilities(&adapter);
        let format = preferred_surface_format(&caps.formats);
        let size = window.inner_size();
        let dpr = window.scale_factor() as f32;
        let logical_w = (size.width as f32 / dpr).max(1.0);
        let logical_h = (size.height as f32 / dpr).max(1.0);

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 1,
        };
        surface.configure(&device, &surface_config);

        let renderer = PondRenderer::new(
            &device,
            &queue,
            format,
            &atlas,
            &bed_data.bed_rgba,
            bed_data.bed_w,
            bed_data.bed_h,
            &bed_data.mask_rgba,
            bed_data.mask_w,
            bed_data.mask_h,
            logical_w,
            logical_h,
            dpr,
            settings.quality,
            settings.display_mode,
        );

        let now_ms = Local::now().timestamp_millis();
        let mut sim = PondSimulation::new(fish, logical_w as f64, logical_h as f64, 42);
        let bed_fit = renderer.bed_fit();
        let map = pond_map(settings.season);
        sim.set_habitat(
            PondHabitat::new(
                logical_w as f64,
                logical_h as f64,
                |x, y| design_to_screen(&bed_fit, x, y, logical_w as f64, logical_h as f64),
                &map,
            ),
            now_ms,
        );

        let mut scene = PondScene::new(catalog.clone(), &settings.turtle_collection, 42);
        scene.set_season(settings.season);
        scene.layout(logical_w as f64, logical_h as f64, bed_fit, &mut sim, now_ms);
        scene.set_look(&settings, None, if settings.night { 1.0 } else { 0.0 });

        let mut ui = PondUi::new(logical_w, logical_h, dpr, Some(&self.assets_dir), self.wallpaper_mode);
        ui.card_collapsed = settings.card_collapsed;
        ui.daily_fed = daily.count as u32;
        if let Some(tab) = self.initial_tab {
            ui.open_panel(tab, &sim);
        }

        let mut audio = PondAudio::new(Some(self.assets_dir.clone()));
        audio.configure(&settings);
        audio.set_active(settings.sound_on);

        let now = Instant::now();
        let last_save_mtime = std::fs::metadata(save_file_path()).and_then(|m| m.modified()).ok();
        self.rt = Some(ActiveRuntime {
            window,
            platform,
            tray,
            surface,
            surface_config,
            device,
            queue,
            renderer,
            catalog,
            sim,
            scene,
            ui,
            audio,
            settings,
            daily,
            save_rev,
            paused: false,
            occluded: false,
            start_instant: now,
            last_frame: now,
            next_frame: now,
            last_occlusion_check: now,
            last_save_sync: now,
            last_save_mtime,
            pointer_pos: [0.0, 0.0],
            pointer_down_at: None,
            last_click_at: None,
        });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(rt) = self.rt.as_mut() else {
            return;
        };
        let dpr = rt.window.scale_factor() as f32;
        let now_secs = rt.start_instant.elapsed().as_secs_f64();
        let mut actions = Vec::new();

        match event {
            WindowEvent::CloseRequested => {
                persist_state(rt.save_rev, &rt.sim.fish, &rt.settings, &rt.daily);
                event_loop.exit();
                return;
            }
            WindowEvent::Resized(new_size) => {
                if new_size.width > 0 && new_size.height > 0 {
                    rt.surface_config.width = new_size.width;
                    rt.surface_config.height = new_size.height;
                    rt.surface.configure(&rt.device, &rt.surface_config);
                    let lw = new_size.width as f32 / dpr;
                    let lh = new_size.height as f32 / dpr;
                    rt.renderer.resize(&rt.device, lw, lh, dpr, rt.settings.quality, rt.settings.display_mode);
                    rt.ui.resize(lw, lh, dpr);
                    let bed_fit = rt.renderer.bed_fit();
                    let map = pond_map(rt.settings.season);
                    let now_ms = Local::now().timestamp_millis();
                    rt.sim.width = lw as f64;
                    rt.sim.height = lh as f64;
                    rt.sim.scale = (lw as f64).min(lh as f64).clamp(475.2, 900.0) / 720.0;
                    rt.sim.set_habitat(
                        PondHabitat::new(lw as f64, lh as f64, |x, y| design_to_screen(&bed_fit, x, y, lw as f64, lh as f64), &map),
                        now_ms,
                    );
                    rt.scene.layout(lw as f64, lh as f64, bed_fit, &mut rt.sim, now_ms);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let x = position.x as f32 / dpr;
                let y = position.y as f32 / dpr;
                rt.pointer_pos = [x, y];
                let consumed = rt.ui.handle_pointer_move(x, y, &mut rt.settings, &mut rt.sim, &mut actions);
                if !consumed {
                    rt.scene.disturb_flies(x as f64, y as f64, 52.0);
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                let [x, y] = rt.pointer_pos;
                if state == ElementState::Pressed {
                    let consumed = rt.ui.handle_pointer_down(x, y, now_secs, &mut rt.settings, &mut rt.sim, &mut actions);
                    if !consumed {
                        rt.pointer_down_at = Some((Instant::now(), [x, y]));
                        handle_pond_tap(rt, x, y);
                    }
                } else {
                    rt.ui.handle_pointer_up();
                    rt.pointer_down_at = None;
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y * 36.0,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / dpr,
                };
                rt.ui.handle_scroll(dy);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match &event.logical_key {
                    Key::Named(NamedKey::Escape) => {
                        rt.ui.handle_key_special("Escape");
                    }
                    Key::Named(NamedKey::Backspace) => {
                        rt.ui.handle_key_special("Backspace");
                    }
                    Key::Named(NamedKey::Enter) => {
                        rt.ui.handle_key_special("Enter");
                    }
                    Key::Named(NamedKey::Space) => {
                        if !rt.ui.handle_text_input(" ") {
                            let cx = rt.scene.w as f32 * 0.5;
                            let cy = rt.scene.h as f32 * 0.5;
                            handle_pond_tap(rt, cx, cy);
                        }
                    }
                    _ => {
                        if let Some(txt) = &event.text {
                            rt.ui.handle_text_input(txt.as_str());
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                render_desktop_frame(&self.assets_dir, rt);
            }
            _ => {}
        }

        if !actions.is_empty() {
            apply_ui_actions(&self.assets_dir, rt, actions);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(rt) = self.rt.as_mut() else {
            return;
        };

        // 1. Poll system tray commands
        let tray_cmds = rt.tray.as_ref().map(|t| t.poll()).unwrap_or_default();
        for cmd in tray_cmds {
            match cmd {
                TrayCommand::TogglePause => {
                    rt.paused = !rt.paused;
                    rt.audio.set_suspended(rt.paused || rt.occluded);
                }
                TrayCommand::ToggleSound => {
                    rt.settings.sound_on = !rt.settings.sound_on;
                    rt.audio.set_active(rt.settings.sound_on);
                    rt.ui.mark_dirty();
                }
                TrayCommand::OpenFishPanel => {
                    if self.wallpaper_mode {
                        spawn_interactive_window("fish");
                    } else {
                        rt.ui.open_panel(PanelTab::Fish, &rt.sim);
                    }
                }
                TrayCommand::OpenWeatherPanel => {
                    if self.wallpaper_mode {
                        spawn_interactive_window("weather");
                    } else {
                        rt.ui.open_panel(PanelTab::Weather, &rt.sim);
                    }
                }
                TrayCommand::OpenSettingsPanel => {
                    if self.wallpaper_mode {
                        spawn_interactive_window("settings");
                    } else {
                        rt.ui.open_panel(PanelTab::Settings, &rt.sim);
                    }
                }
                TrayCommand::SetSeason(s) => {
                    rt.settings.season = s;
                    apply_ui_actions(&self.assets_dir, rt, vec![UiAction::SeasonChanged(s), UiAction::SaveNow]);
                }
                TrayCommand::SetWeather(w) => {
                    rt.settings.weather = w;
                    rt.settings.auto_weather = false;
                    apply_ui_actions(&self.assets_dir, rt, vec![UiAction::WeatherChanged, UiAction::SaveNow]);
                }
                TrayCommand::ToggleNight => {
                    rt.settings.night = !rt.settings.night;
                    apply_ui_actions(&self.assets_dir, rt, vec![UiAction::WeatherChanged, UiAction::SaveNow]);
                }
                TrayCommand::SetQuality(q) => {
                    rt.settings.quality = q;
                    apply_ui_actions(&self.assets_dir, rt, vec![UiAction::SettingsChanged, UiAction::SaveNow]);
                }
                TrayCommand::ToggleAutostart => {
                    let cur = PlatformWallpaper::is_autostart_enabled();
                    let _ = PlatformWallpaper::set_autostart(!cur);
                }
                TrayCommand::Quit => {
                    persist_state(rt.save_rev, &rt.sim.fish, &rt.settings, &rt.daily);
                    event_loop.exit();
                    return;
                }
            }
        }

        // 2. Poll forwarded desktop clicks (Windows wallpaper mode)
        let dpr = rt.window.scale_factor() as f32;
        for ev in rt.platform.poll_desktop_events() {
            match ev {
                DesktopPointerEvent::Down { x, y } => handle_pond_tap(rt, x / dpr, y / dpr),
                DesktopPointerEvent::Move { x, y } => rt.scene.disturb_flies((x / dpr) as f64, (y / dpr) as f64, 52.0),
                DesktopPointerEvent::Up => {}
            }
        }

        // 2.5. Live save.json hot-sync in wallpaper mode (when user edits koi/weather/settings in --window)
        let now_sync = Instant::now();
        if self.wallpaper_mode && now_sync.duration_since(rt.last_save_sync) >= Duration::from_millis(600) {
            rt.last_save_sync = now_sync;
            if let Ok(mt) = std::fs::metadata(save_file_path()).and_then(|m| m.modified()) {
                if rt.last_save_mtime.map(|prev| mt > prev).unwrap_or(true) {
                    rt.last_save_mtime = Some(mt);
                    sync_from_disk(&self.assets_dir, rt);
                }
            }
        }

        // 3. Long-press check (> 0.38s -> firefly lure / scatter)
        if let Some((t0, [px, py])) = rt.pointer_down_at {
            if t0.elapsed() >= Duration::from_millis(380) {
                rt.pointer_down_at = None;
                if !rt.scene.summon_lure(px as f64, py as f64, &rt.settings) {
                    rt.sim.feed(px as f64, py as f64, 7);
                    rt.scene.drop(px as f64, py as f64, 18.0, 0.28, false);
                    rt.audio.plop();
                }
            }
        }

        // 4. True occlusion check (every 350ms -> 0% GPU & 0% audio when covered!)
        let now = Instant::now();
        if now.duration_since(rt.last_occlusion_check) >= Duration::from_millis(350) {
            rt.last_occlusion_check = now;
            let occ = rt.platform.is_occluded(&rt.window);
            if occ != rt.occluded {
                rt.occluded = occ;
                rt.audio.set_suspended(rt.paused || rt.occluded);
                if !occ {
                    rt.last_frame = now;
                    rt.next_frame = now;
                }
            }
        }

        if rt.paused || rt.occluded {
            // TRUE ZERO-GPU SLEEP: wake only twice a second to check occlusion/tray!
            event_loop.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(500)));
            return;
        }

        // 5. Precise OS-sleep frame pacing to target FPS (60 / 30 / 24)
        let interval = Duration::from_secs_f64(1.0 / rt.settings.quality.target_fps() as f64);
        if now >= rt.next_frame {
            rt.window.request_redraw();
            rt.next_frame = now + interval;
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(rt.next_frame));
    }
}

fn handle_pond_tap(rt: &mut ActiveRuntime, x: f32, y: f32) {
    let now = Instant::now();
    // Double-tap -> startle fish
    if let Some((prev_t, [px, py])) = rt.last_click_at {
        if now.duration_since(prev_t) < Duration::from_millis(320) && (x - px).hypot(y - py) < 28.0 {
            rt.last_click_at = None;
            rt.scene.startle(x as f64, y as f64, &mut rt.sim);
            rt.audio.tap();
            return;
        }
    }
    rt.last_click_at = Some((now, [x, y]));

    // Touch lotus / floaters / night lantern first
    if rt.scene.touch_seasons(x as f64, y as f64) {
        rt.audio.tap();
        return;
    }
    if rt.settings.night && rt.scene.moon_lantern_spot(x as f64, y as f64) {
        if rt.scene.release_lantern(x as f64, y as f64, &mut rt.sim) {
            rt.audio.tap();
            return;
        }
    }
    if rt.settings.feed_mode {
        if rt.sim.feed(x as f64, y as f64, 5) {
            let today = Local::now().format("%Y-%m-%d").to_string();
            if rt.daily.date != today {
                rt.daily.date = today;
                rt.daily.count = 0;
            }
            rt.daily.count += 1;
            rt.ui.daily_fed = rt.daily.count as u32;
            rt.ui.mark_dirty();
            rt.scene.drop(x as f64, y as f64, 14.0, 0.24, false);
            rt.audio.plop();
            return;
        }
    }
    rt.scene.drop(x as f64, y as f64, 16.0, 0.28, false);
    rt.audio.tap();
}

fn apply_ui_actions(assets_dir: &PathBuf, rt: &mut ActiveRuntime, actions: Vec<UiAction>) {
    let mut need_save = false;
    let now_ms = Local::now().timestamp_millis();
    for act in actions {
        match act {
            UiAction::ToggleFeed | UiAction::ToggleZen => {}
            UiAction::ToggleSound => {
                rt.audio.configure(&rt.settings);
                rt.audio.set_active(rt.settings.sound_on);
            }
            UiAction::SeasonChanged(season) => {
                if let Ok(bed_data) = load_season_bed(assets_dir, season, &rt.catalog) {
                    rt.renderer.set_background(
                        &rt.device,
                        &rt.queue,
                        &bed_data.bed_rgba,
                        bed_data.bed_w,
                        bed_data.bed_h,
                        &bed_data.mask_rgba,
                        bed_data.mask_w,
                        bed_data.mask_h,
                    );
                    let bed_fit = rt.renderer.bed_fit();
                    let map = pond_map(season);
                    let lw = rt.scene.w;
                    let lh = rt.scene.h;
                    rt.sim.set_habitat(
                        PondHabitat::new(lw, lh, |x, y| design_to_screen(&bed_fit, x, y, lw, lh), &map),
                        now_ms,
                    );
                    rt.scene.set_season(season);
                    rt.scene.layout(lw, lh, bed_fit, &mut rt.sim, now_ms);
                    rt.audio.configure(&rt.settings);
                }
            }
            UiAction::WeatherChanged => {
                rt.audio.configure(&rt.settings);
            }
            UiAction::SettingsChanged => {
                let dpr = rt.window.scale_factor() as f32;
                rt.renderer.resize(
                    &rt.device,
                    rt.scene.w as f32,
                    rt.scene.h as f32,
                    dpr,
                    rt.settings.quality,
                    rt.settings.display_mode,
                );
                rt.audio.configure(&rt.settings);
            }
            UiAction::FishSpriteChanged(idx) => {
                if let Some(f) = rt.sim.fish.get(idx) {
                    let sp = fish_sprite(f, FISH_PPU);
                    rt.renderer.upload_fish_cell(&rt.queue, idx, &sp);
                }
            }
            UiAction::FishCollectionChanged => {
                let batch = render_fish_batch(&rt.sim.fish, FISH_PPU);
                for (i, sp) in batch.iter().enumerate() {
                    rt.renderer.upload_fish_cell(&rt.queue, i, sp);
                }
            }
            UiAction::TurtlesChanged => {
                rt.scene.sync_turtles(&rt.settings.turtle_collection, &mut rt.sim);
            }
            UiAction::SaveNow => need_save = true,
        }
    }
    if need_save {
        rt.save_rev += 1;
        persist_state(rt.save_rev, &rt.sim.fish, &rt.settings, &rt.daily);
        rt.last_save_mtime = std::fs::metadata(save_file_path()).and_then(|m| m.modified()).ok();
    }
}

fn spawn_interactive_window(tab: &str) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe)
            .args(["--window", "--tab", tab])
            .spawn();
    }
}

fn sync_from_disk(assets_dir: &PathBuf, rt: &mut ActiveRuntime) {
    let (rev, fish, new_settings, new_daily) = load_or_create_state();
    if rev <= rt.save_rev {
        return;
    }
    rt.save_rev = rev;
    let season_changed = new_settings.season != rt.settings.season;
    let quality_changed = new_settings.quality != rt.settings.quality
        || new_settings.display_mode != rt.settings.display_mode;
    let turtles_changed = new_settings.turtle_collection != rt.settings.turtle_collection
        || new_settings.turtles != rt.settings.turtles;
    let fish_changed = fish.len() != rt.sim.fish.len()
        || fish.iter().zip(rt.sim.fish.iter()).any(|(a, b)| {
            a.id != b.id || a.palette != b.palette || a.seed != b.seed || a.marks != b.marks || a.name != b.name
        });

    rt.settings = new_settings;
    rt.daily = new_daily;
    rt.ui.daily_fed = rt.daily.count as u32;
    rt.audio.configure(&rt.settings);
    rt.audio.set_active(rt.settings.sound_on);
    rt.audio.set_suspended(rt.paused || rt.occluded);

    let mut actions = Vec::new();
    if season_changed {
        actions.push(UiAction::SeasonChanged(rt.settings.season));
    }
    if quality_changed {
        actions.push(UiAction::SettingsChanged);
    }
    if turtles_changed {
        actions.push(UiAction::TurtlesChanged);
    }
    if fish_changed {
        rt.sim.fish = fish;
        actions.push(UiAction::FishCollectionChanged);
    }
    if !actions.is_empty() {
        apply_ui_actions(assets_dir, rt, actions);
    }
    rt.ui.mark_dirty();
}

fn render_desktop_frame(assets_dir: &PathBuf, rt: &mut ActiveRuntime) {
    let now = Instant::now();
    let dt = now.duration_since(rt.last_frame).as_secs_f64().clamp(0.001, 0.08);
    rt.last_frame = now;

    let local = Local::now();
    let now_ms = local.timestamp_millis();
    let secs_since_midnight = (local.hour() * 3600 + local.minute() * 60 + local.second()) as f64;
    let prev_eaten = rt.sim.total_eaten;

    rt.sim.step(dt, rt.settings.speed, now_ms);
    if rt.sim.total_eaten > prev_eaten {
        rt.audio.gulp();
    }

    rt.scene.set_look(&rt.settings, Some(dt), if rt.settings.night { 1.0 } else { 0.0 });
    rt.scene.update(dt, &rt.settings, &mut rt.sim, now_ms, secs_since_midnight);
    for th in &rt.scene.thunder_events {
        rt.audio.thunder_after(th.delay, th.strength);
    }

    let mut ui_actions = Vec::new();
    rt.ui.tick(dt as f32, rt.start_instant.elapsed().as_secs_f64(), &mut rt.settings, &mut ui_actions);
    if !ui_actions.is_empty() {
        apply_ui_actions(assets_dir, rt, ui_actions);
    }

    if rt.ui.has_visible_content(&rt.settings, &rt.scene) {
        if let Some((uw, uh, bytes)) = rt.ui.render_if_dirty(&rt.settings, &rt.sim, &rt.scene) {
            rt.renderer.set_ui_overlay(&rt.device, &rt.queue, uw, uh, bytes);
        }
    } else {
        rt.renderer.clear_ui_overlay();
    }

    let scene_time = rt.scene.time as f32;
    let scene_look = rt.scene.look;
    let frame = rt.scene.draw(&rt.settings, &rt.sim);

    let output = match rt.surface.get_current_texture() {
        Ok(t) => t,
        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
            rt.surface.configure(&rt.device, &rt.surface_config);
            return;
        }
        Err(_) => return,
    };
    let view = output.texture.create_view(&Default::default());
    let mut encoder = rt.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("moyu-frame-encoder"),
    });
    rt.renderer.render(
        &rt.device,
        &rt.queue,
        &mut encoder,
        &view,
        scene_time,
        dt as f32,
        &scene_look,
        frame,
    );
    rt.queue.submit(Some(encoder.finish()));
    output.present();
}

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code, unused_imports))]
//! Web (WASM32 + WebGPU/WebGL2 via wgpu) host sharing 100% of moyu-core, moyu-art, moyu-scene, moyu-render & moyu-ui.

#[cfg(target_arch = "wasm32")]
mod web_app {

use moyu_art::{
    DrifterCatalog, FISH_PPU, SpriteAtlas, build_float_mask, build_misc_sprites, render_fish_batch,
};
use moyu_core::{
    DisplayMode, PondHabitat, PondSettings, PondSimulation, QualityPreset, Season,
    create_initial_fish, design_to_screen, pond_map,
};
use moyu_render::{PondRenderer, preferred_surface_format};
use moyu_scene::PondScene;
use moyu_ui::{PondUi, UiAction};
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;

#[wasm_bindgen]
pub struct WebPondApp {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: PondRenderer,
    sim: PondSimulation,
    scene: PondScene,
    ui: PondUi,
    settings: PondSettings,
    width: f32,
    height: f32,
    dpr: f32,
    elapsed: f64,
}

#[wasm_bindgen]
impl WebPondApp {
    /// Initialize native Rust+wgpu pond onto an HTMLCanvasElement (WebGPU primary, WebGL2 fallback).
    pub async fn create(
        canvas: HtmlCanvasElement,
        bed_rgba: &[u8],
        bed_w: u32,
        bed_h: u32,
        lotus_rgba: &[u8],
        lotus_w: u32,
        lotus_h: u32,
        drifter_rgba: &[u8],
        drifter_w: u32,
        drifter_h: u32,
        drifter_json: &str,
        width: f32,
        height: f32,
        dpr: f32,
    ) -> Result<WebPondApp, JsValue> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL,
            ..Default::default()
        });
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| JsValue::from_str(&format!("create_surface: {e}")))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| JsValue::from_str("no WebGPU/WebGL2 adapter"))?;
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("moyu-web-device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                        .using_resolution(adapter.limits()),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                },
                None,
            )
            .await
            .map_err(|e| JsValue::from_str(&format!("request_device: {e}")))?;

        let caps = surface.get_capabilities(&adapter);
        let format = preferred_surface_format(&caps.formats);
        let phys_w = (width * dpr).round().max(1.0) as u32;
        let phys_h = (height * dpr).round().max(1.0) as u32;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: phys_w,
            height: phys_h,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let settings = PondSettings::default();
        let now_ms = 1_700_000_000_000i64;
        let fish = create_initial_fish(now_ms);
        let catalog: DrifterCatalog = serde_json::from_str(drifter_json).unwrap_or_default();
        let sprites = build_misc_sprites(
            if lotus_w > 0 && lotus_h > 0 { Some((lotus_rgba, lotus_w, lotus_h)) } else { None },
            if drifter_w > 0 && drifter_h > 0 {
                Some((drifter_rgba, drifter_w, drifter_h, &catalog))
            } else {
                None
            },
        );
        let mut atlas = SpriteAtlas::pack(&sprites);
        for (i, sp) in render_fish_batch(&fish, FISH_PPU).iter().enumerate() {
            atlas.set_fish(i, sp);
        }
        let (mw, mh, mask_rgba) =
            build_float_mask(bed_rgba, bed_w, bed_h, Season::Spring, catalog.for_season(Season::Spring));

        let renderer = PondRenderer::new(
            &device,
            &queue,
            format,
            &atlas,
            bed_rgba,
            bed_w,
            bed_h,
            &mask_rgba,
            mw,
            mh,
            width,
            height,
            dpr,
            QualityPreset::Eco,
            DisplayMode::Auto,
        );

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
        let mut scene = PondScene::new(catalog, &settings.turtle_collection, 42);
        scene.set_season(Season::Spring);
        scene.layout(width as f64, height as f64, bed_fit, &mut sim, now_ms);
        scene.set_look(&settings, None, 0.0);
        let ui = PondUi::new(width, height, dpr, None, false);

        Ok(Self {
            surface,
            config,
            device,
            queue,
            renderer,
            sim,
            scene,
            ui,
            settings,
            width,
            height,
            dpr,
            elapsed: 0.0,
        })
    }

    pub fn step_and_render(&mut self, dt: f64, now_ms: f64, secs_since_midnight: f64) {
        let dt = dt.clamp(0.001, 0.08);
        self.elapsed += dt;
        let now_i = now_ms as i64;
        self.sim.step(dt, self.settings.speed, now_i);
        self.scene.set_look(&self.settings, Some(dt), if self.settings.night { 1.0 } else { 0.0 });
        self.scene.update(dt, &self.settings, &mut self.sim, now_i, secs_since_midnight);
        let mut actions: Vec<UiAction> = Vec::new();
        self.ui.tick(dt as f32, self.elapsed, &mut self.settings, &mut actions);
        if let Some((uw, uh, bytes)) = self.ui.render_if_dirty(&self.settings, &self.sim, &self.scene) {
            self.renderer.set_ui_overlay(&self.device, &self.queue, uw, uh, bytes);
        }
        let frame = self.scene.draw(&self.settings, &self.sim).clone();
        if let Ok(output) = self.surface.get_current_texture() {
            let view = output.texture.create_view(&Default::default());
            let mut enc = self.device.create_command_encoder(&Default::default());
            self.renderer.render(
                &self.device,
                &self.queue,
                &mut enc,
                &view,
                self.scene.time as f32,
                dt as f32,
                &self.scene.look,
                &frame,
            );
            self.queue.submit(Some(enc.finish()));
            output.present();
        }
    }

    pub fn pointer_down(&mut self, x: f32, y: f32) {
        let mut actions = Vec::new();
        if !self.ui.handle_pointer_down(x, y, self.elapsed, &mut self.settings, &mut self.sim, &mut actions) {
            self.sim.feed(x as f64, y as f64, 5);
            self.scene.drop(x as f64, y as f64, 15.0, 0.25, false);
        }
    }

    pub fn resize(&mut self, width: f32, height: f32, dpr: f32) {
        self.width = width;
        self.height = height;
        self.dpr = dpr;
        self.config.width = (width * dpr).round().max(1.0) as u32;
        self.config.height = (height * dpr).round().max(1.0) as u32;
        self.surface.configure(&self.device, &self.config);
        self.renderer.resize(&self.device, width, height, dpr, self.settings.quality, self.settings.display_mode);
        self.ui.resize(width, height, dpr);
    }
}
}

#[cfg(target_arch = "wasm32")]
pub use web_app::*;

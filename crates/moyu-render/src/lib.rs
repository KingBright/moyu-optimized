pub mod renderer;

pub use renderer::*;

#[cfg(test)]
mod tests {
    use super::*;
    use moyu_art::{
        DrifterCatalog, FISH_PPU, SpriteAtlas, build_float_mask, build_misc_sprites,
        render_fish_batch,
    };
    use moyu_core::{
        DisplayMode, PondHabitat, PondSettings, PondSimulation, QualityPreset, Season, Weather,
        create_initial_fish, default_turtles, design_to_screen, pond_map,
    };
    use moyu_scene::PondScene;
    use std::path::PathBuf;
    use std::time::Instant;

    fn assets_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("assets")
    }

    #[test]
    fn render_real_assets_headless_metal_smoke_and_screenshots() {
        let assets = assets_dir();
        let bed_path = assets.join("pond-runtime.png");
        if !bed_path.exists() {
            return;
        }
        let (_inst, adapter, device, queue) = create_headless_device().expect("GPU device");
        eprintln!("moyu-render test adapter: {:?}", adapter.get_info());

        // Load real assets
        let bed_img = image::open(&bed_path).expect("open pond-runtime.png").to_rgba8();
        let (bw, bh) = bed_img.dimensions();
        let bed_raw = bed_img.into_raw();

        let lotus_img = image::open(assets.join("lotus-original.png"))
            .expect("open lotus-original.png")
            .to_rgba8();
        let (lw_i, lh_i) = lotus_img.dimensions();

        let drift_img = image::open(assets.join("drifting-flora.png"))
            .expect("open drifting-flora.png")
            .to_rgba8();
        let (dw_i, dh_i) = drift_img.dimensions();
        let drift_json = std::fs::read_to_string(assets.join("drifting-flora.json"))
            .expect("read drifting-flora.json");

        let lotus_raw = lotus_img.into_raw();
        let drift_raw = drift_img.into_raw();
        let drift_cat: DrifterCatalog = serde_json::from_str(&drift_json).expect("parse drifters");
        let sprites = build_misc_sprites(
            Some((&lotus_raw, lw_i, lh_i)),
            Some((&drift_raw, dw_i, dh_i, &drift_cat)),
        );

        let now_ms = 1_700_000_000_000i64;
        let fish = create_initial_fish(now_ms);
        let mut atlas = SpriteAtlas::pack(&sprites);
        let fish_sprites = render_fish_batch(&fish, FISH_PPU);
        for (i, sp) in fish_sprites.iter().enumerate() {
            atlas.set_fish(i, sp);
        }

        let (mw, mh, mask_raw) =
            build_float_mask(&bed_raw, bw, bh, Season::Spring, drift_cat.for_season(Season::Spring));

        let mut renderer = PondRenderer::new(
            &device,
            &queue,
            wgpu::TextureFormat::Rgba8Unorm,
            &atlas,
            &bed_raw,
            bw,
            bh,
            &mask_raw,
            mw,
            mh,
            1280.0,
            720.0,
            1.0,
            QualityPreset::High,
            DisplayMode::Auto,
        );

        let mut settings = PondSettings::default();
        let mut sim = PondSimulation::new(fish, 1280.0, 720.0, 42);
        let bed_fit = renderer.bed_fit();
        let map = pond_map(Season::Spring);
        let hab = PondHabitat::new(
            1280.0,
            720.0,
            |x, y| design_to_screen(&bed_fit, x, y, 1280.0, 720.0),
            &map,
        );
        sim.set_habitat(hab, now_ms);

        let turtles_cfg = default_turtles();
        let mut scene = PondScene::new(drift_cat, &turtles_cfg, 42);
        scene.set_season(Season::Spring);
        scene.layout(1280.0, 720.0, bed_fit, &mut sim, now_ms);

        let out_dir = PathBuf::from(
            "/Users/jinliang/.gemini/antigravity/brain/a4322e9f-7da0-4c99-86c4-21dd89c836e9/scratch/render-verify",
        );
        let _ = std::fs::create_dir_all(&out_dir);

        let cases = [
            ("spring-sunny", Weather::Sunny, false, 14.0 * 3600.0),
            ("spring-cloudy", Weather::Cloudy, false, 15.0 * 3600.0),
            ("spring-rain", Weather::Rain, false, 16.0 * 3600.0),
            ("spring-night-moon", Weather::Sunny, true, 22.0 * 3600.0),
        ];

        for (label, weather, night, secs) in cases {
            settings.weather = weather;
            settings.night = night;
            scene.set_look(&settings, None, if night { 1.0 } else { 0.0 });
            // Step 45 frames to populate rain/ripples/swim poses
            if weather == Weather::Sunny {
                scene.drop(640.0, 360.0, 22.0, 0.35, false);
            }
            for step in 0..45 {
                let dt = 1.0 / 30.0;
                sim.step(dt, settings.speed, now_ms + step * 33);
                scene.update(dt, &settings, &mut sim, now_ms + step * 33, secs);
            }
            let frame = scene.draw(&settings, &sim).clone();
            let env = scene.look;

            let t0 = Instant::now();
            let (rw, rh, rgba) = renderer.render_to_rgba(
                &device,
                &queue,
                scene.time as f32,
                1.0 / 30.0,
                &env,
                &frame,
            );
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            eprintln!(
                "[{label}] {rw}x{rh} rendered in {elapsed_ms:.2} ms | stats={:?}",
                renderer.last_stats
            );

            // Verify image is not blank/black
            let sum: u64 = rgba.iter().step_by(4).map(|&v| v as u64).sum();
            assert!(sum > 1_000_000, "{label} output looks blank (red sum={sum})");

            let img = image::RgbaImage::from_raw(rw, rh, rgba).expect("rgba image");
            let path = out_dir.join(format!("{label}.png"));
            img.save(&path).expect("save png");
        }
    }
}

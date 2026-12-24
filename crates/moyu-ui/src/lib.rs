pub mod canvas;
pub mod ui;
pub mod weather;

pub use canvas::*;
pub use ui::*;
pub use weather::*;

#[cfg(test)]
mod tests {
    use super::*;
    use moyu_art::DrifterCatalog;
    use moyu_core::{
        PondHabitat, PondSettings, PondSimulation, Season, create_initial_fish, default_turtles,
        design_to_screen, fit_bed, pond_map,
    };
    use moyu_scene::PondScene;
    use std::path::PathBuf;

    #[test]
    fn render_rice_paper_ui_panels_and_composite_preview() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("assets");
        let now_ms = 1_700_000_000_000i64;
        let settings = PondSettings::default();
        let fish = create_initial_fish(now_ms);
        let mut sim = PondSimulation::new(fish, 1280.0, 720.0, 42);
        let bed = fit_bed(3840.0, 2160.0, 1280.0, 720.0, true, settings.display_mode);
        let map = pond_map(Season::Spring);
        let hab = PondHabitat::new(1280.0, 720.0, |x, y| design_to_screen(&bed, x, y, 1280.0, 720.0), &map);
        sim.set_habitat(hab, now_ms);
        let scene = PondScene::new(DrifterCatalog::default(), &default_turtles(), 42);

        let mut ui = PondUi::new(1280.0, 720.0, 1.0, Some(&assets), false);
        let out_dir = PathBuf::from(
            "/Users/jinliang/.gemini/antigravity/brain/a4322e9f-7da0-4c99-86c4-21dd89c836e9/scratch/render-verify",
        );
        let _ = std::fs::create_dir_all(&out_dir);

        // Load our Metal-rendered spring-sunny pond as backdrop if present, otherwise soft sage
        let backdrop = image::open(out_dir.join("spring-sunny.png"))
            .ok()
            .map(|i| i.to_rgba8());

        let composite_save = |ui_bytes: &[u8], w: u32, h: u32, name: &str| {
            let mut out = if let Some(bg) = &backdrop {
                bg.clone().into_raw()
            } else {
                vec![140u8; (w * h * 4) as usize]
            };
            for i in (0..out.len()).step_by(4) {
                let sa = ui_bytes[i + 3] as f32 / 255.0;
                let inv = 1.0 - sa;
                out[i] = (ui_bytes[i] as f32 + out[i] as f32 * inv).min(255.0) as u8;
                out[i + 1] = (ui_bytes[i + 1] as f32 + out[i + 1] as f32 * inv).min(255.0) as u8;
                out[i + 2] = (ui_bytes[i + 2] as f32 + out[i + 2] as f32 * inv).min(255.0) as u8;
                out[i + 3] = 255;
            }
            let img = image::RgbaImage::from_raw(w, h, out).unwrap();
            img.save(out_dir.join(name)).unwrap();
        };

        // 1. Expanded corner card
        ui.render_now(&settings, &sim, &scene);
        let (w, h, bytes) = (1280, 720, ui.render_if_dirty(&settings, &sim, &scene));
        let _ = bytes;
        ui.mark_dirty();
        let (pw, ph, data) = ui.render_if_dirty(&settings, &sim, &scene).expect("dirty ui");
        assert_eq!((pw, ph), (w, h));
        composite_save(data, pw, ph, "ui-card.png");

        // 2. Fish panel with live koi preview + 16 species + collection grid
        ui.open_panel(PanelTab::Fish, &sim);
        let (pw, ph, data) = ui.render_if_dirty(&settings, &sim, &scene).expect("fish panel");
        composite_save(data, pw, ph, "ui-fish-panel.png");

        // 3. Weather panel with 4 real season thumbnails
        ui.open_panel(PanelTab::Weather, &sim);
        let (pw, ph, data) = ui.render_if_dirty(&settings, &sim, &scene).expect("weather panel");
        composite_save(data, pw, ph, "ui-weather-panel.png");
    }
}

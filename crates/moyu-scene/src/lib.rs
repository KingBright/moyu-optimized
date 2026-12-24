pub mod look;
pub mod scene;

pub use look::*;
pub use scene::*;

#[cfg(test)]
mod tests {
    use super::*;
    use moyu_art::DrifterCatalog;
    use moyu_core::{
        PondHabitat, PondSettings, PondSimulation, Season, Weather, create_initial_fish,
        default_turtles, design_to_screen, fit_bed, pond_map,
    };

    #[test]
    fn test_scene_all_seasons_weathers_and_interactions() {
        let now_ms = 1_700_000_000_000i64;
        let mut settings = PondSettings::default();
        let fish = create_initial_fish(now_ms);
        let mut sim = PondSimulation::new(fish, 1280.0, 720.0, 42);
        let bed = fit_bed(3840.0, 2160.0, 1280.0, 720.0, true, settings.display_mode);
        let map = pond_map(Season::Spring);
        let hab = PondHabitat::new(
            1280.0,
            720.0,
            |x, y| design_to_screen(&bed, x, y, 1280.0, 720.0),
            &map,
        );
        sim.set_habitat(hab, now_ms);

        let turtles_cfg = default_turtles();
        let catalog = DrifterCatalog::default();
        let mut scene = PondScene::new(catalog, &turtles_cfg, 42);
        scene.set_season(Season::Spring);
        scene.layout(1280.0, 720.0, bed, &mut sim, now_ms);
        scene.set_look(&settings, None, 0.0);

        for (season, weather, night) in [
            (Season::Spring, Weather::Sunny, false),
            (Season::Summer, Weather::Cloudy, false),
            (Season::Autumn, Weather::Rain, false),
            (Season::Winter, Weather::Snow, true),
        ] {
            settings.season = season;
            settings.weather = weather;
            settings.night = night;
            scene.set_season(season);
            let m = pond_map(season);
            let h = PondHabitat::new(
                1280.0,
                720.0,
                |x, y| design_to_screen(&bed, x, y, 1280.0, 720.0),
                &m,
            );
            sim.set_habitat(h, now_ms);
            scene.layout(1280.0, 720.0, bed, &mut sim, now_ms);
            scene.set_look(&settings, None, if night { 1.0 } else { 0.0 });
            scene.drop(640.0, 360.0, 18.0, 0.3, false);

            for step in 0..30 {
                let dt = 1.0 / 30.0;
                sim.step(dt, settings.speed, now_ms + step * 33);
                scene.update(
                    dt,
                    &settings,
                    &mut sim,
                    now_ms + step * 33,
                    if night { 22.0 * 3600.0 } else { 14.0 * 3600.0 },
                );
            }
            let frame = scene.draw(&settings, &sim);
            assert!(!frame.fish.is_empty(), "fish should render in {:?}", season);
            assert!(
                !frame.floaters.is_empty(),
                "floaters should render in {:?}",
                season
            );
            assert!(
                !frame.sprites.is_empty(),
                "sprites should render in {:?}/{:?}",
                season,
                weather
            );
        }
    }
}

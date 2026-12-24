pub mod maps;
pub mod save;
pub mod sim;
pub mod species;

pub use maps::*;
pub use save::*;
pub use sim::*;
pub use species::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_seasonal_maps_valid() {
        for season in Season::ALL {
            let map = pond_map(season);
            assert_eq!(map.width, DESIGN_W);
            assert_eq!(map.height, DESIGN_H);
            assert!(map.water.len() >= 8);
            for &[u, v] in &map.water {
                assert!((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v));
            }
            for rock in &map.rocks {
                assert!(rock.len() >= 3);
                for &[u, v] in rock {
                    assert!((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v));
                }
            }
        }
    }

    #[test]
    fn fish_swim_stays_inside_water_and_eats_food() {
        let now_ms = 1_700_000_000_000i64;
        let fish = create_initial_fish(now_ms);
        assert_eq!(fish.len(), 24);
        let mut sim = PondSimulation::new(fish, 1920.0, 1080.0, 42);
        let bed = fit_bed(3840.0, 2160.0, 1920.0, 1080.0, true, DisplayMode::Auto);
        let map = pond_map(Season::Spring);
        let hab = PondHabitat::new(
            1920.0,
            1080.0,
            |x, y| design_to_screen(&bed, x, y, 1920.0, 1080.0),
            &map,
        );
        sim.set_habitat(hab, now_ms);

        // Feed near the pond centre
        assert!(sim.feed(960.0, 540.0, 9));
        for _ in 0..360 {
            sim.step(1.0 / 30.0, 1.0, now_ms);
        }
        assert!(sim.total_eaten > 0, "koi should chase and eat pellets");
        for f in &sim.fish {
            assert!(
                sim.is_water_readonly(f.x * 1920.0, f.y * 1080.0, 0.0),
                "fish {} left water at ({}, {})",
                f.name,
                f.x,
                f.y
            );
            assert!(f.spine.is_some());
        }
    }

    #[test]
    fn legacy_save_json_compatible() {
        let legacy = r##"{
            "rev": 12345,
            "fish": [{
                "id": "koi-1",
                "name": "锦时",
                "palette": 6,
                "temper": "greedy",
                "size": 0.9,
                "baseSize": 0.8,
                "seed": 777,
                "eaten": 42,
                "marks": [{"x": 5, "y": -2, "r": 3, "color": "#bc5036"}]
            }],
            "settings": {
                "season": "autumn",
                "weather": "rain",
                "quality": "high",
                "screenMode": "multi",
                "night": true
            },
            "daily": {"date": "2026-12-24", "count": 3}
        }"##;
        let parsed = parse_and_sanitize_save(legacy, 1_700_000_000_000).expect("valid save");
        assert_eq!(parsed.0, 12345);
        assert_eq!(parsed.1.len(), 1);
        assert_eq!(parsed.1[0].name, "锦时");
        assert_eq!(parsed.1[0].palette, 6);
        assert_eq!(parsed.1[0].eaten, 42);
        assert_eq!(parsed.1[0].marks.len(), 1);
        assert_eq!(parsed.2.season, Season::Autumn);
        assert_eq!(parsed.2.weather, Weather::Rain);
        assert!(parsed.2.night);
        assert_eq!(parsed.3.count, 3);
    }
}

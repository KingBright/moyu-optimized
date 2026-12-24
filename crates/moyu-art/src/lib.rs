pub mod atlas;
pub mod creatures;
pub mod fish;
pub mod noise;

pub use atlas::*;
pub use creatures::*;
pub use fish::*;
pub use noise::*;

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

/// Render multiple fish sprites in parallel on desktop/mobile (or sequentially on WASM).
pub fn render_fish_batch(fish: &[moyu_core::Fish], ppu: f64) -> Vec<Sprite> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        fish.par_iter().map(|f| fish_sprite(f, ppu)).collect()
    }
    #[cfg(target_arch = "wasm32")]
    {
        fish.iter().map(|f| fish_sprite(f, ppu)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moyu_core::{create_initial_fish, PALETTES};

    #[test]
    fn generates_all_16_species_and_packs_atlas() {
        let now_ms = 1_700_000_000_000i64;
        let mut fish = create_initial_fish(now_ms);
        // Ensure all 16 palettes are covered
        for i in 0..PALETTES.len() {
            fish[i].palette = i;
        }
        let rendered = render_fish_batch(&fish, FISH_PPU);
        assert_eq!(rendered.len(), 24);
        for sp in &rendered {
            assert_eq!(sp.width, CELL_W);
            assert_eq!(sp.height, CELL_H);
            assert!(sp.data.iter().skip(3).step_by(4).any(|&a| a > 200));
        }

        let misc = build_misc_sprites(None, None);
        assert!(misc.contains_key("fin"));
        assert!(misc.contains_key("turtle0_shell"));
        assert!(misc.contains_key("lantern"));
        let mut atlas = SpriteAtlas::pack(&misc);
        for (i, sp) in rendered.iter().enumerate() {
            assert!(atlas.set_fish(i, sp).is_some());
        }
        assert!(atlas.rects.len() >= 35);
    }
}

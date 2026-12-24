pub mod engine;
pub mod synth;
pub mod wav;

pub use engine::*;
pub use synth::*;
pub use wav::*;

#[cfg(test)]
mod tests {
    use super::*;
    use moyu_core::{PondSettings, Weather};
    use std::path::PathBuf;

    #[test]
    fn decode_real_wavs_and_mix_offline() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("assets");
        if assets.join("audio/pond-water.wav").exists() {
            let water = load_wav_file(&assets.join("audio/pond-water.wav")).expect("decode pond-water.wav");
            assert!(water.len() > 10_000);
            let wind = load_wav_file(&assets.join("audio/leaves-wind.wav")).expect("decode leaves-wind.wav");
            assert!(wind.len() > 10_000);
            let bird = load_wav_file(&assets.join("audio/garden-bird.wav")).expect("decode garden-bird.wav");
            assert!(bird.len() > 5_000);
        }
        let mut settings = PondSettings::default();
        settings.weather = Weather::Rain;
        let samples = PondAudio::test_render_offline(Some(&assets), &settings, 4096);
        let peak = samples.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
        assert!(peak > 0.01 && peak <= 1.0, "unexpected peak={peak}");
        assert!(samples.iter().all(|x| x.is_finite()));
    }
}

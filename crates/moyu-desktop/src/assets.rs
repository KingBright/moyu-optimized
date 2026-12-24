use chrono::Local;
use moyu_art::{
    DrifterCatalog, FISH_PPU, SpriteAtlas, build_float_mask, build_misc_sprites, render_fish_batch,
};
use moyu_core::{
    DailyStats, Fish, PondSettings, SaveFile, Season, create_initial_fish, fish_to_saved,
    parse_and_sanitize_save,
};
use std::path::{Path, PathBuf};

pub fn resolve_assets_dir() -> Result<PathBuf, String> {
    // 1. Explicit env override
    if let Ok(p) = std::env::var("MOYU_ASSETS_DIR") {
        let pb = PathBuf::from(p);
        if pb.join("pond-runtime.png").exists() {
            return Ok(pb);
        }
    }
    // 2. Next to executable (portable release zip & installed bundle)
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for cand in [
                dir.join("assets"),
                dir.join("../assets"),
                dir.join("../Resources/assets"),
                dir.join("../../assets"),
            ] {
                if cand.join("pond-runtime.png").exists() {
                    return Ok(cand);
                }
            }
        }
    }
    // 3. Current working directory & dev workspace parent
    if let Ok(cwd) = std::env::current_dir() {
        for cand in [cwd.join("assets"), cwd.join("../assets")] {
            if cand.join("pond-runtime.png").exists() {
                return Ok(cand);
            }
        }
    }
    // 4. Dev compile-time fallback
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join("assets");
    if dev.join("pond-runtime.png").exists() {
        return Ok(dev);
    }
    Err("找不到 assets/pond-runtime.png 资源目录，请确认 assets 目录与可执行文件同级。".into())
}

pub fn bed_filename(season: Season) -> &'static str {
    match season {
        Season::Spring => "pond-runtime.png",
        Season::Summer => "pond-summer-runtime.png",
        Season::Autumn => "pond-autumn-runtime.png",
        Season::Winter => "pond-winter-runtime.png",
    }
}

pub struct SeasonBedData {
    pub bed_w: u32,
    pub bed_h: u32,
    pub bed_rgba: Vec<u8>,
    pub mask_w: u32,
    pub mask_h: u32,
    pub mask_rgba: Vec<u8>,
}

pub fn load_season_bed(
    assets_dir: &Path,
    season: Season,
    drifter_catalog: &DrifterCatalog,
) -> Result<SeasonBedData, String> {
    let path = assets_dir.join(bed_filename(season));
    let img = image::open(&path)
        .map_err(|e| format!("无法加载底图 {}: {e}", path.display()))?
        .to_rgba8();
    let (bed_w, bed_h) = img.dimensions();
    let bed_rgba = img.into_raw();
    let (mask_w, mask_h, mask_rgba) =
        build_float_mask(&bed_rgba, bed_w, bed_h, season, drifter_catalog.for_season(season));
    Ok(SeasonBedData { bed_w, bed_h, bed_rgba, mask_w, mask_h, mask_rgba })
}

pub fn load_drifter_catalog_and_atlas(
    assets_dir: &Path,
    fish: &[Fish],
) -> Result<(DrifterCatalog, SpriteAtlas), String> {
    let lotus_path = assets_dir.join("lotus-original.png");
    let lotus_data = image::open(&lotus_path).ok().map(|im| {
        let rgba = im.to_rgba8();
        let (w, h) = rgba.dimensions();
        (rgba.into_raw(), w, h)
    });

    let drift_json_path = assets_dir.join("drifting-flora.json");
    let catalog: DrifterCatalog = std::fs::read_to_string(&drift_json_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let drift_img_path = assets_dir.join("drifting-flora.png");
    let drift_data = image::open(&drift_img_path).ok().map(|im| {
        let rgba = im.to_rgba8();
        let (w, h) = rgba.dimensions();
        (rgba.into_raw(), w, h)
    });

    let sprites = build_misc_sprites(
        lotus_data.as_ref().map(|(d, w, h)| (d.as_slice(), *w, *h)),
        drift_data.as_ref().map(|(d, w, h)| (d.as_slice(), *w, *h, &catalog)),
    );
    let mut atlas = SpriteAtlas::pack(&sprites);
    let rendered = render_fish_batch(fish, FISH_PPU);
    for (i, sp) in rendered.iter().enumerate() {
        atlas.set_fish(i, sp);
    }
    Ok((catalog, atlas))
}

pub fn save_file_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = dirs::data_local_dir() {
            return local.join("BichiPond").join("moyu-native-save.json");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(dir) = dirs::data_dir() {
            return dir.join("MoYu").join("save.json");
        }
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("moyu")
        .join("save.json")
}

pub fn load_or_create_state() -> (u64, Vec<Fish>, PondSettings, DailyStats) {
    let now_ms = Local::now().timestamp_millis();
    let path = save_file_path();
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Some(parsed) = parse_and_sanitize_save(&raw, now_ms) {
            return parsed;
        }
    }
    let today = Local::now().format("%Y-%m-%d").to_string();
    (
        1,
        create_initial_fish(now_ms),
        PondSettings::default(),
        DailyStats { date: today, count: 0, eaten: Default::default() },
    )
}

pub fn persist_state(rev: u64, fish: &[Fish], settings: &PondSettings, daily: &DailyStats) {
    let path = save_file_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let save = SaveFile {
        rev,
        fish: fish.iter().map(fish_to_saved).collect(),
        settings: settings.clone(),
        daily: daily.clone(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&save) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

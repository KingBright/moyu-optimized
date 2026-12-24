use crate::platform::PlatformWallpaper;
use muda::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use moyu_core::{QualityPreset, Season, Weather};
use std::path::Path;
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    TogglePause,
    ToggleSound,
    OpenFishPanel,
    OpenWeatherPanel,
    OpenSettingsPanel,
    SetSeason(Season),
    SetWeather(Weather),
    ToggleNight,
    SetQuality(QualityPreset),
    ToggleAutostart,
    Quit,
}

pub struct AppTray {
    _tray: TrayIcon,
    id_pause: String,
    id_sound: String,
    id_fish: String,
    id_weather_panel: String,
    id_settings: String,
    id_seasons: [(String, Season); 4],
    id_weathers: [(String, Weather); 4],
    id_night: String,
    id_qualities: [(String, QualityPreset); 3],
    id_autostart: Option<String>,
    id_quit: String,
}

impl AppTray {
    pub fn build(assets_dir: &Path) -> Result<Self, String> {
        let menu = Menu::new();

        let item_fish = MenuItem::new("我的锦鲤...", true, None);
        let item_weather = MenuItem::new("池塘天气与四季...", true, None);
        let item_settings = MenuItem::new("池塘设置...", true, None);
        let item_pause = MenuItem::new("暂停 / 恢复渲染", true, None);
        let item_sound = MenuItem::new("开启 / 关闭池畔原声", true, None);

        let sub_season = Submenu::new("四季池色", true);
        let s_sp = MenuItem::new("春 · 桃源碧潭", true, None);
        let s_su = MenuItem::new("夏 · 莲影荷风", true, None);
        let s_au = MenuItem::new("秋 · 霜叶浮波", true, None);
        let s_wi = MenuItem::new("冬 · 琼雪寒潭", true, None);
        let _ = sub_season.append_items(&[&s_sp, &s_su, &s_au, &s_wi]);

        let sub_weather = Submenu::new("随心天象", true);
        let w_sun = MenuItem::new("晴日", true, None);
        let w_cld = MenuItem::new("多云", true, None);
        let w_rain = MenuItem::new("细雨", true, None);
        let w_snow = MenuItem::new("落雪", true, None);
        let w_night = MenuItem::new("切换夜色观月", true, None);
        let _ = sub_weather.append_items(&[
            &w_sun,
            &w_cld,
            &w_rain,
            &w_snow,
            &PredefinedMenuItem::separator(),
            &w_night,
        ]);

        let sub_quality = Submenu::new("节能帧率（零画质损失）", true);
        let q_hi = MenuItem::new("细腻 · 60 FPS", true, None);
        let q_eco = MenuItem::new("均衡 · 30 FPS", true, None);
        let q_ult = MenuItem::new("极省电 · 24 FPS", true, None);
        let _ = sub_quality.append_items(&[&q_hi, &q_eco, &q_ult]);

        let _ = menu.append_items(&[
            &item_fish,
            &item_weather,
            &item_settings,
            &PredefinedMenuItem::separator(),
            &sub_season,
            &sub_weather,
            &sub_quality,
            &PredefinedMenuItem::separator(),
            &item_pause,
            &item_sound,
        ]);

        let id_autostart: Option<String>;
        #[cfg(target_os = "windows")]
        {
            let auto_item = CheckMenuItem::new("开机自动启动", true, PlatformWallpaper::is_autostart_enabled(), None);
            id_autostart = Some(auto_item.id().0.clone());
            let _ = menu.append(&auto_item);
        }
        #[cfg(not(target_os = "windows"))]
        {
            id_autostart = None;
            let _ = CheckMenuItem::new("", false, false, None);
            let _ = PlatformWallpaper::is_autostart_enabled();
        }

        let item_quit = MenuItem::new("退出 MoYu", true, None);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&item_quit);

        let icon = load_tray_icon(assets_dir)?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("MoYu · 原生省电锦鲤池塘")
            .with_icon(icon)
            .build()
            .map_err(|e| format!("TrayIconBuilder failed: {e}"))?;

        Ok(Self {
            _tray: tray,
            id_pause: item_pause.id().0.clone(),
            id_sound: item_sound.id().0.clone(),
            id_fish: item_fish.id().0.clone(),
            id_weather_panel: item_weather.id().0.clone(),
            id_settings: item_settings.id().0.clone(),
            id_seasons: [
                (s_sp.id().0.clone(), Season::Spring),
                (s_su.id().0.clone(), Season::Summer),
                (s_au.id().0.clone(), Season::Autumn),
                (s_wi.id().0.clone(), Season::Winter),
            ],
            id_weathers: [
                (w_sun.id().0.clone(), Weather::Sunny),
                (w_cld.id().0.clone(), Weather::Cloudy),
                (w_rain.id().0.clone(), Weather::Rain),
                (w_snow.id().0.clone(), Weather::Snow),
            ],
            id_night: w_night.id().0.clone(),
            id_qualities: [
                (q_hi.id().0.clone(), QualityPreset::High),
                (q_eco.id().0.clone(), QualityPreset::Eco),
                (q_ult.id().0.clone(), QualityPreset::Ultra),
            ],
            id_autostart,
            id_quit: item_quit.id().0.clone(),
        })
    }

    pub fn poll(&self) -> Vec<TrayCommand> {
        let mut out = Vec::new();
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            let id = &ev.id.0;
            if *id == self.id_pause {
                out.push(TrayCommand::TogglePause);
            } else if *id == self.id_sound {
                out.push(TrayCommand::ToggleSound);
            } else if *id == self.id_fish {
                out.push(TrayCommand::OpenFishPanel);
            } else if *id == self.id_weather_panel {
                out.push(TrayCommand::OpenWeatherPanel);
            } else if *id == self.id_settings {
                out.push(TrayCommand::OpenSettingsPanel);
            } else if *id == self.id_night {
                out.push(TrayCommand::ToggleNight);
            } else if *id == self.id_quit {
                out.push(TrayCommand::Quit);
            } else if self.id_autostart.as_deref() == Some(id.as_str()) {
                out.push(TrayCommand::ToggleAutostart);
            } else if let Some(&(_, s)) = self.id_seasons.iter().find(|(k, _)| k == id) {
                out.push(TrayCommand::SetSeason(s));
            } else if let Some(&(_, w)) = self.id_weathers.iter().find(|(k, _)| k == id) {
                out.push(TrayCommand::SetWeather(w));
            } else if let Some(&(_, q)) = self.id_qualities.iter().find(|(k, _)| k == id) {
                out.push(TrayCommand::SetQuality(q));
            }
        }
        out
    }
}

fn load_tray_icon(assets_dir: &Path) -> Result<Icon, String> {
    let p = assets_dir.join("app-icon.png");
    if let Ok(im) = image::open(&p) {
        let resized = im.resize_exact(32, 32, image::imageops::FilterType::Lanczos3).to_rgba8();
        return Icon::from_rgba(resized.into_raw(), 32, 32)
            .map_err(|e| format!("Icon::from_rgba: {e}"));
    }
    // Fallback sage green 16x16 icon
    let mut px = vec![0u8; 16 * 16 * 4];
    for chunk in px.chunks_exact_mut(4) {
        chunk.copy_from_slice(&[88, 125, 102, 255]);
    }
    Icon::from_rgba(px, 16, 16).map_err(|e| format!("fallback icon: {e}"))
}

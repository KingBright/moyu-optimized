use moyu_core::Weather;
#[cfg(not(target_arch = "wasm32"))]
use serde::Deserialize;
use std::sync::mpsc::{self, Receiver};

#[derive(Debug, Clone)]
pub struct CityChoice {
    pub name: String,
    pub admin: String,
    pub country: String,
    pub lat: f64,
    pub lon: f64,
}

impl CityChoice {
    pub fn display_name(&self) -> String {
        if self.admin.is_empty() || self.admin == self.name {
            if self.country.is_empty() {
                self.name.clone()
            } else {
                format!("{} · {}", self.name, self.country)
            }
        } else {
            format!("{} · {}", self.name, self.admin)
        }
    }
}

#[derive(Debug, Clone)]
pub struct WeatherReport {
    pub city: String,
    pub temp_c: f32,
    pub weather: Weather,
    pub is_day: bool,
    pub cloud_cover: f32,
    pub wind_kmh: f32,
    pub rain_intensity: f32,
    pub snow_intensity: f32,
    pub summary: String,
}

pub enum WeatherEvent {
    Cities(Result<Vec<CityChoice>, String>),
    Report(Result<WeatherReport, String>),
}

/// Async non-blocking Open-Meteo geocoding & weather sync client.
pub struct WeatherClient {
    rx: Option<Receiver<WeatherEvent>>,
    last_sync_secs: f64,
    pub searching: bool,
    pub syncing: bool,
    pub results: Vec<CityChoice>,
    pub last_report: Option<WeatherReport>,
    pub last_error: Option<String>,
}

impl Default for WeatherClient {
    fn default() -> Self {
        Self::new()
    }
}

impl WeatherClient {
    pub fn new() -> Self {
        Self {
            rx: None,
            last_sync_secs: -10_000.0,
            searching: false,
            syncing: false,
            results: Vec::new(),
            last_report: None,
            last_error: None,
        }
    }

    pub fn poll(&mut self) -> Option<WeatherEvent> {
        let rx = self.rx.as_ref()?;
        match rx.try_recv() {
            Ok(ev) => {
                match &ev {
                    WeatherEvent::Cities(res) => {
                        self.searching = false;
                        match res {
                            Ok(list) => {
                                self.results = list.clone();
                                self.last_error = None;
                            }
                            Err(e) => self.last_error = Some(e.clone()),
                        }
                    }
                    WeatherEvent::Report(res) => {
                        self.syncing = false;
                        match res {
                            Ok(r) => {
                                self.last_report = Some(r.clone());
                                self.last_error = None;
                            }
                            Err(e) => self.last_error = Some(e.clone()),
                        }
                    }
                }
                self.rx = None;
                Some(ev)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.searching = false;
                self.syncing = false;
                self.rx = None;
                None
            }
        }
    }

    pub fn should_auto_sync(&self, now_secs: f64) -> bool {
        !self.syncing && (now_secs - self.last_sync_secs >= 900.0)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn search_city(&mut self, query: &str) {
        let q = query.trim().to_string();
        if q.is_empty() {
            self.results.clear();
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.searching = true;
        self.last_error = None;
        std::thread::spawn(move || {
            let res = fetch_cities(&q);
            let _ = tx.send(WeatherEvent::Cities(res));
        });
    }

    #[cfg(target_arch = "wasm32")]
    pub fn search_city(&mut self, _query: &str) {}

    #[cfg(not(target_arch = "wasm32"))]
    pub fn sync_city(&mut self, city: &str, lat: f64, lon: f64, now_secs: f64) {
        let name = city.to_string();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.syncing = true;
        self.last_sync_secs = now_secs;
        self.last_error = None;
        std::thread::spawn(move || {
            let res = fetch_weather(&name, lat, lon);
            let _ = tx.send(WeatherEvent::Report(res));
        });
    }

    #[cfg(target_arch = "wasm32")]
    pub fn sync_city(&mut self, _city: &str, _lat: f64, _lon: f64, now_secs: f64) {
        self.last_sync_secs = now_secs;
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Deserialize)]
struct GeoResp {
    results: Option<Vec<GeoItem>>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Deserialize)]
struct GeoItem {
    name: String,
    #[serde(default)]
    admin1: String,
    #[serde(default)]
    country: String,
    latitude: f64,
    longitude: f64,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Deserialize)]
struct ForecastResp {
    current: Option<ForecastCurrent>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Deserialize)]
struct ForecastCurrent {
    temperature_2m: f64,
    weather_code: i32,
    is_day: i32,
    #[serde(default)]
    cloud_cover: f64,
    #[serde(default)]
    wind_speed_10m: f64,
}

#[cfg(not(target_arch = "wasm32"))]
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
fn fetch_cities(query: &str) -> Result<Vec<CityChoice>, String> {
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=6&language=zh&format=json",
        url_encode(query)
    );
    let resp: GeoResp = ureq::get(&url)
        .timeout(std::time::Duration::from_secs(8))
        .call()
        .map_err(|e| format!("网络请求失败: {e}"))?
        .into_json()
        .map_err(|e| format!("解析失败: {e}"))?;
    Ok(resp
        .results
        .unwrap_or_default()
        .into_iter()
        .map(|g| CityChoice {
            name: g.name,
            admin: g.admin1,
            country: g.country,
            lat: g.latitude,
            lon: g.longitude,
        })
        .collect())
}

#[cfg(not(target_arch = "wasm32"))]
fn fetch_weather(city: &str, lat: f64, lon: f64) -> Result<WeatherReport, String> {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,weather_code,is_day,cloud_cover,wind_speed_10m&timezone=auto"
    );
    let resp: ForecastResp = ureq::get(&url)
        .timeout(std::time::Duration::from_secs(8))
        .call()
        .map_err(|e| format!("同步天气失败: {e}"))?
        .into_json()
        .map_err(|e| format!("天气解析失败: {e}"))?;
    let cur = resp.current.ok_or_else(|| "暂无实时天气数据".to_string())?;
    let (weather, rain_i, snow_i, summary) = map_wmo_code(cur.weather_code);
    Ok(WeatherReport {
        city: city.to_string(),
        temp_c: cur.temperature_2m as f32,
        weather,
        is_day: cur.is_day != 0,
        cloud_cover: (cur.cloud_cover / 100.0).clamp(0.0, 1.0) as f32,
        wind_kmh: cur.wind_speed_10m as f32,
        rain_intensity: rain_i,
        snow_intensity: snow_i,
        summary: summary.to_string(),
    })
}

pub fn map_wmo_code(code: i32) -> (Weather, f32, f32, &'static str) {
    match code {
        0 | 1 => (Weather::Sunny, 0.0, 0.0, "晴朗微风"),
        2 | 3 | 45 | 48 => (Weather::Cloudy, 0.0, 0.0, "云影轻移"),
        51 | 53 | 61 | 80 => (Weather::Rain, 0.35, 0.0, "微雨轻落"),
        55 | 63 | 81 => (Weather::Rain, 0.62, 0.0, "细雨打荷"),
        65 | 82 | 95 | 96 | 99 => (Weather::Rain, 0.90, 0.0, "骤雨倾盆"),
        71 | 77 | 85 => (Weather::Snow, 0.0, 0.40, "微雪飘零"),
        73 | 75 | 86 => (Weather::Snow, 0.0, 0.80, "大雪纷飞"),
        _ => (Weather::Sunny, 0.0, 0.0, "池畔清朗"),
    }
}

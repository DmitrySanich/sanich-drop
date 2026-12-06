use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const APP_NAME: &str = "Sanich Drop";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const PUBLISHER_HASH: &str = "e42d37a736499aa3df0ddeeb95e54c97bcff3954f5597b8cf8171d362f6dbc43";
pub const DOWNLOADS_LIMIT: usize = 40;

pub fn now_ts() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub fn now_iso() -> String {
    // «2026-12-05T12:00:00» без внешних крейтов: считаем от epoch вручную.
    let t = now_ts() as i64;
    let days = t.div_euclid(86400);
    let secs = t.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", y, m, d, secs / 3600, (secs % 3600) / 60, secs % 60)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn user_data_dir() -> PathBuf {
    let p = dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("SanichDrop");
    let _ = fs::create_dir_all(&p);
    p
}

pub fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|x| x.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn ui_dir() -> PathBuf {
    // 1) ui/ рядом с exe (release layout), 2) подъём вверх из target/debug (cargo run)
    let mut base = app_dir();
    for _ in 0..5 {
        let cand = base.join("ui");
        if cand.join("index.html").is_file() {
            return cand.canonicalize().unwrap_or(cand);
        }
        match base.parent() {
            Some(p) => base = p.to_path_buf(),
            None => break,
        }
    }
    app_dir().join("ui")
}

pub fn load_json(path: &Path, fallback: Value) -> Value {
    match fs::read_to_string(path) {
        Ok(s) => serde_json::from_str(&s).unwrap_or(fallback),
        Err(_) => fallback,
    }
}

pub fn save_json_atomic(path: &Path, value: &Value) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("tmp");
    if let Ok(text) = serde_json::to_string_pretty(value) {
        if let Ok(mut f) = fs::File::create(&tmp) {
            let _ = f.write_all(text.as_bytes());
            let _ = f.flush();
            drop(f);
            let _ = fs::rename(&tmp, path);
        }
    }
}

pub fn sha256_hex(text: &str) -> String {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    format!("{:x}", h.finalize())
}

pub fn check_publisher_password(password: &str) -> bool {
    // constant-time сравнение
    let a = sha256_hex(password).into_bytes();
    let b = PUBLISHER_HASH.as_bytes().to_vec();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

// ------------------------------------------------------------------ settings

#[derive(Clone)]
pub struct Settings {
    pub catalog_url: String,
    pub install_root: String,
    pub publisher: String,
    pub cover_format: String,
    pub screenshot_hotkey: String,
    pub screenshots_dir: String,
    pub window_width: f64,
    pub window_height: f64,
    pub window_maximized: bool,
    pub theme: String,
}

pub fn config_json() -> Value {
    load_json(&app_dir().join("config.json"), Value::Object(Map::new()))
}

pub fn load_settings() -> Settings {
    let data = load_json(&user_data_dir().join("settings.json"), Value::Object(Map::new()));
    let cfg = config_json();
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let mut s = Settings {
        catalog_url: cfg.get("catalog_url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        install_root: home.join("Games").to_string_lossy().to_string(),
        publisher: cfg.get("publisher").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        cover_format: "poster".to_string(),
        screenshot_hotkey: "F12".to_string(),
        screenshots_dir: String::new(),
        window_width: 1220.0,
        window_height: 780.0,
        window_maximized: false,
        theme: "default".to_string(),
    };
    if let Value::Object(m) = data {
        if let Some(v) = m.get("install_root").and_then(|v| v.as_str()) {
            s.install_root = v.to_string();
        }
        if let Some(v) = m.get("publisher").and_then(|v| v.as_str()) {
            s.publisher = v.to_string();
        }
        if let Some(v) = m.get("cover_format").and_then(|v| v.as_str()) {
            if v == "poster" || v == "wide" {
                s.cover_format = v.to_string();
            }
        }
        if let Some(v) = m.get("screenshot_hotkey").and_then(|v| v.as_str()) {
            if !v.trim().is_empty() {
                s.screenshot_hotkey = v.to_string();
            }
        }
        if let Some(v) = m.get("screenshots_dir").and_then(|v| v.as_str()) {
            s.screenshots_dir = v.trim().to_string();
        }
        if let Some(v) = m.get("window_width").and_then(|v| v.as_f64()) {
            if v >= 960.0 {
                s.window_width = v;
            }
        }
        if let Some(v) = m.get("window_height").and_then(|v| v.as_f64()) {
            if v >= 620.0 {
                s.window_height = v;
            }
        }
        if let Some(v) = m.get("window_maximized").and_then(|v| v.as_bool()) {
            s.window_maximized = v;
        }
        if let Some(v) = m.get("theme").and_then(|v| v.as_str()) {
            if matches!(v, "default" | "dark" | "light") {
                s.theme = v.to_string();
            }
        }
        if !s.catalog_url.is_empty() {
            // адрес поставки из config.json важнее
        } else if let Some(v) = m.get("catalog_url").and_then(|v| v.as_str()) {
            s.catalog_url = v.to_string();
        }
    }
    s
}

pub fn save_settings(s: &Settings) {
    let v = serde_json::json!({
        "catalog_url": s.catalog_url,
        "install_root": s.install_root,
        "publisher": s.publisher,
        "cover_format": s.cover_format,
        "screenshot_hotkey": s.screenshot_hotkey,
        "screenshots_dir": s.screenshots_dir,
        "window_width": s.window_width,
        "window_height": s.window_height,
        "window_maximized": s.window_maximized,
        "theme": s.theme,
    });
    save_json_atomic(&user_data_dir().join("settings.json"), &v);
}

// ------------------------------------------------------------------ catalog

pub fn publisher_catalog_path() -> PathBuf {
    user_data_dir().join("catalog.json")
}

pub fn covers_dir() -> PathBuf {
    let p = user_data_dir().join("covers");
    let _ = fs::create_dir_all(&p);
    p
}

pub fn screenshots_dir() -> PathBuf {
    let p = user_data_dir().join("screenshots");
    let _ = fs::create_dir_all(&p);
    p
}

/// Папка снимков с учётом настройки: пусто — стандартная папка приложения.
pub fn effective_screenshots_dir() -> PathBuf {
    let s = load_settings();
    let t = s.screenshots_dir.trim();
    let p = if t.is_empty() {
        user_data_dir().join("screenshots")
    } else {
        PathBuf::from(t)
    };
    let _ = fs::create_dir_all(&p);
    p
}

pub fn load_publisher_catalog() -> Value {
    let p = publisher_catalog_path();
    if !p.is_file() {
        let v = serde_json::json!({
            "schema": 1,
            "publisher": "Мои игры",
            "games": [],
        });
        save_json_atomic(&p, &v);
        return v;
    }
    let mut v = load_json(&p, serde_json::json!({"games": []}));
    if !v.get("games").map(|g| g.is_array()).unwrap_or(false) {
        v["games"] = Value::Array(vec![]);
    }
    v
}

pub fn save_publisher_catalog(v: &Value) {
    let mut v = v.clone();
    v["schema"] = serde_json::json!(1);
    if let Some(o) = v.as_object_mut() {
        o.remove("signature");
    }
    save_json_atomic(&publisher_catalog_path(), &v);
}

pub fn catalog_games(cat: &Value) -> Vec<Value> {
    cat.get("games")
        .and_then(|g| g.as_array())
        .map(|a| a.iter().filter(|g| g.is_object()).cloned().collect())
        .unwrap_or_default()
}

// ------------------------------------------------------------------ installed

pub fn load_installed() -> Value {
    let v = load_json(&user_data_dir().join("installed.json"), serde_json::json!({"games": {}}));
    if v.get("games").map(|g| g.is_object()).unwrap_or(false) {
        v
    } else {
        serde_json::json!({"games": {}})
    }
}

pub fn save_installed(v: &Value) {
    save_json_atomic(&user_data_dir().join("installed.json"), v);
}

// ------------------------------------------------------------------ playtime

pub fn load_playtime() -> Value {
    let v = load_json(&user_data_dir().join("playtime.json"), serde_json::json!({"games": {}}));
    if v.get("games").map(|g| g.is_object()).unwrap_or(false) {
        v
    } else {
        serde_json::json!({"games": {}})
    }
}

pub fn save_playtime(v: &Value) {
    save_json_atomic(&user_data_dir().join("playtime.json"), v);
}

// ------------------------------------------------------------------ downloads

pub fn load_downloads() -> Value {
    let mut v = load_json(&user_data_dir().join("downloads.json"), serde_json::json!({"items": []}));
    if !v.get("items").map(|g| g.is_array()).unwrap_or(false) {
        v = serde_json::json!({"items": []});
    }
    if let Some(items) = v.get_mut("items").and_then(|i| i.as_array_mut()) {
        items.retain(|i| i.is_object());
        items.truncate(DOWNLOADS_LIMIT);
    }
    v
}

pub fn save_downloads(v: &Value) {
    save_json_atomic(&user_data_dir().join("downloads.json"), v);
}

pub fn mark_stale_downloads() {
    let mut v = load_downloads();
    let mut changed = false;
    if let Some(items) = v.get_mut("items").and_then(|i| i.as_array_mut()) {
        for it in items.iter_mut() {
            if it.get("status").and_then(|s| s.as_str()) == Some("downloading") {
                it["status"] = serde_json::json!("error");
                it["ok"] = serde_json::json!(false);
                it["error"] = serde_json::json!("Загрузка прервана — приложение было закрыто");
                it["finished_at"] = serde_json::json!(now_ts());
                changed = true;
            }
        }
    }
    if changed {
        save_downloads(&v);
    }
}

// ------------------------------------------------------------------ task

#[derive(Clone, Serialize)]
pub struct Task {
    pub active: bool,
    pub kind: String,
    pub title: String,
    pub game_id: String,
    pub stage: String,
    pub stage_title: String,
    pub stage_index: i64,
    pub stage_count: i64,
    pub pct: f64,
    pub speed: f64,
    pub eta: f64,
    pub message: String,
    pub error: String,
    pub ok: bool,
    pub result: Value,
    pub started_at: f64,
    pub finished_at: f64,
}

impl Default for Task {
    fn default() -> Self {
        Task {
            active: false,
            kind: String::new(),
            title: String::new(),
            game_id: String::new(),
            stage: String::new(),
            stage_title: String::new(),
            stage_index: 0,
            stage_count: 0,
            pct: 0.0,
            speed: 0.0,
            eta: 0.0,
            message: String::new(),
            error: String::new(),
            ok: false,
            result: Value::Null,
            started_at: 0.0,
            finished_at: 0.0,
        }
    }
}

pub struct AppState {
    pub settings: Mutex<Settings>,
    pub catalog: Mutex<Value>,
    pub catalog_source: Mutex<String>,
    pub catalog_error: Mutex<String>,
    pub catalog_rev: AtomicU64,
    pub unlocked: AtomicBool,
    pub task: Mutex<Task>,
    pub cancel: AtomicBool,
    pub active_plays: Mutex<HashMap<String, u32>>,
    /// id игры, которая запускалась последней — к ней привязываются скриншоты
    pub last_game: Mutex<String>,
    /// состояние глобального хоткея: "ok:<key>" или "fail:<key>"
    pub hotkey_status: Mutex<String>,
}

impl AppState {
    pub fn new() -> AppState {
        mark_stale_downloads();
        let st = AppState {
            settings: Mutex::new(load_settings()),
            catalog: Mutex::new(load_publisher_catalog()),
            catalog_source: Mutex::new("local".to_string()),
            catalog_error: Mutex::new(String::new()),
            catalog_rev: AtomicU64::new(0),
            unlocked: AtomicBool::new(false),
            task: Mutex::new(Task::default()),
            cancel: AtomicBool::new(false),
            active_plays: Mutex::new(HashMap::new()),
            last_game: Mutex::new(String::new()),
            hotkey_status: Mutex::new(String::new()),
        };
        st.refresh_catalog();
        st
    }

    pub fn refresh_catalog(&self) {
        let url = self.settings.lock().unwrap().catalog_url.clone();
        let mut err = String::new();
        let mut data = Value::Null;
        let mut source = "local".to_string();
        if url.trim().is_empty() {
            data = load_publisher_catalog();
        } else {
            source = "remote".to_string();
            match fetch_json(&url) {
                Ok(v) => {
                    data = v;
                    let _ = fs::write(user_data_dir().join("catalog_cache.json"), serde_json::to_string(&data).unwrap_or_default());
                }
                Err(e) => {
                    err = e;
                    data = load_json(&user_data_dir().join("catalog_cache.json"), serde_json::json!({"games": []}));
                }
            }
        }
        if !data.get("games").map(|g| g.is_array()).unwrap_or(false) {
            data["games"] = Value::Array(vec![]);
        }
        *self.catalog.lock().unwrap() = data;
        *self.catalog_source.lock().unwrap() = source;
        *self.catalog_error.lock().unwrap() = err;
        self.catalog_rev.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

pub fn fetch_json(url: &str) -> Result<Value, String> {
    let resp = ureq::get(url)
        .timeout(std::time::Duration::from_secs(25))
        .call()
        .map_err(|e| format!("{e}"))?;
    let text = resp.into_string().map_err(|e| format!("{e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("Некорректный JSON: {e}"))
}

use crate::state::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct Cancelled;
pub struct EngineError(pub String);

impl From<std::io::Error> for EngineError {
    fn from(e: std::io::Error) -> Self {
        EngineError(e.to_string())
    }
}

pub fn normalize_cloud_url(url: &str) -> String {
    let url = url.trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return url.to_string();
    }
    let lower = url.to_lowercase();
    if lower.contains("drive.google.com") || lower.contains("docs.google.com") {
        if let Some(id) = extract_between(url, "/file/d/", "/") {
            return format!("https://drive.usercontent.google.com/download?id={}&export=download&confirm=t", id);
        }
        if let Some(id) = query_param(url, "id") {
            return format!("https://drive.usercontent.google.com/download?id={}&export=download&confirm=t", id);
        }
    }
    if lower.contains("disk.yandex") || lower.contains("yadi.sk") {
        if let Some(id) = extract_between(url, "/d/", "/").or_else(|| extract_between(url, "/d/", "")) {
            if !url.ends_with("/download") {
                return format!("https://disk.yandex.ru/d/{}/download", id);
            }
        }
    }
    if lower.contains("dropbox.com") {
        if lower.contains("dl=0") {
            return url.replace("dl=0", "dl=1");
        }
        if !lower.contains("dl=1") {
            let sep = if url.contains('?') { "&" } else { "?" };
            return format!("{}{}dl=1", url, sep);
        }
    }
    url.to_string()
}

fn extract_between(s: &str, start: &str, end: &str) -> Option<String> {
    let i = s.find(start)? + start.len();
    let rest = &s[i..];
    let j = if end.is_empty() { rest.len() } else { rest.find(end)? };
    if j == 0 { None } else { Some(rest[..j].to_string()) }
}

fn query_param(url: &str, key: &str) -> Option<String> {
    let q = url.split('?').nth(1)?;
    for pair in q.split('&') {
        let mut it = pair.splitn(2, '=');
        if it.next() == Some(key) {
            return it.next().map(|v| v.to_string());
        }
    }
    None
}

fn set_task(st: &AppState, f: impl FnOnce(&mut Task)) {
    if let Ok(mut t) = st.task.lock() {
        f(&mut t);
    }
}

fn progress(st: &AppState, stage: &str, title: &str, idx: i64, pct: f64, speed: f64, eta: f64, msg: &str) {
    set_task(st, |t| {
        t.stage = stage.to_string();
        t.stage_title = title.to_string();
        t.stage_index = idx;
        t.stage_count = 4;
        t.pct = pct.clamp(0.0, 1.0);
        t.speed = speed;
        t.eta = eta;
        t.message = msg.to_string();
    });
}

fn find_game<'a>(catalog: &'a Value, id: &str) -> Option<Value> {
    catalog_games(catalog).into_iter().find(|g| g.get("id").and_then(|v| v.as_str()) == Some(id))
}

fn part_url(catalog: &Value, base: &str, part: &Value) -> String {
    let u = part.get("url").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if u.starts_with("http://") || u.starts_with("https://") {
        return u;
    }
    if !base.is_empty() {
        return format!("{}/{}", base.trim_end_matches('/'), u.trim_start_matches('/'));
    }
    u
}

pub fn install_game(st: Arc<AppState>, game_id: String, target_dir: String, create_shortcut: bool) -> Result<Value, EngineError> {
    let catalog = st.catalog.lock().unwrap().clone();
    let source = st.catalog_source.lock().unwrap().clone();
    let game = find_game(&catalog, &game_id).ok_or_else(|| EngineError("Игра не найдена в каталоге".into()))?;
    if source == "empty" {
        return Err(EngineError("Каталог недоступен".into()));
    }
    let title = game.get("title").and_then(|v| v.as_str()).unwrap_or(&game_id).to_string();
    let target = PathBuf::from(&target_dir);
    if target_dir.trim().is_empty() {
        return Err(EngineError("Укажи папку установки".into()));
    }
    let parts = game.get("parts").and_then(|p| p.as_array()).cloned().unwrap_or_default();
    if parts.is_empty() {
        return Err(EngineError("В каталоге нет ссылки на файл игры".into()));
    }
    let total_size: i64 = parts.iter().map(|p| p.get("size").and_then(|v| v.as_i64()).unwrap_or(0)).sum();
    let cache = user_data_dir().join("cache").join(&game_id);
    let _ = fs::create_dir_all(&cache);
    let _ = fs::create_dir_all(&target);

    // ------------------------------------------------------------- download
    progress(&st, "download", "Скачивание", 1, 0.0, 0.0, 0.0, "");
    let mut downloaded: Vec<PathBuf> = Vec::new();
    let mut done_bytes: i64 = 0;
    let start = Instant::now();
    let mut last_tick = Instant::now();
    let mut last_bytes: i64 = 0;
    for (i, part) in parts.iter().enumerate() {
        if st.cancel.load(Ordering::SeqCst) {
            cleanup_cache(&cache);
            return Err(EngineError("Отменено".into()));
        }
        let url = part_url(&catalog, &st.settings.lock().unwrap().catalog_url, part);
        let size = part.get("size").and_then(|v| v.as_i64()).unwrap_or(0);
        let dst = cache.join(format!("part{:03}.bin", i));
        if let Ok(meta) = fs::metadata(&dst) {
            if size > 0 && meta.len() == size as u64 {
                downloaded.push(dst.clone());
                done_bytes += size;
                continue;
            }
        }
        download_url(&st, &url, &dst, size, done_bytes, total_size, start, &mut last_tick, &mut last_bytes)?;
        done_bytes += fs::metadata(&dst).map(|m| m.len() as i64).unwrap_or(0);
        downloaded.push(dst);
    }

    // ------------------------------------------------------------- verify
    progress(&st, "verify", "Проверка целостности", 2, 0.72, 0.0, 0.0, "");
    let package = cache.join(format!("{}.gpkg", game_id));
    if downloaded.len() == 1 {
        let _ = fs::copy(&downloaded[0], &package);
    } else {
        let mut out = fs::File::create(&package)?;
        for p in &downloaded {
            let mut f = fs::File::open(p)?;
            std::io::copy(&mut f, &mut out)?;
        }
    }
    let expected = game.get("sha256").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
    if !expected.is_empty() {
        let got = sha256_file(&package)?;
        if got != expected {
            cleanup_cache(&cache);
            return Err(EngineError("SHA-256 пакета не совпал — скачивание повреждено".into()));
        }
    }

    // ------------------------------------------------------------- extract
    progress(&st, "extract", "Распаковка", 3, 0.80, 0.0, 0.0, "");
    let launch = game.get("launch").and_then(|v| v.as_str()).unwrap_or("").replace('\\', "/");
    let exe: PathBuf;
    let launch_rel: String;
    let is_zip = package
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("zip"))
        .unwrap_or(false)
        || is_zip_magic(&package);
    if is_zip {
        extract_zip(&st, &package, &target)?;
        let want = target.join(launch.trim_start_matches("./"));
        if !launch.is_empty() && want.is_file() {
            exe = want;
            launch_rel = launch.trim_start_matches("./").to_string();
        } else {
            let mut cands = Vec::new();
            collect_exes(&target, &mut cands);
            cands.sort_by_key(|p| std::cmp::Reverse(fs::metadata(p).map(|m| m.len()).unwrap_or(0)));
            exe = cands.into_iter().next().ok_or_else(|| EngineError("После установки не найден .exe игры".into()))?;
            launch_rel = rel_string(&exe, &target);
        }
    } else {
        let name = if launch.is_empty() {
            game.get("title").and_then(|v| v.as_str()).unwrap_or(&game_id).to_string() + ".exe"
        } else {
            Path::new(&launch).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "game.exe".into())
        };
        let dest = target.join(&name);
        fs::copy(&package, &dest)?;
        exe = dest;
        launch_rel = name;
    }

    // ------------------------------------------------------------- finish
    progress(&st, "finish", "Ярлыки и регистрация", 4, 0.97, 0.0, 0.0, "");
    let mut shortcuts = Vec::new();
    if create_shortcut {
        shortcuts = create_shortcuts(&title, &exe);
    }
    let record = json!({
        "id": game_id,
        "title": title,
        "version": game.get("version").cloned().unwrap_or(json!("")),
        "dir": target.to_string_lossy(),
        "launch": launch_rel,
        "installed_at": now_iso(),
        "size": total_size,
        "shortcuts": shortcuts,
    });
    let mut reg = load_installed();
    reg["games"][&game_id] = record.clone();
    save_installed(&reg);
    cleanup_cache(&cache);
    set_task(&st, |t| t.pct = 1.0);
    Ok(record)
}

fn cleanup_cache(cache: &Path) {
    let _ = fs::remove_dir_all(cache);
}

fn is_zip_magic(p: &Path) -> bool {
    let mut buf = [0u8; 4];
    if let Ok(mut f) = fs::File::open(p) {
        if f.read_exact(&mut buf).is_ok() {
            return buf == *b"PK\x03\x04" || buf == *b"PK\x05\x06";
        }
    }
    false
}

fn collect_exes(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                collect_exes(&p, out);
            } else if p.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("exe")).unwrap_or(false) {
                out.push(p);
            }
        }
    }
}

fn rel_string(p: &Path, base: &Path) -> String {
    p.strip_prefix(base).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

#[allow(clippy::too_many_arguments)]
fn download_url(
    st: &Arc<AppState>, url: &str, dst: &Path, size: i64,
    done_bytes: i64, total_size: i64, start: Instant,
    last_tick: &mut Instant, last_bytes: &mut i64,
) -> Result<(), EngineError> {
    if url.is_empty() {
        return Err(EngineError("В каталоге пустая ссылка на файл".into()));
    }
    let resp = ureq::get(url)
        .timeout(Duration::from_secs(60))
        .call()
        .map_err(|e| EngineError(format!("Не удалось скачать игру: {e}")))?;
    let _ = fs::remove_file(dst);
    let mut reader = resp.into_reader();
    let mut file = fs::File::create(dst)?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut got: i64 = 0;
    loop {
        if st.cancel.load(Ordering::SeqCst) {
            let _ = fs::remove_file(dst);
            return Err(EngineError("Отменено".into()));
        }
        let n = reader.read(&mut buf).map_err(|e| EngineError(format!("Ошибка загрузки: {e}")))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        got += n as i64;
        if last_tick.elapsed() >= Duration::from_millis(350) {
            let now_bytes = done_bytes + got;
            let dt = last_tick.elapsed().as_secs_f64().max(0.001);
            let speed = ((now_bytes - *last_bytes) as f64 / dt).max(0.0);
            let total = if total_size > 0 { total_size } else { size };
            let frac = if total > 0 { (now_bytes as f64 / total as f64).min(1.0) } else { 0.0 };
            let eta = if speed > 1.0 && total > 0 { ((total - now_bytes) as f64 / speed).max(0.0) } else { 0.0 };
            progress(st, "download", "Скачивание", 1, frac * 0.72, speed, eta, "");
            *last_tick = Instant::now();
            *last_bytes = now_bytes;
        }
    }
    file.flush()?;
    let _ = start;
    if size > 0 && got != size {
        let _ = fs::remove_file(dst);
        return Err(EngineError(format!("Размер скачанного файла не совпал: получено {} из {}", got, size)));
    }
    Ok(())
}

fn sha256_file(p: &Path) -> Result<String, EngineError> {
    let mut f = fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 512 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}

fn extract_zip(st: &AppState, zip_path: &Path, target: &Path) -> Result<(), EngineError> {
    let file = fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| EngineError(format!("Повреждён архив игры: {e}")))?;
    let total: u64 = (0..archive.len()).filter_map(|i| archive.by_index(i).ok().map(|f| f.size())).sum();
    let mut written: u64 = 0;
    for i in 0..archive.len() {
        if st.cancel.load(Ordering::SeqCst) {
            return Err(EngineError("Отменено".into()));
        }
        let mut entry = archive.by_index(i).map_err(|e| EngineError(format!("Ошибка чтения архива: {e}")))?;
        let Some(name) = entry.enclosed_name().map(|p| p.to_path_buf()) else { continue };
        let dest = target.join(&name);
        if entry.is_dir() {
            let _ = fs::create_dir_all(&dest);
            continue;
        }
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut out = fs::File::create(&dest)?;
        std::io::copy(&mut entry, &mut out)?;
        written += entry.size();
        if total > 0 && (written % (8 * 1024 * 1024) < entry.size()) {
            let frac = (written as f64 / total as f64).min(1.0);
            progress(st, "extract", "Распаковка", 3, 0.80 + frac * 0.17, 0.0, 0.0, "");
        }
    }
    Ok(())
}

fn create_shortcuts(title: &str, exe: &Path) -> Vec<String> {
    let mut made = Vec::new();
    let desktop = dirs::desktop_dir().unwrap_or_else(|| PathBuf::from("."));
    let start_menu = dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("Microsoft/Windows/Start Menu/Programs");
    let safe: String = title.chars().map(|c| if "\\/:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    for dir in [desktop, start_menu] {
        let lnk = dir.join(format!("{}.lnk", safe.trim()));
        let ps = format!(
            "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.WorkingDirectory='{}';$s.Save()",
            lnk.to_string_lossy().replace('\'', "''"),
            exe.to_string_lossy().replace('\'', "''"),
            exe.parent().unwrap_or(Path::new(".")).to_string_lossy().replace('\'', "''"),
        );
        let ok = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            made.push(lnk.to_string_lossy().to_string());
        }
    }
    made
}

// ------------------------------------------------------------------ play

pub fn play_game(st: Arc<AppState>, game_id: &str) -> Result<Value, EngineError> {
    let reg = load_installed();
    let rec = reg.get("games").and_then(|g| g.get(game_id)).cloned()
        .ok_or_else(|| EngineError("Игра не установлена".into()))?;
    let dir = PathBuf::from(rec.get("dir").and_then(|v| v.as_str()).unwrap_or(""));
    let launch = rec.get("launch").and_then(|v| v.as_str()).unwrap_or("");
    let exe = if launch.is_empty() { PathBuf::new() } else { dir.join(launch.replace('/', "\\")) };
    if !exe.is_file() {
        return Err(EngineError("Файл игры не найден. Переустанови игру.".into()));
    }
    let mut cmd = Command::new(&exe);
    cmd.current_dir(&dir);
    let child = cmd.spawn().map_err(|e| EngineError(format!("Не удалось запустить игру: {e}")))?;
    let pid = child.id();
    let started = now_ts();
    st.active_plays.lock().unwrap().insert(game_id.to_string(), pid);
    let gid = game_id.to_string();
    std::thread::spawn(move || {
        let mut child = child;
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => std::thread::sleep(Duration::from_secs(2)),
                Err(_) => break,
            }
        }
        let secs = start.elapsed().as_secs() as i64;
        if let Ok(mut plays) = st.active_plays.lock() {
            plays.remove(&gid);
        }
        if secs >= 5 {
            record_playtime(&gid, secs);
        }
    });
    Ok(json!({"pid": pid, "started_at": started}))
}

fn record_playtime(game_id: &str, secs: i64) {
    let mut data = load_playtime();
    let today = now_iso()[..10].to_string();
    {
        let games = data["games"].as_object_mut().unwrap();
        let rec = games.entry(game_id.to_string()).or_insert_with(|| json!({"seconds": 0, "days": {}, "last_played": ""}));
        let total = rec.get("seconds").and_then(|v| v.as_i64()).unwrap_or(0) + secs;
        rec["seconds"] = json!(total);
        if !rec.get("days").map(|d| d.is_object()).unwrap_or(false) {
            rec["days"] = json!({});
        }
        let day_val = rec["days"].get(&today).and_then(|v| v.as_i64()).unwrap_or(0) + secs;
        rec["days"][&today] = json!(day_val);
        rec["last_played"] = json!(today);
    }
    save_playtime(&data);
}

pub fn playtime_summary(game_id: &str, days: i64) -> Value {
    let data = load_playtime();
    let rec = data.get("games").and_then(|g| g.get(game_id)).cloned().unwrap_or(json!({}));
    let total = rec.get("seconds").and_then(|v| v.as_i64()).unwrap_or(0);
    let today = now_iso()[..10].to_string();
    let cutoff = shift_date(&today, -days);
    let mut recent = 0i64;
    if let Some(days_map) = rec.get("days").and_then(|d| d.as_object()) {
        for (k, v) in days_map {
            if k.as_str() >= cutoff.as_str() {
                recent += v.as_i64().unwrap_or(0);
            }
        }
    }
    json!({
        "playtime": total,
        "playtime_2w": recent,
        "last_played": rec.get("last_played").cloned().unwrap_or(json!("")),
        "playing": false,
    })
}

fn shift_date(date: &str, delta: i64) -> String {
    // date = YYYY-MM-DD, переводим в дни от эпохи
    let parts: Vec<i64> = date.split('-').filter_map(|p| p.parse().ok()).collect();
    if parts.len() != 3 {
        return date.to_string();
    }
    let (y, m, d) = (parts[0], parts[1] as u32, parts[2] as u32);
    let days = days_from_civil(y, m, d) + delta;
    let (yy, mm, dd) = civil_from_days_pub(days);
    format!("{:04}-{:02}-{:02}", yy, mm, dd)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

pub fn civil_from_days_pub(z: i64) -> (i64, u32, u32) {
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

pub fn uninstall_game(game_id: &str) -> Result<Value, EngineError> {
    let mut reg = load_installed();
    let rec = reg.get("games").and_then(|g| g.get(game_id)).cloned()
        .ok_or_else(|| EngineError("Игра не установлена".into()))?;
    let mut removed_shortcuts = Vec::new();
    if let Some(arr) = rec.get("shortcuts").and_then(|v| v.as_array()) {
        for s in arr {
            if let Some(p) = s.as_str() {
                if fs::remove_file(p).is_ok() {
                    removed_shortcuts.push(p.to_string());
                }
            }
        }
    }
    let mut removed_dir = false;
    if let Some(d) = rec.get("dir").and_then(|v| v.as_str()) {
        let p = PathBuf::from(d);
        let comps = p.components().count();
        if p.is_dir() && comps >= 3 && Some(&p) != dirs::home_dir().as_ref() {
            if fs::remove_dir_all(&p).is_ok() {
                removed_dir = true;
            }
        }
    }
    if let Some(games) = reg.get_mut("games").and_then(|g| g.as_object_mut()) {
        games.remove(game_id);
    }
    save_installed(&reg);
    Ok(json!({"removed_dir": removed_dir, "removed_shortcuts": removed_shortcuts}))
}

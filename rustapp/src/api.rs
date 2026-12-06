use crate::install;
use crate::state::*;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub fn dispatch(st: Arc<AppState>, method: &str, args: &[Value]) -> Value {
    let arg = |i: usize| -> String { args.get(i).and_then(|v| v.as_str()).unwrap_or("").to_string() };
    match method {
        "bootstrap" => bootstrap(&st),
        "get_state" => json!({
            "task": st.task.lock().unwrap().clone(),
            "catalog": catalog_meta(&st),
            "active_game": active_game_id(&st),
        }),
        "save_settings" => save_settings(&st, args.get(0).cloned().unwrap_or(json!({}))),
        "refresh_catalog" => {
            st.refresh_catalog();
            json!({"ok": true})
        }
        "publisher_unlock" => {
            let p = arg(0);
            if check_publisher_password(&p) {
                st.unlocked.store(true, Ordering::SeqCst);
                json!({"ok": true})
            } else {
                json!({"ok": false, "error": "Неверный пароль"})
            }
        }
        "publisher_lock" => {
            st.unlocked.store(false, Ordering::SeqCst);
            json!({"ok": true})
        }
        "library_list" => library_list(&st),
        "library_add" => library_add(
            &st,
            args.get(0).and_then(|v| v.as_str()).unwrap_or("").trim(),
            args.get(1).and_then(|v| v.as_str()).unwrap_or("").trim(),
            args.get(2).and_then(|v| v.as_str()).unwrap_or("").trim(),
            args.get(3).and_then(|v| v.as_str()).unwrap_or("").trim(),
            args.get(4).and_then(|v| v.as_str()).unwrap_or("").trim(),
            args.get(5).and_then(|v| v.as_str()).unwrap_or("").trim(),
        ),
        "library_remove" => library_remove(&st, &arg(0)),
        "library_edit" => library_edit(
            &st,
            &arg(0),
            args.get(1).and_then(|v| v.as_str()).unwrap_or("").trim(),
            args.get(2).and_then(|v| v.as_str()).unwrap_or("").trim(),
            args.get(3).and_then(|v| v.as_str()).unwrap_or("").trim(),
            args.get(4).and_then(|v| v.as_str()).unwrap_or("").trim(),
            args.get(5).and_then(|v| v.as_str()).unwrap_or("").trim(),
            args.get(6).and_then(|v| v.as_str()).unwrap_or("").trim(),
        ),
        "screenshots_list" => crate::shot::list(),
        "screenshot_capture" => crate::shot::capture_now(&st),
        "screenshot_delete" => crate::shot::delete(&arg(0)),
        "screenshot_open_folder" => {
            open_in_explorer(&crate::state::effective_screenshots_dir(), false);
            json!({"ok": true})
        }
        "screenshot_pick_folder" => pick_folder(),
        "pick_folder" => {
            let start = arg(0);
            let start = if start.is_empty() { st.settings.lock().unwrap().install_root.clone() } else { start };
            match rfd::FileDialog::new().set_directory(&start).pick_folder() {
                Some(p) => json!({"path": p.to_string_lossy()}),
                None => json!({"path": ""}),
            }
        }
        "pick_cover" => match rfd::FileDialog::new()
            .add_filter("Картинка", &["png", "jpg", "jpeg", "webp", "bmp"])
            .pick_file()
        {
            Some(p) => json!({"path": p.to_string_lossy()}),
            None => json!({"path": ""}),
        },
        "install" => start_install(st.clone(), arg(0), arg(1), args.get(2).and_then(|v| v.as_bool()).unwrap_or(false)),
        "play" => match install::play_game(st.clone(), &arg(0)) {
            Ok(v) => {
                *st.last_game.lock().unwrap() = arg(0);
                let mut out = v;
                out["ok"] = json!(true);
                out
            }
            Err(e) => json!({"ok": false, "error": e.0}),
        },
        "uninstall" => match install::uninstall_game(&arg(0)) {
            Ok(v) => {
                let mut out = v;
                out["ok"] = json!(true);
                out
            }
            Err(e) => json!({"ok": false, "error": e.0}),
        },
        "game_stats" => {
            let gid = arg(0);
            let mut s = install::playtime_summary(&gid, 14);
            let playing = st.active_plays.lock().unwrap().contains_key(&gid);
            s["playing"] = json!(playing);
            s["ok"] = json!(true);
            s
        }
        "downloads_clear" => {
            save_downloads(&json!({"items": []}));
            json!({"ok": true})
        }
        "cancel" => {
            st.cancel.store(true, Ordering::SeqCst);
            json!({"ok": true})
        }
        "open_folder" => {
            let p = arg(0);
            if !p.is_empty() {
                open_in_explorer(Path::new(&p), false);
            }
            json!({"ok": true})
        }
        "open_game_folder" => {
            let reg = load_installed();
            if let Some(dir) = reg.get("games").and_then(|g| g.get(&arg(0))).and_then(|r| r.get("dir")).and_then(|d| d.as_str()) {
                open_in_explorer(Path::new(dir), false);
            }
            json!({"ok": true})
        }
        other => json!({"ok": false, "error": format!("Неизвестный метод: {other}")}),
    }
}

fn open_in_explorer(p: &Path, select: bool) {
    let _ = if select && p.is_file() {
        std::process::Command::new("explorer").arg("/select,").arg(p).spawn()
    } else {
        std::process::Command::new("explorer").arg(p).spawn()
    };
}

fn catalog_meta(st: &AppState) -> Value {
    let cat = st.catalog.lock().unwrap().clone();
    json!({
        "source": st.catalog_source.lock().unwrap().clone(),
        "error": st.catalog_error.lock().unwrap().clone(),
        "publisher": cat.get("publisher").cloned().unwrap_or(json!("")),
        "count": catalog_games(&cat).len(),
        "configured": !st.settings.lock().unwrap().catalog_url.trim().is_empty(),
    })
}

fn cover_url_for(g: &Value, key: &str) -> String {
    let field = if key == "wide" { "cover_wide" } else { "cover" };
    if let Some(c) = g.get(field).and_then(|v| v.as_str()) {
        if c.starts_with("http://") || c.starts_with("https://") {
            return c.to_string();
        }
    }
    if let Some(url) = g.get("cover_url").and_then(|v| v.as_str()) {
        if url.starts_with("http") {
            return url.to_string();
        }
    }
    let id = g.get("id").and_then(|v| v.as_str()).unwrap_or("");
    if key == "wide" {
        format!("/cover-wide/{}", id)
    } else {
        format!("/cover/{}", id)
    }
}

pub fn resolve_cover(id: &str, wide: bool) -> Option<PathBuf> {
    let cat = load_publisher_catalog();
    let games = catalog_games(&cat);
    for g in games {
        if g.get("id").and_then(|v| v.as_str()) != Some(id) {
            continue;
        }
        let keys: [&str; 2] = if wide { ["cover_wide", "cover"] } else { ["cover", "cover_wide"] };
        for k in keys {
            if let Some(rel) = g.get(k).and_then(|v| v.as_str()) {
                if rel.starts_with("http") {
                    continue;
                }
                let p = user_data_dir().join(rel.trim_start_matches('/'));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    let dir = covers_dir();
    let suffix = if wide { "-wide" } else { "" };
    for ext in ["png", "jpg", "jpeg", "webp", "bmp"] {
        let p = dir.join(format!("{}{}.{}", id, suffix, ext));
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// id игры, которая прямо сейчас запущена из лаунчера ("" — никакая).
fn active_game_id(st: &AppState) -> String {
    let last = st.last_game.lock().map(|g| g.clone()).unwrap_or_default();
    let plays = match st.active_plays.lock() {
        Ok(p) => p,
        Err(_) => return String::new(),
    };
    if plays.is_empty() {
        return String::new();
    }
    if plays.contains_key(&last) {
        return last;
    }
    plays.keys().next().cloned().unwrap_or_default()
}

fn bootstrap(st: &AppState) -> Value {
    let cat = st.catalog.lock().unwrap().clone();
    let source = st.catalog_source.lock().unwrap().clone();
    let installed = load_installed();
    let ins_map = installed.get("games").and_then(|g| g.as_object()).cloned().unwrap_or_default();
    let mut games = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for g in catalog_games(&cat) {
        let id = g.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if id.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        let mut item = Map::new();
        item.insert("id".into(), json!(id));
        item.insert("title".into(), g.get("title").cloned().unwrap_or(json!("")));
        item.insert("version".into(), g.get("version").cloned().unwrap_or(json!("")));
        item.insert("description".into(), g.get("description").cloned().unwrap_or(json!("")));
        item.insert("size".into(), g.get("size").cloned().unwrap_or(json!(0)));
        item.insert("uncompressed".into(), g.get("uncompressed").cloned().unwrap_or(json!(0)));
        item.insert("cover_url".into(), json!(cover_url_for(&g, "poster")));
        item.insert("cover_wide_url".into(), json!(cover_url_for(&g, "wide")));
        item.insert("in_catalog".into(), json!(true));
        item.insert("installed".into(), ins_map.get(&id).cloned().unwrap_or(Value::Null));
        let mut pt = install::playtime_summary(&id, 14);
        if let Some(o) = pt.as_object_mut() {
            for (k, v) in o.clone() {
                item.insert(k, v);
            }
        }
        games.push(Value::Object(item));
    }
    for (id, rec) in ins_map.iter() {
        if seen.contains(id) {
            continue;
        }
        let mut item = Map::new();
        item.insert("id".into(), json!(id));
        item.insert("title".into(), rec.get("title").cloned().unwrap_or(json!(id)));
        item.insert("version".into(), rec.get("version").cloned().unwrap_or(json!("")));
        item.insert("description".into(), json!("Установлено, но отсутствует в текущем каталоге."));
        item.insert("size".into(), rec.get("size").cloned().unwrap_or(json!(0)));
        item.insert("uncompressed".into(), json!(0));
        item.insert("cover_url".into(), json!(""));
        item.insert("cover_wide_url".into(), json!(""));
        item.insert("in_catalog".into(), json!(false));
        item.insert("installed".into(), rec.clone());
        let pt = install::playtime_summary(id, 14);
        if let Some(o) = pt.as_object() {
            for (k, v) in o {
                item.insert(k.clone(), v.clone());
            }
        }
        games.push(Value::Object(item));
    }
    let settings = st.settings.lock().unwrap().clone();
    let dl = load_downloads();
    json!({
        "app": {"name": APP_NAME, "version": APP_VERSION},
        "settings": {
            "catalog_url": settings.catalog_url,
            "install_root": settings.install_root,
            "publisher": settings.publisher,
            "cover_format": settings.cover_format,
            "screenshot_hotkey": settings.screenshot_hotkey,
            "screenshots_dir": settings.screenshots_dir,
            "screenshots_default": crate::state::screenshots_dir().to_string_lossy(),
            "theme": settings.theme,
        },
        "publisher_unlocked": st.unlocked.load(Ordering::SeqCst),
        "hotkey_status": st.hotkey_status.lock().map(|s| s.clone()).unwrap_or_default(),
        "active_game": active_game_id(st),
        "catalog": catalog_meta(st),
        "games": games,
        "downloads": dl.get("items").cloned().unwrap_or(json!([])),
        "task": st.task.lock().unwrap().clone(),
        "source": source,
        "paths": {"config": user_data_dir().to_string_lossy(), "release": app_dir().to_string_lossy()},
    })
}

fn save_settings(st: &AppState, patch: Value) -> Value {
    let mut s = st.settings.lock().unwrap().clone();
    let old_url = s.catalog_url.clone();
    if let Some(o) = patch.as_object() {
        if let Some(v) = o.get("catalog_url").and_then(|v| v.as_str()) {
            s.catalog_url = v.trim().to_string();
        }
        if let Some(v) = o.get("install_root").and_then(|v| v.as_str()) {
            if !v.trim().is_empty() {
                s.install_root = v.trim().to_string();
            }
        }
        if let Some(v) = o.get("publisher").and_then(|v| v.as_str()) {
            s.publisher = v.trim().to_string();
        }
        if let Some(v) = o.get("cover_format").and_then(|v| v.as_str()) {
            if v == "poster" || v == "wide" {
                s.cover_format = v.to_string();
            }
        }
        if let Some(v) = o.get("screenshot_hotkey").and_then(|v| v.as_str()) {
            if !v.trim().is_empty() {
                s.screenshot_hotkey = v.trim().to_string();
            }
        }
        if let Some(v) = o.get("screenshots_dir").and_then(|v| v.as_str()) {
            let dir = v.trim().to_string();
            if !dir.is_empty() {
                if let Err(e) = std::fs::create_dir_all(&dir) {
                    return json!({"ok": false, "error": format!("Не удалось открыть папку: {}", e)});
                }
            }
            s.screenshots_dir = dir;
        }
        if let Some(v) = o.get("theme").and_then(|v| v.as_str()) {
            if matches!(v, "default" | "dark" | "light") {
                s.theme = v.to_string();
            }
        }
    }
    save_settings_file(&s);
    let changed_url = old_url != s.catalog_url;
    *st.settings.lock().unwrap() = s;
    if changed_url {
        st.refresh_catalog();
    }
    json!({"ok": true})
}

fn save_settings_file(s: &Settings) {
    crate::state::save_settings(s);
}

/// Нативный выбор папки (FolderBrowserDialog через PowerShell).
fn pick_folder() -> Value {
    use std::os::windows::process::CommandExt;
    let script = r#"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms | Out-Null
$d = New-Object System.Windows.Forms.FolderBrowserDialog
$d.Description = 'Куда сохранять скриншоты Sanich Drop'
$d.ShowNewFolderButton = $true
if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { [Console]::Out.Write($d.SelectedPath) }
"#;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-Command", script])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output();
    match out {
        Ok(o) => {
            let path = String::from_utf8_lossy(&o.stdout).trim().to_string();
            json!({"ok": true, "path": path})
        }
        Err(e) => json!({"ok": false, "error": format!("Не удалось открыть выбор папки: {}", e)}),
    }
}

fn library_list(_st: &AppState) -> Value {
    let cat = load_publisher_catalog();
    let games: Vec<Value> = catalog_games(&cat)
        .into_iter()
        .map(|g| {
            let id = g.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let url = g.get("parts").and_then(|p| p.as_array()).and_then(|a| a.first()).and_then(|p| p.get("url")).and_then(|u| u.as_str()).unwrap_or("").to_string();
            json!({
                "id": id,
                "title": g.get("title").cloned().unwrap_or(json!("")),
                "size": g.get("size").cloned().unwrap_or(json!(0)),
                "url": url,
                "cover_url": if resolve_cover(&id, false).is_some() { format!("/cover/{}", id) } else { String::new() },
                "cover_wide_url": if resolve_cover(&id, true).is_some() { format!("/cover-wide/{}", id) } else { String::new() },
            })
        })
        .collect();
    json!({"ok": true, "games": games})
}

fn library_add(st: &AppState, title: &str, url: &str, cover_path: &str, cover_url: &str, wide_path: &str, wide_url: &str) -> Value {
    if !st.unlocked.load(Ordering::SeqCst) {
        return json!({"ok": false, "error": "Раздел Издатель заблокирован"});
    }
    if title.is_empty() {
        return json!({"ok": false, "error": "Укажи название игры"});
    }
    let normalized = install::normalize_cloud_url(url);
    if normalized.is_empty() {
        return json!({"ok": false, "error": "Укажи ссылку на игру"});
    }
    let mut cat = load_publisher_catalog();
    let existing = catalog_games(&cat);
    let mut id = slugify(title);
    if existing.iter().any(|g| g.get("id").and_then(|v| v.as_str()) == Some(id.as_str())) {
        id = format!("{}-{}", id, existing.len() + 1);
    }
    let dir = covers_dir();
    let cover_rel = save_cover(&dir, &id, cover_path, cover_url, false);
    let wide_rel = save_cover(&dir, &id, wide_path, wide_url, true);
    let size = probe_size(&normalized);
    let game = json!({
        "id": id,
        "title": title,
        "version": "1.0",
        "description": "",
        "size": size,
        "uncompressed": 0,
        "cover": cover_rel,
        "cover_wide": wide_rel,
        "parts": [{"url": normalized, "size": size}],
    });
    if !cat.get("games").map(|g| g.is_array()).unwrap_or(false) {
        cat["games"] = json!([]);
    }
    if let Some(arr) = cat.get_mut("games").and_then(|g| g.as_array_mut()) {
        arr.push(game);
    }
    save_publisher_catalog(&cat);
    st.refresh_catalog();
    json!({"ok": true, "id": id})
}

fn library_edit(
    st: &AppState,
    id: &str,
    title: &str,
    url: &str,
    cover_path: &str,
    cover_url: &str,
    wide_path: &str,
    wide_url: &str,
) -> Value {
    if !st.unlocked.load(Ordering::SeqCst) {
        return json!({"ok": false, "error": "Раздел Издатель заблокирован"});
    }
    if id.is_empty() {
        return json!({"ok": false, "error": "Игра не найдена"});
    }
    if title.is_empty() {
        return json!({"ok": false, "error": "Укажи название игры"});
    }
    let normalized = install::normalize_cloud_url(url);
    if normalized.is_empty() {
        return json!({"ok": false, "error": "Укажи ссылку на игру"});
    }
    let mut cat = load_publisher_catalog();
    let mut found = false;
    if let Some(arr) = cat.get_mut("games").and_then(|g| g.as_array_mut()) {
        for g in arr.iter_mut() {
            if g.get("id").and_then(|v| v.as_str()) != Some(id) {
                continue;
            }
            found = true;
            g["title"] = json!(title);
            let old_url = g.get("parts").and_then(|p| p.as_array()).and_then(|a| a.first()).and_then(|p| p.get("url")).and_then(|u| u.as_str()).unwrap_or("");
            let size = if old_url == normalized {
                g.get("size").and_then(|v| v.as_i64()).unwrap_or(0)
            } else {
                probe_size(&normalized)
            };
            g["size"] = json!(size);
            g["parts"] = json!([{"url": normalized, "size": size}]);
            if !cover_path.is_empty() || !cover_url.is_empty() {
                delete_cover_files(id, false);
                let rel = save_cover(&covers_dir(), id, cover_path, cover_url, false);
                if !rel.is_empty() {
                    g["cover"] = json!(rel);
                }
            }
            if !wide_path.is_empty() || !wide_url.is_empty() {
                delete_cover_files(id, true);
                let rel = save_cover(&covers_dir(), id, wide_path, wide_url, true);
                if !rel.is_empty() {
                    g["cover_wide"] = json!(rel);
                }
            }
        }
    }
    if !found {
        return json!({"ok": false, "error": "Игра не найдена"});
    }
    save_publisher_catalog(&cat);
    st.refresh_catalog();
    json!({"ok": true, "id": id})
}

fn delete_cover_files(id: &str, wide: bool) {
    let suffix = if wide { "-wide" } else { "" };
    for ext in ["png", "jpg", "jpeg", "webp", "bmp"] {
        let _ = fs::remove_file(covers_dir().join(format!("{}{}.{}", id, suffix, ext)));
    }
}

fn save_cover(dir: &Path, id: &str, path: &str, url: &str, wide: bool) -> String {
    let suffix = if wide { "-wide" } else { "" };
    if !path.is_empty() {
        let src = PathBuf::from(path);
        if src.is_file() {
            let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("png").to_lowercase();
            let dst = dir.join(format!("{}{}.{}", id, suffix, ext));
            if fs::copy(&src, &dst).is_ok() {
                return dst.strip_prefix(user_data_dir()).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            }
        }
    }
    if !url.is_empty() && (url.starts_with("http://") || url.starts_with("https://")) {
        if let Ok(resp) = ureq::get(url).timeout(std::time::Duration::from_secs(20)).call() {
            let ext = url.split('?').next().unwrap_or("").rsplit('.').next().unwrap_or("png").to_lowercase();
            let ext = if ["png", "jpg", "jpeg", "webp", "bmp"].contains(&ext.as_str()) { ext } else { "png".into() };
            if let Ok(mut reader) = resp.into_reader().read_to_end_vec() {
                let dst = dir.join(format!("{}{}.{}", id, suffix, ext));
                if fs::write(&dst, &reader).is_ok() {
                    return dst.strip_prefix(user_data_dir()).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
                }
                reader.clear();
            }
        }
    }
    String::new()
}

// маленький помощник, чтобы не тянуть io::Read в сигнатуру
trait ReadToVec {
    fn read_to_end_vec(&mut self) -> std::io::Result<Vec<u8>>;
}
impl<R: std::io::Read> ReadToVec for R {
    fn read_to_end_vec(&mut self) -> std::io::Result<Vec<u8>> {
        let mut v = Vec::new();
        self.read_to_end(&mut v)?;
        Ok(v)
    }
}

fn probe_size(url: &str) -> i64 {
    if let Ok(resp) = ureq::head(url).timeout(std::time::Duration::from_secs(12)).call() {
        if let Some(v) = resp.header("content-length") {
            if let Ok(n) = v.parse::<i64>() {
                if n > 0 {
                    return n;
                }
            }
        }
    }
    0
}

pub fn slugify(s: &str) -> String {
    const MAP: &[(&str, &str)] = &[
        ("а","a"),("б","b"),("в","v"),("г","g"),("д","d"),("е","e"),("ё","e"),("ж","zh"),("з","z"),
        ("и","i"),("й","y"),("к","k"),("л","l"),("м","m"),("н","n"),("о","o"),("п","p"),("р","r"),
        ("с","s"),("т","t"),("у","u"),("ф","f"),("х","h"),("ц","c"),("ч","ch"),("ш","sh"),("щ","sch"),
        ("ъ",""),("ы","y"),("ь",""),("э","e"),("ю","yu"),("я","ya"),
    ];
    let lower = s.to_lowercase();
    let mut out = String::new();
    for ch in lower.chars() {
        let mut hit = false;
        for (k, v) in MAP {
            if ch.to_string() == *k {
                out.push_str(v);
                hit = true;
                break;
            }
        }
        if !hit {
            out.push(ch);
        }
    }
    let mut slug = String::new();
    let mut dash = false;
    for ch in out.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            dash = false;
        } else if !dash {
            slug.push('-');
            dash = true;
        }
    }
    let slug = slug.trim_matches('-').to_string();
    let slug: String = slug.chars().take(48).collect();
    if slug.is_empty() { "game".into() } else { slug }
}

fn library_remove(st: &AppState, id: &str) -> Value {
    if !st.unlocked.load(Ordering::SeqCst) {
        return json!({"ok": false, "error": "Раздел Издатель заблокирован"});
    }
    let mut cat = load_publisher_catalog();
    let mut removed = false;
    if let Some(arr) = cat.get_mut("games").and_then(|g| g.as_array_mut()) {
        let before = arr.len();
        arr.retain(|g| g.get("id").and_then(|v| v.as_str()) != Some(id));
        removed = arr.len() != before;
    }
    if removed {
        save_publisher_catalog(&cat);
        let dir = covers_dir();
        for ext in ["png", "jpg", "jpeg", "webp", "bmp"] {
            let _ = fs::remove_file(dir.join(format!("{}.{}", id, ext)));
            let _ = fs::remove_file(dir.join(format!("{}-wide.{}", id, ext)));
        }
        st.refresh_catalog();
        json!({"ok": true})
    } else {
        json!({"ok": false, "error": "Игра не найдена"})
    }
}

fn start_install(st: Arc<AppState>, game_id: String, target: String, shortcut: bool) -> Value {
    {
        let t = st.task.lock().unwrap();
        if t.active {
            return json!({"ok": false, "error": "Другая операция уже выполняется"});
        }
    }
    if game_id.is_empty() {
        return json!({"ok": false, "error": "Игра не найдена"});
    }
    if target.trim().is_empty() {
        return json!({"ok": false, "error": "Укажи папку установки"});
    }
    st.cancel.store(false, Ordering::SeqCst);
    {
        let mut t = st.task.lock().unwrap();
        *t = Task {
            active: true,
            kind: "install".into(),
            title: game_id.clone(),
            game_id: game_id.clone(),
            started_at: now_ts(),
            ..Task::default()
        };
    }
    let dl_key = format!("{}:{:.3}", game_id, now_ts());
    let catalog = st.catalog.lock().unwrap().clone();
    let game = catalog_games(&catalog).into_iter().find(|g| g.get("id").and_then(|v| v.as_str()) == Some(game_id.as_str()));
    let title = game.as_ref().and_then(|g| g.get("title")).and_then(|v| v.as_str()).unwrap_or(&game_id).to_string();
    let cover = game.as_ref().map(|g| cover_url_for(g, "poster")).unwrap_or_default();
    let size = game.as_ref().and_then(|g| g.get("size")).and_then(|v| v.as_i64()).unwrap_or(0);
    record_download_start(&dl_key, &game_id, &title, &cover, size);
    if let Some(t) = game.as_ref().and_then(|g| g.get("title")).and_then(|v| v.as_str()) {
        let mut tk = st.task.lock().unwrap();
        tk.title = t.to_string();
    }

    let bg = st.clone();
    let thread_state = dl_key.clone();
    std::thread::spawn(move || {
        let res = install::install_game(bg.clone(), game_id.clone(), target.clone(), shortcut);
        let (ok, error, result, pct) = match res {
            Ok(rec) => (true, String::new(), rec, 1.0),
            Err(e) if e.0 == "Отменено" => (false, e.0, Value::Null, 0.0),
            Err(e) => (false, e.0, Value::Null, 0.0),
        };
        finish_download(&thread_state, ok, &error, &result, pct);
        if let Ok(mut t) = bg.task.lock() {
            t.active = false;
            t.ok = ok;
            t.error = error.clone();
            t.result = result;
            t.finished_at = now_ts();
            if ok {
                t.pct = 1.0;
                t.stage = "done".into();
                t.stage_title = "Готово".into();
            } else if error == "Отменено" {
                t.stage = "cancelled".into();
                t.stage_title = "Отменено".into();
            } else {
                t.stage = "error".into();
                t.stage_title = "Ошибка".into();
            }
        }
        bg.cancel.store(false, Ordering::SeqCst);
    });
    json!({"ok": true})
}

fn record_download_start(key: &str, game_id: &str, title: &str, cover: &str, size: i64) {
    let mut v = load_downloads();
    if !v.get("items").map(|i| i.is_array()).unwrap_or(false) {
        v["items"] = json!([]);
    }
    let item = json!({
        "key": key,
        "game_id": game_id,
        "title": title,
        "cover_url": cover,
        "size": size,
        "status": "downloading",
        "pct": 0.0,
        "ok": false,
        "error": "",
        "started_at": now_ts(),
        "finished_at": 0.0,
    });
    if let Some(arr) = v.get_mut("items").and_then(|i| i.as_array_mut()) {
        arr.insert(0, item);
        arr.truncate(DOWNLOADS_LIMIT);
    }
    save_downloads(&v);
}

fn finish_download(key: &str, ok: bool, error: &str, result: &Value, pct: f64) {
    let mut v = load_downloads();
    let mut changed = false;
    if let Some(arr) = v.get_mut("items").and_then(|i| i.as_array_mut()) {
        for it in arr.iter_mut() {
            if it.get("key").and_then(|k| k.as_str()) == Some(key) {
                it["status"] = json!(if ok { "done" } else if error == "Отменено" { "cancelled" } else { "error" });
                it["ok"] = json!(ok);
                it["pct"] = json!(if ok { 1.0 } else { pct });
                it["error"] = json!(error);
                it["finished_at"] = json!(now_ts());
                if ok {
                    it["dir"] = result.get("dir").cloned().unwrap_or(json!(""));
                }
                changed = true;
            }
        }
    }
    if changed {
        save_downloads(&v);
    }
}

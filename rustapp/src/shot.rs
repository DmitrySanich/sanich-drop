// Скриншоты: снимок экрана, список сохранённых файлов, удаление.
//
// Снимок делается через GDI (BitBlt с экранного DC) и кодируется в PNG.
// Клавиша-хоткей регистрируется глобально через RegisterHotKey, поэтому
// работает и когда окно приложения свёрнуто, а на экране идёт игра.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::state::{self, now_iso, AppState};

/// Чтобы удержать двойной снимок (хоткей + F12 в самом окне) — не чаще раза в 800 мс.
static LAST_CAPTURE_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn shots_root() -> PathBuf {
    state::effective_screenshots_dir()
}

fn dir_for(game: &str) -> PathBuf {
    let name = if game.trim().is_empty() { "other" } else { game.trim() };
    let d = shots_root().join(name);
    let _ = fs::create_dir_all(&d);
    d
}

fn file_stamp() -> String {
    let iso = now_iso();
    let mut s = String::with_capacity(iso.len());
    for ch in iso.chars() {
        match ch {
            ':' => s.push('-'),
            '.' => s.push('-'),
            'Z' | 'z' | '+' => {}
            c => s.push(c),
        }
    }
    format!("shot-{}", s)
}

// ------------------------------------------------------------------- список

pub fn list() -> Value {
    let root = shots_root();
    let mut games: Vec<Value> = Vec::new();
    let mut total = 0usize;
    if let Ok(rd) = fs::read_dir(&root) {
        let mut dirs: Vec<(String, SystemTime)> = Vec::new();
        for e in rd.flatten() {
            if e.path().is_dir() {
                let name = e.file_name().to_string_lossy().to_string();
                let mt = e.metadata().ok().and_then(|m| m.modified().ok());
                dirs.push((name, mt.unwrap_or(UNIX_EPOCH)));
            }
        }
        dirs.sort_by(|a, b| a.0.cmp(&b.0));
        for (gid, _) in dirs {
            let mut shots: Vec<Value> = Vec::new();
            if let Ok(rd) = fs::read_dir(root.join(&gid)) {
                let mut items: Vec<(String, u64, u64)> = Vec::new();
                for f in rd.flatten() {
                    let p = f.path();
                    if !p.is_file() {
                        continue;
                    }
                    let name = f.file_name().to_string_lossy().to_string();
                    let lower = name.to_lowercase();
                    if !(lower.ends_with(".png") || lower.ends_with(".jpg")) {
                        continue;
                    }
                    let meta = f.metadata().ok();
                    let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                    let mt = meta
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    items.push((name, size, mt));
                }
                items.sort_by(|a, b| b.0.cmp(&a.0));
                total += items.len();
                for (name, size, ts) in items {
                    shots.push(json!({
                        "name": name,
                        "rel": format!("{}/{}", gid, name),
                        "path": root.join(&gid).join(&name).to_string_lossy(),
                        "url": format!("/shot/{}/{}", gid, urlencode(&name)),
                        "size": size,
                        "ts": ts,
                    }));
                }
            }
            if !shots.is_empty() {
                games.push(json!({"id": gid, "shots": shots}));
            }
        }
    }
    json!({"ok": true, "total": total, "games": games})
}

fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn delete(rel: &str) -> Value {
    let rel = rel.replace('\\', "/");
    if rel.is_empty() || rel.contains("..") || rel.starts_with('/') {
        return json!({"ok": false, "error": "Некорректный файл"});
    }
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.len() != 2 {
        return json!({"ok": false, "error": "Некорректный файл"});
    }
    let path = shots_root().join(parts[0]).join(parts[1]);
    if !path.is_file() {
        return json!({"ok": false, "error": "Скриншот не найден"});
    }
    match fs::remove_file(&path) {
        Ok(_) => json!({"ok": true}),
        Err(e) => json!({"ok": false, "error": e.to_string()}),
    }
}

// ------------------------------------------------------------------- снимок

/// Игра, запущенная из лаунчера прямо сейчас (если есть).
pub fn active_game(st: &Arc<AppState>) -> Option<String> {
    let last = st.last_game.lock().map(|g| g.clone()).unwrap_or_default();
    let plays = st.active_plays.lock().ok()?;
    if plays.is_empty() {
        return None;
    }
    if plays.contains_key(&last) {
        return Some(last);
    }
    plays.keys().next().cloned()
}

/// Делает снимок экрана и кладёт его в папку текущей игры.
/// Работает только пока игра, запущенная из лаунчера, ещё не закрыта.
pub fn capture_now(st: &Arc<AppState>) -> Value {
    let game = match active_game(st) {
        Some(g) => g,
        None => {
            return json!({
                "ok": false,
                "no_game": true,
                "error": "Игра не запущена. Скриншоты делаются только во время игры из Sanich Drop"
            })
        }
    };

    let last = LAST_CAPTURE_MS.load(Ordering::SeqCst);
    let t = now_ms();
    if t.saturating_sub(last) < 800 {
        return json!({"ok": false, "error": "Слишком часто"});
    }
    LAST_CAPTURE_MS.store(t, Ordering::SeqCst);

    let dir = dir_for(&game);
    let name = format!("{}.png", file_stamp());
    let path = dir.join(&name);

    match grab_png(&path) {
        Ok((w, h)) => {
            let gid = if game.trim().is_empty() { "other".to_string() } else { game };
            json!({
                "ok": true,
                "game": gid,
                "name": name,
                "url": format!("/shot/{}/{}", gid, urlencode(&name)),
                "width": w,
                "height": h,
            })
        }
        Err(e) => json!({"ok": false, "error": e}),
    }
}

#[cfg(windows)]
fn grab_png(path: &std::path::Path) -> Result<(u32, u32), String> {
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        SRCCOPY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return Err("Не удалось получить доступ к экрану".into());
        }
        let w = GetSystemMetrics(SM_CXSCREEN).max(1) as u32;
        let h = GetSystemMetrics(SM_CYSCREEN).max(1) as u32;

        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w as i32, h as i32);
        if mem.is_null() || bmp.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return Err("Не удалось создать буфер снимка".into());
        }
        let old = SelectObject(mem, bmp);
        let copied = BitBlt(mem, 0, 0, w as i32, h as i32, screen, 0, 0, SRCCOPY);

        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w as i32;
        bi.bmiHeader.biHeight = -(h as i32); // top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;

        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        let lines = GetDIBits(
            mem,
            bmp,
            0,
            h,
            buf.as_mut_ptr() as *mut std::ffi::c_void,
            &mut bi,
            DIB_RGB_COLORS,
        );

        SelectObject(mem, old);
        DeleteObject(bmp as _);
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), screen);

        if copied == 0 || lines == 0 {
            return Err("Не удалось скопировать изображение экрана".into());
        }

        // GDI отдаёт BGRA — png ждёт RGBA.
        for px in buf.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        save_png(path, &buf, w, h)?;
        Ok((w, h))
    }
}

#[cfg(not(windows))]
fn grab_png(_path: &std::path::Path) -> Result<(u32, u32), String> {
    Err("Скриншоты поддерживаются только в Windows".into())
}

fn save_png(path: &std::path::Path, rgba: &[u8], w: u32, h: u32) -> Result<(), String> {
    let img: image::RgbaImage = image::ImageBuffer::from_raw(w, h, rgba.to_vec())
        .ok_or_else(|| "Неверный размер изображения".to_string())?;
    img.save_with_format(path, image::ImageFormat::Png)
        .map_err(|e| e.to_string())
}

// --------------------------------------------------------------- глобальный хоткей

#[cfg(windows)]
fn vk_of(name: &str) -> Option<u32> {
    let n = name.trim().to_uppercase();
    let b = n.as_bytes();
    if b.len() == 1 {
        let c = b[0] as char;
        if c.is_ascii_alphabetic() || c.is_ascii_digit() {
            return Some(c as u32);
        }
    }
    if n.len() >= 2 && n.len() <= 3 && b[0] == b'F' {
        if let Ok(num) = n[1..].parse::<u32>() {
            if (1..=24).contains(&num) {
                return Some(0x70 + num - 1);
            }
        }
    }
    Some(match n.as_str() {
        "PRINTSCREEN" | "PRTSC" | "PRTSCN" => 0x2C,
        "PAUSE" | "BREAK" => 0x13,
        "SCROLLLOCK" => 0x91,
        "INSERT" | "INS" => 0x2D,
        "DELETE" | "DEL" => 0x2E,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" | "PGUP" => 0x21,
        "PAGEDOWN" | "PGDN" => 0x22,
        "SPACE" => 0x20,
        "TAB" => 0x09,
        "ENTER" | "RETURN" => 0x0D,
        "ESC" | "ESCAPE" => 0x1B,
        "BACKSPACE" => 0x08,
        "UP" => 0x26,
        "DOWN" => 0x28,
        "LEFT" => 0x25,
        "RIGHT" => 0x27,
        "NUMPAD0" => 0x60,
        "NUMPAD1" => 0x61,
        "NUMPAD2" => 0x62,
        "NUMPAD3" => 0x63,
        "NUMPAD4" => 0x64,
        "NUMPAD5" => 0x65,
        "NUMPAD6" => 0x66,
        "NUMPAD7" => 0x67,
        "NUMPAD8" => 0x68,
        "NUMPAD9" => 0x69,
        _ => return None,
    })
}

#[cfg(windows)]
fn parse_hotkey(spec: &str) -> Option<(u32, u32)> {
    let mut mods = 0x4000u32; // MOD_NOREPEAT
    let mut vk = None;
    for raw in spec.split('+') {
        let part = raw.trim();
        if part.is_empty() {
            continue;
        }
        match part.to_lowercase().as_str() {
            "ctrl" | "control" => mods |= 0x0002,
            "alt" => mods |= 0x0001,
            "shift" => mods |= 0x0004,
            "win" | "super" | "meta" => mods |= 0x0008,
            other => vk = vk_of(other),
        }
    }
    vk.map(|k| (mods, k))
}

/// Запускает фоновый поток, который держит глобальный хоткей актуальным.
pub fn start_hotkey_thread(st: Arc<AppState>) {
    std::thread::spawn(move || {
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY,
            };

            const ID: i32 = 0x5A17;
            let mut current = String::new();
            let mut msg: MSG = unsafe { std::mem::zeroed() };

            loop {
                let want = st
                    .settings
                    .lock()
                    .map(|s| s.screenshot_hotkey.clone())
                    .unwrap_or_else(|_| "F12".to_string());
                if want != current {
                    unsafe {
                        UnregisterHotKey(std::ptr::null_mut(), ID);
                        match parse_hotkey(&want) {
                            Some((mods, vk)) => {
                                if RegisterHotKey(std::ptr::null_mut(), ID, mods, vk) != 0 {
                                    eprintln!("HOTKEY: {} (0x{:X} | 0x{:X})", want, mods, vk);
                                    if let Ok(mut hs) = st.hotkey_status.lock() {
                                        *hs = format!("ok:{}", want);
                                    }
                                    current = want;
                                } else {
                                    eprintln!("HOTKEY: не удалось занять {}", want);
                                    if let Ok(mut hs) = st.hotkey_status.lock() {
                                        *hs = format!("fail:{}", want);
                                    }
                                    current = want; // не долбим реестр каждый тик
                                }
                            }
                            None => {
                                eprintln!("HOTKEY: непонятная комбинация '{}'", want);
                                current = want;
                            }
                        }
                    }
                }

                unsafe {
                    while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        if msg.message == WM_HOTKEY && msg.wParam == ID as usize {
                            let res = capture_now(&st);
                            if res.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                                eprintln!(
                                    "SHOT: {}",
                                    res.get("url").and_then(|v| v.as_str()).unwrap_or("")
                                );
                            } else if res.get("no_game").and_then(|v| v.as_bool()) == Some(true) {
                                // игра не запущена — клавиша просто ждёт, без шума в логе
                            } else {
                                eprintln!(
                                    "SHOT ERROR: {}",
                                    res.get("error").and_then(|v| v.as_str()).unwrap_or("?")
                                );
                            }
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        }
        #[cfg(not(windows))]
        {
            let _ = st;
        }
    });
}

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod install;
mod shot;
mod state;

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

fn main() {
    let st = Arc::new(state::AppState::new());
    shot::start_hotkey_thread(st.clone());
    let port = start_server(st.clone());
    let url = format!("http://127.0.0.1:{}/index.html", port);
    eprintln!("UI: {}", url);

    if std::env::var("SANICH_HEADLESS").is_ok() {
        eprintln!("HEADLESS");
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }

    let event_loop = EventLoop::new();
    let saved = st.settings.lock().unwrap().clone();
    let mut builder = WindowBuilder::new()
        .with_title("Sanich Drop")
        .with_inner_size(tao::dpi::LogicalSize::new(saved.window_width, saved.window_height))
        .with_min_inner_size(tao::dpi::LogicalSize::new(960.0, 620.0));
    if saved.window_maximized {
        builder = builder.with_maximized(true);
    }
    let window = builder
        .build(&event_loop)
        .expect("не удалось создать окно");

    let _webview = WebViewBuilder::new(&window)
        .with_url(&url)
        .with_initialization_script("window.__NATIVE__ = true;")
        .build()
        .expect("не удалось создать WebView");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            let mut s = st.settings.lock().unwrap().clone();
            s.window_maximized = window.is_maximized();
            if !s.window_maximized {
                let sz = window.inner_size();
                let sf = window.scale_factor();
                s.window_width = (sz.width as f64 / sf).round();
                s.window_height = (sz.height as f64 / sf).round();
            }
            state::save_settings(&s);
            *st.settings.lock().unwrap() = s;
            *control_flow = ControlFlow::Exit;
        }
    });
}

fn start_server(st: Arc<state::AppState>) -> u16 {
    let want = std::env::var("SANICH_PORT").ok().and_then(|v| v.parse::<u16>().ok());
    let listener = match want {
        Some(p) => TcpListener::bind(("127.0.0.1", p)).expect("не удалось занять порт"),
        None => TcpListener::bind("127.0.0.1:0").expect("не удалось занять порт"),
    };
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let st = st.clone();
            std::thread::spawn(move || {
                let _ = handle(stream, st);
            });
        }
    });
    port
}

struct Request {
    method: String,
    path: String,
    body: Vec<u8>,
}

fn handle(mut stream: TcpStream, st: Arc<state::AppState>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(());
    }
    let mut it = line.split_whitespace();
    let method = it.next().unwrap_or("GET").to_string();
    let path = it.next().unwrap_or("/").to_string();
    let mut content_length = 0usize;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 {
            break;
        }
        if h == "\r\n" || h == "\n" {
            break;
        }
        let low = h.to_lowercase();
        if let Some(v) = low.strip_prefix("content-length:") {
            content_length = v.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }
    let req = Request { method, path, body };

    let clean = req.path.split('?').next().unwrap_or("/").to_string();
    if clean == "/api" || clean == "/api/" {
        let payload: Value = serde_json::from_slice(&req.body).unwrap_or(json!({}));
        let method_name = payload.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let args: Vec<Value> = payload.get("args").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let result = api::dispatch(st, method_name, &args);
        return respond_json(&mut stream, &result);
    }
    if clean.starts_with("/cover/") || clean.starts_with("/cover-wide/") {
        let wide = clean.starts_with("/cover-wide/");
        let id = clean.rsplit('/').next().unwrap_or("");
        match api::resolve_cover(id, wide) {
            Some(p) => {
                let data = std::fs::read(&p)?;
                let mime = mime_of(&p);
                return write_response(&mut stream, "200 OK", mime, &data);
            }
            None => return write_response(&mut stream, "404 Not Found", "text/plain", b"no cover"),
        }
    }
    if clean.starts_with("/shot/") {
        let rest = clean.trim_start_matches("/shot/");
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.len() != 2 || parts[0].contains("..") || parts[1].contains("..") {
            return write_response(&mut stream, "404 Not Found", "text/plain", b"not found");
        }
        let name = urldecode(parts[1]);
        let p = state::effective_screenshots_dir().join(parts[0]).join(&name);
        if !p.is_file() {
            return write_response(&mut stream, "404 Not Found", "text/plain", b"not found");
        }
        let data = std::fs::read(&p)?;
        let mime = mime_of(&p);
        return write_response(&mut stream, "200 OK", mime, &data);
    }
    // static
    let rel = clean.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    if rel.contains("..") {
        return write_response(&mut stream, "403 Forbidden", "text/plain", b"forbidden");
    }
    let mut file: PathBuf = state::ui_dir().join(rel);
    if !file.is_file() {
        file = state::ui_dir().join("index.html");
    }
    let data = std::fs::read(&file).unwrap_or_default();
    let mime = mime_of(&file);
    write_response(&mut stream, "200 OK", mime, &data)
}

fn respond_json(stream: &mut TcpStream, v: &Value) -> std::io::Result<()> {
    let body = serde_json::to_vec(v).unwrap_or_else(|_| b"{}".to_vec());
    write_response(stream, "200 OK", "application/json; charset=utf-8", &body)
}

fn write_response(stream: &mut TcpStream, status: &str, mime: &str, body: &[u8]) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        status, mime, body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn urldecode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn mime_of(p: &std::path::Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

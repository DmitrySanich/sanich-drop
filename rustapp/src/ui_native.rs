// Нативный интерфейс Sanich Drop на egui/eframe.
#![allow(clippy::too_many_arguments)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use eframe::egui::{Align, Align2, Color32, CornerRadius, FontId, Id, Rect, RichText, Sense, Stroke, Vec2};
use serde_json::{json, Value};

use crate::api;
use crate::state::{self, AppState, Settings};

// ------------------------------------------------------------------ палитра

#[derive(Clone, Copy)]
struct Palette {
    bg: Color32,
    bg2: Color32,
    rail: Color32,
    card: Color32,
    card2: Color32,
    line: Color32,
    text: Color32,
    muted: Color32,
    accent: Color32,
    good: Color32,
    bad: Color32,
    warn: Color32,
    light: bool,
}

fn pal_default() -> Palette {
    Palette {
        bg: Color32::from_rgb(0x0e, 0x14, 0x1b),
        bg2: Color32::from_rgb(0x11, 0x1a, 0x24),
        rail: Color32::from_rgb(0x13, 0x1c, 0x27),
        card: Color32::from_rgb(0x16, 0x21, 0x2e),
        card2: Color32::from_rgb(0x1b, 0x29, 0x3a),
        line: Color32::from_rgb(0x22, 0x34, 0x4a),
        text: Color32::from_rgb(0xe8, 0xee, 0xf6),
        muted: Color32::from_rgb(0x8b, 0xa3, 0xbd),
        accent: Color32::from_rgb(0x1a, 0x9f, 0xff),
        good: Color32::from_rgb(0xa4, 0xd0, 0x07),
        bad: Color32::from_rgb(0xe3, 0x5d, 0x5d),
        warn: Color32::from_rgb(0xe0, 0xa3, 0x3a),
        light: false,
    }
}

fn pal_dark() -> Palette {
    Palette {
        bg: Color32::from_rgb(0x07, 0x09, 0x0b),
        bg2: Color32::from_rgb(0x0b, 0x0e, 0x12),
        rail: Color32::from_rgb(0x0c, 0x10, 0x14),
        card: Color32::from_rgb(0x12, 0x16, 0x1c),
        card2: Color32::from_rgb(0x19, 0x1f, 0x27),
        line: Color32::from_rgb(0x26, 0x2d, 0x36),
        text: Color32::from_rgb(0xe6, 0xea, 0xf0),
        muted: Color32::from_rgb(0x8a, 0x94, 0xa3),
        accent: Color32::from_rgb(0x7a, 0xa7, 0xff),
        good: Color32::from_rgb(0x7c, 0xc5, 0x76),
        bad: Color32::from_rgb(0xef, 0x6b, 0x6b),
        warn: Color32::from_rgb(0xe0, 0xb2, 0x5a),
        light: false,
    }
}

fn pal_light() -> Palette {
    Palette {
        bg: Color32::from_rgb(0xee, 0xf1, 0xf5),
        bg2: Color32::from_rgb(0xf7, 0xf9, 0xfb),
        rail: Color32::from_rgb(0xf3, 0xf5, 0xf8),
        card: Color32::from_rgb(0xff, 0xff, 0xff),
        card2: Color32::from_rgb(0xf1, 0xf4, 0xf8),
        line: Color32::from_rgb(0xd6, 0xdd, 0xe6),
        text: Color32::from_rgb(0x14, 0x20, 0x2b),
        muted: Color32::from_rgb(0x5b, 0x6b, 0x7c),
        accent: Color32::from_rgb(0x0a, 0x66, 0xc2),
        good: Color32::from_rgb(0x2f, 0x7d, 0x32),
        bad: Color32::from_rgb(0xc6, 0x28, 0x28),
        warn: Color32::from_rgb(0xa8, 0x6b, 0x00),
        light: true,
    }
}

fn palette(theme: &str) -> Palette {
    match theme {
        "dark" => pal_dark(),
        "light" => pal_light(),
        _ => pal_default(),
    }
}

fn cover_uv(tex: &egui::TextureHandle, rect: Rect) -> Rect {
    let ts = tex.size_vec2();
    let ra = rect.width() / rect.height().max(1.0);
    let ta = ts.x / ts.y.max(1.0);
    if ta > ra {
        let f = (ra / ta).clamp(0.0, 1.0);
        let pad = (1.0 - f) / 2.0;
        Rect::from_min_max(egui::pos2(pad, 0.0), egui::pos2(1.0 - pad, 1.0))
    } else {
        let f = (ta / ra).clamp(0.0, 1.0);
        let pad = (1.0 - f) / 2.0;
        Rect::from_min_max(egui::pos2(0.0, pad), egui::pos2(1.0, 1.0 - pad))
    }
}

fn vgrad(ui: &egui::Ui, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
}

fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn theme_label(theme: &str) -> &'static str {
    match theme {
        "dark" => "Тёмная",
        "light" => "Белая",
        _ => "Стандарт",
    }
}

// ------------------------------------------------------------------ модели

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Library,
    Screenshots,
    Downloads,
    Publisher,
}

#[derive(Clone, Default)]
struct Game {
    id: String,
    title: String,
    version: String,
    description: String,
    size: f64,
    cover: String,
    cover_wide: String,
    installed: bool,
    dir: String,
    playtime: f64,
}

#[derive(Clone, Default)]
struct TaskView {
    active: bool,
    kind: String,
    title: String,
    stage: String,
    stage_title: String,
    stage_index: i64,
    stage_count: i64,
    pct: f64,
    speed: f64,
    eta: f64,
    message: String,
    error: String,
    ok: bool,
}

#[derive(Clone, Default)]
struct Download {
    title: String,
    status: String,
    pct: f64,
    ok: bool,
    error: String,
    size: f64,
}

#[derive(Clone, Default)]
struct Snap {
    install_root: String,
    shots_dir: String,
    hotkey: String,
    cover_format: String,
    catalog_url: String,
}

#[derive(Clone)]
struct HoverCard {
    id: String,
    rect: Rect,
    since: f64,
    last_inside: f64,
}

#[derive(Default, Clone)]
struct AddForm {
    title: String,
    url: String,
    desc: String,
    cover: String,
    wide: String,
}

#[derive(Clone)]
struct EditForm {
    id: String,
    title: String,
    url: String,
    cover: String,
    wide: String,
}

struct InstallDlg {
    game_id: String,
    title: String,
    target: String,
    shortcut: bool,
}

#[derive(Clone)]
struct ShotItem {
    rel: String,
    path: String,
    name: String,
    size: f64,
    ts: f64,
}

#[derive(Clone)]
struct Lightbox {
    game_id: String,
    title: String,
    item: ShotItem,
}

// ------------------------------------------------------------------ сообщения

enum UiMsg {
    Bootstrap(Value),
    Api(Tag, Value),
    Poll(Value),
    Img(String, Option<(usize, usize, Vec<u8>)>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tag {
    None,
    Bootstrap,
    Publisher,
    Shots,
    Unlock,
    Locked,
    LibSaved,
    Install,
    Play,
    Capture,
    Refreshed,
}

// ------------------------------------------------------------------ приложение

pub struct SanichApp {
    st: Arc<AppState>,
    tx: Sender<UiMsg>,
    rx: Receiver<UiMsg>,

    tab: Tab,
    loaded: bool,
    theme: String,
    search: String,
    games: Vec<Game>,
    downloads: Vec<Download>,
    task: TaskView,
    hotkey_status: String,
    active_game: String,
    catalog_error: String,
    catalog_count: usize,
    publisher_unlocked: bool,
    publisher: String,
    snap: Snap,

    theme_open_until: f64,
    theme_pinned: bool,
    hover: Option<HoverCard>,
    popup_rect: Option<Rect>,
    resize: Option<ResizeDrag>,
    win_drag: Option<WinDrag>,

    toast: Option<(String, bool, f64)>,

    install: Option<InstallDlg>,
    detail: Option<Game>,
    pending_delete: Option<(String, String, bool)>, // id, title, uninstall

    pub_locked_pass: String,
    pub_error: String,
    pub_games: Vec<Game>,
    add: AddForm,
    add_open: bool,
    edit: Option<EditForm>,

    shots: Value,
    binding_hotkey: bool,
    lightbox: Option<Lightbox>,

    tex: HashMap<String, Option<egui::TextureHandle>>,
    loading: std::collections::HashSet<String>,

    last_window_save: Instant,
}

impl SanichApp {
    pub fn new(cc: &eframe::CreationContext<'_>, st: Arc<AppState>) -> Self {
        install_fonts(&cc.egui_ctx);
        let (tx, rx) = channel();
        {
            let st = st.clone();
            let tx = tx.clone();
            std::thread::spawn(move || loop {
                let v = api::dispatch(st.clone(), "get_state", &[]);
                if tx.send(UiMsg::Poll(v)).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(700));
            });
        }
        let app = Self {
            st,
            tx,
            rx,
            tab: Tab::Library,
            loaded: false,
            theme: "default".into(),
            search: String::new(),
            games: Vec::new(),
            downloads: Vec::new(),
            task: TaskView::default(),
            hotkey_status: String::new(),
            active_game: String::new(),
            catalog_error: String::new(),
            catalog_count: 0,
            publisher_unlocked: false,
            publisher: String::new(),
            snap: Snap::default(),
            theme_open_until: 0.0,
            theme_pinned: false,
            hover: None,
            popup_rect: None,
            resize: None,
            win_drag: None,
            toast: None,
            install: None,
            detail: None,
            pending_delete: None,
            pub_locked_pass: String::new(),
            pub_error: String::new(),
            pub_games: Vec::new(),
            add: AddForm::default(),
            add_open: false,
            edit: None,
            shots: json!({"games": [], "total": 0}),
            binding_hotkey: false,
            lightbox: None,
            tex: HashMap::new(),
            loading: std::collections::HashSet::new(),
            last_window_save: Instant::now(),
        };
        app.reload_async();
        app
    }

    fn spawn_api(&self, tag: Tag, method: &str, args: Vec<Value>) {
        let st = self.st.clone();
        let tx = self.tx.clone();
        let method = method.to_string();
        std::thread::spawn(move || {
            let v = api::dispatch(st, &method, &args);
            let _ = tx.send(UiMsg::Api(tag, v));
        });
    }

    fn reload_async(&self) {
        self.spawn_api(Tag::Bootstrap, "bootstrap", vec![]);
    }

    fn load_publisher(&self) {
        self.spawn_api(Tag::Publisher, "library_list", vec![]);
    }

    fn load_shots(&self) {
        self.spawn_api(Tag::Shots, "screenshots_list", vec![]);
    }

    fn note(&mut self, msg: impl Into<String>, bad: bool) {
        self.toast = Some((msg.into(), bad, self.now() + 3.2));
    }

    fn now(&self) -> f64 {
        Instant::now().elapsed().as_secs_f64()
    }

    fn apply_bootstrap(&mut self, v: &Value) {
        self.games = v
            .get("games")
            .and_then(|g| g.as_array())
            .map(|a| a.iter().map(parse_game).collect())
            .unwrap_or_default();
        self.downloads = v
            .get("downloads")
            .and_then(|g| g.as_array())
            .map(|a| a.iter().map(parse_download).collect())
            .unwrap_or_default();
        if let Some(t) = v.get("task") {
            self.task = parse_task(t);
        }
        self.publisher_unlocked = v.get("publisher_unlocked").and_then(|b| b.as_bool()).unwrap_or(false);
        self.hotkey_status = s(v, "hotkey_status");
        self.active_game = v.get("active_game").and_then(|x| x.as_str()).unwrap_or("").to_string();
        self.catalog_error = v.get("catalog").and_then(|c| c.get("error")).and_then(|e| e.as_str()).unwrap_or("").to_string();
        self.catalog_count = v.get("catalog").and_then(|c| c.get("count")).and_then(|e| e.as_u64()).unwrap_or(0) as usize;
        if let Some(app) = v.get("app") {
            self.publisher = s(app, "publisher");
        }
        if let Some(st) = v.get("settings") {
            let theme = st.get("theme").and_then(|x| x.as_str()).unwrap_or("default").to_string();
            if matches!(theme.as_str(), "default" | "dark" | "light") {
                self.theme = theme;
            }
            self.snap = Snap {
                install_root: s(st, "install_root"),
                shots_dir: s(st, "screenshots_dir"),
                hotkey: s(st, "screenshot_hotkey"),
                cover_format: s(st, "cover_format"),
                catalog_url: s(st, "catalog_url"),
            };
        }
        if self.games.is_empty() && self.catalog_error.is_empty() {
            if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
                if !err.is_empty() {
                    self.catalog_error = err.to_string();
                }
            }
        }
        self.loaded = true;
    }

    fn handle_api(&mut self, tag: Tag, v: Value) {
        match tag {
            Tag::Bootstrap => self.apply_bootstrap(&v),
            Tag::Publisher => {
                self.pub_games = v
                    .get("games")
                    .and_then(|g| g.as_array())
                    .map(|a| a.iter().map(parse_game).collect())
                    .unwrap_or_default();
            }
            Tag::Shots => {
                self.shots = v;
                self.tex.retain(|k, _| !k.starts_with("shot:"));
            }
            Tag::Unlock => {
                if v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) {
                    self.publisher_unlocked = true;
                    self.pub_locked_pass.clear();
                    self.pub_error.clear();
                    self.load_publisher();
                } else {
                    self.pub_error = s(&v, "error");
                }
            }
            Tag::Locked => {
                self.publisher_unlocked = false;
                self.pub_games.clear();
                self.notify_api(&v);
            }
            Tag::LibSaved => {
                self.notify_api(&v);
                if v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) {
                    self.load_publisher();
                    self.reload_async();
                }
            }
            Tag::Install => {
                self.notify_api(&v);
                if v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) {
                    self.tab = Tab::Downloads;
                }
            }
            Tag::Play => {
                self.notify_api(&v);
            }
            Tag::Capture => {
                self.notify_api(&v);
                if v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) {
                    self.load_shots();
                } else if s(&v, "error").contains("игр") {
                    self.note("Скриншоты доступны только во время игры из лаунчера", true);
                }
            }
            Tag::Refreshed => {
                self.notify_api(&v);
                self.reload_async();
            }
            Tag::None => {}
        }
    }

    fn notify_api(&mut self, v: &Value) {
        if v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) {
            if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
                if !err.is_empty() {
                    self.note(err.to_string(), true);
                }
            }
        } else {
            let err = s(v, "error");
            if !err.is_empty() {
                self.note(err, true);
            }
        }
    }

    fn handle_poll(&mut self, v: Value) {
        let was_active = self.task.active;
        if let Some(t) = v.get("task") {
            self.task = parse_task(t);
        }
        if let Some(a) = v.get("active_game").and_then(|x| x.as_str()) {
            self.active_game = a.to_string();
        }
        if let Some(c) = v.get("catalog") {
            let err = c.get("error").and_then(|e| e.as_str()).unwrap_or("");
            if err != self.catalog_error {
                self.catalog_error = err.to_string();
            }
            self.catalog_count = c.get("count").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        }
        if was_active && !self.task.active {
            if self.task.ok {
                self.note("Готово", false);
            } else if !self.task.error.is_empty() {
                let e = self.task.error.clone();
                self.note(e, true);
            }
            self.reload_async();
            self.load_shots();
        }
    }

    // -------------------------------------------------------------- картинки

    fn tex_for(&mut self, key: String, src: ImgSrc) {
        if self.tex.contains_key(&key) || self.loading.contains(&key) {
            return;
        }
        self.loading.insert(key.clone());
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let data = load_image(src);
            let _ = tx.send(UiMsg::Img(key, data));
        });
    }

    fn image(&mut self, ctx: &egui::Context, key: &str, src: Option<ImgSrc>, size: Vec2, p: Palette) -> Option<egui::TextureHandle> {
        if src.is_none() {
            return None;
        }
        let src = src.unwrap();
        let cache_key = match &src {
            ImgSrc::Local(path) => format!("{}|{}", key, path.display()),
            ImgSrc::Remote(url) => format!("{}|{}", key, url),
        };
        self.tex_for(cache_key.clone(), src);
        if let Some(Some(t)) = self.tex.get(&cache_key) {
            return Some(t.clone());
        }
        // ждём загрузки: рисуем заглушку
        let _ = (ctx, size, p);
        None
    }

    fn game_cover_src(g: &Game, wide: bool) -> Option<ImgSrc> {
        let remote = if wide { &g.cover_wide } else { &g.cover };
        if !remote.is_empty() && (remote.starts_with("http://") || remote.starts_with("https://")) {
            return Some(ImgSrc::Remote(remote.clone()));
        }
        let local = api::resolve_cover(&g.id, wide).or_else(|| {
            if wide {
                api::resolve_cover(&g.id, false)
            } else {
                api::resolve_cover(&g.id, true)
            }
        });
        local.map(ImgSrc::Local)
    }

    fn theme_picker(&mut self, ui: &mut egui::Ui, p: Palette) {
        let resp = ui
            .add(egui::Button::new(RichText::new("").size(1.0)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE).min_size(Vec2::new(40.0, 36.0)))
            .interact(Sense::click());
        let rect = resp.rect;
        let painter = ui.painter();
        if resp.hovered() {
            painter.rect_filled(rect, CornerRadius::same(9), p.card2);
        }
        let c = rect.center();
        let r = 9.0;
        painter.circle_stroke(c, r, Stroke::new(1.6, p.text));
        let clip = Rect::from_min_max(egui::pos2(c.x, c.y - r), egui::pos2(c.x + r + 1.0, c.y + r));
        painter.with_clip_rect(clip).circle_filled(c, r - 2.4, p.text);
        let hovered = resp.hovered();
        if hovered {
            self.theme_open_until = self.now() + 0.35;
        }
        if resp.clicked() {
            self.theme_pinned = !self.theme_pinned;
        }
        resp.on_hover_text("Тема оформления");

        let open = self.theme_pinned || self.now() < self.theme_open_until;
        let alpha = ui.ctx().animate_bool_with_time(Id::new("theme_pop"), open, 0.10);
        if alpha <= 0.01 {
            if !open {
                self.theme_pinned = false;
            }
            return;
        }
        let pos = rect.left_top() + Vec2::new(-178.0, 42.0);
        let mut chosen: Option<&str> = None;
        let mut area_hover = false;
        egui::Area::new(Id::new("theme_pop_area"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ui.ctx(), |ui| {
                ui.set_opacity(alpha);
                let frame = egui::Frame {
                    fill: p.card,
                    stroke: Stroke::new(1.0, p.line),
                    inner_margin: egui::Margin::same(6),
                    corner_radius: CornerRadius::same(10),
                    ..Default::default()
                };
                frame.show(ui, |ui| {
                    ui.set_min_width(182.0);
                    for key in ["default", "dark", "light"] {
                        let selected = self.theme == key;
                        let label = format!("      {}", theme_label(key));
                        let b = egui::Button::new(RichText::new(label).size(14.0).color(p.text))
                            .fill(if selected { p.card2 } else { Color32::TRANSPARENT })
                            .stroke(Stroke::NONE)
                            .min_size(Vec2::new(180.0, 32.0));
                        let resp = ui.add(b);
                        if selected {
                            let c = egui::pos2(resp.rect.left() + 15.0, resp.rect.center().y);
                            ui.painter().circle_filled(c, 3.5, p.accent);
                        }
                        if resp.clicked() {
                            chosen = Some(key);
                        }
                    }
                });
                area_hover = ui.min_rect().contains(ui.input(|i| i.pointer.hover_pos().unwrap_or(egui::pos2(-1.0, -1.0))));
            });
        if area_hover {
            self.theme_open_until = self.now() + 0.4;
        }
        if let Some(key) = chosen {
            self.theme = key.to_string();
            self.theme_pinned = false;
            self.theme_open_until = 0.0;
            self.spawn_api(Tag::None, "save_settings", vec![json!({"theme": key})]);
        }
    }

    // -------------------------------------------------------------- шапка

    fn window_bar(&mut self, ctx: &egui::Context, p: Palette) {
        egui::TopBottomPanel::top("winbar")
            .exact_height(30.0)
            .frame(egui::Frame {
                fill: p.bg,
                inner_margin: egui::Margin::symmetric(0, 0),
                ..Default::default()
            })
            .show(ctx, |ui| {
                let bar = ui.max_rect();
                ui.horizontal_centered(|ui| {
                    ui.add_space(12.0);
                    let (dot, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 6.0, p.accent);
                    ui.add_space(7.0);
                    ui.label(RichText::new("Sanich Drop").size(12.0).color(p.muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if win_button(ui, WinBtn::Close, p).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        let maxed = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        if win_button(ui, WinBtn::Max, p).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed));
                        }
                        if win_button(ui, WinBtn::Min, p).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                    });
                });
                let drag = egui::Rect::from_min_max(bar.min, egui::pos2(bar.right() - 132.0, bar.bottom()));
                let resp = ui.interact(drag, ui.id().with("winbar_drag"), Sense::click_and_drag());
                let maxed = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                if resp.drag_started() && !maxed {
                    let outer = ctx
                        .input(|i| i.viewport().outer_rect.map(|r| r.min))
                        .unwrap_or(egui::Pos2::ZERO);
                    let ppp = ctx.input(|i| i.viewport().native_pixels_per_point.unwrap_or(1.0)).max(0.5);
                    let origin = ctx.input(|i| i.pointer.press_origin()).unwrap_or_default();
                    self.win_drag = Some(WinDrag {
                        outer,
                        cursor: [
                            ((outer.x + origin.x) * ppp).round() as i32,
                            ((outer.y + origin.y) * ppp).round() as i32,
                        ],
                    });
                }
                if resp.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed));
                }
            });

        if let Some(wd) = self.win_drag {
            if ctx.input(|i| i.pointer.primary_down()) && !ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
                if let Some(cur) = global_cursor() {
                    let ppp = ctx.input(|i| i.viewport().native_pixels_per_point.unwrap_or(1.0)).max(0.5);
                    let dx = (cur[0] - wd.cursor[0]) as f32 / ppp;
                    let dy = (cur[1] - wd.cursor[1]) as f32 / ppp;
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                        wd.outer.x + dx,
                        wd.outer.y + dy,
                    )));
                    ctx.request_repaint();
                }
            } else {
                self.win_drag = None;
            }
        }
    }

    fn resize_handles(&mut self, ctx: &egui::Context) {
        use egui::{CursorIcon, Rect, ResizeDirection as D};
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            self.resize = None;
            return;
        }
        let s = ctx.screen_rect();
        let t = 6.0;
        let c = 14.0;
        let defs: [(D, Rect, CursorIcon); 8] = [
            (D::North, Rect::from_min_max(egui::pos2(s.left() + c, s.top()), egui::pos2(s.right() - c, s.top() + t)), CursorIcon::ResizeVertical),
            (D::South, Rect::from_min_max(egui::pos2(s.left() + c, s.bottom() - t), egui::pos2(s.right() - c, s.bottom())), CursorIcon::ResizeVertical),
            (D::West, Rect::from_min_max(egui::pos2(s.left(), s.top() + c), egui::pos2(s.left() + t, s.bottom() - c)), CursorIcon::ResizeHorizontal),
            (D::East, Rect::from_min_max(egui::pos2(s.right() - t, s.top() + c), egui::pos2(s.right(), s.bottom() - c)), CursorIcon::ResizeHorizontal),
            (D::NorthWest, Rect::from_min_max(s.left_top(), egui::pos2(s.left() + c, s.top() + c)), CursorIcon::ResizeNwSe),
            (D::NorthEast, Rect::from_min_max(egui::pos2(s.right() - c, s.top()), egui::pos2(s.right(), s.top() + c)), CursorIcon::ResizeNeSw),
            (D::SouthWest, Rect::from_min_max(egui::pos2(s.left(), s.bottom() - c), egui::pos2(s.left() + c, s.bottom())), CursorIcon::ResizeNeSw),
            (D::SouthEast, Rect::from_min_max(egui::pos2(s.right() - c, s.bottom() - c), egui::pos2(s.right(), s.bottom())), CursorIcon::ResizeNwSe),
        ];

        for (i, (dir, rect, cur)) in defs.into_iter().enumerate() {
            let resp = egui::Area::new(egui::Id::new(("resize_grip", i)))
                .fixed_pos(rect.min)
                .movable(false)
                .constrain(false)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    ui.allocate_rect(Rect::from_min_size(rect.min, rect.size()), Sense::drag())
                })
                .inner
                .on_hover_cursor(cur);
            if resp.drag_started() {
                let (inner, outer) = ctx.input(|inp| {
                    let vp = inp.viewport();
                    (
                        vp.inner_rect.map(|r| r.size()).unwrap_or_else(|| s.size()),
                        vp.outer_rect.map(|r| r.min).unwrap_or(s.min),
                    )
                });
                self.resize = Some(ResizeDrag {
                    dir,
                    inner,
                    outer,
                    ptr: ctx.input(|inp| inp.pointer.interact_pos()).unwrap_or_default(),
                });
            }
        }

        if let Some(rd) = self.resize {
            if !ctx.input(|inp| inp.pointer.primary_down()) {
                self.resize = None;
                return;
            }
            let ptr = ctx.input(|inp| inp.pointer.interact_pos()).unwrap_or(rd.ptr);
            let dx = ptr.x - rd.ptr.x;
            let dy = ptr.y - rd.ptr.y;
            let (mut w, mut h) = (rd.inner.x, rd.inner.y);
            let (mut ox, mut oy) = (rd.outer.x, rd.outer.y);
            match rd.dir {
                D::East => w += dx,
                D::West => { w -= dx; ox += dx; }
                D::North => { h -= dy; oy += dy; }
                D::South => h += dy,
                D::NorthEast => { w += dx; h -= dy; oy += dy; }
                D::NorthWest => { w -= dx; h -= dy; ox += dx; oy += dy; }
                D::SouthEast => { w += dx; h += dy; }
                D::SouthWest => { w -= dx; h += dy; ox += dx; }
            }
            w = w.max(960.0);
            h = h.max(620.0);
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
            if ox != rd.outer.x || oy != rd.outer.y {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(ox, oy)));
            }
            ctx.request_repaint();
        }
    }

    fn rail(&mut self, ctx: &egui::Context, p: Palette) {
        let shot_total = self.shots.get("total").and_then(|t| t.as_u64()).unwrap_or(0);
        egui::SidePanel::left("rail")
            .exact_width(250.0)
            .resizable(false)
            .frame(egui::Frame {
                fill: p.rail,
                inner_margin: egui::Margin::symmetric(14, 18),
                ..Default::default()
            })
            .show(ctx, |ui| {
                ui.set_width(222.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(11), p.accent);
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, "SD", FontId::proportional(14.0), Color32::WHITE);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.add_space(3.0);
                        ui.label(RichText::new("Sanich Drop").size(16.0).strong().color(p.text));
                        ui.label(RichText::new("DIMAN TRANS").size(10.5).color(p.muted));
                    });
                });
                ui.add_space(16.0);
                let sep = ui.cursor().top();
                ui.painter().hline(ui.max_rect().x_range(), sep, Stroke::new(1.0, p.line));
                ui.add_space(18.0);

                let mut go: Option<Tab> = None;
                let items = [
                    (Tab::Library, "Библиотека", self.catalog_count.to_string()),
                    (Tab::Screenshots, "Скриншоты", if shot_total > 0 { shot_total.to_string() } else { String::new() }),
                    (Tab::Downloads, "Загрузки", if self.task.active { format!("{}%", self.task.pct.round() as i64) } else { String::new() }),
                    (Tab::Publisher, "Издатель", String::new()),
                ];
                for (t, label, badge) in items {
                    if self.nav_item(ui, p, t, label, &badge) {
                        go = Some(t);
                    }
                    ui.add_space(4.0);
                }
                if let Some(t) = go {
                    if self.tab != t {
                        self.tab = t;
                        self.hover = None;
                        self.popup_rect = None;
                        if t == Tab::Publisher && self.publisher_unlocked {
                            self.load_publisher();
                        }
                        if t == Tab::Screenshots {
                            self.load_shots();
                        }
                    }
                }

                ui.with_layout(egui::Layout::bottom_up(Align::LEFT), |ui| {
                    ui.label(RichText::new(format!("Sanich Drop {}", env!("CARGO_PKG_VERSION"))).size(10.5).color(blend(p.muted, p.rail, 0.4)));
                    ui.add_space(4.0);
                });
            });
    }

    fn nav_item(&self, ui: &mut egui::Ui, p: Palette, t: Tab, label: &str, badge: &str) -> bool {
        let selected = self.tab == t;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
        if selected {
            ui.painter().rect_filled(rect, CornerRadius::same(9), blend(p.rail, p.accent, 0.16));
            ui.painter().rect_filled(
                Rect::from_min_max(rect.min, egui::pos2(rect.left() + 3.0, rect.bottom())),
                CornerRadius::same(2),
                p.accent,
            );
        } else if resp.hovered() {
            ui.painter().rect_filled(rect, CornerRadius::same(9), blend(p.rail, p.text, 0.05));
        }
        let col = if selected { p.text } else { blend(p.muted, p.text, 0.45) };
        ui.painter().text(
            egui::pos2(rect.left() + 16.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.5),
            col,
        );
        if !badge.is_empty() {
            let galley = ui.painter().layout_no_wrap(badge.to_string(), FontId::proportional(10.5), col);
            let bw = galley.size().x + 14.0;
            let br = Rect::from_center_size(
                egui::pos2(rect.right() - 14.0 - bw / 2.0, rect.center().y),
                egui::vec2(bw, 18.0),
            );
            ui.painter().rect_filled(br, CornerRadius::same(9), if selected { blend(p.rail, p.accent, 0.3) } else { p.card2 });
            ui.painter().galley(
                egui::pos2(br.center().x - galley.size().x / 2.0, br.center().y - galley.size().y / 2.0),
                galley,
                col,
            );
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp.clicked()
    }

    fn page_header(&mut self, ctx: &egui::Context, p: Palette) {
        let (title, sub) = match self.tab {
            Tab::Library => ("Библиотека", "Игры, которые можно установить на этот компьютер"),
            Tab::Screenshots => ("Скриншоты", "Только во время игры, запущенной из Sanich Drop"),
            Tab::Downloads => ("Загрузки", "Скачивание, проверка и установка игр"),
            Tab::Publisher => ("Издатель", "Добавление игр в библиотеку и правка карточек"),
        };
        egui::TopBottomPanel::top("pagehead")
            .exact_height(84.0)
            .frame(egui::Frame {
                fill: p.bg,
                inner_margin: egui::Margin::symmetric(28, 16),
                ..Default::default()
            })
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(title).size(24.0).strong().color(p.text));
                        ui.label(RichText::new(sub).size(12.0).color(p.muted));
                    });
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        self.theme_picker(ui, p);
                        ui.add_space(6.0);
                        match self.tab {
                            Tab::Library => {
                                let refresh = egui::Button::new(RichText::new("Обновить").size(13.0).color(p.text))
                                    .fill(p.card2)
                                    .stroke(Stroke::new(1.0, p.line))
                                    .min_size(Vec2::new(94.0, 32.0));
                                if ui.add(refresh).on_hover_text("Перечитать каталог").clicked() {
                                    self.spawn_api(Tag::Refreshed, "refresh_catalog", vec![]);
                                }
                            }
                            Tab::Downloads => {
                                let refresh = egui::Button::new(RichText::new("Обновить").size(13.0).color(p.text))
                                    .fill(p.card2)
                                    .stroke(Stroke::new(1.0, p.line))
                                    .min_size(Vec2::new(94.0, 32.0));
                                if ui.add(refresh).on_hover_text("Перечитать каталог").clicked() {
                                    self.spawn_api(Tag::Refreshed, "refresh_catalog", vec![]);
                                }
                            }
                            Tab::Screenshots => {
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new("Открыть папку").size(12.5).color(p.text))
                                            .fill(p.card2)
                                            .stroke(Stroke::new(1.0, p.line))
                                            .min_size(Vec2::new(130.0, 32.0)),
                                    )
                                    .clicked()
                                {
                                    self.spawn_api(Tag::None, "screenshot_open_folder", vec![]);
                                }
                            }
                            Tab::Publisher => {}
                        }
                    });
                });
                let y = ui.max_rect().bottom() + 15.0;
                ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, p.line));
            });
    }

    // -------------------------------------------------------------- библиотека

    fn library(&mut self, ui: &mut egui::Ui, p: Palette) {
        if !self.catalog_error.is_empty() {
            egui::Frame {
                fill: if p.light { Color32::from_rgb(0xff, 0xf4, 0xe0) } else { Color32::from_rgb(0x2a, 0x22, 0x10) },
                stroke: Stroke::new(1.0, p.warn),
                inner_margin: egui::Margin::same(12),
                corner_radius: CornerRadius::same(9),
                ..Default::default()
            }
            .show(ui, |ui| {
                ui.label(RichText::new(format!("Каталог: {}", self.catalog_error)).size(12.0).color(p.warn));
            });
            ui.add_space(10.0);
        }
        let q = self.search.trim().to_lowercase();
        let mut games: Vec<Game> = self
            .games
            .iter()
            .filter(|g| q.is_empty() || g.title.to_lowercase().contains(&q))
            .cloned()
            .collect();
        games.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        if games.is_empty() {
            self.empty_library(ui, p);
            return;
        }
        let wide = self.snap.cover_format != "poster";
        let gap = 16.0;
        let avail = ui.available_width();
        let cols = (((avail + gap) / (160.0 + gap)).floor() as usize).max(1);
        let cw = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).min(196.0).floor();
        let ch = (cw * 1.5).floor();
        let mut actions: Vec<Action> = Vec::new();
        let mut cand: Option<(String, Rect)> = None;
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            for row in games.chunks(cols) {
                ui.horizontal(|ui| {
                    for g in row {
                        ui.push_id(&g.id, |ui| {
                            let (resp, rect) = self.cover_card(ui, g, cw, ch, p);
                            if resp.hovered() {
                                cand = Some((g.id.clone(), rect));
                            }
                            if resp.clicked() {
                                actions.push(Action::Detail(g.clone()));
                            }
                        });
                        ui.add_space(gap);
                    }
                });
                ui.add_space(12.0);
            }
        });
        let now = ui.input(|i| i.time);
        let pointer = ui.ctx().input(|i| i.pointer.hover_pos());
        let popup_rect = self.popup_rect;
        let over_popup = matches!((pointer, popup_rect), (Some(pt), Some(r)) if r.contains(pt));
        let over_card = matches!((pointer, &self.hover), (Some(pt), Some(h)) if h.rect.contains(pt));
        if over_popup || over_card {
            if let Some(h) = &mut self.hover {
                h.last_inside = now;
            }
        }
        match (&mut self.hover, cand) {
            (Some(h), Some((id, rect))) if h.id == id => h.rect = rect,
            (Some(h), _) => {
                if now - h.last_inside > 0.18 {
                    self.hover = None;
                    self.popup_rect = None;
                }
            }
            (None, Some((id, rect))) => {
                self.hover = Some(HoverCard { id, rect, since: now, last_inside: now });
            }
            _ => {}
        }
        self.run_actions(actions);
        if self.hover.is_some() {
            self.hover_popup(ui.ctx(), p);
        }
    }

    fn cover_card(&mut self, ui: &mut egui::Ui, g: &Game, cw: f32, ch: f32, p: Palette) -> (egui::Response, Rect) {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(cw, ch), Sense::click());
        ui.painter().rect_filled(rect, CornerRadius::same(10), p.card2);
        let wide = false;
        let mut painted = false;
        if let Some(src) = Self::game_cover_src(g, wide) {
            let key = format!("poster:{}", g.id);
            if let Some(tex) = self.image(ui.ctx(), &key, Some(src), rect.size(), p) {
                let uv = cover_uv(&tex, rect);
                ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
                painted = true;
            }
        }
        if !painted {
            let letter = g.title.chars().next().unwrap_or('?').to_string();
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, letter, FontId::proportional((cw * 0.3).max(28.0)), p.muted);
        }
        if g.installed {
            let txt = "Установлена";
            let galley = ui.painter().layout_no_wrap(txt.to_string(), FontId::proportional(10.0), blend(p.good, Color32::WHITE, 0.25));
            let br = Rect::from_min_size(
                egui::pos2(rect.left() + 8.0, rect.top() + 8.0),
                egui::vec2(galley.size().x + 14.0, 19.0),
            );
            ui.painter().rect_filled(br, CornerRadius::same(10), Color32::from_black_alpha(210));
            ui.painter().rect_stroke(br, CornerRadius::same(10), Stroke::new(1.0, blend(p.good, p.card, 0.5)), egui::StrokeKind::Inside);
            ui.painter().galley(
                egui::pos2(br.center().x - galley.size().x / 2.0, br.center().y - galley.size().y / 2.0),
                galley,
                Color32::WHITE,
            );
        }
        if resp.hovered() {
            let wash = if p.light { Color32::from_black_alpha(8) } else { Color32::from_white_alpha(12) };
            ui.painter().rect_filled(rect, CornerRadius::same(10), wash);
            ui.painter().rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.5, p.accent), egui::StrokeKind::Inside);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        (resp, rect)
    }

    fn hover_popup(&mut self, ctx: &egui::Context, p: Palette) {
        let Some(h) = self.hover.clone() else {
            self.popup_rect = None;
            return;
        };
        let now = ctx.input(|i| i.time);
        if now - h.since < 0.24 {
            self.popup_rect = None;
            ctx.request_repaint_after(std::time::Duration::from_millis(40));
            return;
        }
        let Some(g) = self.games.iter().find(|g| g.id == h.id).cloned() else {
            self.hover = None;
            self.popup_rect = None;
            return;
        };
        let screen = ctx.screen_rect();
        let w = 344.0;
        let art_h = 132.0;
        let est_h = art_h + 210.0;
        let mut x = h.rect.right() + 14.0;
        if x + w > screen.right() - 12.0 {
            x = h.rect.left() - w - 14.0;
        }
        x = x.max(screen.left() + 12.0);
        let y = (h.rect.top() - 10.0)
            .min(screen.bottom() - est_h - 12.0)
            .max(screen.top() + 44.0);
        let mut actions: Vec<Action> = Vec::new();
        let shell = blend(p.card, p.bg, 0.22);
        let area = egui::Area::new(egui::Id::new("hover_card"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(x, y))
            .show(ctx, |ui| {
                egui::Frame {
                    fill: shell,
                    stroke: Stroke::new(1.0, blend(p.line, p.accent, 0.25)),
                    corner_radius: CornerRadius::same(10),
                    inner_margin: egui::Margin::same(0),
                    shadow: egui::epaint::Shadow {
                        offset: [0, 22],
                        blur: 60,
                        spread: 0,
                        color: Color32::from_black_alpha(165),
                    },
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.set_width(w);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, art_h), Sense::hover());
                    ui.painter().rect_filled(rect, CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 }, p.card2);
                    if let Some(src) = Self::game_cover_src(&g, true) {
                        if let Some(tex) = self.image(ui.ctx(), &format!("hover:{}", g.id), Some(src), rect.size(), p) {
                            let uv = cover_uv(&tex, rect);
                            ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
                        }
                    }
                    vgrad(ui, rect, Color32::TRANSPARENT, shell);
                    let galley = ui.painter().layout(
                        g.title.clone(),
                        FontId::proportional(19.0),
                        Color32::WHITE,
                        w - 32.0,
                    );
                    let ty = rect.bottom() - 26.0;
                    ui.painter().galley(egui::pos2(rect.left() + 16.0, ty), galley.clone(), Color32::WHITE);
                    let state = if g.installed {
                        format!("Установлена{}", if g.size > 0.0 { format!(" · {}", fmt_size(g.size)) } else { String::new() })
                    } else {
                        format!("Не установлена{}", if g.size > 0.0 { format!(" · {}", fmt_size(g.size)) } else { String::new() })
                    };
                    ui.painter().text(
                        egui::pos2(rect.left() + 16.0, ty + galley.size().y + 4.0),
                        Align2::LEFT_TOP,
                        state,
                        FontId::proportional(11.0),
                        if g.installed { p.good } else { p.muted },
                    );
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        ui.add_space(16.0);
                        let pw = w - 32.0;
                        egui::Frame {
                            fill: if p.light { Color32::from_black_alpha(8) } else { Color32::from_black_alpha(56) },
                            stroke: Stroke::new(1.0, p.line),
                            inner_margin: egui::Margin::symmetric(11, 8),
                            corner_radius: CornerRadius::same(8),
                            ..Default::default()
                        }
                        .show(ui, |ui| {
                            ui.set_width(pw - 22.0);
                            let line = if g.playtime >= 60.0 {
                                format!("Всего в игре: {}", fmt_playtime(g.playtime))
                            } else {
                                "Вы ещё не играли".to_string()
                            };
                            ui.label(RichText::new(line).size(12.0).color(blend(p.text, p.muted, 0.15)));
                        });
                    });
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.add_space(16.0);
                        if g.installed {
                            let b = egui::Button::new(RichText::new("Играть").size(12.0).strong().color(Color32::from_rgb(4, 18, 29)))
                                .fill(p.accent)
                                .stroke(Stroke::NONE)
                                .min_size(Vec2::new(96.0, 30.0))
                                .corner_radius(CornerRadius::same(7));
                            if ui.add(b).clicked() {
                                actions.push(Action::Play(g.id.clone()));
                            }
                            let f = egui::Button::new(RichText::new("Папка").size(12.0).color(p.text))
                                .fill(p.card2)
                                .stroke(Stroke::new(1.0, p.line))
                                .min_size(Vec2::new(76.0, 30.0))
                                .corner_radius(CornerRadius::same(7));
                            if ui.add(f).clicked() {
                                actions.push(Action::OpenFolder(g.id.clone()));
                            }
                        } else {
                            let b = egui::Button::new(RichText::new("Установить").size(12.0).strong().color(Color32::from_rgb(4, 18, 29)))
                                .fill(p.accent)
                                .stroke(Stroke::NONE)
                                .min_size(Vec2::new(112.0, 30.0))
                                .corner_radius(CornerRadius::same(7));
                            if ui.add(b).clicked() {
                                actions.push(Action::Install(g.clone()));
                            }
                        }
                    });
                    ui.add_space(13.0);
                });
            });
        self.popup_rect = Some(area.response.rect);
        self.run_actions(actions);
    }

    fn empty_library(&mut self, ui: &mut egui::Ui, p: Palette) {
        egui::Frame {
            fill: p.card,
            stroke: Stroke::new(1.0, p.line),
            inner_margin: egui::Margin::same(28),
            corner_radius: CornerRadius::same(14),
            ..Default::default()
        }
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width().min(520.0));
            ui.label(RichText::new("Пока пусто").size(19.0).strong().color(p.text));
            ui.label(RichText::new("Каталог пуст или не настроен. Игры добавляются в разделе «Издатель».").size(13.0).color(p.muted));
            ui.add_space(10.0);
            if ui
                .add(egui::Button::new(RichText::new("Открыть раздел Издатель").color(Color32::WHITE)).fill(p.accent).min_size(Vec2::new(210.0, 34.0)))
                .clicked()
            {
                self.tab = Tab::Publisher;
            }
        });
    }

    // -------------------------------------------------------------- загрузки

    fn downloads(&mut self, ui: &mut egui::Ui, p: Palette) {
        if !self.downloads.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(egui::Button::new(RichText::new("Очистить историю").size(12.0).color(p.muted)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(140.0, 30.0)))
                    .clicked()
                {
                    self.spawn_api(Tag::None, "downloads_clear", vec![]);
                    self.downloads.clear();
                }
            });
            ui.add_space(8.0);
        }
        if self.task.active {
            egui::Frame {
                fill: p.card,
                stroke: Stroke::new(1.0, p.line),
                inner_margin: egui::Margin::same(16),
                corner_radius: CornerRadius::same(12),
                ..Default::default()
            }
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if self.task.title.is_empty() { "Загрузка" } else { &self.task.title }).size(15.0).strong().color(p.text));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Отмена").size(12.0).color(p.bad)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, p.bad)).min_size(Vec2::new(84.0, 28.0))).clicked() {
                            self.spawn_api(Tag::None, "cancel", vec![]);
                        }
                    });
                });
                let stage = if self.task.stage_title.is_empty() { self.task.stage.clone() } else { self.task.stage_title.clone() };
                if !stage.is_empty() {
                    ui.label(RichText::new(stage).size(12.0).color(p.muted));
                }
                ui.add_space(8.0);
                progress(ui, (self.task.pct / 100.0) as f32, p, Vec2::new(ui.available_width(), 10.0));
                ui.add_space(4.0);
                let mut line = format!("{:.0}%", self.task.pct.max(0.0));
                if self.task.speed > 0.0 {
                    line.push_str(&format!(" · {}/с", fmt_size(self.task.speed)));
                }
                if self.task.eta > 0.0 && self.task.eta < 36000.0 {
                    line.push_str(&format!(" · осталось {}", fmt_eta(self.task.eta)));
                }
                if !self.task.message.is_empty() {
                    line.push_str(&format!(" · {}", self.task.message));
                }
                ui.label(RichText::new(line).size(11.5).color(p.muted));
            });
            ui.add_space(12.0);
        }
        if self.downloads.is_empty() && !self.task.active {
            ui.label(RichText::new("История пуста").size(13.0).color(p.muted));
            return;
        }
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            for d in &self.downloads {
                egui::Frame {
                    fill: p.card,
                    stroke: Stroke::new(1.0, p.line),
                    inner_margin: egui::Margin::symmetric(14, 10),
                    corner_radius: CornerRadius::same(10),
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&d.title).size(13.5).strong().color(p.text));
                            let mut sub = if d.status.is_empty() { "—".to_string() } else { d.status.clone() };
                            if d.size > 0.0 {
                                sub.push_str(&format!(" · {}", fmt_size(d.size)));
                            }
                            ui.label(RichText::new(sub).size(11.0).color(p.muted));
                        });
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            let (txt, col) = if !d.error.is_empty() {
                                (d.error.clone(), p.bad)
                            } else if d.ok {
                                ("Готово".to_string(), p.good)
                            } else {
                                ("Отменено".to_string(), p.warn)
                            };
                            ui.label(RichText::new(txt).size(11.5).color(col));
                        });
                    });
                });
                ui.add_space(6.0);
            }
        });
    }

    // -------------------------------------------------------------- издатель

    fn publisher_tab(&mut self, ui: &mut egui::Ui, p: Palette) {
        if !self.publisher_unlocked {
            ui.vertical_centered(|ui| {
                ui.add_space(70.0);
                egui::Frame {
                    fill: p.card,
                    stroke: Stroke::new(1.0, p.line),
                    inner_margin: egui::Margin::same(24),
                    corner_radius: CornerRadius::same(14),
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.set_width(360.0);
                    ui.label(RichText::new("Раздел Издатель").size(20.0).strong().color(p.text));
                    ui.label(RichText::new("Доступ по паролю").size(12.0).color(p.muted));
                    ui.add_space(12.0);
                    let te = egui::TextEdit::singleline(&mut self.pub_locked_pass).password(true).hint_text("Пароль");
                    let r = ui.add_sized([340.0, 34.0], te);
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.add_space(8.0);
                    if ui.add(egui::Button::new(RichText::new("Войти").color(Color32::WHITE)).fill(p.accent).min_size(Vec2::new(340.0, 34.0))).clicked() || enter {
                        let pass = std::mem::take(&mut self.pub_locked_pass);
                        self.pub_error.clear();
                        self.spawn_api(Tag::Unlock, "publisher_unlock", vec![json!(pass)]);
                    }
                    if !self.pub_error.is_empty() {
                        ui.add_space(6.0);
                        ui.label(RichText::new(&self.pub_error).size(12.0).color(p.bad));
                    }
                });
            });
            return;
        }

        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            if ui.add(egui::Button::new(RichText::new("Заблокировать").size(12.0).color(p.muted)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(130.0, 30.0))).clicked() {
                self.spawn_api(Tag::Locked, "publisher_lock", vec![]);
            }
            if ui.add(egui::Button::new(RichText::new("+ Добавить игру").color(Color32::WHITE)).fill(p.accent).min_size(Vec2::new(150.0, 30.0))).clicked() {
                self.add_open = !self.add_open;
            }
        });
        ui.add_space(4.0);

        if self.add_open {
            self.add_form(ui, p);
            ui.add_space(12.0);
        }

        if self.pub_games.is_empty() {
            ui.label(RichText::new("В каталоге пока нет игр").size(13.0).color(p.muted));
            return;
        }
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            let mut actions: Vec<Action> = Vec::new();
            for g in self.pub_games.clone() {
                egui::Frame {
                    fill: p.card,
                    stroke: Stroke::new(1.0, p.line),
                    inner_margin: egui::Margin::same(10),
                    corner_radius: CornerRadius::same(10),
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(56.0, 76.0), Sense::hover());
                        let mut painted = false;
                        if let Some(src) = Self::game_cover_src(&g, false) {
                            if let Some(tex) = self.image(ui.ctx(), &format!("cover:{}:false", g.id), Some(src), r.size(), p) {
                                ui.painter().image(tex.id(), r, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                                painted = true;
                            }
                        }
                        if !painted {
                            ui.painter().rect_filled(r, CornerRadius::same(7), p.card2);
                        }
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&g.title).size(14.0).strong().color(p.text));
                            ui.label(RichText::new(format!("#{} · {}", g.id, fmt_size(g.size))).size(11.0).color(p.muted));
                        });
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(egui::Button::new(RichText::new("Удалить").size(12.0).color(p.bad)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, p.bad)).min_size(Vec2::new(84.0, 28.0))).clicked() {
                                actions.push(Action::DeleteGame(g.id.clone(), g.title.clone()));
                            }
                            if ui.add(egui::Button::new(RichText::new("Изменить").size(12.0).color(p.text)).fill(p.card2).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(96.0, 28.0))).clicked() {
                                actions.push(Action::EditGame(g.clone()));
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }
            self.run_actions(actions);
        });
    }

    fn add_form(&mut self, ui: &mut egui::Ui, p: Palette) {
        egui::Frame {
            fill: p.card,
            stroke: Stroke::new(1.0, p.line),
            inner_margin: egui::Margin::same(16),
            corner_radius: CornerRadius::same(12),
            ..Default::default()
        }
        .show(ui, |ui| {
            ui.label(RichText::new("Новая игра").size(15.0).strong().color(p.text));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                field(ui, p, "Название", &mut self.add.title, 300.0);
                field(ui, p, "Ссылка на архив", &mut self.add.url, 380.0);
            });
            ui.add_space(4.0);
            field(ui, p, "Описание (необязательно)", &mut self.add.desc, 700.0);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                cover_pick(ui, p, "Обложка", &mut self.add.cover);
                cover_pick(ui, p, "Широкая обложка", &mut self.add.wide);
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let can = !self.add.title.trim().is_empty() && !self.add.url.trim().is_empty();
                let btn = egui::Button::new(RichText::new("Добавить в каталог").color(Color32::WHITE)).fill(if can { p.accent } else { p.muted }).min_size(Vec2::new(180.0, 32.0));
                if ui.add_enabled(can, btn).clicked() {
                    let f = self.add.clone();
                    self.spawn_api(
                        Tag::LibSaved,
                        "library_add",
                        vec![json!(f.title.trim()), json!(f.url.trim()), json!(f.cover), json!(""), json!(f.wide), json!("")],
                    );
                    self.add = AddForm::default();
                    self.add_open = false;
                }
                if ui.add(egui::Button::new(RichText::new("Отмена").size(12.0).color(p.muted)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(90.0, 32.0))).clicked() {
                    self.add_open = false;
                }
            });
        });
    }

    // -------------------------------------------------------------- скриншоты

    fn screenshots(&mut self, ui: &mut egui::Ui, p: Palette) {
        ui.add_space(2.0);

        egui::Frame {
            fill: p.card,
            stroke: Stroke::new(1.0, p.line),
            inner_margin: egui::Margin::same(14),
            corner_radius: CornerRadius::same(12),
            ..Default::default()
        }
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Клавиша снимка:").size(12.5).color(p.muted));
                ui.label(RichText::new(if self.snap.hotkey.is_empty() { "F12" } else { &self.snap.hotkey }).size(13.0).strong().color(p.text));
                if self.binding_hotkey {
                    ui.label(RichText::new("нажми клавишу… (Esc — отмена)").size(12.0).color(p.warn));
                } else if ui.add(egui::Button::new(RichText::new("Изменить").size(11.5).color(p.text)).fill(p.card2).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(84.0, 26.0))).clicked() {
                    self.binding_hotkey = true;
                }
                ui.add_space(16.0);
                if !self.active_game.is_empty() {
                    ui.label(RichText::new("● идёт игра — снимки включены").size(12.0).color(p.good));
                } else {
                    ui.label(RichText::new("снимки работают только во время игры").size(12.0).color(p.muted));
                }
            });
            if let Some(key) = self.hotkey_status.strip_prefix("fail:") {
                if !key.is_empty() {
                    ui.label(
                        RichText::new(format!("Клавиша {key} занята другой программой — выберите другую"))
                            .size(11.0)
                            .color(p.warn),
                    );
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Папка:").size(12.0).color(p.muted));
                ui.label(RichText::new(&self.snap.shots_dir).size(12.0).color(p.text));
                if ui.add(egui::Button::new(RichText::new("Сменить").size(11.0).color(p.text)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(80.0, 24.0))).clicked() {
                    if let Some(dir) = rfd::FileDialog::new().set_title("Папка для скриншотов").pick_folder() {
                        self.snap.shots_dir = dir.to_string_lossy().to_string();
                        self.spawn_api(Tag::None, "save_settings", vec![json!({"screenshots_dir": self.snap.shots_dir})]);
                        self.note("Папка скриншотов сохранена", false);
                    }
                }
            });
        });
        ui.add_space(14.0);

        let groups = self.shots.get("games").and_then(|g| g.as_array()).cloned().unwrap_or_default();
        if groups.is_empty() {
            ui.label(RichText::new("Снимков пока нет. Запусти игру из лаунчера и нажми клавишу снимка.").size(13.0).color(p.muted));
            return;
        }
        let mut open_lightbox: Option<Lightbox> = None;
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            for grp in &groups {
                let gid = grp.get("id").and_then(|x| x.as_str()).unwrap_or("");
                let title = self
                    .games
                    .iter()
                    .find(|g| g.id == gid)
                    .map(|g| g.title.clone())
                    .unwrap_or_else(|| gid.to_string());
                ui.label(RichText::new(title.clone()).size(15.0).strong().color(p.text));
                ui.add_space(6.0);
                let items: Vec<ShotItem> = grp
                    .get("shots")
                    .and_then(|s| s.as_array())
                    .map(|a| a.iter().map(parse_shot).collect())
                    .unwrap_or_default();
                ui.horizontal_wrapped(|ui| {
                    for it in items.iter().cloned() {
                        ui.push_id(&it.rel, |ui| {
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(236.0, 133.0), Sense::click());
                            let mut painted = false;
                            if let Some(tex) = self.image(ui.ctx(), &format!("shot:{}", it.rel), Some(ImgSrc::Local(PathBuf::from(&it.path))), rect.size(), p) {
                                ui.painter().image(tex.id(), rect, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                                painted = true;
                            }
                            if !painted {
                                ui.painter().rect_filled(rect, CornerRadius::same(8), p.card2);
                            }
                            if resp.hovered() {
                                ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.5, p.accent), egui::StrokeKind::Inside);
                            }
                            if resp.clicked() {
                                open_lightbox = Some(Lightbox {
                                    game_id: gid.to_string(),
                                    title: title.clone(),
                                    item: it.clone(),
                                });
                            }
                        });
                    }
                });
                ui.add_space(16.0);
            }
        });
        if let Some(lb) = open_lightbox {
            self.lightbox = Some(lb);
        }
    }

    fn lightbox(&mut self, ctx: &egui::Context, p: Palette) {
        let mut close = false;
        let mut delete = false;
        let mut open_folder = false;
        if let Some(lb) = self.lightbox.clone() {
            let mut open = true;
            egui::Window::new(RichText::new(&lb.item.name).size(13.0).color(p.text))
                .id(Id::new("lightbox"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    let max = Vec2::new(860.0, 480.0);
                    ui.vertical_centered(|ui| {
                        let mut painted = false;
                        if let Some(tex) = self.image(ui.ctx(), &format!("shot:{}", lb.item.rel), Some(ImgSrc::Local(PathBuf::from(&lb.item.path))), max, p) {
                            let sz = tex.size_vec2();
                            let scale = (max.x / sz.x).min(max.y / sz.y).min(1.0);
                            let size = sz * scale;
                            ui.image(egui::load::SizedTexture::new(tex.id(), size));
                            painted = true;
                        }
                        if !painted {
                            ui.allocate_exact_size(max, Sense::hover());
                            ui.label(RichText::new("Загрузка…").color(p.muted));
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new("Показать в папке").color(p.text)).fill(p.card2).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(160.0, 30.0))).clicked() {
                            open_folder = true;
                        }
                        if ui.add(egui::Button::new(RichText::new("Удалить").color(p.bad)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, p.bad)).min_size(Vec2::new(100.0, 30.0))).clicked() {
                            delete = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(egui::Button::new(RichText::new("Закрыть").color(p.muted)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(92.0, 30.0))).clicked() {
                                close = true;
                            }
                        });
                    });
                });
            let _ = &mut open;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if open_folder {
            if let Some(lb) = &self.lightbox {
                self.spawn_api(Tag::None, "open_folder", vec![json!(lb.item.path)]);
            }
        }
        if delete {
            if let Some(lb) = &self.lightbox {
                let rel = lb.item.rel.clone();
                self.spawn_api(Tag::Shots, "screenshot_delete", vec![json!(rel)]);
                self.note("Снимок удалён", false);
                self.lightbox = None;
                self.load_shots();
                return;
            }
        }
        if close {
            self.lightbox = None;
        }
    }

    // -------------------------------------------------------------- модалки

    fn modals(&mut self, ctx: &egui::Context, p: Palette) {
        // установка
        if let Some(dlg) = &mut self.install {
            let mut start = false;
            let mut cancel = false;
            egui::Window::new(RichText::new("Установка").size(16.0).strong().color(p.text))
                .id(Id::new("install_modal"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(520.0);
                    ui.label(RichText::new(&dlg.title).size(13.0).color(p.muted));
                    ui.add_space(8.0);
                    ui.label(RichText::new("Папка установки").size(12.0).color(p.muted));
                    let te = egui::TextEdit::singleline(&mut dlg.target);
                    let resp = ui.add_sized([500.0, 32.0], te);
                    let _ = resp;
                    ui.add_space(4.0);
                    if ui.add(egui::Button::new(RichText::new("Выбрать папку…").size(11.5).color(p.text)).fill(p.card2).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(140.0, 26.0))).clicked() {
                        if let Some(dir) = rfd::FileDialog::new().set_title("Куда установить игру").pick_folder() {
                            dlg.target = dir.to_string_lossy().to_string();
                        }
                    }
                    ui.add_space(8.0);
                    ui.checkbox(&mut dlg.shortcut, "Создать ярлык на рабочем столе");
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new("Установить").color(Color32::WHITE)).fill(p.accent).min_size(Vec2::new(140.0, 32.0))).clicked() {
                            start = true;
                        }
                        if ui.add(egui::Button::new(RichText::new("Отмена").color(p.muted)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(100.0, 32.0))).clicked() {
                            cancel = true;
                        }
                    });
                });
            if start {
                if let Some(d) = self.install.take() {
                    self.spawn_api(
                        Tag::Install,
                        "install",
                        vec![json!(d.game_id), json!(d.target), json!(d.shortcut)],
                    );
                }
            } else if cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.install = None;
            }
        }

        // подробности игры
        if let Some(g) = self.detail.clone() {
            let mut close = false;
            let mut act: Option<Action> = None;
            egui::Window::new(RichText::new(&g.title).size(17.0).strong().color(p.text))
                .id(Id::new("detail_modal"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(620.0);
                    ui.horizontal_top(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(180.0, 268.0), Sense::hover());
                        let mut painted = false;
                        if let Some(src) = Self::game_cover_src(&g, false) {
                            if let Some(tex) = self.image(ui.ctx(), &format!("cover:{}:false", g.id), Some(src), r.size(), p) {
                                ui.painter().image(tex.id(), r, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                                painted = true;
                            }
                        }
                        if !painted {
                            ui.painter().rect_filled(r, CornerRadius::same(9), p.card2);
                        }
                        ui.add_space(14.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(format!("v{} · {}", g.version, fmt_size(g.size))).size(12.0).color(p.muted));
                            ui.add_space(6.0);
                            if g.description.is_empty() {
                                ui.label(RichText::new("Описание не указано").size(12.5).color(p.muted));
                            } else {
                                ui.label(RichText::new(&g.description).size(12.5).color(p.text));
                            }
                        });
                    });
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if g.installed {
                            if ui.add(egui::Button::new(RichText::new("Играть").color(Color32::WHITE)).fill(p.accent).min_size(Vec2::new(130.0, 32.0))).clicked() {
                                act = Some(Action::Play(g.id.clone()));
                            }
                            if ui.add(egui::Button::new(RichText::new("Открыть папку").color(p.text)).fill(p.card2).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(140.0, 32.0))).clicked() {
                                act = Some(Action::OpenFolder(g.id.clone()));
                            }
                        } else if ui.add(egui::Button::new(RichText::new("Установить").color(Color32::WHITE)).fill(p.accent).min_size(Vec2::new(130.0, 32.0))).clicked() {
                            act = Some(Action::Install(g.clone()));
                        }
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(egui::Button::new(RichText::new("Закрыть").color(p.muted)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(96.0, 32.0))).clicked() {
                                close = true;
                            }
                        });
                    });
                });
            if let Some(a) = act {
                self.run_actions(vec![a]);
                self.detail = None;
            } else if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.detail = None;
            }
        }

        // редактирование игры
        if let Some(ed) = &mut self.edit {
            let mut save = false;
            let mut cancel = false;
            egui::Window::new(RichText::new("Изменить игру").size(16.0).strong().color(p.text))
                .id(Id::new("edit_modal"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(560.0);
                    field(ui, p, "Название", &mut ed.title, 520.0);
                    field(ui, p, "Ссылка на архив", &mut ed.url, 520.0);
                    ui.add_space(8.0);
                    cover_pick(ui, p, "Обложка", &mut ed.cover);
                    cover_pick(ui, p, "Широкая", &mut ed.wide);
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new("Сохранить").color(Color32::WHITE)).fill(p.accent).min_size(Vec2::new(130.0, 32.0))).clicked() {
                            save = true;
                        }
                        if ui.add(egui::Button::new(RichText::new("Отмена").color(p.muted)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(100.0, 32.0))).clicked() {
                            cancel = true;
                        }
                    });
                });
            if save {
                if let Some(e) = self.edit.take() {
                    self.spawn_api(
                        Tag::LibSaved,
                        "library_edit",
                        vec![json!(e.id), json!(e.title), json!(e.url), json!(e.cover), json!(""), json!(e.wide), json!("")],
                    );
                }
            } else if cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.edit = None;
            }
        }

        // подтверждение удаления
        if let Some((id, title, uninstall)) = self.pending_delete.clone() {
            let mut yes = false;
            let mut no = false;
            egui::Window::new(RichText::new("Удалить?").size(16.0).strong().color(p.text))
                .id(Id::new("delete_modal"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.label(RichText::new(&title).size(13.0).color(p.text));
                    ui.label(
                        RichText::new(if uninstall {
                            "Игра будет удалена с диска вместе с файлами."
                        } else {
                            "Игра будет удалена из каталога. Установленные копии останутся."
                        })
                        .size(12.0)
                        .color(p.muted),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new("Удалить").color(Color32::WHITE)).fill(p.bad).min_size(Vec2::new(110.0, 30.0))).clicked() {
                            yes = true;
                        }
                        if ui.add(egui::Button::new(RichText::new("Отмена").color(p.muted)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(100.0, 30.0))).clicked() {
                            no = true;
                        }
                    });
                });
            if yes {
                if uninstall {
                    self.spawn_api(Tag::Install, "uninstall", vec![json!(id)]);
                } else {
                    self.spawn_api(Tag::LibSaved, "library_remove", vec![json!(id)]);
                }
                self.pending_delete = None;
            } else if no || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.pending_delete = None;
            }
        }
    }

    // -------------------------------------------------------------- действия

    fn run_actions(&mut self, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Play(id) => {
                    self.spawn_api(Tag::Play, "play", vec![json!(id)]);
                    if let Some(g) = self.games.iter().find(|g| g.id == id) {
                        self.note(format!("Запускаю «{}»", g.title), false);
                    }
                }
                Action::Install(g) => {
                    let root = if self.snap.install_root.is_empty() {
                        dirs::home_dir().map(|h| h.join("Games")).unwrap_or_else(|| PathBuf::from("C:\\Games"))
                    } else {
                        PathBuf::from(&self.snap.install_root)
                    };
                    let target = root.join(slugify(&g.title));
                    self.install = Some(InstallDlg {
                        game_id: g.id,
                        title: g.title,
                        target: target.to_string_lossy().to_string(),
                        shortcut: true,
                    });
                }
                Action::OpenFolder(id) => {
                    self.spawn_api(Tag::None, "open_game_folder", vec![json!(id)]);
                }
                Action::Detail(g) => self.detail = Some(g),
                Action::EditGame(g) => {
                    self.edit = Some(EditForm {
                        id: g.id,
                        title: g.title,
                        url: String::new(),
                        cover: String::new(),
                        wide: String::new(),
                    });
                    self.spawn_api(Tag::Publisher, "library_list", vec![]);
                }
                Action::DeleteGame(id, title) => self.pending_delete = Some((id, title, false)),
            }
        }
    }

    fn hotkey_binding(&mut self, ctx: &egui::Context) {
        if !self.binding_hotkey {
            return;
        }
        let key = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let egui::Event::Key { key, pressed: true, .. } = e {
                    Some(*key)
                } else {
                    None
                }
            })
        });
        let Some(key) = key else { return };
        if key == egui::Key::Escape {
            self.binding_hotkey = false;
            return;
        }
        if let Some(name) = key_name(key) {
            self.binding_hotkey = false;
            self.snap.hotkey = name.to_string();
            self.spawn_api(Tag::Refreshed, "save_settings", vec![json!({"screenshot_hotkey": name})]);
            self.note(format!("Клавиша снимка: {}", name), false);
        } else {
            self.note("Нужна клавиша F1–F12 или Print Screen", true);
        }
    }

    fn toast_ui(&mut self, ctx: &egui::Context, p: Palette) {
        let Some((msg, bad, until)) = self.toast.clone() else { return };
        if self.now() > until {
            self.toast = None;
            return;
        }
        egui::Area::new(Id::new("toast"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -24.0))
            .show(ctx, |ui| {
                egui::Frame {
                    fill: if bad { p.bad } else { p.card2 },
                    stroke: Stroke::new(1.0, if bad { p.bad } else { p.line }),
                    inner_margin: egui::Margin::symmetric(16, 9),
                    corner_radius: CornerRadius::same(20),
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.label(RichText::new(msg).size(12.5).color(if bad { Color32::WHITE } else { p.text }));
                });
            });
        ctx.request_repaint_after(Duration::from_millis(120));
    }

    fn apply_visuals(&self, ctx: &egui::Context, p: Palette) {
        let mut v = if p.light { egui::Visuals::light() } else { egui::Visuals::dark() };
        v.override_text_color = Some(p.text);
        v.panel_fill = p.bg;
        v.window_fill = p.card;
        v.extreme_bg_color = if p.light { Color32::from_rgb(0xe4, 0xe9, 0xf0) } else { Color32::from_rgb(0x0a, 0x0f, 0x15) };
        v.faint_bg_color = p.card2;
        v.window_stroke = Stroke::new(1.0, p.line);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
        v.widgets.noninteractive.bg_fill = p.card;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.inactive.bg_fill = p.card2;
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.hovered.bg_fill = if p.light { Color32::from_rgb(0xe6, 0xed, 0xf6) } else { Color32::from_rgb(0x24, 0x36, 0x4b) };
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.active.bg_fill = p.accent;
        v.selection.bg_fill = p.accent.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, p.text);
        ctx.set_visuals(v);
    }

    fn persist_window(&mut self, ctx: &egui::Context, force: bool) {
        if !force && self.last_window_save.elapsed() < Duration::from_secs(4) {
            return;
        }
        let info = ctx.input(|i| i.viewport().clone());
        if let Some(rect) = info.inner_rect {
            let mut s = self.st.settings.lock().unwrap().clone();
            let w = rect.width().round() as f64;
            let h = rect.height().round() as f64;
            let max = info.maximized.unwrap_or(false);
            let mut changed = false;
            if !max && ((s.window_width - w).abs() > 1.0 || (s.window_height - h).abs() > 1.0) {
                s.window_width = w;
                s.window_height = h;
                changed = true;
            }
            if s.window_maximized != max {
                s.window_maximized = max;
                changed = true;
            }
            if changed {
                let _ = state::save_settings(&s);
                *self.st.settings.lock().unwrap() = s;
            }
        }
        self.last_window_save = Instant::now();
    }
}

#[derive(Clone)]
enum Action {
    Play(String),
    Install(Game),
    OpenFolder(String),
    Detail(Game),
    EditGame(Game),
    DeleteGame(String, String),
}

impl eframe::App for SanichApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let p = palette(&self.theme);
        self.apply_visuals(ctx, p);

        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                UiMsg::Bootstrap(v) => self.handle_api(Tag::Bootstrap, v),
                UiMsg::Api(t, v) => self.handle_api(t, v),
                UiMsg::Poll(v) => self.handle_poll(v),
                UiMsg::Img(key, data) => {
                    self.loading.remove(&key);
                    match data {
                        Some((w, h, rgba)) => {
                            let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                            let tex = ctx.load_texture(&key, img, egui::TextureOptions::LINEAR);
                            self.tex.insert(key, Some(tex));
                        }
                        None => {
                            self.tex.insert(key, None);
                        }
                    }
                }
            }
        }

        self.hotkey_binding(ctx);

        if ctx.input(|i| i.viewport().close_requested()) {
            self.persist_window(ctx, true);
        }
        self.persist_window(ctx, false);

        self.resize_handles(ctx);
        self.window_bar(ctx, p);
        self.rail(ctx, p);
        self.page_header(ctx, p);
        egui::CentralPanel::default()
            .frame(egui::Frame {
                fill: p.bg,
                inner_margin: egui::Margin::symmetric(28, 22),
                ..Default::default()
            })
            .show(ctx, |ui| {
                if !self.loaded {
                    ui.vertical_centered(|ui| {
                        ui.add_space(160.0);
                        ui.spinner();
                        ui.add_space(10.0);
                        ui.label(RichText::new("Загрузка библиотеки…").size(13.0).color(p.muted));
                    });
                    return;
                }
                match self.tab {
                    Tab::Library => self.library(ui, p),
                    Tab::Screenshots => self.screenshots(ui, p),
                    Tab::Downloads => self.downloads(ui, p),
                    Tab::Publisher => self.publisher_tab(ui, p),
                }
            });

        self.modals(ctx, p);
        self.lightbox(ctx, p);
        self.toast_ui(ctx, p);

        if self.task.active {
            ctx.request_repaint_after(Duration::from_millis(700));
        }
    }
}

// ------------------------------------------------------------------ загрузка картинок

#[derive(Clone)]
enum ImgSrc {
    Local(PathBuf),
    Remote(String),
}

fn load_image(src: ImgSrc) -> Option<(usize, usize, Vec<u8>)> {
    let bytes = match src {
        ImgSrc::Local(path) => std::fs::read(path).ok()?,
        ImgSrc::Remote(url) => {
            let dir = dirs::data_dir().map(|d| d.join("SanichDrop").join("imgcache")).unwrap_or_else(|| PathBuf::from("."));
            let _ = std::fs::create_dir_all(&dir);
            let file = dir.join(state::sha256_hex(&url));
            if let Ok(b) = std::fs::read(&file) {
                if !b.is_empty() {
                    return decode(&b);
                }
            }
            let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(20)).build();
            let resp = agent.get(&url).call().ok()?;
            let mut b: Vec<u8> = Vec::new();
            use std::io::Read;
            resp.into_reader().take(16 * 1024 * 1024).read_to_end(&mut b).ok()?;
            if b.is_empty() {
                return None;
            }
            let _ = std::fs::write(&file, &b);
            b
        }
    };
    decode(&bytes)
}

fn decode(bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return None;
    }
    Some((w as usize, h as usize, rgba.into_raw()))
}

// ------------------------------------------------------------------ утилиты

fn s(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn parse_game(v: &Value) -> Game {
    let inst = v.get("installed");
    let installed = inst.map(|i| i.is_object() || i.as_bool().unwrap_or(false)).unwrap_or(false);
    let dir = inst
        .and_then(|i| i.get("dir"))
        .and_then(|d| d.as_str())
        .or_else(|| v.get("dir").and_then(|d| d.as_str()))
        .unwrap_or("")
        .to_string();
    Game {
        id: s(v, "id"),
        title: s(v, "title"),
        version: s(v, "version"),
        description: s(v, "description"),
        size: v.get("size").and_then(|x| x.as_f64()).unwrap_or(0.0),
        cover: s(v, "cover_url"),
        cover_wide: s(v, "cover_wide_url"),
        installed: installed || !dir.is_empty(),
        dir,
        playtime: v
            .get("playtime")
            .and_then(|x| x.as_f64())
            .or_else(|| v.get("playtime_s").and_then(|x| x.as_f64()))
            .unwrap_or(0.0),
    }
}

fn parse_task(v: &Value) -> TaskView {
    TaskView {
        active: v.get("active").and_then(|x| x.as_bool()).unwrap_or(false),
        kind: s(v, "kind"),
        title: s(v, "title"),
        stage: s(v, "stage"),
        stage_title: s(v, "stage_title"),
        stage_index: v.get("stage_index").and_then(|x| x.as_i64()).unwrap_or(0),
        stage_count: v.get("stage_count").and_then(|x| x.as_i64()).unwrap_or(0),
        pct: v.get("pct").and_then(|x| x.as_f64()).unwrap_or(0.0),
        speed: v.get("speed").and_then(|x| x.as_f64()).unwrap_or(0.0),
        eta: v.get("eta").and_then(|x| x.as_f64()).unwrap_or(0.0),
        message: s(v, "message"),
        error: s(v, "error"),
        ok: v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false),
    }
}

fn parse_download(v: &Value) -> Download {
    Download {
        title: s(v, "title"),
        status: s(v, "status"),
        pct: v.get("pct").and_then(|x| x.as_f64()).unwrap_or(0.0),
        ok: v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false),
        error: s(v, "error"),
        size: v.get("size").and_then(|x| x.as_f64()).unwrap_or(0.0),
    }
}

fn parse_shot(v: &Value) -> ShotItem {
    ShotItem {
        rel: s(v, "rel"),
        path: s(v, "path"),
        name: s(v, "name"),
        size: v.get("size").and_then(|x| x.as_f64()).unwrap_or(0.0),
        ts: v.get("ts").and_then(|x| x.as_f64()).unwrap_or(0.0),
    }
}

fn fmt_size(bytes: f64) -> String {
    let mut b = bytes.max(0.0);
    let mut unit = "Б";
    for u in ["КБ", "МБ", "ГБ", "ТБ"] {
        if b >= 1024.0 {
            b /= 1024.0;
            unit = u;
        } else {
            break;
        }
    }
    if unit == "Б" {
        format!("{:.0} {}", b, unit)
    } else {
        format!("{:.1} {}", b, unit)
    }
}

fn fmt_playtime(secs: f64) -> String {
    let m = (secs / 60.0).round() as i64;
    if m < 60 {
        format!("{} мин", m)
    } else {
        format!("{} ч {} мин", m / 60, m % 60)
    }
}

fn fmt_eta(secs: f64) -> String {
    let s = secs.round() as i64;
    if s < 60 {
        format!("{} с", s)
    } else if s < 3600 {
        format!("{} мин", s / 60)
    } else {
        format!("{} ч {} мин", s / 3600, (s % 3600) / 60)
    }
}

fn global_cursor() -> Option<[i32; 2]> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut pt = POINT { x: 0, y: 0 };
    let ok = unsafe { GetCursorPos(&mut pt) };
    if ok != 0 { Some([pt.x, pt.y]) } else { None }
}

#[derive(Clone, Copy)]
struct WinDrag {
    outer: egui::Pos2,
    cursor: [i32; 2],
}

#[derive(Clone, Copy)]
struct ResizeDrag {
    dir: egui::ResizeDirection,
    inner: egui::Vec2,
    outer: egui::Pos2,
    ptr: egui::Pos2,
}

#[derive(Clone, Copy)]
enum WinBtn {
    Min,
    Max,
    Close,
}

fn win_button(ui: &mut egui::Ui, kind: WinBtn, p: Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(38.0, 30.0), Sense::click());
    let hovered = resp.hovered();
    let close = matches!(kind, WinBtn::Close);
    if hovered {
        let fill = if close { Color32::from_rgb(0xC4, 0x2B, 0x1C) } else { p.card2 };
        ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
    }
    let col = if hovered && close { Color32::WHITE } else { p.muted };
    let c = rect.center();
    let st = Stroke::new(1.2, col);
    match kind {
        WinBtn::Min => {
            ui.painter().line_segment([egui::pos2(c.x - 5.0, c.y), egui::pos2(c.x + 5.0, c.y)], st);
        }
        WinBtn::Max => {
            let r = egui::Rect::from_center_size(c, Vec2::splat(9.0));
            ui.painter().rect_stroke(r, CornerRadius::ZERO, st, egui::StrokeKind::Inside);
        }
        WinBtn::Close => {
            ui.painter().line_segment([egui::pos2(c.x - 4.0, c.y - 4.0), egui::pos2(c.x + 4.0, c.y + 4.0)], st);
            ui.painter().line_segment([egui::pos2(c.x - 4.0, c.y + 4.0), egui::pos2(c.x + 4.0, c.y - 4.0)], st);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn progress(ui: &mut egui::Ui, frac: f32, p: Palette, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let r = CornerRadius::same((size.y / 2.0) as u8);
    ui.painter().rect_filled(rect, r, p.card2);
    let f = frac.clamp(0.0, 1.0);
    if f > 0.0 {
        let w = rect.width() * f;
        let fill = Rect::from_min_size(rect.min, Vec2::new(w.max(2.0), rect.height()));
        ui.painter().rect_filled(fill, r, p.accent);
    }
}

fn field(ui: &mut egui::Ui, p: Palette, label: &str, value: &mut String, width: f32) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).size(11.5).color(p.muted));
        let te = egui::TextEdit::singleline(value).vertical_align(Align::Center);
        ui.add_sized([width, 32.0], te);
    });
}

fn cover_pick(ui: &mut egui::Ui, p: Palette, label: &str, value: &mut String) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).size(11.5).color(p.muted));
        ui.horizontal(|ui| {
            let shown = if value.is_empty() {
                "не выбрана".to_string()
            } else {
                PathBuf::from(&*value)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| value.clone())
            };
            ui.label(RichText::new(shown).size(11.5).color(if value.is_empty() { p.muted } else { p.text }));
            if ui.add(egui::Button::new(RichText::new("Выбрать…").size(11.0).color(p.text)).fill(p.card2).stroke(Stroke::new(1.0, p.line)).min_size(Vec2::new(92.0, 26.0))).clicked() {
                if let Some(file) = rfd::FileDialog::new().add_filter("Изображение", &["png", "jpg", "jpeg", "webp", "bmp"]).pick_file() {
                    *value = file.to_string_lossy().to_string();
                }
            }
            if !value.is_empty()
                && ui.add(egui::Button::new(RichText::new("×").size(13.0).color(p.muted)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE).min_size(Vec2::new(22.0, 26.0))).clicked()
            {
                value.clear();
            }
        });
    });
}

fn key_name(key: egui::Key) -> Option<&'static str> {
    use egui::Key::*;
    Some(match key {
        F1 => "F1",
        F2 => "F2",
        F3 => "F3",
        F4 => "F4",
        F5 => "F5",
        F6 => "F6",
        F7 => "F7",
        F8 => "F8",
        F9 => "F9",
        F10 => "F10",
        F11 => "F11",
        F12 => "F12",
        PrintScreen => "PrintScreen",
        Insert => "Insert",
        _ => return None,
    })
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in s.chars() {
        if c.is_alphanumeric() || c == '_' {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(c.to_ascii_lowercase());
        } else if c.is_whitespace() || c == '-' {
            dash = true;
        }
    }
    if out.is_empty() {
        "game".into()
    } else {
        out
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut added = false;
    for (name, path) in [
        ("segoe", PathBuf::from("C:\\Windows\\Fonts\\segoeui.ttf")),
        ("segoe-alt", PathBuf::from("C:\\Windows\\Fonts\\tahoma.ttf")),
    ] {
        if let Ok(bytes) = std::fs::read(&path) {
            fonts.font_data.insert(name.to_string(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, name.to_string());
            fonts.families.entry(egui::FontFamily::Monospace).or_default().push(name.to_string());
            added = true;
            break;
        }
    }
    if added {
        ctx.set_fonts(fonts);
    }
}

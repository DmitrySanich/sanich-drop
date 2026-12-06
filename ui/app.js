"use strict";

const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => Array.from(r.querySelectorAll(s));

const S = {
  games: [],
  downloads: [],
  task: null,
  settings: {},
  unlocked: false,
  shots: [],
  pubGames: [],
  editing: null,
  installGame: null,
  binding: false,
  hotkeyStatus: "",
  shotsDefault: "",
  overlayWasActive: false,
  lastShotRefresh: 0,
};

const TITLES = {
  library: ["Библиотека", "Игры, которые можно установить на этот компьютер"],
  screenshots: ["Скриншоты", "Только во время игры, запущенной из Sanich Drop"],
  downloads: ["Загрузки", "Скачивание, проверка и установка игр"],
  publisher: ["Издатель", "Добавление игр в библиотеку и правка карточек"],
};

// ------------------------------------------------------------------ утилиты

function esc(v) {
  return String(v == null ? "" : v).replace(/[&<>"']/g, (c) => ({
    "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;",
  }[c]));
}

function fmtBytes(n) {
  n = Number(n) || 0;
  if (n <= 0) return "—";
  const u = ["Б", "КБ", "МБ", "ГБ", "ТБ"];
  let i = 0, v = n;
  while (v >= 1024 && i < u.length - 1) { v /= 1024; i++; }
  return (i <= 1 ? Math.round(v) : v.toFixed(v >= 10 ? 1 : 2)) + " " + u[i];
}

function fmtPlay(secs) {
  secs = Math.max(0, Number(secs) || 0);
  if (secs < 60) return secs + " сек";
  const m = Math.floor(secs / 60);
  if (m < 60) return m + " мин";
  const h = m / 60;
  return h.toFixed(1).replace(".", ",") + " ч";
}

function fmtSteam(secs) {
  const m = Math.floor(Math.max(0, Number(secs) || 0) / 60);
  if (m < 60) return m + " мин.";
  const h = m / 60;
  return (h >= 10 ? Math.round(h) : h.toFixed(1)).toString().replace(".", ",") + " ч";
}

function fmtSpeed(bps) {
  bps = Number(bps) || 0;
  if (bps <= 0) return "";
  return fmtBytes(bps) + "/с";
}

function fmtEta(sec) {
  sec = Math.round(Number(sec) || 0);
  if (sec <= 0) return "";
  if (sec < 60) return sec + " с";
  const m = Math.floor(sec / 60);
  if (m < 60) return m + " мин";
  return Math.floor(m / 60) + " ч " + (m % 60) + " мин";
}

function fmtDate(ts) {
  ts = Number(ts) || 0;
  if (!ts) return "";
  const d = new Date(ts * 1000);
  const p = (x) => String(x).padStart(2, "0");
  return p(d.getDate()) + "." + p(d.getMonth() + 1) + "." + d.getFullYear() + " " + p(d.getHours()) + ":" + p(d.getMinutes());
}

let toastTimer = 0;
function toast(msg, kind) {
  const el = $("#toast");
  if (!el) return;
  el.textContent = msg;
  el.className = "toast " + (kind || "ok");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.className = "toast hidden"; }, 3200);
}

async function api(method, ...args) {
  const res = await fetch("/api", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ method: method, args: args }),
  });
  if (!res.ok) throw new Error("HTTP " + res.status);
  const data = await res.json();
  if (data && data.ok === false) throw new Error(data.error || "Ошибка");
  return data || {};
}

function placeholder(title) {
  const letter = (String(title || "?").trim()[0] || "?").toUpperCase();
  const hue = (letter.charCodeAt(0) * 37) % 360;
  const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="300" height="450">' +
    '<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">' +
    '<stop offset="0" stop-color="hsl(' + hue + ',45%,26%)"/>' +
    '<stop offset="1" stop-color="hsl(' + ((hue + 40) % 360) + ',40%,12%)"/>' +
    '</linearGradient></defs><rect width="300" height="450" fill="url(#g)"/>' +
    '<text x="150" y="245" font-family="Segoe UI, sans-serif" font-size="120" font-weight="700" ' +
    'fill="rgba(255,255,255,.75)" text-anchor="middle">' + letter + "</text></svg>";
  return "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg);
}

function coverSrc(g, wide) {
  const src = wide ? (g.cover_wide_url || g.cover_url) : (g.cover_url || g.cover_wide_url);
  return src || placeholder(g.title);
}

function applyTheme(theme, persist) {
  const t = ["default", "dark", "light"].includes(theme) ? theme : "default";
  document.documentElement.dataset.theme = t;
  try { localStorage.setItem("sd-theme", t); } catch (e) {}
  $$(".theme-opt").forEach((b) => b.classList.toggle("active", b.dataset.theme === t));
  if (persist) api("save_settings", { theme: t }).catch(() => {});
}

function findGame(id) {
  return S.games.find((g) => g.id === id) || null;
}

// ------------------------------------------------------------------ вкладки

function setTab(name) {
  if (!TITLES[name]) name = "library";
  $$(".nav-btn").forEach((b) => b.classList.toggle("active", b.dataset.tab === name));
  $$(".view").forEach((v) => v.classList.toggle("active", v.id === "view-" + name));
  const t = TITLES[name];
  $("#pageTitle").textContent = t[0];
  $("#pageSub").textContent = t[1];
  const refresh = $("#refreshBtn");
  if (refresh) refresh.classList.toggle("hidden", name === "screenshots" || name === "publisher");
  try { localStorage.setItem("sd.tab", name); } catch (e) {}
  if (name === "screenshots") loadShots();
  if (name === "downloads") renderDownloads();
  if (name === "publisher") renderPublisher();
}

// ------------------------------------------------------------------ библиотека

function renderLibrary() {
  const grid = $("#gameGrid");
  const empty = $("#emptyState");
  if (!grid) return;
  grid.innerHTML = "";
  const games = S.games.slice().sort((a, b) => String(a.title).localeCompare(String(b.title), "ru"));
  empty.classList.toggle("hidden", games.length > 0);
  $("#navCount").textContent = String(games.length);

  hideHover();
  for (const g of games) {
    const inst = g.installed && typeof g.installed === "object" ? g.installed : null;
    const card = document.createElement("article");
    card.className = "card" + (inst ? " installed" : "");
    card.dataset.id = g.id;
    card.innerHTML =
      '<div class="cover">' +
        '<img class="cover-img" src="' + esc(coverSrc(g, false)) + '" alt="' + esc(g.title) + '" loading="lazy">' +
        (inst ? '<div class="cover-badge">Установлена</div>' : "") +
      "</div>" +
      '<div class="card-body">' +
        '<div class="card-title">' + esc(g.title) + "</div>" +
        '<div class="card-meta">' + (inst ? "Установлена" : "Не установлена") + (Number(g.size) > 0 ? " · " + esc(fmtBytes(g.size)) : "") + "</div>" +
      "</div>";
    card.addEventListener("mouseenter", () => queueHover(g, card));
    card.addEventListener("mouseleave", hideHoverSoon);
    grid.appendChild(card);
  }
}

// ------------------------------------------------------------------ окно при наведении (как в Steam)

let hoverShowT = 0, hoverHideT = 0, hoverCard = null;

function queueHover(g, card) {
  clearTimeout(hoverHideT);
  clearTimeout(hoverShowT);
  hoverCard = card;
  hoverShowT = setTimeout(() => showHover(g, card), 240);
}

function hideHoverSoon() {
  clearTimeout(hoverShowT);
  clearTimeout(hoverHideT);
  hoverHideT = setTimeout(hideHover, 130);
}

function hideHover() {
  clearTimeout(hoverShowT);
  clearTimeout(hoverHideT);
  hoverCard = null;
  const el = $("#steamHover");
  if (el) { el.classList.remove("show"); el.setAttribute("aria-hidden", "true"); }
}

function showHover(g, card) {
  const el = $("#steamHover");
  if (!el || !card.isConnected) return;
  const inst = g.installed && typeof g.installed === "object" ? g.installed : null;
  const total = Number(g.playtime) || 0;
  const two = Number(g.playtime_2w) || 0;
  el.innerHTML =
    '<div class="sh-art"><img src="' + esc(coverSrc(g, true)) + '" alt=""></div>' +
    '<div class="sh-body">' +
      '<div class="sh-title">' + esc(g.title) + "</div>" +
      '<div class="sh-state">' + (inst ? "<b>Установлена</b>" : "Не установлена") + (Number(g.size) > 0 ? " · " + esc(fmtBytes(g.size)) : "") + "</div>" +
      '<div class="sh-play">' +
        "<div>" + esc(fmtSteam(two)) + " за последние 2 недели</div>" +
        '<div class="muted">' + esc(fmtSteam(total)) + " всего</div>" +
        (g.last_played ? '<div class="muted">Последний запуск: ' + esc(g.last_played) + "</div>" : "") +
      "</div>" +
      '<div class="sh-actions">' +
        (inst
          ? '<button class="btn primary small" data-act="play" data-id="' + esc(g.id) + '">Играть</button>' +
            '<button class="btn ghost small" data-act="folder" data-id="' + esc(g.id) + '">Папка</button>'
          : '<button class="btn primary small" data-act="install" data-id="' + esc(g.id) + '">Установить</button>') +
      "</div>" +
    "</div>";
  if (!el.dataset.wired) {
    el.dataset.wired = "1";
    el.addEventListener("mouseenter", () => { clearTimeout(hoverHideT); });
    el.addEventListener("mouseleave", hideHoverSoon);
    el.addEventListener("click", (e) => {
      const b = e.target.closest("button[data-act]");
      if (!b) return;
      e.stopPropagation();
      hideHover();
      cardAction(b.dataset.id, b.dataset.act);
    });
  }
  const r = card.getBoundingClientRect();
  const w = 344, h = Math.min(el.offsetHeight || 330, window.innerHeight - 24);
  let left = r.right + 14;
  if (left + w > window.innerWidth - 12) left = r.left - w - 14;
  if (left < 12) left = Math.max(12, window.innerWidth - w - 12);
  const top = Math.min(Math.max(12, r.top - 10), Math.max(12, window.innerHeight - h - 12));
  el.style.left = left + "px";
  el.style.top = top + "px";
  el.classList.add("show");
  el.setAttribute("aria-hidden", "false");
}

async function cardAction(id, act) {
  hideHover();
  const g = findGame(id);
  if (!g) return;
  if (act === "install") return openInstall(g);
  if (act === "play") {
    try {
      await api("play", id);
      toast("Игра запускается: " + g.title);
      setTimeout(refreshLibrary, 2500);
    } catch (e) { toast(e.message, "bad"); }
    return;
  }
  if (act === "folder") {
    try { await api("open_game_folder", id); } catch (e) { toast(e.message, "bad"); }
    return;
  }
  if (act === "uninstall") {
    if (!confirm("Удалить игру «" + g.title + "» с компьютера? Файлы игры будут стёрты.")) return;
    try {
      await api("uninstall", id);
      toast("Игра удалена");
      await refreshLibrary();
    } catch (e) { toast(e.message, "bad"); }
  }
}

async function refreshLibrary() {
  try {
    const b = await api("bootstrap");
    applyBootstrap(b, true);
  } catch (e) { toast(e.message, "bad"); }
}

// ------------------------------------------------------------------ установка

function openInstall(g) {
  S.installGame = g;
  $("#imTitle").textContent = g.title;
  const root = S.settings.install_root || "";
  $("#imTarget").value = root ? root.replace(/[\\/]+$/, "") + "\\" + g.title : "";
  $("#imHint").textContent = "Размер загрузки: " + fmtBytes(g.size);
  $("#imShortcut").checked = true;
  $("#installModal").classList.remove("hidden");
  $("#imGo").disabled = false;
}

function closeInstall() {
  $("#installModal").classList.add("hidden");
  S.installGame = null;
}

async function doInstall() {
  const g = S.installGame;
  if (!g) return;
  const target = $("#imTarget").value.trim();
  if (!target) { $("#imHint").textContent = "Укажи папку установки"; return; }
  $("#imGo").disabled = true;
  try {
    await api("install", g.id, target, $("#imShortcut").checked);
    closeInstall();
    setTab("downloads");
    toast("Установка началась");
    pollOnce();
  } catch (e) {
    $("#imGo").disabled = false;
    $("#imHint").textContent = e.message;
  }
}

// ------------------------------------------------------------------ загрузки

function dlStatus(it) {
  const st = it.status || "";
  if (st === "done") return ["Установлена", "ok"];
  if (st === "cancelled") return ["Отменена", "warn"];
  if (st === "downloading") return ["Загрузка…", "live"];
  return ["Ошибка", "bad"];
}

function renderDownloads() {
  const list = $("#dlList");
  const empty = $("#dlEmpty");
  const active = $("#dlActive");
  const clear = $("#dlClearBtn");
  if (!list) return;
  const items = S.downloads || [];
  empty.classList.toggle("hidden", items.length > 0);
  clear.classList.toggle("hidden", items.length === 0);

  const t = S.task;
  if (t && t.active) {
    const g = findGame(t.game_id);
    const pct = Math.max(0, Math.min(1, Number(t.pct) || 0));
    active.classList.remove("hidden");
    active.innerHTML =
      '<div class="dl-hero">' +
        '<img class="dl-hero-img" src="' + esc(g ? coverSrc(g, true) : placeholder(t.title)) + '" alt="">' +
        '<div class="dl-hero-body">' +
          '<div class="dl-hero-top"><div><div class="eyebrow">' + esc(t.kind || "Установка") + "</div>" +
          '<div class="dl-hero-title">' + esc(t.title || "Игра") + "</div></div>" +
          '<div class="dl-hero-pct">' + Math.round(pct * 100) + "%</div></div>" +
          '<div class="bar"><div class="bar-fill" style="width:' + (pct * 100).toFixed(1) + '%"></div></div>' +
          '<div class="dl-hero-meta"><span>' + esc(t.stage_title || "Подготовка") + "</span>" +
          '<span>' + esc(fmtSpeed(t.speed)) + "</span><span>" + (t.eta ? "осталось " + esc(fmtEta(t.eta)) : "") + "</span></div>" +
          (t.message ? '<div class="dl-hero-msg">' + esc(t.message) + "</div>" : "") +
          '<div class="card-actions"><button class="btn ghost small" id="dlCancelBtn">Отменить</button></div>' +
        "</div>" +
      "</div>";
    const cb = $("#dlCancelBtn");
    if (cb) cb.onclick = () => api("cancel").catch((e) => toast(e.message, "bad"));
  } else {
    active.classList.add("hidden");
    active.innerHTML = "";
  }

  list.innerHTML = items.map((it, idx) => {
    const g = findGame(it.game_id);
    const src = g ? coverSrc(g, true) : (it.cover_url || placeholder(it.title));
    const st = dlStatus(it);
    const pct = Math.max(0, Math.min(1, Number(it.pct) || (it.status === "done" ? 1 : 0)));
    return '<div class="dl-row" data-dl="' + idx + '">' +
      '<img class="dl-thumb" src="' + esc(src) + '" alt="" loading="lazy">' +
      '<div class="dl-main">' +
        '<div class="dl-title">' + esc(it.title || it.game_id || "Игра") + "</div>" +
        '<div class="dl-sub">' + esc(fmtBytes(it.size)) + (it.started_at ? " · " + esc(fmtDate(it.started_at)) : "") + "</div>" +
        '<div class="bar small"><div class="bar-fill" style="width:' + (pct * 100).toFixed(1) + '%"></div></div>' +
        (it.status === "error" && it.error ? '<div class="dl-err">' + esc(it.error) + "</div>" : "") +
      "</div>" +
      '<div class="dl-side"><span class="pill ' + st[1] + '">' + esc(st[0]) + "</span>" +
        (it.status === "done" && g ? '<button class="btn ghost small" data-dl-play="' + esc(it.game_id) + '">Играть</button>' : "") +
      "</div></div>";
  }).join("");
}

// ------------------------------------------------------------------ скриншоты

function prettyGame(id) {
  if (!id || id === "other") return "Прочее";
  const g = findGame(id);
  return g ? g.title : id;
}

async function loadShots() {
  try {
    const res = await api("screenshots_list");
    S.shots = res.games || [];
    renderShots(res.total || 0);
  } catch (e) { toast(e.message, "bad"); }
}

function renderShots(total) {
  const box = $("#shotGroups");
  const empty = $("#shotEmpty");
  const badge = $("#shotCount");
  if (!box) return;
  box.innerHTML = "";
  empty.classList.toggle("hidden", total > 0);
  badge.textContent = String(total);
  badge.classList.toggle("hidden", total === 0);

  for (const grp of S.shots) {
    const wrap = document.createElement("div");
    wrap.className = "shot-group";
    wrap.innerHTML = '<div class="shot-group-head"><h3>' + esc(prettyGame(grp.id)) + "</h3>" +
      '<span class="sub">' + grp.shots.length + " шт.</span></div>" +
      '<div class="shot-grid">' + grp.shots.map((s) =>
        '<figure class="shot" data-shot="' + esc(grp.id + "/" + s.name) + '" data-url="' + esc(s.url) + '">' +
          '<img src="' + esc(s.url) + '" alt="' + esc(s.name) + '" loading="lazy">' +
          '<figcaption><span>' + esc(fmtDate(s.ts)) + "</span><span>" + esc(fmtBytes(s.size)) + "</span></figcaption>" +
          '<button class="shot-del" data-del="' + esc(grp.id + "/" + s.name) + '" title="Удалить снимок">✕</button>' +
        "</figure>").join("") + "</div>";
    box.appendChild(wrap);
  }
}

function renderShotStatus() {
  const el = $("#shotStatus");
  if (!el) return;
  const id = S.activeGame || "";
  const g = id ? findGame(id) : null;
  const name = g ? g.title : id;
  const on = !!id;
  el.classList.toggle("on", on);
  el.textContent = on
    ? "Игра запущена: " + name + " — клавиша " + (S.settings.screenshot_hotkey || "F12") + " сохранит снимок"
    : "Игра не запущена — по клавише снимки не делаются";
}

async function takeShot() {
  if (!S.activeGame) return;
  try {
    const r = await api("screenshot_capture");
    if (r.ok === false) throw new Error(r.error || "Не удалось сделать снимок");
    await loadShots();
  } catch (e) { toast(e.message, "bad"); }
}

function startBind() {
  if (S.binding) return;
  S.binding = true;
  const inp = $("#shotHotkey");
  inp.classList.add("listening");
  inp.value = "Нажми сочетание…";
  $("#hotkeyHint").classList.remove("hidden");
  $("#hotkeyHint").textContent = "Нажми нужную комбинацию. Esc — отмена, Backspace — сбросить на F12.";
}

function stopBind() {
  S.binding = false;
  const inp = $("#shotHotkey");
  if (inp) inp.classList.remove("listening");
  const hint = $("#hotkeyHint");
  if (hint) hint.classList.add("hidden");
  renderHotkey();
}

function renderShotDir() {
  const inp = $("#shotDir");
  if (!inp) return;
  const cur = (S.settings && S.settings.screenshots_dir) || "";
  inp.value = cur;
  inp.placeholder = "По умолчанию: " + (S.shotsDefault || "папка приложения");
  inp.title = cur || S.shotsDefault || "";
  inp.classList.toggle("is-default", !cur);
}

function renderHotkey() {
  const inp = $("#shotHotkey");
  if (inp && !S.binding) inp.value = S.settings.screenshot_hotkey || "F12";
}

const VK_NAMES = {
  " ": "SPACE", Escape: "ESC", PrintScreen: "PRINTSCREEN",
  ArrowUp: "UP", ArrowDown: "DOWN", ArrowLeft: "LEFT", ArrowRight: "RIGHT",
  PageUp: "PAGEUP", PageDown: "PAGEDOWN", Insert: "INSERT", Delete: "DELETE",
  Home: "HOME", End: "END", Enter: "ENTER", Tab: "TAB", Backspace: "BACKSPACE",
};

function keyName(e) {
  if (VK_NAMES[e.key]) return VK_NAMES[e.key];
  if (/^F\d{1,2}$/.test(e.key)) return e.key.toUpperCase();
  if (e.key.length === 1) return e.key.toUpperCase();
  return e.key.toUpperCase();
}

async function applyHotkey(spec) {
  try {
    await api("save_settings", { screenshot_hotkey: spec });
    S.settings.screenshot_hotkey = spec;
    toast("Клавиша снимка: " + spec);
  } catch (e) { toast(e.message, "bad"); }
}

document.addEventListener("keydown", async (e) => {
  if (S.binding) {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") { stopBind(); return; }
    if (e.key === "Backspace" && !e.ctrlKey && !e.altKey && !e.shiftKey) {
      stopBind();
      await applyHotkey("F12");
      return;
    }
    if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return;
    const parts = [];
    if (e.ctrlKey) parts.push("Ctrl");
    if (e.altKey) parts.push("Alt");
    if (e.shiftKey) parts.push("Shift");
    parts.push(keyName(e));
    stopBind();
    await applyHotkey(parts.join("+"));
    return;
  }
  if (e.key === "Escape") {
    closeLightbox();
    if (!$("#installModal").classList.contains("hidden")) closeInstall();
    if (!$("#editModal").classList.contains("hidden")) closeEdit();
    return;
  }
  if (e.key === "F12" && !e.ctrlKey && !e.altKey && !e.shiftKey) {
    e.preventDefault();
    const now = Date.now();
    if (now - S.lastShotRefresh > 900) { S.lastShotRefresh = now; takeShot(); }
    return;
  }
  if ((e.key === "s" || e.key === "ы") && e.ctrlKey && e.shiftKey) {
    e.preventDefault();
    takeShot();
  }
}, true);

function openLightbox(url, rel) {
  const lb = $("#lightbox");
  if (!lb) return;
  lb.dataset.rel = rel || "";
  $("#lbImg").src = url;
  lb.classList.remove("hidden");
}

function closeLightbox() {
  const lb = $("#lightbox");
  if (!lb || lb.classList.contains("hidden")) return;
  lb.classList.add("hidden");
  $("#lbImg").src = "";
}

// ------------------------------------------------------------------ издатель

function renderPublisher() {
  const gate = $("#pubGate");
  const body = $("#pubBody");
  if (!gate) return;
  gate.classList.toggle("hidden", S.unlocked);
  body.classList.toggle("hidden", !S.unlocked);
  if (!S.unlocked) return;

  const box = $("#pubGames");
  const games = S.pubGames.slice().sort((a, b) => String(a.title).localeCompare(String(b.title), "ru"));
  if (!games.length) {
    box.innerHTML = '<div class="pub-empty">В библиотеке пока нет игр. Добавь первую — она сразу появится в «Библиотеке».</div>';
    return;
  }
  box.innerHTML = games.map((g) =>
    '<div class="pub-row" data-pub="' + esc(g.id) + '">' +
      '<img class="pub-thumb" src="' + esc(coverSrc(g, false)) + '" alt="" loading="lazy">' +
      '<div class="pub-main"><div class="pub-title">' + esc(g.title) + "</div>" +
        '<div class="pub-sub">' + esc(fmtBytes(g.size)) + " · " + esc((g.url || "").slice(0, 64)) + "</div></div>" +
      '<div class="pub-actions">' +
        '<button class="btn ghost small" data-edit="' + esc(g.id) + '">Изменить</button>' +
        '<button class="btn ghost small danger" data-pubdel="' + esc(g.id) + '">Удалить</button>' +
      "</div></div>").join("");
}

async function loadPublisherGames() {
  try {
    const r = await api("library_list");
    S.pubGames = r.games || [];
    renderPublisher();
  } catch (e) { toast(e.message, "bad"); }
}

async function unlockPublisher() {
  const pass = $("#pubPass").value;
  if (!pass) return;
  try {
    await api("publisher_unlock", pass);
    S.unlocked = true;
    $("#pubPass").value = "";
    $("#pubGateHint").textContent = "";
    renderPublisher();
    await loadPublisherGames();
    toast("Раздел «Издатель» разблокирован");
  } catch (e) {
    $("#pubGateHint").textContent = e.message;
  }
}

async function addGame() {
  const title = $("#pubTitle").value.trim();
  const url = $("#pubUrl").value.trim();
  const cover = $("#pubCover").value.trim();
  const wide = $("#pubCoverWide").value.trim();
  const hint = $("#pubAddHint");
  if (!title) { hint.textContent = "Укажи название игры"; return; }
  if (!url) { hint.textContent = "Укажи ссылку на игру в облаке"; return; }
  hint.textContent = "Проверяю ссылку и обложки…";
  try {
    await api("library_add", title, url, cover, cover, wide, wide);
    hint.textContent = "";
    $("#pubTitle").value = "";
    $("#pubUrl").value = "";
    $("#pubCover").value = "";
    $("#pubCoverWide").value = "";
    toast("Игра добавлена в библиотеку");
    await loadPublisherGames();
    await refreshLibrary();
  } catch (e) {
    hint.textContent = e.message;
  }
}

function openEdit(id) {
  const g = S.pubGames.find((x) => x.id === id) || findGame(id);
  if (!g) return;
  S.editing = id;
  $("#emTitle").value = g.title || "";
  $("#emUrl").value = g.url || "";
  $("#emCover").value = "";
  $("#emCoverWide").value = "";
  $("#emCover").placeholder = "Пусто — оставить текущую";
  $("#emCoverWide").placeholder = "Пусто — оставить текущую";
  $("#emHint").textContent = "";
  $("#editModal").classList.remove("hidden");
}

function closeEdit() {
  $("#editModal").classList.add("hidden");
  S.editing = null;
}

async function saveEdit() {
  if (!S.editing) return;
  const title = $("#emTitle").value.trim();
  const url = $("#emUrl").value.trim();
  const cover = $("#emCover").value.trim();
  const wide = $("#emCoverWide").value.trim();
  if (!title) { $("#emHint").textContent = "Название не может быть пустым"; return; }
  $("#emSave").disabled = true;
  try {
    await api("library_edit", S.editing, title, url, cover, cover, wide, wide);
    closeEdit();
    toast("Изменения сохранены");
    await loadPublisherGames();
    await refreshLibrary();
  } catch (e) {
    $("#emHint").textContent = e.message;
  } finally {
    $("#emSave").disabled = false;
  }
}

async function removeGame(id) {
  const g = S.pubGames.find((x) => x.id === id);
  if (!confirm("Удалить «" + (g ? g.title : id) + "» из библиотеки?")) return;
  try {
    await api("library_remove", id);
    toast("Игра удалена из библиотеки");
    await loadPublisherGames();
    await refreshLibrary();
  } catch (e) { toast(e.message, "bad"); }
}

// ------------------------------------------------------------------ оверлей задачи

function renderOverlay() {
  const ov = $("#overlay");
  const t = S.task;
  const active = !!(t && t.active);
  if (active) {
    S.overlayWasActive = true;
    ov.classList.remove("hidden");
    $("#ovKind").textContent = t.kind || "Установка";
    $("#ovTitle").textContent = t.title || "Игра";
    const pct = Math.max(0, Math.min(1, Number(t.pct) || 0));
    $("#ovBar").style.width = (pct * 100).toFixed(1) + "%";
    $("#ovPct").textContent = Math.round(pct * 100) + "%";
    $("#ovStage").textContent = t.stage_title || "Подготовка";
    $("#ovSpeed").textContent = (fmtSpeed(t.speed) + (t.eta ? " · осталось " + fmtEta(t.eta) : "")).trim();
    $("#ovMsg").textContent = t.message || "";
    $("#ovSpin").className = "spin";
    $("#ovActions").innerHTML = '<button class="btn ghost" id="ovCancel">Отменить</button>';
    $("#ovCancel").onclick = () => api("cancel").catch(() => {});
    return;
  }
  if (!S.overlayWasActive) { ov.classList.add("hidden"); return; }
  // задача завершилась — оставляем карточку с итогом, пока пользователь не закроет
  S.overlayWasActive = false;
  const ok = !!(t && t.ok);
  $("#ovSpin").className = "spin done " + (ok ? "good" : "bad");
  $("#ovBar").style.width = ok ? "100%" : (Number(t && t.pct) ? (Number(t.pct) * 100).toFixed(1) : "0") + "%";
  $("#ovPct").textContent = ok ? "100%" : Math.round((Number(t && t.pct) || 0) * 100) + "%";
  $("#ovStage").textContent = ok ? "Готово" : (t && t.error === "Отменено" ? "Отменено" : "Ошибка");
  $("#ovSpeed").textContent = "";
  $("#ovMsg").textContent = ok ? "Игра установлена и готова к запуску." : ((t && (t.error || t.message)) || "Не удалось завершить установку");
  const gid = (t && t.game_id) || "";
  $("#ovActions").innerHTML =
    (ok ? '<button class="btn primary" id="ovPlay">Запустить игру</button><button class="btn ghost" id="ovFolder">Открыть папку</button>' : "") +
    '<button class="btn ghost" id="ovClose">Закрыть</button>';
  if (ok) {
    $("#ovPlay").onclick = async () => {
      try { await api("play", gid); toast("Игра запускается"); ov.classList.add("hidden"); await refreshLibrary(); }
      catch (e) { toast(e.message, "bad"); }
    };
    $("#ovFolder").onclick = () => api("open_game_folder", gid).catch((e) => toast(e.message, "bad"));
  }
  $("#ovClose").onclick = () => ov.classList.add("hidden");
}

// ------------------------------------------------------------------ общий рендер

function applyBootstrap(b, keepTab) {
  S.games = b.games || [];
  S.downloads = b.downloads || [];
  S.settings = b.settings || {};
  S.task = b.task || null;
  S.unlocked = !!b.publisher_unlocked;
  S.hotkeyStatus = b.hotkey_status || "";
  S.shotsDefault = b.screenshots_default || (b.settings && b.settings.screenshots_default) || "";
  S.activeGame = b.active_game || "";

  applyTheme((b.settings && b.settings.theme) || "default", false);
  $("#brandSub").textContent = "Diman Trans";
  $("#verLine").textContent = "Sanich Drop · v" + ((b.app && b.app.version) || "");
  document.title = "Sanich Drop";

  const alert = $("#alertBar");
  const err = b.catalog && b.catalog.error;
  if (err) { alert.textContent = "Каталог: " + err; alert.classList.remove("hidden"); }
  else alert.classList.add("hidden");

  renderHotkey();
  renderShotDir();
  renderShotStatus();
  renderLibrary();
  renderDownloads();
  renderPublisher();
  renderOverlay();
  if (S.downloads.length) {
    const badge = $("#dlBadge");
    const act = S.downloads.filter((d) => d.status === "downloading").length;
    badge.textContent = act ? act + " идёт" : "";
    badge.classList.toggle("hidden", !act);
  } else {
    $("#dlBadge").classList.add("hidden");
  }
}

async function pollOnce() {
  try {
    const st = await api("get_state");
    S.task = st.task || null;
    S.activeGame = st.active_game || "";
    renderShotStatus();
    renderOverlay();
    renderDownloads();
    if (st.task && !st.task.active && S.downloads.length) {
      // обновим историю и библиотеку один раз после завершения
      const b = await api("bootstrap");
      applyBootstrap(b, true);
    }
  } catch (e) { /* тихо: сервер может быть занят */ }
}

function bindEvents() {
  $$(".nav-btn").forEach((b) => b.addEventListener("click", () => setTab(b.dataset.tab)));
  $$("[data-goto]").forEach((b) => b.addEventListener("click", () => setTab(b.dataset.goto)));
  $$(".theme-opt").forEach((b) => b.addEventListener("click", () => applyTheme(b.dataset.theme, true)));

  $("#refreshBtn").addEventListener("click", async () => {
    try { await api("refresh_catalog"); await refreshLibrary(); toast("Каталог обновлён"); }
    catch (e) { toast(e.message, "bad"); }
  });
  $("#gameGrid").addEventListener("click", (e) => {
    const btn = e.target.closest("[data-act]");
    const card = e.target.closest(".card");
    if (!card) return;
    if (btn) { e.stopPropagation(); cardAction(card.dataset.id, btn.dataset.act); return; }
    const g = findGame(card.dataset.id);
    if (!g) return;
    if (g.installed) cardAction(g.id, "play"); else openInstall(g);
  });

  $("#imClose").addEventListener("click", closeInstall);
  $("#imCancel").addEventListener("click", closeInstall);
  $("#imGo").addEventListener("click", doInstall);
  $("#imBrowse").addEventListener("click", async () => {
    try {
      const r = await api("pick_folder", $("#imTarget").value || "");
      if (r.path) $("#imTarget").value = r.path;
    } catch (e) { toast(e.message, "bad"); }
  });

  $("#shotFolderBtn").addEventListener("click", () => api("screenshot_open_folder").catch((e) => toast(e.message, "bad")));
  $("#shotBindBtn").addEventListener("click", startBind);
  $("#shotDirPick").addEventListener("click", async () => {
    const btn = $("#shotDirPick");
    const old = btn.textContent;
    btn.disabled = true;
    btn.textContent = "Выбираю…";
    try {
      const r = await api("screenshot_pick_folder");
      if (r.path) {
        await api("save_settings", { screenshots_dir: r.path });
        S.settings.screenshots_dir = r.path;
        renderShotDir();
        await loadShots();
        toast("Скриншоты сохраняются в выбранную папку");
      }
    } catch (e) { toast(e.message, "bad"); }
    finally { btn.disabled = false; btn.textContent = old; }
  });
  $("#shotDirReset").addEventListener("click", async () => {
    try {
      await api("save_settings", { screenshots_dir: "" });
      S.settings.screenshots_dir = "";
      renderShotDir();
      await loadShots();
      toast("Скриншоты снова в папке по умолчанию");
    } catch (e) { toast(e.message, "bad"); }
  });
  $("#shotHotkey").addEventListener("click", startBind);

  $("#shotGroups").addEventListener("click", async (e) => {
    const del = e.target.closest("[data-del]");
    if (del) {
      e.stopPropagation();
      if (!confirm("Удалить этот снимок?")) return;
      try { await api("screenshot_delete", del.dataset.del); await loadShots(); toast("Снимок удалён"); }
      catch (err) { toast(err.message, "bad"); }
      return;
    }
    const fig = e.target.closest(".shot");
    if (fig) openLightbox(fig.dataset.url, fig.dataset.shot);
  });

  const lb = $("#lightbox");
  lb.addEventListener("click", async (e) => {
    if (e.target === lb || e.target.id === "lbClose") { closeLightbox(); return; }
    if (e.target.id === "lbOpen") {
      try { await api("open_folder", ""); } catch (err) {}
    }
    if (e.target.id === "lbDel") {
      const rel = lb.dataset.rel;
      if (!rel || !confirm("Удалить этот снимок?")) return;
      try { await api("screenshot_delete", rel); closeLightbox(); await loadShots(); toast("Снимок удалён"); }
      catch (err) { toast(err.message, "bad"); }
    }
  });

  $("#dlClearBtn").addEventListener("click", async () => {
    if (!confirm("Очистить историю загрузок?")) return;
    try { await api("downloads_clear"); S.downloads = []; renderDownloads(); toast("История очищена"); }
    catch (e) { toast(e.message, "bad"); }
  });
  $("#dlList").addEventListener("click", (e) => {
    const p = e.target.closest("[data-dl-play]");
    if (!p) return;
    api("play", p.dataset.dlPlay).then(() => toast("Игра запускается")).catch((err) => toast(err.message, "bad"));
  });

  $("#pubUnlockBtn").addEventListener("click", unlockPublisher);
  $("#pubPass").addEventListener("keydown", (e) => { if (e.key === "Enter") unlockPublisher(); });
  $("#pubLockBtn").addEventListener("click", async () => {
    try { await api("publisher_lock"); } catch (e) {}
    S.unlocked = false;
    renderPublisher();
  });
  $("#pubAddBtn").addEventListener("click", addGame);
  $("#pubCoverBtn").addEventListener("click", async () => {
    try { const r = await api("pick_cover"); if (r.path) $("#pubCover").value = r.path; } catch (e) { toast(e.message, "bad"); }
  });
  $("#pubCoverWideBtn").addEventListener("click", async () => {
    try { const r = await api("pick_cover"); if (r.path) $("#pubCoverWide").value = r.path; } catch (e) { toast(e.message, "bad"); }
  });

  $("#pubGames").addEventListener("click", (e) => {
    const ed = e.target.closest("[data-edit]");
    if (ed) { openEdit(ed.dataset.edit); return; }
    const del = e.target.closest("[data-pubdel]");
    if (del) removeGame(del.dataset.pubdel);
  });

  $("#emClose").addEventListener("click", closeEdit);
  $("#emCancel").addEventListener("click", closeEdit);
  $("#emSave").addEventListener("click", saveEdit);
  $("#emCoverBtn").addEventListener("click", async () => {
    try { const r = await api("pick_cover"); if (r.path) $("#emCover").value = r.path; } catch (e) { toast(e.message, "bad"); }
  });
  $("#emCoverWideBtn").addEventListener("click", async () => {
    try { const r = await api("pick_cover"); if (r.path) $("#emCoverWide").value = r.path; } catch (e) { toast(e.message, "bad"); }
  });
}

async function boot() {
  document.addEventListener("error", (e) => {
    const img = e.target;
    if (img && img.tagName === "IMG" && !img.dataset.fb) {
      img.dataset.fb = "1";
      img.src = placeholder(img.alt || "?");
    }
  }, true);
  bindEvents();
  try {
    const b = await api("bootstrap");
    applyBootstrap(b, false);
  } catch (e) {
    toast("Не удалось связаться с приложением: " + e.message, "bad");
  }
  let saved = "library";
  try { saved = localStorage.getItem("sd.tab") || "library"; } catch (e) {}
  setTab(saved === "publisher" ? "library" : saved);
  if (S.settings.screenshot_hotkey) S.settings.screenshot_hotkey = S.settings.screenshot_hotkey;
  loadShots();
  setInterval(pollOnce, 700);
}

window.addEventListener("scroll", hideHover, true);
window.addEventListener("resize", hideHover);
document.addEventListener("DOMContentLoaded", boot);

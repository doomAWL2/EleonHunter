import "./styles.css";
import { api } from "./bridge.js";
import { icons } from "./icons.js";
import { setupUpdater } from "./updater.js";
import { createSettingsPage } from "./settings.js";
import { TYPES, TYPE_ORDER, typeInfo, hexToRgba, lighten } from "./types.js";

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------
const state = {
  view: "hunter",
  sidebarOpen: true,
  catalog: { eleons: [], source: "", note: "" },
  query: "",
  typeFilters: [],
  rarityFilter: [],
  catchableOnly: false,
  settings: null,
  selectedKeys: [],
  hunt: {
    running: false,
    armed: false,
    target: null,
    targets: [],
    status: "Ready",
    encounters: 0,
    found: false,
    paused: false,
    startedAt: null,
  },
  hunts: [],
  logs: [],
  error: "",
  // Saved routes (routes.json) and the route recorder state.
  routes: { mode: "grass", selected: "", routes: [] },
  recording: { active: false, seconds: 0, steps: 0 },
  pendingRoute: null,
  // True after "New route": the Start/Stop keys record a new route.
  newRoute: false,
  routeNote: "",
  routeNoteBad: false,
};

// How many Eleons can be picked as targets at the same time.
const MAX_TARGETS = 4;

const els = {};
const unlisteners = [];
let fullscreenOn = false;
let settingsPage = null;
let recTimer = null;

// Rarity filter order and colors (the pills on the cards use the same colors).
const RARITIES = [
  { id: "common", label: "Common", color: "#94a3b8" },
  { id: "rare", label: "Rare", color: "#60a5fa" },
  { id: "legendary", label: "Legendary", color: "#fbbf24" },
  { id: "mythical", label: "Mythical", color: "#e879f9" },
  { id: "epic", label: "Epic", color: "#8b5cf6" },
  { id: "limited", label: "Limited", color: "#f43f5e" },
];
const RARITY_RANK = { common: 0, rare: 1, legendary: 2, mythical: 3, epic: 4, limited: 5 };

// Default order of the Hunter list: rarity first (Common, Rare, Legendary,
// Mythical, Epic, Limited), then by name A to Z.
function sortEleons(list) {
  return [...list].sort((a, b) => {
    const ra = RARITY_RANK[String(a.rarity || "").toLowerCase()] ?? 6;
    const rb = RARITY_RANK[String(b.rarity || "").toLowerCase()] ?? 6;
    if (ra !== rb) return ra - rb;
    return a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
  });
}

// Key names shown in the top bar, buttons and notes (from the settings).
function keyNames() {
  const s = state.settings || {};
  return {
    start: (s.startKey && s.startKey.label) || "F6",
    stop: (s.stopKey && s.stopKey.label) || "F7",
  };
}

// True when the Start/Stop keys record and stop a route instead of starting
// and stopping a hunt: no saved route is selected, or "New route" was pressed.
function recordModeNow() {
  return !!state.newRoute || !(state.routes && state.routes.selected);
}

function applyKeybindLabels() {
  const { start, stop } = keyNames();
  const rec = recordModeNow();
  if (els.hintStartKbd) els.hintStartKbd.textContent = start;
  if (els.hintStopKbd) els.hintStopKbd.textContent = stop;
  if (els.playKbd) els.playKbd.textContent = start;
  if (els.stopKbd) els.stopKbd.textContent = stop;
  if (els.hunterSub) {
    els.hunterSub.textContent = rec
      ? `Pick up to ${MAX_TARGETS} Eleons, then press ${start} to record a hunting loop — or click Record.`
      : `Pick up to ${MAX_TARGETS} Eleons, stand in a grass patch, then press ${start} — or click Play.`;
  }
  if (els.panelNote) {
    els.panelNote.textContent = rec
      ? `The game must be in the foreground while recording. ${start} starts recording and ${stop} stops it, from anywhere.`
      : `The game must be in the foreground while hunting. ${start} starts and ${stop} stops from anywhere.`;
  }
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------
function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = text;
  return node;
}

function iconSpan(name, cls = "ico") {
  const span = el("span", cls);
  span.innerHTML = icons[name] || "";
  return span;
}

function errText(err) {
  if (!err) return "Unknown error";
  if (typeof err === "string") return err;
  return err.message || String(err);
}

function hydrateIcons(root = document) {
  root.querySelectorAll("[data-icon]").forEach((node) => {
    const name = node.getAttribute("data-icon");
    if (name && icons[name]) node.innerHTML = icons[name];
  });
}

function entryKey(entry) {
  return String(entry && entry.name ? entry.name : "").trim().toLowerCase();
}

function normalizeEntry(raw) {
  const e = raw && typeof raw === "object" ? raw : {};
  const name = typeof e.name === "string" ? e.name.trim() : "";
  const rawTypes = Array.isArray(e.types) ? e.types : [];
  const types = [...new Set(rawTypes.map((t) => String(t).trim().toLowerCase()).filter((t) => TYPES[t]))];
  let number = null;
  if (typeof e.number === "number" && Number.isFinite(e.number)) number = e.number;
  else if (typeof e.number === "string" && e.number.trim() !== "" && Number.isFinite(Number(e.number))) {
    number = Number(e.number);
  }
  return {
    name,
    number,
    types,
    rarity: typeof e.rarity === "string" ? e.rarity.trim() : "",
    catchable: e.catchable === true,
    location: typeof e.location === "string" ? e.location.trim() : "",
    sprite: typeof e.sprite === "string" ? e.sprite.trim() : "",
    fromWiki: e.fromWiki === true,
  };
}

function normalizeCatalog(raw) {
  const src = raw && typeof raw === "object" ? raw : {};
  const list = Array.isArray(src.eleons) ? src.eleons : [];
  const eleons = list.map(normalizeEntry).filter((e) => e.name);
  return {
    eleons,
    source: typeof src.source === "string" ? src.source : "",
    note: typeof src.note === "string" ? src.note : "",
  };
}

function selectedEntries() {
  return state.selectedKeys
    .map((key) => state.catalog.eleons.find((e) => entryKey(e) === key && e.catchable === true))
    .filter(Boolean);
}

function formatDuration(totalSeconds) {
  const s = Math.max(0, Math.round(Number(totalSeconds) || 0));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const pad = (n) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(sec)}` : `${m}:${pad(sec)}`;
}

function formatRate(seconds, encounters) {
  const minutes = (Number(seconds) || 0) / 60;
  if (minutes < 0.5) return "";
  return `${Math.round(((Number(encounters) || 0) / minutes) * 60)}/h`;
}

// ---------------------------------------------------------------------------
// Toast-free logging
// ---------------------------------------------------------------------------
function addLog(line) {
  const text = String(line ?? "").trimEnd();
  if (!text) return;
  for (const part of text.split(/\r?\n/)) {
    state.logs.push(part);
    if (els.logBox) els.logBox.append(el("div", "log-line", part));
  }
  while (state.logs.length > 200) {
    state.logs.shift();
    if (els.logBox && els.logBox.firstElementChild) els.logBox.firstElementChild.remove();
  }
  if (els.logBox) els.logBox.scrollTop = els.logBox.scrollHeight;
}

// ---------------------------------------------------------------------------
// Chrome (top bar + sidebar)
// ---------------------------------------------------------------------------
function setupChrome() {
  if (api.isTauri) document.documentElement.classList.add("tauri");
  hydrateIcons(document);
  els.brandLogo = document.getElementById("brandLogo");
  if (els.brandLogo) els.brandLogo.innerHTML = icons.logo;

  els.sidebarToggle = document.getElementById("sidebarToggle");
  els.sidebarClose = document.getElementById("sidebarClose");
  els.fullscreenBtn = document.getElementById("fullscreenBtn");
  els.openDataBtn = document.getElementById("openDataBtn");
  els.hintStartKbd = document.getElementById("hintStartKbd");
  els.hintStopKbd = document.getElementById("hintStopKbd");
  els.content = document.getElementById("content");
  els.navItems = [...document.querySelectorAll(".nav-item")];

  // Wiki controls. The live page covers the content area in the app, so its
  // Back, Reload and Open-in-browser buttons sit in the top bar.
  const topbarRight = document.querySelector(".topbar-right");
  if (topbarRight) {
    const tools = el("div", "wiki-tools");
    const toolButton = (icon, label, action) => {
      const b = el("button", "icon-btn small wiki-tool");
      b.type = "button";
      b.innerHTML = icons[icon] || "";
      b.title = label;
      b.setAttribute("aria-label", label);
      b.addEventListener("click", () => {
        Promise.resolve()
          .then(() => api.wikiAction(action))
          .catch((err) => addLog(`Wiki: ${errText(err)}`));
      });
      return b;
    };
    tools.append(
      toolButton("arrowLeft", "Back", "back"),
      toolButton("refresh", "Reload the wiki page", "reload"),
      toolButton("external", "Open the wiki in your browser", "open")
    );
    topbarRight.prepend(tools);
  }

  els.sidebarToggle.addEventListener("click", () => setSidebar(!state.sidebarOpen));
  els.sidebarClose.addEventListener("click", () => setSidebar(false));
  els.fullscreenBtn.addEventListener("click", toggleFullscreen);
  els.openDataBtn.addEventListener("click", () => {
    Promise.resolve()
      .then(() => api.openDataFolder())
      .catch((err) => addLog(`Could not open the data folder: ${errText(err)}`));
  });

  for (const btn of els.navItems) {
    btn.addEventListener("click", () => {
      const next = btn.getAttribute("data-view");
      if (next === "wiki" || next === "hunter" || next === "settings") applyView(next, true);
    });
  }

  window.addEventListener("keydown", (e) => {
    if (e.key === "F11") {
      e.preventDefault();
      toggleFullscreen();
      return;
    }
    // Ctrl+1 / 2 / 3 jump to Hunter, Wiki and Settings. Not while a keybind
    // is being recorded or while the update dialog is open.
    if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey) {
      const target = e.key === "1" ? "hunter" : e.key === "2" ? "wiki" : e.key === "3" ? "settings" : null;
      if (!target) return;
      const modal = document.getElementById("updateModal");
      if ((modal && !modal.hidden) || document.querySelector(".keybind-btn.capturing")) return;
      e.preventDefault();
      applyView(target, true);
    }
  });

  renderFullscreenButton();
}

function renderFullscreenButton() {
  if (!els.fullscreenBtn) return;
  els.fullscreenBtn.innerHTML = fullscreenOn ? icons.compress : icons.expand;
  els.fullscreenBtn.title = fullscreenOn ? "Exit fullscreen (F11)" : "Toggle fullscreen (F11)";
  els.fullscreenBtn.setAttribute("aria-label", fullscreenOn ? "Exit fullscreen" : "Toggle fullscreen");
  els.fullscreenBtn.setAttribute("aria-pressed", fullscreenOn ? "true" : "false");
}

async function toggleFullscreen() {
  try {
    const on = await api.toggleFullscreen();
    fullscreenOn = !!on;
  } catch (err) {
    addLog(`Fullscreen failed: ${errText(err)}`);
  }
  renderFullscreenButton();
}

function setSidebar(open, notify = true) {
  state.sidebarOpen = !!open;
  document.body.classList.toggle("sidebar-closed", !state.sidebarOpen);
  const toggle = els.sidebarToggle;
  if (toggle) {
    toggle.setAttribute("aria-expanded", state.sidebarOpen ? "true" : "false");
    toggle.title = state.sidebarOpen ? "Hide sidebar" : "Show sidebar";
  }
  if (notify) {
    Promise.resolve()
      .then(() => api.setSidebar(state.sidebarOpen))
      .catch(() => {});
  }
}

function renderView() {
  document.body.dataset.view = state.view;
  for (const btn of els.navItems) {
    const active = btn.getAttribute("data-view") === state.view;
    btn.classList.toggle("active", active);
    if (active) btn.setAttribute("aria-current", "page");
    else btn.removeAttribute("aria-current");
  }
}

function applyView(view, notify = true) {
  if (view !== "wiki" && view !== "hunter" && view !== "settings") return;
  if (view !== "settings" && settingsPage) settingsPage.cancel();
  state.view = view;
  renderView();
  // Show the settings file's values every time the Settings page opens, so
  // the page can never show an old value.
  if (view === "settings" && settingsPage) {
    Promise.resolve(settingsPage.load()).catch((err) => addLog(`Could not load settings: ${errText(err)}`));
  }
  if (notify) {
    Promise.resolve()
      .then(() => api.setView(view))
      .catch((err) => addLog(`Could not switch page: ${errText(err)}`));
  }
}

// ---------------------------------------------------------------------------
// Views (built once, then updated)
// ---------------------------------------------------------------------------
function buildViews() {
  buildHunterView();
  buildWikiView();
  settingsPage = createSettingsPage({
    container: els.content,
    onChange: (saved) => {
      state.settings = saved;
      applyKeybindLabels();
    },
  });
}

function buildHunterView() {
  const view = el("div", "hunter-view");

  const head = el("div", "page-head");
  const headSub = el("p", "page-sub", `Pick up to ${MAX_TARGETS} Eleons, stand in a grass patch, then press F6 — or click Play.`);
  head.append(el("h1", "page-title", "Hunter"), headSub);

  const grid = el("div", "hunter-grid");
  const left = el("div", "hunter-left");

  // --- search panel ---
  const searchPanel = el("section", "search-panel");
  const searchWrap = el("div", "search-wrap");
  searchWrap.append(iconSpan("search", "search-ico"));
  const input = el("input", "search-input");
  input.id = "searchInput";
  input.type = "text";
  input.placeholder = "Search Eleons by name…";
  input.autocomplete = "off";
  input.spellcheck = false;
  input.setAttribute("aria-label", "Search Eleons by name");
  const clearBtn = el("button", "icon-btn small clear-btn");
  clearBtn.type = "button";
  clearBtn.title = "Clear search";
  clearBtn.setAttribute("aria-label", "Clear search");
  clearBtn.innerHTML = icons.x;
  clearBtn.hidden = true;
  searchWrap.append(input, clearBtn);
  const chips = el("div", "chips");
  chips.setAttribute("role", "group");
  chips.setAttribute("aria-label", "Filter by type (pick up to 2)");
  const rarityChips = el("div", "chips rarity-chips");
  rarityChips.setAttribute("role", "group");
  rarityChips.setAttribute("aria-label", "Filter by rarity");
  searchPanel.append(searchWrap, chips, rarityChips);

  // --- results ---
  const rHead = el("div", "results-head");
  const rTitle = el("h2", "results-title", "Results");
  const rCount = el("span", "count-pill", "0");
  const rSub = el("p", "sub-note", "");
  rHead.append(rTitle, rCount, rSub);
  const results = el("div", "results");
  left.append(searchPanel, rHead, results);

  // --- control panel ---
  const panel = el("aside", "control-panel");
  panel.setAttribute("aria-label", "Selected Eleon and hunt controls");
  const selectedInfo = el("div", "selected-info");

  const controls = el("div", "controls");
  // Start / Stop keys as buttons. With no saved route selected (or after
  // "New route") they are Record and Stop recording instead of Play and Stop.
  const playBtn = el("button", "btn play");
  playBtn.id = "playBtn";
  playBtn.type = "button";
  const playIcon = el("span", "btn-ico");
  playIcon.innerHTML = icons.play;
  const playText = el("span", "", "Play");
  const playKbd = el("kbd", "", "F6");
  playKbd.id = "playKbd";
  playBtn.append(playIcon, playText, playKbd);
  const stopBtn = el("button", "btn stop");
  stopBtn.id = "stopBtn";
  stopBtn.type = "button";
  const stopIcon = el("span", "btn-ico");
  stopIcon.innerHTML = icons.stop;
  const stopText = el("span", "", "Stop");
  const stopKbd = el("kbd", "", "F7");
  stopKbd.id = "stopKbd";
  stopBtn.append(stopIcon, stopText, stopKbd);
  controls.append(playBtn, stopBtn);

  // --- walking: pace in the grass, or walk a saved route ---
  const routeBox = el("section", "route-box");
  routeBox.setAttribute("aria-label", "Walking and saved routes");
  const routeHead = el("div", "route-head");
  const routeState = el("span", "route-state", "In the grass");
  routeHead.append(el("span", "panel-title", "Saved routes"), routeState);
  const routeSeg = el("div", "segmented route-seg");
  routeSeg.setAttribute("role", "group");
  routeSeg.setAttribute("aria-label", "Walking mode");
  const routeGrassBtn = el("button", "seg active", "In the grass");
  routeGrassBtn.type = "button";
  routeGrassBtn.dataset.setting = "walk:grass";
  const routeSavedBtn = el("button", "seg", "Saved route");
  routeSavedBtn.type = "button";
  routeSavedBtn.dataset.setting = "walk:route";
  routeSeg.append(routeGrassBtn, routeSavedBtn);
  const routeSelectRow = el("div", "route-row");
  const routeSelect = el("select", "route-select");
  routeSelect.id = "routeSelect";
  routeSelect.setAttribute("aria-label", "Saved route");
  // Add a new route: the Start/Stop keys then record and stop a new route.
  const routeNewBtn = el("button", "mini-btn ok route-new", "New route");
  routeNewBtn.type = "button";
  routeNewBtn.id = "newRouteBtn";
  routeNewBtn.title = "Record a new route: the Start key begins and the Stop key ends the recording";
  routeNewBtn.dataset.setting = "routeNew";
  const routeDelete = el("button", "mini-btn", "Delete");
  routeDelete.type = "button";
  routeDelete.title = "Delete the picked route";
  routeDelete.dataset.setting = "routeDelete";
  routeSelectRow.append(routeSelect, routeNewBtn, routeDelete);
  const routeSaveRow = el("div", "route-row");
  routeSaveRow.hidden = true;
  const routeName = el("input", "route-name");
  routeName.type = "text";
  routeName.maxLength = 32;
  routeName.placeholder = "Route name";
  routeName.setAttribute("aria-label", "New route name");
  const saveRouteBtn = el("button", "mini-btn ok", "Save route");
  saveRouteBtn.type = "button";
  saveRouteBtn.dataset.setting = "routeSave";
  const discardRouteBtn = el("button", "mini-btn", "Discard");
  discardRouteBtn.type = "button";
  routeSaveRow.append(routeName, saveRouteBtn, discardRouteBtn);
  const routeHint = el("div", "route-hint");
  routeBox.append(routeHead, routeSeg, routeSelectRow, routeSaveRow, routeHint);

  const errorBox = el("div", "error-box");
  errorBox.hidden = true;
  errorBox.setAttribute("role", "alert");

  const statusRow = el("div", "status-row");
  const statusDot = el("span", "status-dot idle");
  const statusText = el("span", "status-text", "Ready");
  statusRow.append(statusDot, statusText);

  const counter = el("div", "encounter-box");
  const encounterCount = el("span", "encounter-count", "0");
  encounterCount.id = "encounterCount";
  counter.append(encounterCount, el("span", "encounter-label", "encounters"));

  const foundBanner = el("div", "found-banner");
  foundBanner.hidden = true;
  foundBanner.setAttribute("role", "status");
  foundBanner.innerHTML = `${icons.spark}<span>Found! Macro stopped. Go catch it!</span>`;

  const pausedBanner = el("div", "paused-banner");
  pausedBanner.hidden = true;
  pausedBanner.setAttribute("role", "status");
  pausedBanner.textContent = "Paused — check the game screen. Nothing was clicked.";

  const logWrap = el("div", "log-wrap");
  const logHead = el("div", "log-head");
  const saveLogBtn = el("button", "ghost-btn tiny", "Save log");
  saveLogBtn.type = "button";
  saveLogBtn.id = "saveLogBtn";
  saveLogBtn.title = "Write the Activity log to a text file in the app data folder";
  logHead.append(el("div", "log-title", "Activity"), saveLogBtn);
  logWrap.append(logHead);
  const logBox = el("div", "log-box");
  logBox.setAttribute("role", "log");
  logBox.setAttribute("aria-live", "polite");
  logWrap.append(logBox);

  // Past hunts: saved to hunts.json by the app when a hunt ends.
  const histWrap = el("div", "hist-wrap");
  const histHead = el("div", "hist-head");
  const histClear = el("button", "ghost-btn tiny", "Clear");
  histClear.type = "button";
  histClear.title = "Delete all past hunts";
  histClear.hidden = true;
  histHead.append(el("div", "log-title", "Past hunts"), histClear);
  const histList = el("div", "hist-list");
  histWrap.append(histHead, histList);

  const panelNote = el(
    "p",
    "panel-note",
    "The game must be in the foreground while hunting. F6 starts and F7 stops from anywhere."
  );
  panel.append(
    el("div", "panel-title", `Targets (up to ${MAX_TARGETS})`),
    selectedInfo,
    controls,
    routeBox,
    errorBox,
    statusRow,
    counter,
    foundBanner,
    pausedBanner,
    logWrap,
    histWrap,
    panelNote
  );

  grid.append(left, panel);
  view.append(head, grid);
  els.content.append(view);

  Object.assign(els, {
    hunterView: view,
    hunterSub: headSub,
    searchInput: input,
    clearSearch: clearBtn,
    chips,
    rarityChips,
    playKbd: document.getElementById("playKbd"),
    stopKbd: document.getElementById("stopKbd"),
    panelNote,
    resultsTitle: rTitle,
    resultsCount: rCount,
    resultsSub: rSub,
    results,
    controlPanel: panel,
    selectedInfo,
    playBtn,
    playIcon,
    playText,
    stopBtn,
    stopText,
    errorBox,
    statusDot,
    statusText,
    encounterCount,
    foundBanner,
    pausedBanner,
    histClear,
    histList,
    logBox,
    routeBox,
    routeState,
    routeGrassBtn,
    routeSavedBtn,
    routeSeg,
    routeSelect,
    routeNewBtn,
    routeDelete,
    routeSaveRow,
    routeName,
    saveRouteBtn,
    discardRouteBtn,
    routeHint,
  });

  // --- event wiring ---
  input.addEventListener("input", () => {
    state.query = input.value;
    clearBtn.hidden = state.query.length === 0;
    renderResults();
  });
  clearBtn.addEventListener("click", () => {
    state.query = "";
    input.value = "";
    clearBtn.hidden = true;
    renderResults();
    input.focus();
  });
  playBtn.addEventListener("click", () => {
    if (recordModeNow()) startRecordingFromUi();
    else startHuntFromUi();
  });
  histClear.addEventListener("click", () => {
    Promise.resolve()
      .then(() => api.clearHunts())
      .then(() => {
        state.hunts = [];
        renderHistory();
      })
      .catch((err) => addLog(`Could not clear the past hunts: ${errText(err)}`));
  });
  stopBtn.addEventListener("click", () => {
    if (state.recording.active) {
      stopRecordingFromUi();
    } else if (!recordModeNow()) {
      Promise.resolve()
        .then(() => api.stopHunt())
        .catch((err) => addLog(`Could not stop: ${errText(err)}`));
    }
  });

  // --- route recorder and walking mode ---
  routeGrassBtn.addEventListener("click", () => pickRouteMode("grass"));
  routeSavedBtn.addEventListener("click", () => pickRouteMode("route"));
  routeSelect.addEventListener("change", () => pickRouteMode("route", routeSelect.value));
  routeDelete.addEventListener("click", () => {
    const name = state.routes.selected;
    if (!name) return;
    Promise.resolve()
      .then(() => api.deleteRoute(name))
      .then((view) => {
        state.routeNote = `Deleted route “${name}”.`;
        state.routeNoteBad = false;
        onRoutesChanged(view);
      })
      .catch((err) => setRouteNote(errText(err), true));
  });
  routeNewBtn.addEventListener("click", () => {
    const cancel = state.newRoute && !state.recording.active && !state.pendingRoute;
    Promise.resolve()
      .then(() => api.newRoute(!cancel))
      .then(() => {
        state.newRoute = !cancel;
        state.routeNote = "";
        state.routeNoteBad = false;
        applyKeybindLabels();
        renderRoute();
      })
      .catch((err) => setRouteNote(errText(err), true));
  });
  saveRouteBtn.addEventListener("click", () => {
    const name = routeName.value;
    Promise.resolve()
      .then(() => api.saveRecording(name))
      .then((view) => {
        state.pendingRoute = null;
        state.newRoute = false;
        state.routeNote = "";
        state.routeNoteBad = false;
        onRoutesChanged(view);
        applyKeybindLabels();
        addLog(`Saved route “${state.routes.selected}”. Walking is set to Saved route: the hunter repeats it in a loop and walks back to it after ! markers.`);
      })
      .catch((err) => setRouteNote(errText(err), true));
  });
  discardRouteBtn.addEventListener("click", () => {
    stopRecTicker();
    Promise.resolve()
      .then(() => api.cancelRecording())
      .catch(() => {});
    state.pendingRoute = null;
    state.newRoute = false;
    state.recording = { active: false, seconds: 0, steps: 0 };
    state.routeNote = "";
    state.routeNoteBad = false;
    applyKeybindLabels();
    renderRoute();
  });
  routeName.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      saveRouteBtn.click();
    }
  });
  saveLogBtn.addEventListener("click", () => {
    Promise.resolve()
      .then(() => api.saveLog(state.logs.join("\n")))
      .then((path) => addLog(`Log saved to ${path}`))
      .catch((err) => addLog(`Could not save the log: ${errText(err)}`));
  });
}

// ---------------------------------------------------------------------------
// Saved routes and the route recorder
// ---------------------------------------------------------------------------
function setRouteNote(text, bad) {
  state.routeNote = text || "";
  state.routeNoteBad = !!bad;
  renderRoute();
}

function onRoutesChanged(payload) {
  if (!payload || typeof payload !== "object") return;
  state.routes = {
    mode: payload.mode === "route" ? "route" : "grass",
    selected: String(payload.selected || ""),
    routes: Array.isArray(payload.routes) ? payload.routes : [],
  };
  // A saved route picked or removed can switch the Start/Stop keys between
  // Record/Stop recording and Play/Stop hunting.
  applyKeybindLabels();
  renderRoute();
}

async function pickRouteMode(mode, name) {
  if (state.recording.active || state.pendingRoute) return;
  const selected = name !== undefined ? name : state.routes.selected;
  try {
    const view = await api.selectRoute(mode, selected || "");
    state.newRoute = false;
    state.routeNote = "";
    state.routeNoteBad = false;
    onRoutesChanged(view);
  } catch (err) {
    setRouteNote(errText(err), true);
  }
}

function stopRecTicker() {
  if (recTimer) {
    clearInterval(recTimer);
    recTimer = null;
  }
}

function startRecTicker() {
  stopRecTicker();
  recTimer = setInterval(() => {
    Promise.resolve()
      .then(() => api.getRecording())
      .then((st) => {
        if (!state.recording.active) return;
        if (st && st.recording) {
          state.recording = { active: true, seconds: Number(st.seconds) || 0, steps: Number(st.steps) || 0 };
        } else {
          state.recording = { active: false, seconds: 0, steps: 0 };
          stopRecTicker();
        }
        renderRoute();
      })
      .catch(() => {});
  }, 250);
}

// Start recording a route from the Record button (the same as the Start key).
function startRecordingFromUi() {
  Promise.resolve()
    .then(() => api.startRecording())
    .then(() => {
      if (state.recording.active) return;
      state.recording = { active: true, seconds: 0, steps: 0 };
      state.pendingRoute = null;
      state.routeNote = "";
      state.routeNoteBad = false;
      renderRoute();
      startRecTicker();
    })
    .catch((err) => setRouteNote(errText(err), true));
}

// Stop recording from the Stop recording button (the same as the Stop key).
function stopRecordingFromUi() {
  stopRecTicker();
  Promise.resolve()
    .then(() => api.stopRecording())
    .then((info) => onRoutePending(info))
    .catch((err) => {
      state.recording = { active: false, seconds: 0, steps: 0 };
      state.pendingRoute = null;
      setRouteNote(errText(err), true);
    });
}

// The backend started or stopped the recorder (for example from the Start or
// Stop key in Roblox).
function onRecordingChanged(st) {
  if (!st || typeof st !== "object") return;
  if (st.recording) {
    if (!state.recording.active) {
      state.recording = { active: true, seconds: Number(st.seconds) || 0, steps: Number(st.steps) || 0 };
      state.pendingRoute = null;
      state.routeNote = "";
      state.routeNoteBad = false;
      startRecTicker();
      renderRoute();
    }
  } else if (state.recording.active) {
    stopRecTicker();
    state.recording = { active: false, seconds: 0, steps: 0 };
    renderRoute();
  }
}

// A recording was stopped and waits for a name (pressed Stop key in Roblox).
function onRoutePending(info) {
  stopRecTicker();
  state.recording = { active: false, seconds: 0, steps: 0 };
  state.pendingRoute = {
    seconds: Number(info && info.seconds) || 0,
    steps: Number(info && info.steps) || 0,
  };
  const next = (state.routes.routes || []).length + 1;
  if (els.routeName) els.routeName.value = `Route ${next}`;
  state.routeNote = "";
  state.routeNoteBad = false;
  applyKeybindLabels();
  renderRoute();
  if (els.routeName && typeof els.routeName.focus === "function") els.routeName.focus();
  if (els.routeName && typeof els.routeName.select === "function") els.routeName.select();
}

function renderRoute() {
  if (!els.routeBox) return;
  const r = state.routes || { mode: "grass", selected: "", routes: [] };
  const routes = Array.isArray(r.routes) ? r.routes : [];
  const mode = r.mode === "route" && routes.length ? "route" : "grass";
  const recording = !!state.recording.active;
  const pending = !!state.pendingRoute;
  // "New route" armed: the big buttons stay Record / Stop recording through
  // the pending name and save step. `arming` is the moment before recording.
  const newRoute = !!state.newRoute;
  const arming = newRoute && !recording && !pending;
  // Record/Stop recording instead of Play/Stop when no saved route is
  // selected, or while a new route is being added.
  const rec = recording || newRoute || !r.selected;
  const running = !!state.hunt.running;
  const busy = recording || pending || arming;
  const { start, stop } = keyNames();

  if (els.playText && els.stopText) {
    els.playText.textContent = rec ? "Record" : "Play";
    els.playIcon.innerHTML = rec ? icons.record : icons.play;
    els.stopText.textContent = rec ? "Stop recording" : "Stop";
    els.playBtn.parentElement.classList.toggle("record-mode", rec);
    els.playBtn.classList.toggle("record", rec);
    els.playBtn.disabled = recording || pending || running || (!rec && !selectedEntries().length);
    els.stopBtn.disabled = rec ? !recording : !running;
  }

  els.routeGrassBtn.className = `seg${mode === "grass" ? " active" : ""}`;
  els.routeGrassBtn.setAttribute("aria-pressed", mode === "grass" ? "true" : "false");
  els.routeSavedBtn.className = `seg${mode === "route" ? " active" : ""}`;
  els.routeSavedBtn.setAttribute("aria-pressed", mode === "route" ? "true" : "false");
  els.routeState.title = recording
    ? "Recording…"
    : pending
      ? "New route recorded"
      : arming
        ? "New route"
        : r.selected
          ? `Saved route: ${r.selected}`
          : "No saved route yet";
  els.routeState.textContent = recording
    ? "Recording…"
    : pending
      ? "New route recorded"
      : arming
        ? "New route"
        : r.selected
          ? `Saved route: ${r.selected}`
          : "No saved route yet";

  els.routeSelect.replaceChildren();
  if (!routes.length) {
    const option = el("option", "", "No saved routes yet");
    option.value = "";
    els.routeSelect.append(option);
  } else {
    for (const route of routes) {
      const option = el("option", "", `${route.name} · ${(Number(route.seconds) || 0).toFixed(1)} s`);
      option.value = route.name;
      if (route.name === r.selected) option.selected = true;
      els.routeSelect.append(option);
    }
  }
  els.routeSelect.disabled = busy || !routes.length;
  els.routeDelete.hidden = !routes.length;
  els.routeDelete.disabled = busy;
  els.routeNewBtn.textContent = arming ? "Cancel new route" : "New route";
  els.routeNewBtn.disabled = recording || pending || running;
  els.routeNewBtn.classList.toggle("cancel", arming);
  els.routeGrassBtn.disabled = busy;
  els.routeSavedBtn.disabled = busy || !routes.length;
  els.routeSeg.classList.toggle("disabled", busy);
  els.routeSaveRow.hidden = !pending;

  let hint = "";
  if (recording) {
    hint = `Recording… ${(Number(state.recording.seconds) || 0).toFixed(1)} s, ${Number(state.recording.steps) || 0} steps. Walk in Roblox now; hold the right mouse button to turn the camera. Press ${stop} to stop.`;
  } else if (pending) {
    hint = `Recorded ${(Number(state.pendingRoute.seconds) || 0).toFixed(1)} s (${Number(state.pendingRoute.steps) || 0} steps). Give it a name and press Save route.`;
  } else if (state.routeNote) {
    hint = state.routeNote;
  } else if (arming) {
    hint = `New route: press ${start} (Record) in Roblox to start recording, walk a loop around your hunting spot, then press ${stop} to stop and save it. Hold the right mouse button to turn the camera.`;
  } else if (!routes.length) {
    hint = `No saved route yet: ${start} records a route and ${stop} stops it. Walk a loop in Roblox while recording (a circle around your hunting spot), then save it. The hunter repeats the loop and walks to ! markers.`;
  } else if (mode === "route") {
    hint = `The hunter repeats “${r.selected}” in a loop. When it sees a ! or clock marker it walks to it, then walks the same way back to the route and continues the loop.`;
  } else {
    hint = "In the grass: short grass steps with a walk back to the spot every few seconds. Press New route to record walking to another spot.";
  }
  els.routeHint.textContent = hint;
  els.routeHint.classList.toggle("error", !!state.routeNoteBad);
}

async function loadRoutes() {
  try {
    const view = await api.getRoutes();
    onRoutesChanged(view);
  } catch (err) {
    /* older backend without saved routes */
  }
}

function buildWikiView() {
  const view = el("div", "wiki-view");
  const card = el("div", "wiki-fallback");
  card.append(el("div", "wiki-kicker", "Live website"));
  card.append(el("h1", "wiki-title", "Eleons Wiki"));
  card.append(
    el(
      "p",
      "wiki-text",
      "In the app, this page shows eleonadventure.com live in this window. On any Eleon you can find in the wild, a Hunt button appears and brings you back here with that Eleon selected."
    )
  );
  const actions = el("div", "wiki-actions");
  const openBtn = el("button", "btn open");
  openBtn.type = "button";
  openBtn.innerHTML = `${icons.external}<span>Open eleonadventure.com</span>`;
  openBtn.addEventListener("click", () => {
    Promise.resolve()
      .then(() => api.openExternal("https://eleonadventure.com/"))
      .catch((err) => addLog(`Could not open the website: ${errText(err)}`));
  });
  actions.append(openBtn);
  card.append(actions);
  card.append(
    el(
      "p",
      "wiki-note",
      "This preview runs in a normal browser tab, so the site cannot be embedded here (it sends X-Frame-Options: SAMEORIGIN). The desktop app loads it in its own webview."
    )
  );
  view.append(card);
  els.content.append(view);
  els.wikiView = view;
}

// ---------------------------------------------------------------------------
// Rendering: type and rarity chips
// ---------------------------------------------------------------------------
function addChip(box, { label, color, icon, count, active, dim, title, onClick }) {
  const chip = el("button", "chip" + (active ? " active" : "") + (dim ? " no-data" : ""));
  chip.type = "button";
  chip.style.setProperty("--chip", color);
  chip.style.setProperty("--chip-bg", hexToRgba(color, active ? 0.34 : 0.13));
  chip.style.setProperty("--chip-border", hexToRgba(color, active ? 0.95 : 0.42));
  chip.style.setProperty("--chip-glow", hexToRgba(color, 0.45));
  chip.style.setProperty("--chip-text", active ? "#ffffff" : lighten(color, 0.42));
  if (icon) {
    const ic = el("span", "chip-ico");
    ic.innerHTML = icon;
    chip.append(ic);
  }
  chip.append(el("span", "chip-label", label));
  if (count !== undefined && count !== null) chip.append(el("span", "chip-count", String(count)));
  chip.setAttribute("aria-pressed", active ? "true" : "false");
  if (title) chip.title = title;
  chip.addEventListener("click", onClick);
  box.append(chip);
}

function refreshFilters() {
  renderFilterChips();
  renderResults();
}

function renderTypeChips() {
  renderFilterChips();
}

function renderFilterChips() {
  // --- type row ---
  const box = els.chips;
  box.replaceChildren();
  const counts = new Map();
  for (const entry of state.catalog.eleons) {
    for (const t of entry.types) counts.set(t, (counts.get(t) || 0) + 1);
  }

  addChip(box, {
    label: "All",
    color: "#94a3b8",
    icon: icons.list,
    count: state.catalog.eleons.length,
    active: !state.typeFilters.length && !state.rarityFilter.length && !state.catchableOnly,
    title: "Clear every filter and show all Eleons",
    onClick: clearFilters,
  });

  // Every type is shown, like on the wiki, so the row doubles as a legend.
  // Types with no entries in the catalog are dimmed.
  for (const id of TYPE_ORDER) {
    const count = counts.get(id) || 0;
    const t = typeInfo(id);
    const active = state.typeFilters.includes(id);
    addChip(box, {
      label: t.label,
      color: t.color,
      icon: t.icon,
      count,
      dim: count === 0,
      active,
      title: count
        ? `${active ? "Remove" : "Add"} ${t.label} (you can pick 2 types at a time)`
        : `No ${t.label} Eleons in your data file yet`,
      onClick: () => {
        const i = state.typeFilters.indexOf(id);
        if (i >= 0) {
          state.typeFilters.splice(i, 1);
        } else {
          if (state.typeFilters.length >= 2) state.typeFilters.shift();
          state.typeFilters.push(id);
        }
        refreshFilters();
      },
    });
  }

  addChip(box, {
    label: "Catchable only",
    color: "#22c55e",
    icon: icons.check,
    active: state.catchableOnly,
    title: "Hide Eleons you cannot catch",
    onClick: () => {
      state.catchableOnly = !state.catchableOnly;
      refreshFilters();
    },
  });

  // --- rarity row ---
  const rbox = els.rarityChips;
  if (!rbox) return;
  rbox.replaceChildren();
  const rcounts = new Map();
  for (const entry of state.catalog.eleons) {
    const r = String(entry.rarity || "").toLowerCase();
    rcounts.set(r, (rcounts.get(r) || 0) + 1);
  }
  const allOn = RARITIES.every((r) => state.rarityFilter.includes(r.id));

  addChip(rbox, {
    label: "All rarities",
    color: "#a78bfa",
    icon: icons.list,
    count: state.catalog.eleons.length,
    active: allOn,
    title: allOn ? "Unclick: turn every rarity off" : "Click: turn every rarity on",
    onClick: () => {
      state.rarityFilter = allOn ? [] : RARITIES.map((r) => r.id);
      refreshFilters();
    },
  });

  for (const r of RARITIES) {
    const count = rcounts.get(r.id) || 0;
    const active = state.rarityFilter.includes(r.id);
    addChip(rbox, {
      label: r.label,
      color: r.color,
      count,
      dim: count === 0,
      active,
      title: active ? `Hide ${r.label} Eleons` : `Show ${r.label} Eleons`,
      onClick: () => {
        const i = state.rarityFilter.indexOf(r.id);
        if (i >= 0) state.rarityFilter.splice(i, 1);
        else state.rarityFilter.push(r.id);
        refreshFilters();
      },
    });
  }
}

// ---------------------------------------------------------------------------
// Rendering: result cards
// ---------------------------------------------------------------------------
function rarityPill(rarity) {
  const r = String(rarity || "").toLowerCase();
  const kind = /limited/.test(r)
    ? "limited"
    : /epic/.test(r)
      ? "epic"
      : /mythic/.test(r)
        ? "mythical"
        : /legend/.test(r)
          ? "legendary"
          : /starter/.test(r)
            ? "starter"
            : /rare/.test(r)
              ? "rare"
              : /common/.test(r)
                ? "common"
                : "neutral";
  return el("span", `rarity-pill ${kind}`, rarity);
}

function typeBadge(id) {
  const t = typeInfo(id);
  const b = el("span", "type-badge");
  b.style.setProperty("--tb", t.color);
  b.style.setProperty("--tb-bg", hexToRgba(t.color, 0.14));
  b.style.setProperty("--tb-border", hexToRgba(t.color, 0.42));
  b.style.setProperty("--tb-text", lighten(t.color, 0.4));
  const ic = el("span", "type-ico");
  ic.innerHTML = t.icon;
  b.append(ic, el("span", "type-label", t.label));
  return b;
}

function initialTile(entry, size) {
  const first = String(entry.name || "?").trim().charAt(0).toUpperCase() || "?";
  const info = typeInfo(entry.types[0]);
  const color = entry.types.length ? info.color : "#7c6cf0";
  const tile = el("span", "sprite-initial", first);
  tile.style.color = lighten(color, 0.35);
  tile.style.fontSize = `${Math.round(size * 0.4)}px`;
  return tile;
}

function buildSprite(entry, size) {
  const wrap = el("div", "sprite" + (size >= 88 ? " big" : ""));
  wrap.style.width = `${size}px`;
  wrap.style.height = `${size}px`;
  if (entry.sprite) {
    const img = el("img");
    img.src = entry.sprite;
    img.alt = `${entry.name} sprite`;
    img.draggable = false;
    img.addEventListener(
      "error",
      () => {
        wrap.replaceChildren(initialTile(entry, size));
      },
      { once: true }
    );
    wrap.append(img);
  } else {
    wrap.append(initialTile(entry, size));
  }
  return wrap;
}

function buildCard(entry) {
  const key = entryKey(entry);
  const selected = state.selectedKeys.includes(key);
  const catchable = entry.catchable === true;

  const card = el(
    catchable ? "button" : "div",
    "card" + (catchable ? "" : " not-catchable") + (selected ? " selected" : "")
  );
  if (catchable) {
    card.type = "button";
    card.setAttribute("aria-pressed", selected ? "true" : "false");
    card.addEventListener("click", () => toggleEntry(entry));
  } else {
    card.setAttribute("aria-disabled", "true");
    card.title = "This Eleon cannot be caught in the wild";
  }

  card.append(buildSprite(entry, 64));

  const body = el("div", "card-body");
  const top = el("div", "card-top");
  top.append(el("span", "card-name", entry.name));
  if (entry.number !== null) top.append(el("span", "card-num", `#${entry.number}`));
  if (entry.rarity) top.append(rarityPill(entry.rarity));
  body.append(top);

  if (entry.types.length) {
    const tw = el("div", "card-types");
    for (const t of entry.types) tw.append(typeBadge(t));
    body.append(tw);
  }

  const status = el("div", "card-status " + (catchable ? "ok" : "no"));
  status.append(el("span", "dot"));
  status.append(el("span", "status-label", catchable ? "Catchable" : "Not catchable"));
  if (!catchable) status.append(iconSpan("lock", "lock-ico"));
  body.append(status);

  if (catchable && entry.location) {
    const loc = el("div", "card-loc", entry.location);
    loc.title = entry.location;
    body.append(loc);
  }

  card.append(body);

  if (selected) {
    const badge = el("span", "check-badge");
    badge.innerHTML = icons.check;
    card.append(badge);
  }
  return card;
}

function clearFilters() {
  state.query = "";
  state.typeFilters = [];
  state.rarityFilter = [];
  state.catchableOnly = false;
  if (els.searchInput) els.searchInput.value = "";
  if (els.clearSearch) els.clearSearch.hidden = true;
  refreshFilters();
}

function renderResults() {
  const grid = els.results;
  if (!grid) return;
  grid.replaceChildren();

  const q = state.query.trim().toLowerCase();
  const types = state.typeFilters;
  const rarities = state.rarityFilter;
  const filtering = !!q || types.length > 0 || rarities.length > 0 || state.catchableOnly;

  let list = state.catalog.eleons;
  if (types.length) list = list.filter((e) => types.some((t) => e.types.includes(t)));
  if (rarities.length) list = list.filter((e) => rarities.includes(String(e.rarity || "").toLowerCase()));
  if (state.catchableOnly) list = list.filter((e) => e.catchable === true);
  if (q) list = list.filter((e) => e.name.toLowerCase().includes(q));
  const shown = sortEleons(list);

  els.resultsTitle.textContent = filtering ? "Results" : "All Eleons";
  const notes = [];
  if (types.length) {
    notes.push(`Type: ${types.map((t) => typeInfo(t).label).join(" or ")}`);
  }
  if (rarities.length) {
    notes.push(`Rarity: ${RARITIES.filter((r) => rarities.includes(r.id)).map((r) => r.label).join(", ")}`);
  }
  notes.push("Sorted by rarity, then by name A to Z.");
  els.resultsSub.textContent = notes.join(" · ");
  els.resultsSub.hidden = false;
  els.resultsCount.textContent = String(shown.length);

  if (!shown.length) {
    const empty = el("div", "empty");
    empty.append(el("div", "empty-title", "No Eleons match these filters."));
    const btn = el("button", "ghost-btn");
    btn.type = "button";
    btn.textContent = "Clear filters";
    btn.addEventListener("click", clearFilters);
    empty.append(btn);
    grid.append(empty);
    return;
  }

  for (const entry of shown) grid.append(buildCard(entry));
}

// ---------------------------------------------------------------------------
// Rendering: selected panel + controls
// ---------------------------------------------------------------------------
function renderSelected() {
  const box = els.selectedInfo;
  if (!box) return;
  box.replaceChildren();
  const entries = selectedEntries();
  if (!entries.length) {
    box.append(
      el(
        "div",
        "sel-empty",
        `No Eleon selected — pick up to ${MAX_TARGETS} catchable ones from the list. Click a selected card again to remove it.`
      )
    );
    return;
  }

  const list = el("div", "sel-list");
  for (const entry of entries) {
    const item = el("div", "sel-item");
    item.append(buildSprite(entry, 56));

    const meta = el("div", "sel-meta");
    const top = el("div", "sel-item-top");
    const name = el("span", "sel-name", entry.name);
    name.title = entry.name;
    top.append(name);
    if (entry.number !== null) top.append(el("span", "card-num", `#${entry.number}`));
    if (entry.rarity) top.append(rarityPill(entry.rarity));
    meta.append(top);

    if (entry.types.length) {
      const tw = el("div", "card-types");
      for (const t of entry.types) tw.append(typeBadge(t));
      meta.append(tw);
    }
    if (entry.location) {
      const loc = el("div", "sel-loc-text", entry.location);
      loc.title = entry.location;
      meta.append(loc);
    }
    if (entry.fromWiki) meta.append(el("div", "from-wiki", "From the Wiki page"));
    item.append(meta);

    const remove = el("button", "sel-remove");
    remove.type = "button";
    remove.title = `Remove ${entry.name}`;
    remove.setAttribute("aria-label", `Remove ${entry.name} from the targets`);
    remove.innerHTML = icons.x;
    remove.addEventListener("click", () => toggleEntry(entry));
    item.append(remove);
    list.append(item);
  }
  box.append(list);
  if (entries.length > 1) {
    box.append(el("div", "sel-hint", `${entries.length} of ${MAX_TARGETS} targets. The hunt stops for any of them.`));
  }
}

function renderControls() {
  if (!els.playBtn) return;
  const s = state.hunt || {};
  const entries = selectedEntries();
  els.playBtn.disabled = !entries.length || !!s.running;
  els.stopBtn.disabled = !s.running;

  els.encounterCount.textContent = String(Number.isFinite(s.encounters) ? s.encounters : 0);
  els.statusText.textContent = s.status || (s.running ? "Hunting..." : "Ready");

  let dot = "idle";
  if (s.found) dot = "found";
  else if (s.paused && !s.running) dot = "paused";
  else if (s.running) dot = "hunting";
  else if (s.status && /couldn|never|fail|error|could not|problem|pick|not sure/i.test(s.status)) dot = "error";
  els.statusDot.className = `status-dot ${dot}`;
  els.statusText.className = `status-text ${dot}`;

  els.foundBanner.hidden = !s.found;
  if (els.pausedBanner) els.pausedBanner.hidden = !(s.paused && !s.running);
  els.errorBox.hidden = !state.error;
  els.errorBox.textContent = state.error || "";
  renderRoute();
}

// ---------------------------------------------------------------------------
// Past hunts
// ---------------------------------------------------------------------------
function renderHistory() {
  const list = els.histList;
  if (!list) return;
  list.replaceChildren();
  const hunts = Array.isArray(state.hunts) ? state.hunts : [];
  if (els.histClear) els.histClear.hidden = hunts.length === 0;
  if (!hunts.length) {
    list.append(el("div", "hist-empty", "No past hunts yet. Each hunt is saved here with its time and encounters."));
    return;
  }
  for (const h of hunts.slice(0, 20)) {
    const row = el("div", "hist-row");
    const top = el("div", "hist-top");
    const names = Array.isArray(h.targets) && h.targets.length ? h.targets.join(", ") : "—";
    const namesEl = el("span", "hist-names", names);
    namesEl.title = names;
    top.append(namesEl);
    const kind = h.found ? "found" : h.paused ? "paused" : "stopped";
    const tag = h.found ? `Found ${h.foundName || ""}`.trim() : h.paused ? "Paused" : "Stopped";
    top.append(el("span", `hist-tag ${kind}`, tag));
    row.append(top);

    const parts = [];
    if (h.startedAt) {
      const d = new Date(Number(h.startedAt));
      if (!Number.isNaN(d.getTime())) {
        parts.push(d.toLocaleDateString(undefined, { month: "short", day: "numeric" }) + " " + d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" }));
      }
    }
    parts.push(formatDuration(h.seconds));
    parts.push(`${Number(h.encounters) || 0} enc`);
    const rate = formatRate(h.seconds, h.encounters);
    if (rate) parts.push(rate);
    row.append(el("div", "hist-meta", parts.join(" · ")));
    if (h.paused && h.reason) {
      const why = el("div", "hist-why", h.reason);
      why.title = h.reason;
      row.append(why);
    }
    list.append(row);
  }
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------
function afterSelectionChange() {
  renderResults();
  renderSelected();
  renderControls();
  const names = selectedEntries().map((e) => e.name);
  Promise.resolve()
    .then(() => api.setHuntingReady(names))
    .catch((err) => addLog(`Could not set the targets: ${errText(err)}`));
}

// Click on a card: add it to the targets, or take it out again.
function toggleEntry(entry) {
  if (!entry || entry.catchable !== true) return;
  const key = entryKey(entry);
  const i = state.selectedKeys.indexOf(key);
  if (i >= 0) {
    state.selectedKeys.splice(i, 1);
  } else {
    if (state.selectedKeys.length >= MAX_TARGETS) {
      addLog(`You can pick up to ${MAX_TARGETS} targets at a time. Remove one first (press × in the Targets list).`);
      return;
    }
    state.selectedKeys.push(key);
  }
  state.error = "";
  afterSelectionChange();
}

// Replace the selection with exactly these entries (used by the Wiki button).
function setSelection(entries) {
  state.selectedKeys = (entries || []).filter((e) => e && e.catchable === true).map(entryKey);
  state.error = "";
  afterSelectionChange();
}

async function startHuntFromUi() {
  const entries = selectedEntries();
  if (!entries.length) {
    state.error = "Pick a catchable Eleon first.";
    renderControls();
    return;
  }
  if (state.hunt.running) return;
  state.error = "";
  renderControls();
  const names = entries.map((e) => e.name);
  try {
    await api.startHunt(names);
    state.hunt = {
      ...state.hunt,
      running: true,
      armed: true,
      found: false,
      paused: false,
      target: names[0],
      targets: names,
      status: "Hunting...",
      encounters: 0,
      startedAt: Date.now(),
    };
    renderControls();
  } catch (err) {
    state.error = `Could not start: ${errText(err)}`;
    addLog(state.error);
    renderControls();
  }
}

// ---------------------------------------------------------------------------
// Backend events
// ---------------------------------------------------------------------------
function onHuntState(payload) {
  if (!payload || typeof payload !== "object") return;
  state.hunt = { ...state.hunt, ...payload };
  // The backend owns which page is shown (tray menu, Wiki button, start
  // page). Keep the sidebar in step with it.
  const backendView = payload.view;
  if ((backendView === "wiki" || backendView === "hunter" || backendView === "settings") && backendView !== state.view) {
    applyView(backendView, false);
  }
  renderControls();
}

function onHuntLog(payload) {
  const line = payload && typeof payload === "object" ? payload.line : payload;
  if (line !== undefined && line !== null) addLog(line);
}

function onHuntRequest(payload) {
  if (!payload || typeof payload !== "object" || !payload.name) return;
  const incoming = normalizeEntry({ ...payload, catchable: true, fromWiki: true });
  if (!incoming.name) return;

  const key = entryKey(incoming);
  let entry = state.catalog.eleons.find((e) => entryKey(e) === key);
  if (entry) {
    entry.catchable = true;
    entry.fromWiki = true;
    if (!entry.types.length && incoming.types.length) entry.types = incoming.types;
    if (!entry.rarity && incoming.rarity) entry.rarity = incoming.rarity;
    if (!entry.location && incoming.location) entry.location = incoming.location;
    if (!entry.sprite && incoming.sprite) entry.sprite = incoming.sprite;
  } else {
    entry = incoming;
    state.catalog.eleons.push(entry);
  }

  // Clear the search and filters so the selected Eleon is visible.
  state.query = "";
  state.typeFilters = [];
  state.rarityFilter = [];
  state.catchableOnly = false;
  if (els.searchInput) els.searchInput.value = "";
  if (els.clearSearch) els.clearSearch.hidden = true;

  renderTypeChips();
  setSelection([entry]);
  applyView("hunter", false);
  addLog(`Wiki sent ${entry.name} to the Hunter.`);
  addLog(`Ready to hunt ${entry.name}. Stand in the grass, then press ${keyNames().start}.`);

  requestAnimationFrame(() => {
    const card = els.results ? els.results.querySelector(".card.selected") : null;
    if (card && typeof card.scrollIntoView === "function") {
      card.scrollIntoView({ block: "nearest", behavior: "smooth" });
    }
    if (els.controlPanel && typeof els.controlPanel.scrollIntoView === "function") {
      // On narrow layouts the panel sits below the results; bring it into view there.
      const narrow = typeof window.matchMedia === "function" && window.matchMedia("(max-width: 1079px)").matches;
      if (narrow) {
        els.controlPanel.scrollIntoView({ block: "nearest", behavior: "smooth" });
      }
    }
  });
}

async function subscribe(event, handler) {
  try {
    const un = await api.listen(event, handler);
    if (typeof un === "function") unlisteners.push(un);
  } catch (err) {
    console.warn(`Could not listen for "${event}":`, err);
  }
}

// ---------------------------------------------------------------------------
// Boot
// ---------------------------------------------------------------------------
async function init() {
  setupChrome();
  // Show the real app version (from the Rust side) next to the logo.
  Promise.resolve()
    .then(() => api.getVersion())
    .then((v) => {
      const badge = document.getElementById("brandVer");
      if (badge && typeof v === "string" && v) badge.textContent = `v${v}`;
    })
    .catch(() => {});
  buildViews();
  renderView();
  setSidebar(true, false);
  renderSelected();
  renderControls();
  addLog("Ready.");

  // Tell the backend the initial layout (also moves the Wiki webview into place).
  Promise.resolve()
    .then(() => api.setSidebar(true))
    .catch(() => {});

  // Settings first: key names, tray options and the start page.
  try {
    await settingsPage.load();
  } catch (err) {
    addLog(`Could not load settings: ${errText(err)}`);
  }
  // Put the settings file path in the Activity log so a save problem is easy
  // to see and report.
  try {
    const info = await api.getSettingsInfo();
    if (info && info.problem) addLog(`Settings: ${info.problem}`);
    else if (info && info.path) addLog(`Settings file: ${info.path}`);
  } catch (err) {
    /* older backend without getSettingsInfo */
  }
  applyKeybindLabels();
  try {
    const s = settingsPage.get();
    addLog(
      `Settings: start on ${s.startPage === "wiki" ? "Wiki" : "Hunter"}, close to tray ${s.closeToTray ? "on" : "off"}, minimize to tray ${s.minimizeToTray ? "on" : "off"}.`
    );
  } catch (err) {
    /* only a log line */
  }

  // Subscribe before reading state so no event is missed.
  await subscribe("hunt-state", onHuntState);
  await subscribe("hunt-log", onHuntLog);
  await subscribe("hunt-request", onHuntRequest);
  await subscribe("hunts-changed", (payload) => {
    state.hunts = Array.isArray(payload) ? payload : [];
    renderHistory();
  });
  await subscribe("settings-changed", (payload) => {
    if (settingsPage) settingsPage.onExternalChange(payload);
  });
  await subscribe("routes-changed", onRoutesChanged);
  await subscribe("recording-changed", onRecordingChanged);
  await subscribe("route-pending", onRoutePending);
  await loadRoutes();
  await subscribe("view-changed", (payload) => {
    const v = payload && typeof payload === "object" ? payload.view : payload;
    if (v === "wiki" || v === "hunter" || v === "settings") applyView(v, false);
  });

  // Built-in updater: update button + progress dialog (checks quietly on start
  // when the setting for it is on).
  try {
    await setupUpdater({ subscribe, autoCheck: !state.settings || state.settings.checkUpdates !== false });
  } catch (err) {
    console.warn("Updater UI failed to start:", err);
  }

  try {
    state.catalog = normalizeCatalog(await api.getCatalog());
  } catch (err) {
    addLog(`Could not load the Eleon catalog: ${errText(err)}`);
  }

  let initial = null;
  try {
    initial = await api.getState();
    if (initial && typeof initial === "object") state.hunt = { ...state.hunt, ...initial };
  } catch (err) {
    /* Older or mock backends may not provide state; ignore. */
  }

  // Open the page the backend starts on (Hunter, or Wiki if picked in
  // Settings). If the first state read gave no view, use the saved start page.
  let startView =
    initial && (initial.view === "wiki" || initial.view === "hunter" || initial.view === "settings") ? initial.view : null;
  if (!startView) startView = state.settings && state.settings.startPage === "wiki" ? "wiki" : "hunter";
  applyView(startView, false);

  // If the backend already has targets armed (for example after a page refresh), select them.
  const wanted =
    Array.isArray(state.hunt.targets) && state.hunt.targets.length
      ? state.hunt.targets
      : state.hunt.target
        ? [state.hunt.target]
        : [];
  if (!state.selectedKeys.length && wanted.length) {
    const matches = wanted
      .map((n) => state.catalog.eleons.find((e) => entryKey(e) === String(n).trim().toLowerCase() && e.catchable === true))
      .filter(Boolean);
    if (matches.length) {
      state.selectedKeys = matches.map(entryKey);
      Promise.resolve()
        .then(() => api.setHuntingReady(matches.map((e) => e.name)))
        .catch(() => {});
    }
  }

  // Past hunts (saved by the app in hunts.json).
  try {
    const hunts = await api.getHunts();
    state.hunts = Array.isArray(hunts) ? hunts : [];
  } catch (err) {
    state.hunts = [];
  }

  renderTypeChips();
  renderResults();
  renderSelected();
  renderControls();
  renderHistory();
  await loadRoutes();
}

init().catch((err) => {
  console.error("Eleon Hunter failed to start:", err);
  if (els.logBox) addLog(`Startup error: ${errText(err)}`);
});

window.addEventListener("beforeunload", () => {
  for (const un of unlisteners) {
    try {
      un();
    } catch (err) {
      /* ignore */
    }
  }
});

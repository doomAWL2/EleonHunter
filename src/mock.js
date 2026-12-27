// In-memory stand-in for the Rust backend, used only when the UI runs in a normal browser tab
// (Vite preview). It simulates a short hunt so the whole interface can be tried without Windows.

// The same catalog the app bundles (all catchable Eleons). Sprites are loaded
// live from the wiki's image folder.
import bundledCatalog from "../src-tauri/data/eleons.json";

const SAMPLE_ELEONS = bundledCatalog.eleons;
const SAMPLE_SOURCE = bundledCatalog.source;
const SAMPLE_NOTE = "Preview catalog. In the desktop app this list comes from your local data file.";

const SETTINGS_KEY = "eleonHunterSettings";
const HUNTS_KEY = "eleonHunterHunts";
const DEFAULT_SETTINGS = {
  startKey: { code: 117, label: "F6" },
  stopKey: { code: 118, label: "F7" },
  minimizeToTray: true,
  closeToTray: true,
  startPage: "hunter",
  checkUpdates: true,
  chime: true,
  chimeVolume: 70,
  walkBack: true,
  walkBackMinutes: 5,
  keepAwake: true,
  pauseUnclear: true,
  antiAfk: true,
  antiAfkMinutes: 5,
  rarityTargets: [],
  overlay: true,
};

function loadMockSettings() {
  try {
    const raw = JSON.parse(window.localStorage.getItem(SETTINGS_KEY) || "null");
    if (raw && typeof raw === "object") return { ...DEFAULT_SETTINGS, ...raw };
  } catch (err) {
    /* private mode or bad JSON: use the defaults */
  }
  return { ...DEFAULT_SETTINGS };
}

export function createMock() {
  const listeners = new Map();
  const timers = new Set();
  const state = {
    running: false,
    armed: false,
    target: null,
    targets: [],
    status: "Ready",
    encounters: 0,
    found: false,
    paused: false,
    startedAt: null,
  };
  let view = "hunter";
  let fullscreen = false;
  let settings = loadMockSettings();
  let hunts = loadMockHunts();

  function loadMockHunts() {
    try {
      const raw = JSON.parse(window.localStorage.getItem(HUNTS_KEY) || "[]");
      if (Array.isArray(raw)) return raw;
    } catch (err) {
      /* ignore */
    }
    return [];
  }
  function saveMockHunts() {
    try {
      window.localStorage.setItem(HUNTS_KEY, JSON.stringify(hunts));
    } catch (err) {
      /* ignore */
    }
  }

  function emit(event, payload) {
    const set = listeners.get(event);
    if (!set) return;
    for (const fn of [...set]) {
      try {
        fn(payload);
      } catch (err) {
        console.error(err);
      }
    }
  }
  function emitState() {
    emit("hunt-state", { ...state });
  }
  function log(line) {
    emit("hunt-log", { line });
  }
  function later(ms, fn) {
    const id = setTimeout(() => {
      timers.delete(id);
      fn();
    }, ms);
    timers.add(id);
  }
  function clearTimers() {
    for (const id of timers) clearTimeout(id);
    timers.clear();
  }

  const mock = {
    isTauri: false,
    async getCatalog() {
      return {
        eleons: SAMPLE_ELEONS.map((e) => ({ ...e, types: [...e.types] })),
        source: SAMPLE_SOURCE,
        note: SAMPLE_NOTE,
      };
    },
    async getState() {
      return { ...state, view };
    },
    async setView(next) {
      if (next === "wiki" || next === "hunter" || next === "settings") view = next;
    },
    async setSidebar() {},
    async setHuntingReady(targets) {
      if (state.running) return;
      const list = (Array.isArray(targets) ? targets : targets ? [targets] : []).filter(Boolean);
      state.armed = list.length > 0;
      state.targets = list;
      state.target = list[0] || null;
      state.status = list.length ? `Ready to hunt ${list.join(", ")}` : "Ready";
      state.found = false;
      state.paused = false;
      emitState();
    },
    async getHunts() {
      return JSON.parse(JSON.stringify(hunts));
    },
    async clearHunts() {
      hunts = [];
      saveMockHunts();
      emit("hunts-changed", []);
      return [];
    },
    async startHunt(targets) {
      if (state.running) throw new Error("A hunt is already running.");
      const list = (Array.isArray(targets) ? targets : targets ? [targets] : []).filter(Boolean);
      if (!list.length) throw new Error("Pick a catchable Eleon first.");
      const name = list[0];
      clearTimers();
      const startedAt = Date.now();
      Object.assign(state, {
        running: true,
        armed: true,
        target: name,
        targets: list,
        status: "Hunting...",
        encounters: 0,
        found: false,
        paused: false,
        startedAt,
      });
      emitState();
      log(`Hunting: ${list.join(", ")}. Stand in the grass, click back into Roblox, then press ${settings.startKey.label} (${settings.stopKey.label} stops).`);
      const script = [
        [
          900,
          () => {
            state.encounters = 1;
            emitState();
            log("Battle found. Encounter #1");
            later(260, () => log("Read 'vinuki' (match 22%)"));
          },
        ],
        [2200, () => log("Left the battle. Walking off the cooldown.")],
        [
          3300,
          () => {
            state.encounters = 2;
            emitState();
            log("Battle found. Encounter #2");
            later(260, () => log("Read 'cascub' (match 14%)"));
          },
        ],
        [
          4700,
          () => {
            state.encounters = 3;
            emitState();
            log("Battle found. Encounter #3");
            later(260, () => log("Read 'puppetear' (match 100%)"));
          },
        ],
        [
          5450,
          () => {
            log(`FOUND ${String(name).toUpperCase()}! Catch it yourself.`);
            Object.assign(state, { running: false, found: true, status: `Found ${name}! Stopped.` });
            hunts.unshift({
              targets: list,
              startedAt,
              seconds: Math.max(1, Math.round((Date.now() - startedAt) / 1000)),
              encounters: state.encounters,
              found: true,
              paused: false,
              foundName: name,
              reason: "",
            });
            hunts = hunts.slice(0, 100);
            saveMockHunts();
            emit("hunts-changed", JSON.parse(JSON.stringify(hunts)));
            emitState();
          },
        ],
      ];
      for (const [ms, fn] of script) {
        later(ms, () => {
          if (state.running) fn();
        });
      }
    },
    async stopHunt() {
      clearTimers();
      if (!state.running) return;
      log("Stopped.");
      Object.assign(state, { running: false, status: "Stopped" });
      hunts.unshift({
        targets: state.targets,
        startedAt: state.startedAt || Date.now(),
        seconds: Math.max(0, Math.round((Date.now() - (state.startedAt || Date.now())) / 1000)),
        encounters: state.encounters,
        found: false,
        paused: false,
        foundName: "",
        reason: "Stopped.",
      });
      hunts = hunts.slice(0, 100);
      saveMockHunts();
      emit("hunts-changed", JSON.parse(JSON.stringify(hunts)));
      emitState();
    },
    async toggleFullscreen() {
      fullscreen = !fullscreen;
      try {
        if (fullscreen) {
          if (typeof document.documentElement.requestFullscreen === "function") {
            await document.documentElement.requestFullscreen();
          }
        } else if (document.fullscreenElement && typeof document.exitFullscreen === "function") {
          await document.exitFullscreen();
        }
      } catch (err) {
        /* browsers may refuse fullscreen without a user gesture */
      }
      return fullscreen;
    },
    async openExternal(url) {
      window.open(String(url), "_blank", "noopener,noreferrer");
    },
    async openDataFolder() {
      log("Open data folder is only available in the desktop app.");
    },
    async setModal(open) {
      return null;
    },
    async wikiAction(action) {
      return null;
    },
    async getSettingsInfo() {
      return { path: "settings.ini (browser preview, saved in localStorage)", exists: true, modifiedMs: Date.now(), problem: null };
    },
    async getSettings() {
      return JSON.parse(JSON.stringify(settings));
    },
    async saveSettings(next) {
      const clean = { ...settings, ...(next && typeof next === "object" ? next : {}) };
      if (clean.startKey && clean.stopKey && Number(clean.startKey.code) === Number(clean.stopKey.code)) {
        throw new Error("Start hunt and Stop hunt must use different keys.");
      }
      settings = clean;
      try {
        window.localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
      } catch (err) {
        /* storage may be blocked; the settings still work for this tab */
      }
      emit("settings-changed", JSON.parse(JSON.stringify(settings)));
      return JSON.parse(JSON.stringify(settings));
    },
    async getVersion() {
      return "0.4.6";
    },
    async checkUpdate() {
      // In a browser tab, add "#update-demo" to the address to try the update
      // dialog. The desktop app checks the real GitHub release instead.
      if (/update-demo/.test(window.location.hash)) {
        return {
          available: true,
          current: "0.4.6",
          latest: "0.4.7",
          url: "https://github.com/doomAWL2/EleonHunter/releases/download/v0.4.7/EleonHunter-Setup-x64.exe",
          size: 2100000,
          notes: "Preview of the update dialog.\nIn the desktop app the real setup file is downloaded here.",
        };
      }
      return { available: false, current: "0.4.6", latest: "0.4.6", url: null, size: 0, notes: null };
    },
    async installUpdate() {
      if (!/update-demo/.test(window.location.hash)) {
        throw new Error("Updates only work in the desktop app.");
      }
      const total = 2100000;
      const steps = 28;
      for (let i = 1; i <= steps; i++) {
        later(i * 80, () =>
          emit("update-progress", { stage: "downloading", downloaded: Math.round((total * i) / steps), total, message: null })
        );
      }
      later(steps * 80 + 300, () => emit("update-progress", { stage: "installing", downloaded: total, total, message: null }));
      later(steps * 80 + 1600, () =>
        emit("update-progress", {
          stage: "error",
          downloaded: 0,
          total: 0,
          message: "Preview only: in the desktop app the setup runs silently and Eleon Hunter opens again as the new version.",
        })
      );
    },
    listen(event, handler) {
      if (!listeners.has(event)) listeners.set(event, new Set());
      listeners.get(event).add(handler);
      return () => {
        const set = listeners.get(event);
        if (set) set.delete(handler);
      };
    },
  };

  window.addEventListener("keydown", (e) => {
    const code = Number(e.keyCode || 0);
    if (code === Number(settings.startKey.code)) {
      e.preventDefault();
      if (view !== "hunter") {
        log(`${settings.startKey.label} works on the Hunter page. Pick an Eleon there first.`);
      } else if (!state.armed || !state.targets.length) {
        log(`Select a catchable Eleon first, then press ${settings.startKey.label}.`);
      } else if (!state.running) {
        mock.startHunt(state.targets).catch((err) => log(err.message || String(err)));
      }
    } else if (code === Number(settings.stopKey.code)) {
      e.preventDefault();
      mock.stopHunt();
    }
  });
  document.addEventListener("fullscreenchange", () => {
    fullscreen = !!document.fullscreenElement;
  });

  return mock;
}

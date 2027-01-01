// In-memory stand-in for the Rust backend, used only when the UI runs in a normal browser tab
// (Vite preview). It simulates a short hunt so the whole interface can be tried without Windows.

// The same catalog the app bundles (all catchable Eleons). Sprites are loaded
// live from the wiki's image folder, except bundled ones that ship with the app.
import bundledCatalog from "../src-tauri/data/eleons.json";
import popverSprite from "../src-tauri/data/sprites/popver.png";

const BUNDLED_SPRITES = { "bundled/popver.png": popverSprite };

const SAMPLE_ELEONS = bundledCatalog.eleons;
const SAMPLE_SOURCE = bundledCatalog.source;
const SAMPLE_NOTE = "Preview catalog. In the desktop app this list comes from your local data file.";

const SETTINGS_KEY = "eleonHunterSettings";
const HUNTS_KEY = "eleonHunterHunts";
const WEBHOOK_RE = /^https:\/\/(discord|discordapp|canary\.discord|ptb\.discord)\.com\/api\/webhooks\/[A-Za-z0-9_-]+\/[A-Za-z0-9_-]+\/?$/;
const DEFAULT_SETTINGS = {
  startKey: { code: 117, label: "F6" },
  stopKey: { code: 118, label: "F7" },
  minimizeToTray: true,
  closeToTray: true,
  startPage: "hunter",
  checkUpdates: true,
  chime: true,
  chimeVolume: 70,
  keepAwake: true,
  focusGuard: true,
  pauseUnclear: true,
  antiAfk: true,
  antiAfkMinutes: 5,
  shinyAlert: true,
  discordAlerts: false,
  discordWebhook: "",
  discordName: "",
  robloxName: "",
  robloxDisplay: "",
  discordId: "",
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
    phase: "",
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
        eleons: SAMPLE_ELEONS.map((e) => ({ ...e, types: [...e.types], sprite: BUNDLED_SPRITES[e.sprite] || e.sprite })),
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
      state.phase = "";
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
        phase: "",
        encounters: 0,
        found: false,
        paused: false,
        startedAt,
      });
      emitState();
      log(`Hunting: ${list.join(", ")}. Stand in the grass, click back into Roblox, then press ${settings.startKey.label} (${settings.stopKey.label} stops).`);
      const setPhase = (phase) => {
        state.phase = phase;
        state.status = phase ? `Hunting — ${phase}` : "Hunting...";
        emitState();
      };
      const script = [
        [400, () => setPhase("Looking around")],
        [
          900,
          () => {
            setPhase("In battle");
            state.encounters = 1;
            emitState();
            log("Battle found. Encounter #1");
            later(260, () => log("Read 'vinuki' (match 22%)"));
          },
        ],
        [2200, () => {
          setPhase("After battle");
          log("Left the battle. Looking for the next clock or !.");
        }],
        [2600, () => setPhase("Waiting for the !")],
        [3250, () => log("The clock marker turned into a !. Walking over it.")],
        [
          3300,
          () => {
            setPhase("In battle");
            state.encounters = 2;
            emitState();
            log("Battle found. Encounter #2");
            later(260, () => log("Read 'cascub' (match 14%)"));
          },
        ],
        [
          4700,
          () => {
            setPhase("In battle");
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
            Object.assign(state, { running: false, found: true, phase: "", status: `Found ${name}! Stopped.` });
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
      Object.assign(state, { running: false, paused: false, phase: "", status: "Stopped" });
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
      const hook = typeof clean.discordWebhook === "string" ? clean.discordWebhook.trim() : "";
      if (hook && !WEBHOOK_RE.test(hook)) {
        throw new Error("That is not a Discord webhook URL. In Discord: Edit Channel, Integrations, Webhooks, Copy Webhook URL.");
      }
      clean.discordWebhook = hook;
      clean.discordName =
        typeof clean.discordName === "string"
          ? clean.discordName.trim().replace(/^@+/, "").replace(/[^A-Za-z0-9._]/g, "").slice(0, 32)
          : "";
      clean.robloxName = typeof clean.robloxName === "string" ? clean.robloxName.trim().replace(/[^A-Za-z0-9_]/g, "").slice(0, 20) : "";
      clean.robloxDisplay =
        typeof clean.robloxDisplay === "string"
          ? clean.robloxDisplay.trim().replace(/[^A-Za-z0-9 ._-]/g, "").replace(/\s+/g, " ").slice(0, 32)
          : "";
      clean.discordId = typeof clean.discordId === "string" ? clean.discordId.trim().replace(/\D/g, "").slice(0, 20) : "";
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
      return "0.6.0";
    },
    async checkUpdate() {
      // In a browser tab, add "#update-demo" to the address to try the update
      // dialog. The desktop app checks the real GitHub release instead.
      if (/update-demo/.test(window.location.hash)) {
        return {
          available: true,
          current: "0.6.0",
          latest: "0.6.1",
          url: "https://example.com/releases/download/v0.6.1/EleonHunter-Setup-x64.exe",
          size: 2100000,
          notes: "Preview of the update dialog.\nIn the desktop app the real setup file is downloaded here.",
        };
      }
      return { available: false, current: "0.6.0", latest: "0.6.0", url: null, size: 0, notes: null };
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
    async saveLog() {
      return "eleon-hunter-log-preview.txt (browser preview: nothing was written to disk)";
    },
    async testWebhook(url) {
      const link = String(url || "").trim();
      if (!WEBHOOK_RE.test(link)) {
        throw new Error("Paste a Discord webhook URL first (Edit Channel, Integrations, Webhooks).");
      }
      return "Preview only: in the desktop app a test message is sent to the channel.";
    },
    async saveNames(discordName, robloxName, discordId) {
      const d = String(discordName ?? "").trim().replace(/^@+/, "");
      const r = String(robloxName ?? "").trim();
      const id = String(discordId ?? "").trim();
      if (d && !/^[A-Za-z0-9._]{2,32}$/.test(d)) {
        throw new Error("A Discord username has 2 to 32 letters, numbers, . or _ .");
      }
      if (r && !/^[A-Za-z0-9_]{3,20}$/.test(r)) {
        throw new Error("A Roblox username has 3 to 20 letters, numbers or _ .");
      }
      if (id && !/^\d{17,20}$/.test(id)) {
        throw new Error("A Discord user ID is a number with 17 to 20 digits. In Discord: right-click your name, Copy User ID.");
      }
      // Preview: the desktop app asks the Roblox website for the display name.
      // A browser tab cannot ask Roblox, so the name is shown as typed.
      const canon = r;
      const display = "";
      settings.discordName = d;
      settings.robloxName = canon;
      settings.robloxDisplay = display;
      settings.discordId = id;
      try {
        window.localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
      } catch (err) {
        /* storage may be blocked; the settings still work for this tab */
      }
      const label = canon
        ? display && display.toLowerCase() !== canon.toLowerCase()
          ? `${display}[${canon}]`
          : canon
        : d;
      const ping = !!id;
      const pingNote = d
        ? ping
          ? `Ping ready: @${d} is pinged when an Eleon is found or the hunt pauses.`
          : "Preview: the desktop app looks your Discord user up from the username when the server's public member list is on. If the ping does not work, add your Discord user ID."
        : "";
      emit("settings-changed", JSON.parse(JSON.stringify(settings)));
      return {
        discordName: d,
        robloxName: canon,
        robloxDisplay: display,
        discordId: id,
        label,
        ping,
        pingNote,
        problem: "",
      };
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

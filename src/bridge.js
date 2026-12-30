// Bridge between the local UI and the Rust/Tauri backend.
// In a plain browser (Vite preview) a small in-memory mock is used instead.
import { createMock } from "./mock.js";

const hasTauri = typeof window !== "undefined" && !!(window.__TAURI__ || window.__TAURI_INTERNALS__);

function invokeReal(cmd, args) {
  const tauri = window.__TAURI__;
  if (tauri && tauri.core && typeof tauri.core.invoke === "function") {
    return tauri.core.invoke(cmd, args);
  }
  return window.__TAURI_INTERNALS__.invoke(cmd, args);
}

function listenReal(event, handler) {
  const safeCall = (payload) => {
    try {
      handler(payload);
    } catch (err) {
      console.error(`Event handler for "${event}" failed:`, err);
    }
  };
  const tauri = window.__TAURI__;
  if (tauri && tauri.event && typeof tauri.event.listen === "function") {
    return tauri.event
      .listen(event, (e) => safeCall(e ? e.payload : undefined))
      .then((unlisten) => () => {
        try {
          if (typeof unlisten === "function") unlisten();
        } catch (err) {
          /* ignore */
        }
      });
  }
  const internals = window.__TAURI_INTERNALS__;
  if (internals && typeof internals.invoke === "function" && typeof internals.transformCallback === "function") {
    const callbackId = internals.transformCallback((e) => safeCall(e ? e.payload : undefined));
    const target = { kind: "Any" };
    return internals
      .invoke("plugin:event|listen", { event, target, handler: callbackId })
      .then((eventId) => () => {
        internals.invoke("plugin:event|unlisten", { event, eventId, target }).catch(() => {});
      });
  }
  return Promise.reject(new Error("Tauri events are not available."));
}

function cleanList(value) {
  const list = Array.isArray(value) ? value : value ? [value] : [];
  return list.filter((v) => typeof v === "string" && v.trim() !== "");
}

const real = {
  isTauri: true,
  getCatalog: () => invokeReal("get_catalog"),
  getState: () => invokeReal("get_state"),
  startHunt: (targets) => invokeReal("start_hunt", { targets: cleanList(targets) }),
  stopHunt: () => invokeReal("stop_hunt"),
  setHuntingReady: (targets) => invokeReal("set_hunting_ready", { targets: cleanList(targets) }),
  getHunts: () => invokeReal("get_hunts"),
  clearHunts: () => invokeReal("clear_hunts"),
  setView: (view) => invokeReal("set_view", { view }),
  setSidebar: (open) => invokeReal("set_sidebar", { open: !!open }),
  toggleFullscreen: () => invokeReal("toggle_fullscreen"),
  openExternal: (url) => invokeReal("open_external", { url }),
  setModal: (open) => invokeReal("set_modal", { open: !!open }),
  wikiAction: (action) => invokeReal("wiki_action", { action: String(action) }),
  openDataFolder: () => invokeReal("open_data_folder"),
  getSettings: () => invokeReal("get_settings"),
  getSettingsInfo: () => invokeReal("get_settings_info"),
  saveSettings: (settings) => invokeReal("save_settings", { settings }),
  getVersion: () => invokeReal("get_version"),
  checkUpdate: () => invokeReal("check_update"),
  installUpdate: (url) => invokeReal("install_update", { url }),
  getRoutes: () => invokeReal("get_routes"),
  startRecording: () => invokeReal("start_recording"),
  getRecording: () => invokeReal("get_recording"),
  stopRecording: () => invokeReal("stop_recording"),
  saveRecording: (name) => invokeReal("save_recording", { name: String(name ?? "") }),
  cancelRecording: () => invokeReal("cancel_recording"),
  deleteRoute: (name) => invokeReal("delete_route", { name: String(name ?? "") }),
  selectRoute: (mode, name) => invokeReal("select_route", { mode: String(mode ?? "grass"), name: String(name ?? "") }),
  saveLog: (text) => invokeReal("save_log", { text: String(text ?? "") }),
  testWebhook: (url) => invokeReal("test_webhook", { url: String(url ?? "") }),
  newRoute: (armed) => invokeReal("set_new_route", { armed: !!armed }),
  saveNames: (discordName, robloxName, discordId) =>
    invokeReal("save_names", {
      discordName: String(discordName ?? ""),
      robloxName: String(robloxName ?? ""),
      discordId: String(discordId ?? ""),
    }),
  listen: listenReal,
};

export const api = hasTauri ? real : createMock();

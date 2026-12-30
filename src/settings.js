// Settings page: keybinds, tray, hunt options and the update check.
// Every change saves at once to the backend (`settings.ini` in the app data
// folder), so the settings stay through updates and reinstalls.
import { api } from "./bridge.js";

export const DEFAULT_SETTINGS = {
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

// Rarities that can be picked as "stop at any Eleon of this rarity".
const RARITY_TARGETS = [
  { id: "common", label: "Common", color: "#94a3b8" },
  { id: "rare", label: "Rare", color: "#60a5fa" },
  { id: "legendary", label: "Legendary", color: "#fbbf24" },
  { id: "mythical", label: "Mythical", color: "#e879f9" },
];

// Windows virtual-key codes that cannot be used as a hunt key: mouse buttons,
// Shift/Ctrl/Alt, CapsLock, Esc (cancels the capture), Windows keys, F11
// (fullscreen), NumLock, ScrollLock and the right-side modifiers.
const RESERVED_CODES = new Set([
  0, 1, 2, 3, 4, 5, 6, 0x10, 0x11, 0x12, 0x14, 0x1b, 0x5b, 0x5c, 0x5d, 0x7a, 0x90, 0x91, 0xa0, 0xa1,
  0xa2, 0xa3, 0xa4, 0xa5, 0xff,
]);
const MODIFIER_KEYS = new Set([
  "Shift",
  "Control",
  "Alt",
  "Meta",
  "OS",
  "AltGraph",
  "CapsLock",
  "NumLock",
  "ScrollLock",
  "Fn",
  "Dead",
]);

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = text;
  return node;
}

function clamp(value, low, high) {
  return Math.max(low, Math.min(high, value));
}

// "Saved at 14:02:11" from a Unix time in milliseconds.
function clockText(ms) {
  if (!Number.isFinite(Number(ms)) || Number(ms) <= 0) return "";
  try {
    return new Date(Number(ms)).toLocaleTimeString();
  } catch (err) {
    return "";
  }
}

// A short local time of day, for error messages.
function nowText() {
  try {
    return new Date().toLocaleTimeString();
  } catch (err) {
    return "";
  }
}

// How long one save may take before the page says so.
const SAVE_TIMEOUT_MS = 8000;

// Run a backend call with a time limit, so a stuck call shows an error
// instead of leaving the page waiting forever.
function withTimeout(promise, ms, what) {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      reject(new Error(`${what} took longer than ${Math.round(ms / 1000)} seconds. The app did not answer; check the Settings file line below.`));
    }, ms);
    Promise.resolve(promise).then(
      (value) => {
        clearTimeout(timer);
        resolve(value);
      },
      (err) => {
        clearTimeout(timer);
        reject(err);
      }
    );
  });
}

function normalize(raw) {
  const s = raw && typeof raw === "object" ? raw : {};
  const d = DEFAULT_SETTINGS;
  const num = (v, fallback) => (Number.isFinite(Number(v)) ? Number(v) : fallback);
  const key = (v, fallback) =>
    v && typeof v === "object" && Number.isFinite(Number(v.code))
      ? { code: Number(v.code), label: String(v.label || fallback.label) }
      : { ...fallback };
  return {
    startKey: key(s.startKey, d.startKey),
    stopKey: key(s.stopKey, d.stopKey),
    minimizeToTray: s.minimizeToTray !== false,
    closeToTray: s.closeToTray !== false,
    startPage: s.startPage === "wiki" ? "wiki" : "hunter",
    checkUpdates: s.checkUpdates !== false,
    chime: s.chime !== false,
    chimeVolume: clamp(Math.round(num(s.chimeVolume, d.chimeVolume)), 0, 100),
    walkBack: s.walkBack !== false,
    walkBackMinutes: clamp(Math.round(num(s.walkBackMinutes, d.walkBackMinutes)), 1, 30),
    keepAwake: s.keepAwake !== false,
    pauseUnclear: s.pauseUnclear !== false,
    antiAfk: s.antiAfk !== false,
    antiAfkMinutes: clamp(Math.round(num(s.antiAfkMinutes, d.antiAfkMinutes)), 1, 15),
    shinyAlert: s.shinyAlert !== false,
    discordAlerts: s.discordAlerts === true,
    discordWebhook: typeof s.discordWebhook === "string" ? s.discordWebhook.trim().slice(0, 300) : "",
    discordName: typeof s.discordName === "string" ? s.discordName.trim().replace(/^@+/, "").slice(0, 32) : "",
    robloxName: typeof s.robloxName === "string" ? s.robloxName.trim().slice(0, 20) : "",
    robloxDisplay: typeof s.robloxDisplay === "string" ? s.robloxDisplay.trim().slice(0, 32) : "",
    discordId: typeof s.discordId === "string" ? s.discordId.trim().slice(0, 20) : "",
    rarityTargets: Array.isArray(s.rarityTargets)
      ? [...new Set(s.rarityTargets.map((r) => String(r).toLowerCase()).filter((r) => RARITY_TARGETS.some((x) => x.id === r)))]
      : [],
    overlay: s.overlay !== false,
  };
}

// A short name for the pressed key, like the one the Windows side uses.
function labelFromEvent(e) {
  const code = e.code || "";
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^Numpad[0-9]$/.test(code)) return `Numpad ${code.slice(6)}`;
  if (code === "NumpadAdd") return "Numpad +";
  if (code === "NumpadSubtract") return "Numpad -";
  if (code === "NumpadMultiply") return "Numpad *";
  if (code === "NumpadDivide") return "Numpad /";
  if (code === "NumpadDecimal") return "Numpad .";
  if (code === "NumpadEnter") return "Numpad Enter";
  if (code === "PageUp") return "Page Up";
  if (code === "PageDown") return "Page Down";
  if (code === "ScrollLock") return "Scroll Lock";
  if (code === "Space") return "Space";
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
  if (e.key && e.key.length <= 12) return e.key.toUpperCase();
  return `Key ${e.keyCode || 0}`;
}

export function createSettingsPage({ container, onChange }) {
  let current = normalize(DEFAULT_SETTINGS);
  let capturing = null; // "startKey" | "stopKey" | null
  let pending = null; // { which, key: { code, label } }
  let saveError = "";
  let saveNote = "";
  let noteTimer = null;
  // Result line under the Discord webhook field: { text, bad } or null.
  let webhookNote = null;
  // Result line under the usernames: { text, bad } or null.
  let namesNote = null;
  // Where the backend keeps settings.ini: { path, exists, problem }.
  let info = null;
  // Saves run one at a time and always send the newest picked state, so two
  // quick clicks on different switches cannot undo each other.
  let wanted = null; // newest settings the user picked, not saved yet
  let confirmed = null; // last settings the backend confirmed
  let saving = false;

  const view = el("div", "settings-view");
  const head = el("div", "page-head");
  head.append(
    el("h1", "page-title", "Settings"),
    el("p", "page-sub", "Keys, tray and hunt options. Changes save by themselves and stay through updates.")
  );
  const statusLine = el("p", "settings-status");
  statusLine.hidden = true;
  const fileLine = el("p", "settings-file");
  fileLine.hidden = true;
  const resetBtn = el("button", "mini-btn settings-reset", "Reset to defaults");
  resetBtn.type = "button";
  resetBtn.title = "Put every setting back to its default value.";
  resetBtn.addEventListener("click", () => {
    capturing = null;
    pending = null;
    saveError = "";
    patch(normalize(DEFAULT_SETTINGS));
  });
  head.append(statusLine, fileLine, resetBtn);
  const grid = el("div", "settings-grid");
  view.append(head, grid);
  container.append(view);

  function setStatus() {
    if (info && info.path) {
      fileLine.hidden = false;
      const when = info.exists ? clockText(info.modifiedMs) : "";
      fileLine.textContent = info.exists
        ? `Settings file: ${info.path}${when ? ` · saved ${when}` : ""}`
        : `Settings file: ${info.path} (not created yet — change any setting to save it)`;
    } else {
      fileLine.hidden = true;
      fileLine.textContent = "";
    }
    if (saveError) {
      statusLine.hidden = false;
      statusLine.className = "settings-status error";
      statusLine.textContent = saveError;
    } else if (saveNote) {
      statusLine.hidden = false;
      statusLine.className = "settings-status ok";
      statusLine.textContent = saveNote;
    } else {
      statusLine.hidden = true;
      statusLine.textContent = "";
    }
  }

  function flashNote(text) {
    saveNote = text;
    if (noteTimer) clearTimeout(noteTimer);
    noteTimer = setTimeout(() => {
      saveNote = "";
      noteTimer = null;
      setStatus();
    }, 1800);
  }

  // Show the new value at once, then save. On an error the switch goes back
  // to the last saved value and the error is shown in red.
  function patch(changes) {
    wanted = { ...(wanted || current), ...changes };
    current = wanted;
    if (typeof onChange === "function") onChange(current);
    render();
    void saveLoop();
  }

  async function refreshInfo() {
    try {
      const fresh = await Promise.resolve(api.getSettingsInfo ? api.getSettingsInfo() : null);
      if (fresh && typeof fresh === "object") info = fresh;
    } catch (err) {
      /* info is only for the status line */
    }
  }

  async function saveLoop() {
    if (saving) return;
    saving = true;
    try {
      while (wanted && wanted !== confirmed) {
        const toSend = wanted;
        try {
          await withTimeout(api.saveSettings(toSend), SAVE_TIMEOUT_MS, "Saving");
          // Read the file back through the backend and show that, so the page
          // can never show a value the settings file does not have.
          let disk = toSend;
          try {
            disk = normalize(await withTimeout(api.getSettings(), SAVE_TIMEOUT_MS, "Reading the settings back"));
          } catch (err) {
            disk = normalize(toSend);
          }
          confirmed = disk;
          if (info) {
            info.exists = true;
            info.problem = null;
          }
          await refreshInfo();
          if (JSON.stringify(disk) !== JSON.stringify(normalize(toSend))) {
            saveError = `The saved settings did not keep the change. The page now shows what the settings file has (${nowText()}).`;
            saveNote = "";
            if (wanted === toSend) {
              wanted = null;
              current = disk;
            }
          } else {
            saveError = "";
            flashNote("Saved.");
            if (wanted === toSend) {
              wanted = null;
              current = disk;
            }
          }
        } catch (err) {
          saveError = err && err.message ? err.message : String(err);
          saveNote = "";
          await refreshInfo();
          if (wanted === toSend) {
            // Nothing newer was picked: go back to the last saved state.
            wanted = null;
            current = confirmed || normalize(DEFAULT_SETTINGS);
          }
        }
        render();
        if (typeof onChange === "function") onChange(current);
      }
    } finally {
      saving = false;
    }
    if (wanted && wanted !== confirmed) void saveLoop();
  }

  // ---------- rows ----------

  function card(title, hint) {
    const sec = el("section", "settings-card");
    sec.append(el("h2", "settings-card-title", title));
    if (hint) sec.append(el("p", "settings-card-hint", hint));
    return sec;
  }

  function row(label, hint) {
    const node = el("div", "setting-row");
    const text = el("div", "setting-text");
    text.append(el("div", "setting-label", label));
    if (hint) text.append(el("div", "setting-hint", hint));
    const control = el("div", "setting-control");
    node.append(text, control);
    return { node, control };
  }

  function keyRow(which, label, hint) {
    const { node, control } = row(label, hint);
    if (capturing === which) {
      const btn = el("button", "keybind-btn capturing");
      btn.type = "button";
      btn.append(el("kbd", "kb-key", "Press a key…"));
      btn.addEventListener("click", () => {});
      control.append(btn);
    } else if (pending && pending.which === which) {
      const box = el("div", "keybind-pending");
      box.append(el("kbd", "kb-key", pending.key.label));
      const ok = el("button", "mini-btn ok", "Confirm");
      ok.type = "button";
      ok.addEventListener("click", confirmPending);
      const no = el("button", "mini-btn", "Cancel");
      no.type = "button";
      no.addEventListener("click", () => {
        pending = null;
        capturing = null;
        saveError = "";
        render();
      });
      box.append(ok, no);
      control.append(box);
    } else {
      const btn = el("button", "keybind-btn");
      btn.type = "button";
      btn.dataset.keybind = which;
      btn.title = `Change the ${label.toLowerCase()} key`;
      btn.append(el("kbd", "kb-key", current[which].label), el("span", "keybind-change", "Change"));
      btn.addEventListener("click", () => {
        capturing = which;
        pending = null;
        saveError = "";
        render();
      });
      control.append(btn);
    }
    return node;
  }

  function toggleRow(field, label, hint) {
    const { node, control } = row(label, hint);
    const on = current[field] === true;
    const sw = el("button", "switch" + (on ? " on" : ""));
    sw.type = "button";
    sw.setAttribute("role", "switch");
    sw.setAttribute("aria-checked", on ? "true" : "false");
    sw.setAttribute("aria-label", label);
    sw.dataset.setting = field;
    sw.append(el("span", "switch-knob"), el("span", "switch-text", on ? "On" : "Off"));
    sw.addEventListener("click", () => patch({ [field]: !on }));
    control.append(sw);
    return node;
  }

  // "Stop at any Eleon of this rarity": a row of on/off chips.
  function rarityRow() {
    const { node, control } = row(
      "Also stop for these rarities",
      "Any wild Eleon with a chosen rarity stops the hunt too, together with your picked Eleons. Only the ones in your data file count."
    );
    const box = el("div", "rarity-targets");
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", "Stop at any Eleon of these rarities");
    for (const r of RARITY_TARGETS) {
      const on = current.rarityTargets.includes(r.id);
      const chip = el("button", "rarity-target" + (on ? " on" : ""), r.label);
      chip.type = "button";
      chip.style.setProperty("--rt", r.color);
      chip.setAttribute("aria-pressed", on ? "true" : "false");
      chip.dataset.setting = `rarity:${r.id}`;
      chip.addEventListener("click", () => {
        const list = [...current.rarityTargets];
        const i = list.indexOf(r.id);
        if (i >= 0) list.splice(i, 1);
        else list.push(r.id);
        patch({ rarityTargets: list });
      });
      box.append(chip);
    }
    control.append(box);
    return node;
  }

  function segmentRow(field, label, hint, options) {
    const { node, control } = row(label, hint);
    const seg = el("div", "segmented");
    seg.setAttribute("role", "group");
    seg.setAttribute("aria-label", label);
    for (const [value, text] of options) {
      const btn = el("button", "seg" + (current[field] === value ? " active" : ""), text);
      btn.type = "button";
      btn.setAttribute("aria-pressed", current[field] === value ? "true" : "false");
      btn.dataset.setting = `${field}:${value}`;
      btn.addEventListener("click", () => {
        if (current[field] !== value) patch({ [field]: value });
      });
      seg.append(btn);
    }
    control.append(seg);
    return node;
  }

  function rangeRow(field, label, hint, { min, max, step, suffix }) {
    const { node, control } = row(label, hint);
    const wrap = el("div", "range-wrap");
    const input = el("input", "range");
    input.type = "range";
    input.min = String(min);
    input.max = String(max);
    input.step = String(step);
    input.value = String(current[field]);
    input.setAttribute("aria-label", label);
    input.dataset.setting = field;
    const value = el("span", "range-value", `${current[field]}${suffix}`);
    input.addEventListener("input", () => {
      value.textContent = `${input.value}${suffix}`;
    });
    input.addEventListener("change", () => {
      patch({ [field]: clamp(Math.round(Number(input.value) || 0), min, max) });
    });
    wrap.append(input, value);
    control.append(wrap);
    return node;
  }

  function numberRow(field, label, hint, { min, max, suffix, disabled }) {
    const { node, control } = row(label, hint);
    const wrap = el("div", "number-wrap");
    const input = el("input", "number");
    input.type = "number";
    input.min = String(min);
    input.max = String(max);
    input.step = "1";
    input.value = String(current[field]);
    input.disabled = !!disabled;
    input.setAttribute("aria-label", label);
    input.dataset.setting = field;
    input.addEventListener("change", () => {
      const next = clamp(Math.round(Number(input.value) || min), min, max);
      input.value = String(next);
      if (next !== current[field]) patch({ [field]: next });
    });
    wrap.append(input, el("span", "range-value", suffix));
    control.append(wrap);
    return node;
  }

  // ---------- keybind capture ----------

  function confirmPending() {
    if (!pending) return;
    const { which, key } = pending;
    const other = which === "startKey" ? "stopKey" : "startKey";
    const otherLabel = other === "startKey" ? "Start hunt" : "Stop hunt";
    if (current[other].code === key.code) {
      saveError = `${otherLabel} already uses ${key.label}. Pick a different key.`;
      pending = null;
      capturing = null;
      render();
      return;
    }
    pending = null;
    capturing = null;
    saveError = "";
    patch({ [which]: key });
  }

  function onKeyDown(e) {
    if (!capturing) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.repeat) return;
    const key = e.key || "";
    if (key === "Escape") {
      capturing = null;
      pending = null;
      render();
      return;
    }
    if (MODIFIER_KEYS.has(key)) return; // wait for a real key
    const code = Number(e.keyCode || e.which || 0);
    if (!Number.isFinite(code) || code <= 0 || code > 254 || RESERVED_CODES.has(code)) {
      saveError = "That key cannot be used. Pick another key (F11, Esc, Shift, Ctrl, Alt and mouse buttons cannot be used).";
      capturing = null;
      render();
      return;
    }
    pending = { which: capturing, key: { code, label: labelFromEvent(e) } };
    capturing = null;
    saveError = "";
    render();
  }
  window.addEventListener("keydown", onKeyDown, true);

  // ---------- render ----------

  function render() {
    grid.replaceChildren();

    const kb = card(
      "Keybinds",
      "Click Change, press the key you want, then press Confirm. Esc cancels. These keys work anywhere in the app."
    );
    kb.append(
      keyRow("startKey", "Start hunt", "Starts a hunt for the selected Eleon (on the Hunter page)."),
      keyRow("stopKey", "Stop hunt", "Stops a running hunt from anywhere.")
    );
    if (capturing) {
      kb.append(el("p", "keybind-note", `Press the new key for ${capturing === "startKey" ? "Start hunt" : "Stop hunt"} now. Esc cancels.`));
    }
    grid.append(kb);

    const tray = card("Window and tray", "");
    tray.append(
      toggleRow("minimizeToTray", "Minimize to tray", "The minimize button hides the window. The app keeps running in the tray."),
      toggleRow("closeToTray", "Close button hides to tray", "The X button hides the window. Use Exit in the tray menu to quit the app."),
      segmentRow("startPage", "Start on page", "The page that opens when Eleon Hunter starts.", [
        ["hunter", "Hunter"],
        ["wiki", "Wiki"],
      ]),
      el(
        "p",
        "settings-note",
        "Tray icon: left-click opens the window. Right-click shows Wiki, Hunter, Settings, Edit Eleon data and Exit."
      )
    );
    grid.append(tray);

    const hunt = card("Hunting", "");
    hunt.append(
      toggleRow("chime", "Chime when the target is found", "Plays the three-note chime when the right Eleon shows up."),
      rangeRow("chimeVolume", "Chime volume", "How loud the chime plays.", { min: 0, max: 100, step: 5, suffix: "%" }),
      toggleRow("walkBack", "Walk back after no encounter", "If no real battle happens for a while, the hunter walks back to the last spot."),
      numberRow("walkBackMinutes", "Walk back after", "Minutes without a battle before walking back.", {
        min: 1,
        max: 30,
        suffix: "minutes",
        disabled: !current.walkBack,
      }),
      toggleRow("keepAwake", "Keep the screen awake while hunting", "Stops Windows from turning off the screen or sleeping during a hunt."),
      toggleRow(
        "pauseUnclear",
        "Pause when not sure what it found",
        "If the name in the battle box cannot be read, or is only a few letters off a target and not another Eleon, the macro stops with a warning sound and leaves the box open. It does not click Run away or Yes. Other Eleons from your list are run from as normal."
      ),
      toggleRow(
        "antiAfk",
        "Anti-AFK Jump",
        "Presses the Space key (Jump) when you give no keyboard or mouse input for a while, so Roblox does not kick you from the server. Any input from you resets the wait."
      ),
      numberRow("antiAfkMinutes", "Anti-AFK every", "Minutes without input from you before the Jump press.", {
        min: 1,
        max: 15,
        suffix: "minutes",
        disabled: !current.antiAfk,
      }),
      toggleRow(
        "shinyAlert",
        "Stop and alert on shiny Eleons",
        "When a wild Eleon's name says Shiny, the hunt stops with the chime and the battle box stays open for you, even if it is not one of your targets. Turn this off to run from shinies like any other Eleon."
      ),
      rarityRow(),
      toggleRow(
        "overlay",
        "Stats overlay while hunting",
        "A small always-on-top bar at the top centre of the screen shows time, encounters, encounters per hour and your targets. It passes mouse clicks through to the game."
      )
    );
    grid.append(hunt);

    const alerts = card(
      "Discord alerts",
      "Send a message to a Discord channel when a hunt starts and when it ends: target or shiny found (a card with the Eleon's sprite from the wiki and “found by” you), paused, or stopped, with the number of encounters and the hunt time. With your usernames set, the found card shows you as Display[Username] (for example Doom[DoomSeemsDoomed]) and pings your Discord user when the app can find it. Nothing is sent while the switch is off or no URL is saved."
    );
    alerts.append(
      toggleRow(
        "discordAlerts",
        "Send hunt reports to Discord",
        "Uses the webhook URL below. The start message and the end message (found, shiny, paused or stopped) go to the channel."
      )
    );
    const hookRow = row(
      "Webhook URL",
      "In Discord: Edit Channel, Integrations, Webhooks, New Webhook, Copy Webhook URL. Paste it here, then press Save URL. Only Discord webhook links are accepted."
    );
    const hookWrap = el("div", "webhook-wrap");
    const hookInput = el("input", "url-input");
    hookInput.type = "url";
    hookInput.placeholder = "https://discord.com/api/webhooks/…";
    hookInput.value = current.discordWebhook || "";
    hookInput.spellcheck = false;
    hookInput.autocomplete = "off";
    hookInput.setAttribute("aria-label", "Discord webhook URL");
    hookInput.dataset.setting = "discordWebhook";
    const hookButtons = el("div", "webhook-buttons");
    const saveUrl = el("button", "mini-btn ok", "Save URL");
    saveUrl.type = "button";
    saveUrl.dataset.setting = "discordWebhookSave";
    saveUrl.addEventListener("click", () => {
      const value = hookInput.value.trim();
      webhookNote = null;
      if (value === (current.discordWebhook || "")) {
        flashNote("Webhook URL is unchanged.");
        return;
      }
      patch({ discordWebhook: value });
    });
    const testBtn = el("button", "mini-btn", "Test webhook");
    testBtn.type = "button";
    testBtn.dataset.setting = "discordWebhookTest";
    testBtn.addEventListener("click", async () => {
      const url = hookInput.value.trim();
      if (!url) {
        webhookNote = { text: "Paste a Discord webhook URL first.", bad: true };
        render();
        return;
      }
      if (url !== (current.discordWebhook || "")) {
        webhookNote = { text: "Press Save URL first, then test.", bad: true };
        render();
        return;
      }
      webhookNote = { text: "Sending…", bad: false };
      render();
      try {
        const message = await Promise.resolve(api.testWebhook ? api.testWebhook(url) : "Test message sent.");
        webhookNote = { text: message || "Test message sent.", bad: false };
      } catch (err) {
        webhookNote = { text: err && err.message ? err.message : String(err), bad: true };
      }
      render();
    });
    hookButtons.append(saveUrl, testBtn);
    hookWrap.append(hookInput, hookButtons);
    if (webhookNote && webhookNote.text) {
      hookWrap.append(el("div", "webhook-note" + (webhookNote.bad ? " error" : ""), webhookNote.text));
    }
    hookRow.control.append(hookWrap);
    const discordRow = row(
      "Your Discord username (optional)",
      "Used to ping you in the found and paused messages when you are in the server. Not case sensitive: DoomSeemsDoomed and doomseemsdoomed are the same."
    );
    const discordWrap = el("div", "webhook-wrap");
    const discordInput = el("input", "url-input");
    discordInput.type = "text";
    discordInput.placeholder = "DoomSeemsDoomed";
    discordInput.maxLength = 32;
    discordInput.value = current.discordName || "";
    discordInput.spellcheck = false;
    discordInput.autocomplete = "off";
    discordInput.setAttribute("aria-label", "Your Discord username");
    discordInput.dataset.setting = "discordName";
    discordWrap.append(discordInput);
    discordRow.control.append(discordWrap);

    const robloxRow = row(
      "Your Roblox username (optional)",
      "The app looks up your display name on the Roblox website and shows you as Display[Username], for example Doom[DoomSeemsDoomed]. Not case sensitive: doomseemsdoomed works too."
    );
    const robloxWrap = el("div", "webhook-wrap");
    const robloxInput = el("input", "url-input");
    robloxInput.type = "text";
    robloxInput.placeholder = "DoomSeemsDoomed";
    robloxInput.maxLength = 20;
    robloxInput.value = current.robloxName || "";
    robloxInput.spellcheck = false;
    robloxInput.autocomplete = "off";
    robloxInput.setAttribute("aria-label", "Your Roblox username");
    robloxInput.dataset.setting = "robloxName";
    robloxWrap.append(robloxInput);
    robloxRow.control.append(robloxWrap);

    const idRow = row(
      "Discord user ID (optional)",
      "Only needed if the ping does not work. In Discord: Settings, Advanced, turn on Developer Mode, then right-click your name and press Copy User ID."
    );
    const idWrap = el("div", "webhook-wrap");
    const idInput = el("input", "url-input");
    idInput.type = "text";
    idInput.inputMode = "numeric";
    idInput.placeholder = "123456789012345678";
    idInput.maxLength = 20;
    idInput.value = current.discordId || "";
    idInput.spellcheck = false;
    idInput.autocomplete = "off";
    idInput.setAttribute("aria-label", "Discord user ID");
    idInput.dataset.setting = "discordId";
    const idButtons = el("div", "webhook-buttons");
    const saveNames = el("button", "mini-btn ok", "Save names");
    saveNames.type = "button";
    saveNames.dataset.setting = "namesSave";
    saveNames.addEventListener("click", async () => {
      namesNote = { text: "Saving…", bad: false };
      render();
      try {
        const res = await Promise.resolve(
          api.saveNames ? api.saveNames(discordInput.value, robloxInput.value, idInput.value) : null
        );
        try {
          current = normalize(await api.getSettings());
          confirmed = current;
          wanted = null;
        } catch (err) {
          /* keep the page as it is; the result line below tells what was saved */
        }
        if (res && typeof res === "object") {
          const parts = [];
          parts.push(res.label ? `Saved. You show as ${res.label} in Discord messages.` : "Saved. No usernames set.");
          if (res.problem) parts.push(res.problem);
          if (res.pingNote) parts.push(res.pingNote);
          namesNote = { text: parts.join(" "), bad: !!res.problem || (!!res.discordName && !res.ping) };
        } else {
          namesNote = { text: "Saved.", bad: false };
        }
        if (typeof onChange === "function") onChange(current);
      } catch (err) {
        namesNote = { text: err && err.message ? err.message : String(err), bad: true };
      }
      render();
    });
    idButtons.append(saveNames);
    idWrap.append(idInput, idButtons);
    if (namesNote && namesNote.text) {
      idWrap.append(el("div", "webhook-note" + (namesNote.bad ? " error" : ""), namesNote.text));
    }
    idRow.control.append(idWrap);
    alerts.append(hookRow.node, discordRow.node, robloxRow.node, idRow.node);
    grid.append(alerts);

    const updates = card("Updates", "");
    updates.append(
      toggleRow(
        "checkUpdates",
        "Check for updates when Eleon Hunter starts",
        "Shows the green Update button in the top bar when a new version is out. You can always press Check for updates in the sidebar."
      ),
      el("p", "settings-note", "Updates download the setup file, install it without clicks and open the new version. Your settings stay.")
    );
    grid.append(updates);

    setStatus();
  }

  // Read the settings from the backend. Called at start and every time the
  // Settings page is opened, so the page always shows the file's values.
  async function load() {
    // Never overwrite a change that is still being saved.
    if (saving || wanted) return current;
    try {
      const [saved, details] = await Promise.all([
        withTimeout(api.getSettings(), SAVE_TIMEOUT_MS, "Loading the settings"),
        Promise.resolve(api.getSettingsInfo ? api.getSettingsInfo() : null).catch(() => null),
      ]);
      current = normalize(saved);
      confirmed = current;
      wanted = null;
      webhookNote = null;
      namesNote = null;
      info = details && typeof details === "object" ? details : null;
      saveError = info && info.problem ? info.problem : "";
    } catch (err) {
      current = normalize(DEFAULT_SETTINGS);
      confirmed = current;
      wanted = null;
      saveError = `Could not load settings: ${err && err.message ? err.message : String(err)}`;
    }
    render();
    if (typeof onChange === "function") onChange(current);
    return current;
  }

  // Stop a waiting key capture (for example when the user leaves the page).
  function cancel() {
    if (!capturing && !pending) return;
    capturing = null;
    pending = null;
    saveError = "";
    render();
  }

  const onSettingsEvent = (payload) => {
    if (!payload || typeof payload !== "object") return;
    confirmed = normalize(payload);
    // Do not overwrite a change the user just made that is still saving.
    if (saving || wanted) return;
    current = confirmed;
    render();
    if (typeof onChange === "function") onChange(current);
  };

  render();

  return {
    view,
    load,
    cancel,
    get: () => current,
    onExternalChange: onSettingsEvent,
  };
}

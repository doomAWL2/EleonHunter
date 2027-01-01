// Small stats bar that sits over the game while a hunt runs (the "overlay"
// window in the desktop app). It shows the time, the encounters, encounters
// per hour and the selected targets. In a browser tab, open
// overlay.html?preview to see it with fake numbers.
import { api } from "./bridge.js";

const params = new URLSearchParams(window.location.search);
const preview = !api.isTauri && params.has("preview");

let hunt = {
  running: false,
  paused: false,
  found: false,
  targets: [],
  encounters: 0,
  startedAt: null,
};

const els = {
  bar: document.getElementById("ov"),
  time: document.getElementById("ovTime"),
  enc: document.getElementById("ovEnc"),
  rate: document.getElementById("ovRate"),
  state: document.getElementById("ovState"),
  phase: document.getElementById("ovPhase"),
  targets: document.getElementById("ovTargets"),
};

export function formatClock(totalSeconds) {
  const s = Math.max(0, Math.floor(totalSeconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const pad = (n) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(sec)}` : `${m}:${pad(sec)}`;
}

function targetList() {
  const list = Array.isArray(hunt.targets) ? hunt.targets.filter(Boolean) : [];
  return list.length ? list : hunt.target ? [hunt.target] : [];
}

function render() {
  if (!els.bar) return;
  const startedAt = Number(hunt.startedAt ?? hunt.started_at);
  const elapsed = Number.isFinite(startedAt) && startedAt > 0 ? Math.max(0, (Date.now() - startedAt) / 1000) : 0;
  const encounters = Number.isFinite(Number(hunt.encounters)) ? Number(hunt.encounters) : 0;
  const minutes = elapsed / 60;
  const perHour = minutes >= 0.5 ? Math.round((encounters / minutes) * 60) : 0;

  els.time.textContent = formatClock(elapsed);
  els.enc.textContent = String(encounters);
  els.rate.textContent = `${perHour}/h`;

  let mode = "idle";
  let label = "Idle";
  if (hunt.running) {
    mode = "hunting";
    label = "Hunting";
    if (hunt.paused) {
      mode = "paused";
      label = "Paused";
    }
  } else if (hunt.found) {
    mode = "found";
    label = "Found!";
  } else if (hunt.paused) {
    mode = "paused";
    label = "Paused";
  }
  els.bar.className = `ov ${mode}`;
  els.state.className = `state ${mode}`;
  els.state.textContent = label;
  if (els.phase) els.phase.textContent = hunt.running && hunt.phase ? String(hunt.phase) : "";

  const names = targetList();
  els.targets.replaceChildren();
  if (names.length) {
    els.targets.append("for ");
    const b = document.createElement("b");
    b.textContent = names.join(", ");
    els.targets.append(b);
    els.targets.title = names.join(", ");
  }
}

async function init() {
  try {
    await api.listen("hunt-state", (payload) => {
      if (payload && typeof payload === "object") {
        hunt = { ...hunt, ...payload };
        render();
      }
    });
  } catch (err) {
    /* no events in a plain page: the timer still runs from the first state */
  }
  if (preview) {
    hunt = {
      running: true,
      paused: false,
      found: false,
      phase: "Waiting for the !",
      targets: ["Strigump", "Dollop"],
      encounters: 23,
      startedAt: Date.now() - 754000,
    };
    render();
    return;
  }
  try {
    const state = await api.getState();
    if (state && typeof state === "object") hunt = { ...hunt, ...state };
  } catch (err) {
    /* keep the idle bar */
  }
  render();
}

setInterval(render, 250);
init().catch((err) => console.error("Overlay failed to start:", err));

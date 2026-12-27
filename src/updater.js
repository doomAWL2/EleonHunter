// Built-in updater UI.
// Asks the backend (GitHub release check) for a newer version, shows an
// "Update" button in the top bar, and a dialog with a progress bar while the
// setup file downloads. Installing is done by the backend: the setup runs
// silently and opens the new version.
import { api } from "./bridge.js";
import { icons } from "./icons.js";

function el(tag, cls, text) {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text !== undefined && text !== null) node.textContent = text;
  return node;
}

function errText(err) {
  if (!err) return "Unknown error";
  if (typeof err === "string") return err;
  return err.message || String(err);
}

function mb(bytes) {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export async function setupUpdater({ subscribe, autoCheck = true }) {
  const topbarRight = document.querySelector(".topbar-right");
  const fullscreenBtn = document.getElementById("fullscreenBtn");
  const foot = document.querySelector(".sidebar-foot");
  const openDataBtn = document.getElementById("openDataBtn");
  if (!topbarRight || !foot) return;

  // --- top bar: "Update vX" chip, shown only when an update is available ---
  const chip = el("button", "update-chip");
  chip.type = "button";
  chip.id = "updateChip";
  chip.hidden = true;
  chip.innerHTML = `${icons.download || ""}<span>Update</span>`;
  chip.title = "Install the new version";
  if (fullscreenBtn) topbarRight.insertBefore(chip, fullscreenBtn);
  else topbarRight.append(chip);

  // --- sidebar: "Check for updates" + one status line ---
  const checkBtn = el("button", "ghost-btn");
  checkBtn.type = "button";
  checkBtn.id = "checkUpdatesBtn";
  checkBtn.innerHTML = `${icons.download || ""}<span>Check for updates</span>`;
  const status = el("p", "side-note update-status");
  status.id = "updateStatus";
  status.hidden = true;
  if (openDataBtn) {
    openDataBtn.after(checkBtn);
    checkBtn.after(status);
  } else {
    foot.append(checkBtn, status);
  }

  // --- dialog ---
  const modal = el("div", "update-backdrop");
  modal.id = "updateModal";
  modal.hidden = true;
  const card = el("div", "update-card");
  card.setAttribute("role", "dialog");
  card.setAttribute("aria-modal", "true");
  card.setAttribute("aria-labelledby", "updateTitle");

  const head = el("div", "update-head");
  const headIcon = el("span", "update-head-ico");
  headIcon.innerHTML = icons.download || "";
  const headText = el("div");
  const title = el("h2", "update-title", "Update Eleon Hunter");
  title.id = "updateTitle";
  const sub = el("p", "update-sub", "");
  headText.append(title, sub);
  head.append(headIcon, headText);

  const notes = el("pre", "update-notes");
  notes.hidden = true;

  const progressBox = el("div", "update-progress");
  progressBox.hidden = true;
  const bar = el("div", "update-bar");
  const fill = el("div", "update-bar-fill");
  bar.append(fill);
  const progressText = el("p", "update-progress-text", "");
  progressBox.append(bar, progressText);

  const actions = el("div", "update-actions");
  const laterBtn = el("button", "btn ghost update-later", "Later");
  laterBtn.type = "button";
  const goBtn = el("button", "btn play update-go");
  goBtn.type = "button";
  goBtn.innerHTML = `${icons.download || ""}<span>Update now</span>`;
  actions.append(laterBtn, goBtn);

  card.append(head, notes, progressBox, actions);
  modal.append(card);
  document.body.append(modal);

  let info = null; // UpdateInfo from the backend
  let stage = "idle"; // idle | downloading | installing | error
  let checking = false;
  let modalOpen = false; // backend told to move the wiki page aside

  // The dialog lives in the app page. The live wiki page is a separate layer
  // above it, so the backend hides the wiki page while the dialog is open.
  function notifyModal(open) {
    const want = !!open;
    if (want === modalOpen) return;
    modalOpen = want;
    if (typeof api.setModal !== "function") return;
    Promise.resolve()
      .then(() => api.setModal(want))
      .catch(() => {});
  }

  function setStatus(text, kind) {
    status.hidden = false;
    status.textContent = text;
    status.className = "side-note update-status" + (kind ? ` ${kind}` : "");
  }

  function setChip(show, version) {
    chip.hidden = !show;
    if (show) {
      chip.querySelector("span").textContent = `Update v${version}`;
      chip.title = `Update to v${version}`;
    }
  }

  function showError(message) {
    stage = "error";
    progressBox.hidden = false;
    fill.style.width = "100%";
    fill.classList.add("error");
    bar.classList.remove("indeterminate");
    progressText.textContent = message || "The update failed.";
    progressText.classList.add("error");
    actions.hidden = false;
    laterBtn.textContent = "Close";
    goBtn.hidden = false;
    goBtn.querySelector("span").textContent = "Try again";
    setStatus("Update failed.", "error");
  }

  function showProgress(stageName, downloaded, total) {
    stage = stageName;
    progressBox.hidden = false;
    actions.hidden = true;
    progressText.classList.remove("error");
    fill.classList.remove("error");
    if (stageName === "installing") {
      bar.classList.remove("indeterminate");
      fill.style.width = "100%";
      progressText.textContent =
        "Installing the update… Eleon Hunter closes and opens again as the new version.";
      setStatus("Installing the update…");
      return;
    }
    if (!total) {
      bar.classList.add("indeterminate");
      fill.style.width = "40%";
      progressText.textContent = `Downloading the setup file… ${mb(downloaded || 0)}`;
      return;
    }
    const pct = Math.max(0, Math.min(100, Math.round(((downloaded || 0) / total) * 100)));
    bar.classList.remove("indeterminate");
    fill.style.width = `${pct}%`;
    progressText.textContent = `Downloading the setup file… ${mb(downloaded || 0)} of ${mb(total)} (${pct}%)`;
  }

  function openDialog() {
    if (!info || !info.available) return;
    title.textContent = `Update Eleon Hunter to v${info.latest}`;
    sub.textContent = `You have v${info.current}. The new version downloads, installs and opens by itself.`;
    if (info.notes) {
      notes.hidden = false;
      notes.textContent = info.notes;
    } else {
      notes.hidden = true;
    }
    stage = "idle";
    progressBox.hidden = true;
    bar.classList.remove("indeterminate");
    fill.style.width = "0%";
    fill.classList.remove("error");
    progressText.classList.remove("error");
    actions.hidden = false;
    laterBtn.textContent = "Later";
    goBtn.hidden = false;
    goBtn.querySelector("span").textContent = "Update now";
    modal.hidden = false;
    document.body.classList.add("update-open");
    notifyModal(true);
    goBtn.focus();
  }

  function closeDialog() {
    if (stage === "downloading" || stage === "installing") return;
    modal.hidden = true;
    document.body.classList.remove("update-open");
    notifyModal(false);
  }

  async function check(manual) {
    if (checking) return;
    checking = true;
    if (manual) setStatus("Checking for updates…");
    try {
      info = await api.checkUpdate();
    } catch (err) {
      info = null;
      setChip(false);
      setStatus(
        manual ? `Could not check for updates: ${errText(err)}` : "Could not check for updates.",
        manual ? "error" : ""
      );
      checking = false;
      return;
    }
    checking = false;
    if (info && info.available) {
      setChip(true, info.latest);
      setStatus(`New version v${info.latest} is ready to install.`, "has-update");
      if (manual) openDialog();
    } else {
      setChip(false);
      setStatus(`You have the newest version (v${info ? info.current : info ? info.latest : ""}).`, "ok");
    }
  }

  async function startInstall() {
    if (!info || !info.url) return;
    fill.classList.remove("error");
    progressText.classList.remove("error");
    setStatus(`Downloading the update v${info.latest}…`);
    showProgress("downloading", 0, info.size || 0);
    try {
      await api.installUpdate(info.url);
    } catch (err) {
      showError(errText(err));
    }
  }

  chip.addEventListener("click", openDialog);
  checkBtn.addEventListener("click", () => check(true));
  laterBtn.addEventListener("click", () => {
    if (stage === "error") {
      modal.hidden = true;
      document.body.classList.remove("update-open");
      notifyModal(false);
      return;
    }
    closeDialog();
  });
  goBtn.addEventListener("click", startInstall);
  modal.addEventListener("click", (event) => {
    if (event.target === modal) closeDialog();
  });
  window.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !modal.hidden) closeDialog();
  });

  // Progress events from the backend download thread.
  await subscribe("update-progress", (payload) => {
    if (!payload || typeof payload !== "object") return;
    if (modal.hidden) {
      // The dialog may be closed; show the update chip again on failure.
      if (payload.stage === "error") setStatus(`Update failed: ${payload.message || "unknown error"}`, "error");
      return;
    }
    if (payload.stage === "downloading") {
      showProgress("downloading", Number(payload.downloaded) || 0, Number(payload.total) || (info ? info.size : 0));
    } else if (payload.stage === "installing") {
      showProgress("installing");
    } else if (payload.stage === "error") {
      showError(payload.message || "The update failed.");
    }
  });

  // Quiet check shortly after start so the Update button appears by itself.
  if (autoCheck) setTimeout(() => check(false), 1500);
}

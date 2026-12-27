/*
 * Injected into the live eleonadventure.com webview.
 *
 * It reads the Eleon page that is already on screen and, when the page shows
 * where the Eleon can be found in the wild, adds a "Hunt with Eleon Hunter"
 * button. Pressing it asks the app to select that Eleon on the Hunter page.
 * Nothing is copied out of the page and no data is collected in bulk.
 */
(function () {
  "use strict";

  try {
    if (window.top !== window) return;
    if (window.location.protocol !== "https:") return;
    if (!/(^|\.)eleonadventure\.com$/i.test(window.location.hostname)) return;
  } catch (_) {
    return;
  }

  var BUTTON_ID = "eleon-hunter-hunt";
  var STYLE_ID = "eleon-hunter-style";
  var TYPES = [
    "basic", "flora", "water", "electric", "fire", "earth", "dark", "frost",
    "air", "martial", "bug", "psychic", "metal", "soul", "fairy", "mystic", "toxic",
  ];

  function clean(value, limit) {
    return String(value || "").replace(/\s+/g, " ").trim().slice(0, limit);
  }

  function textOf(el) {
    return el ? clean(el.textContent, 240) : "";
  }

  function injectStyle() {
    if (document.getElementById(STYLE_ID)) return;
    var style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent =
      "#" + BUTTON_ID + "{" +
      "display:flex;align-items:center;gap:8px;width:100%;box-sizing:border-box;" +
      "padding:11px 14px;border-radius:10px;cursor:pointer;text-align:left;" +
      "border:1px solid rgba(124,108,240,.7);color:#eef2ff;" +
      "background:linear-gradient(135deg,rgba(124,108,240,.30),rgba(56,189,248,.16));" +
      "font:600 14px/1.25 'Plus Jakarta Sans',system-ui,-apple-system,'Segoe UI',sans-serif;" +
      "transition:transform .12s ease,border-color .12s ease,background .12s ease;}" +
      "#" + BUTTON_ID + ":hover{transform:translateY(-1px);border-color:#a78bfa;" +
      "background:linear-gradient(135deg,rgba(124,108,240,.45),rgba(56,189,248,.24));}" +
      "#" + BUTTON_ID + ":active{transform:translateY(0);}" +
      "#" + BUTTON_ID + ":disabled{opacity:.65;cursor:progress;}" +
      "#" + BUTTON_ID + " svg{width:18px;height:18px;flex:none;}" +
      "#" + BUTTON_ID + " small{display:block;font-weight:500;font-size:11px;color:#b9c6dc;}";
    (document.head || document.documentElement).appendChild(style);
  }

  function readPage() {
    if (!/\/pedia\/[a-z0-9-]+/i.test(window.location.pathname)) return null;
    var head = document.querySelector(".ehead");
    if (!head) return null;
    var name = textOf(head.querySelector("h1"));
    if (!name) return null;

    var types = [];
    var typeEls = head.querySelectorAll(".eleon-types .type");
    Array.prototype.forEach.call(typeEls, function (el) {
      if (el.classList.contains("unknown")) return;
      for (var i = 0; i < TYPES.length; i++) {
        if (el.classList.contains(TYPES[i])) {
          if (types.indexOf(TYPES[i]) < 0) types.push(TYPES[i]);
          return;
        }
      }
    });

    var rarity = textOf(head.querySelector(".rarity"));
    var location = textOf(head.querySelector(".ehead-line span"));
    // Wild Eleons show where they can be found: either the header line names
    // a place, or the page has a "Where it spawns" list. Evolutions, starters,
    // eggs from events and Eleons that are not in the game yet do not count.
    var notWild = /chosen at the start|not in the game|not found|not available|does not appear|coming soon|evolves from|story intro|^petal egg|^podapea egg|rises from the water/i.test(location);
    var hasSpawnList = !!document.querySelector('.panel[id="where"] .spots');
    var catchable = !notWild && (!!location || hasSpawnList);
    var img = head.querySelector(".eleon-portrait img");
    var m = window.location.pathname.match(/\/pedia\/([a-z0-9-]+)/i);

    return {
      name: name.slice(0, 40),
      types: types,
      rarity: rarity.slice(0, 24),
      location: location.slice(0, 140),
      catchable: catchable,
      sprite: img && img.src ? String(img.src) : "",
      slug: m ? m[1] : "",
    };
  }

  function askApp(info) {
    var payload = {
      name: info.name,
      types: info.types,
      rarity: info.rarity,
      location: info.location,
      sprite: info.sprite,
      slug: info.slug,
      catchable: true,
    };
    try {
      if (window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke) {
        return window.__TAURI__.core.invoke("request_hunt", { payload: payload });
      }
      if (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke) {
        return window.__TAURI_INTERNALS__.invoke("request_hunt", { payload: payload });
      }
    } catch (_) {}
    return null;
  }

  function sync() {
    try {
      injectStyle();
      var existing = document.getElementById(BUTTON_ID);
      var info = readPage();
      if (!info || !info.catchable) {
        if (existing) existing.remove();
        return;
      }
      if (existing && existing.getAttribute("data-eleon") === info.name) return;
      if (existing) existing.remove();
      var head = document.querySelector(".ehead");
      var actions = head ? head.querySelector(".ehead-actions") : null;
      if (!actions) return;

      var button = document.createElement("button");
      button.type = "button";
      button.id = BUTTON_ID;
      button.setAttribute("data-eleon", info.name);
      button.title = "Select " + info.name + " in Eleon Hunter";
      button.innerHTML =
        '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" ' +
        'stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
        '<circle cx="12" cy="12" r="7"/><circle cx="12" cy="12" r="2"/>' +
        '<path d="M12 2v4M12 18v4M2 12h4M18 12h4"/></svg>' +
        '<span>Hunt with Eleon Hunter</span>';
      button.addEventListener("click", function (event) {
        event.preventDefault();
        event.stopPropagation();
        button.disabled = true;
        var pending = askApp(info);
        if (pending && typeof pending.then === "function") {
          pending.then(null, function () { button.disabled = false; });
        } else {
          button.disabled = false;
        }
      });
      actions.insertBefore(button, actions.firstChild);
    } catch (_) {
      /* never break the page */
    }
  }

  sync();
  window.addEventListener("popstate", sync);
  window.addEventListener("hashchange", sync);
  setInterval(sync, 700);
})();

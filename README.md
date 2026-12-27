# Eleon Hunter

A desktop program for **Eleons** on Roblox that puts the Eleons wiki and a
catch macro in one window.

- **Wiki** — loads <https://eleonadventure.com/> live in the app window. On any
  Eleon page that shows where it can be found in the wild, a
  **Hunt with Eleon Hunter** button appears. Press it and the Hunter page opens
  with that Eleon already selected.
- **Hunter** — search every Eleon that can be caught in the wild, filter by
  type, and let the macro do the walking. If the search bar is empty it
  suggests the Mythics and Legendaries that can be caught.
- **One window** — sidebar with Wiki and Hunter, a close button for the
  sidebar, fullscreen (F11 or the top bar button), resizable, no File/View/Help
  menu bar.
- **F6 / F7** — start and stop from inside the game once an Eleon is selected
  on the Hunter page.
- **Chime** — when the target Eleon shows up, the hunter plays a chime and
  stops by itself.
- **Built-in updater** — **Check for updates** in the sidebar (or the green
  **Update vX** button that appears in the top bar) downloads the new setup
  file with a progress bar, runs it silently — no Next/Install clicks — and
  the new version opens by itself.

Built with Tauri 2: Rust for the window, the macro and the platform work, and
plain HTML/CSS/JS for the local UI.

![Eleon Hunter — Hunter page](docs/screenshot-hunter.png)

The screenshot shows the Hunter page in the browser preview; the cards use the
sprites from eleonadventure.com.

## What the macro does

1. You select an Eleon, stand in a grass patch in Eleons, and press **Play**
   (or **F6**).
2. It watches the screen for the orange **"!"** marker above wild Eleons. When
   it sees one, it walks toward it (turning the camera when nothing is in
   sight) and paces on the spot in the grass when there is nothing to walk to.
3. When a battle starts it clicks **Run**, then **Yes**.
4. It reads the Eleon's name from the *"Run away from ...?"* box.
   - **Not your target:** it clicks **Yes**, clicks **Continue**, waits for the
     cooldown (about 3.5 seconds) while doing random WASD movements so the game
     does not mark you as away, and starts again.
   - **Your target:** it clicks **No** (so the box stays open for you), plays
     the chime, and stops the macro.
5. If there was no normal (non-enraged) battle for 5 minutes, it walks back
   along the path it came from to the place of the last real encounter and
   tries again.

The first battle is ignored for the walk-back timer only when it is a normal
encounter; enraged encounters do not reset it. **F7** or **Stop** stops at any
time. The macro releases every key and mouse button when it stops.

Only catchable Eleons can be selected, so you cannot start the hunter for an
Eleon that does not appear in the wild.

## Quick start (Windows 10 / 11)

1. Download `EleonHunter-Setup-x64.exe` (installer) or
   `EleonHunter-Portable-x64.zip` (unzip and run `Eleon Hunter.exe`) from the
   [latest release](https://github.com/doomAWL2/EleonHunter/releases/latest).
   No Python or other runtime is needed. The release files are built on a
   Windows runner by [.github/workflows/release.yml](.github/workflows/release.yml).
   After that, the app updates itself (see [Updating](#updating)).
2. Start **Eleon Hunter**, open **Hunter**, pick a catchable Eleon.
3. Start Eleons on Roblox, stand in a grass patch, keep the game in front.
4. Press **F6** (or click **Play** in the app). Press **F7** (or **Stop**) to
   stop.

Notes for the game window:

- Use a 16:9 window at 1920x1080 or similar. The button positions are found by
  text, so most sizes work, but a standard window is safest.
- Run Roblox as a normal user. Do not run it as administrator, otherwise
  Windows blocks the macro's mouse and keyboard input.
- The button words (*Run*, *Yes*, *Continue*, *No*) and the Eleon name are read
  with the OCR that ships with Windows. The English OCR language pack is
  normally installed with Windows; if the status line says OCR is not ready,
  add it in Windows Settings → Time & language → Language & region → English →
  Language options → Optical character recognition.

## Data file and the wiki's terms

The Hunter's search list is `eleons.json` in the app data folder
(`%APPDATA%\com.eleonhunter.app\eleons.json`). The sidebar has an **Open data
folder** button. The format and an example are in
[data/README.md](data/README.md).

The bundled list has **all 51 Eleons that can be caught in the wild**, taken
from their pedia pages on eleonadventure.com (the same Eleons the site's
"Lives in" filter shows for an area): name, pedia number, types, rarity,
where it spawns, and a sprite link. Eleons that cannot be caught in the grass
(pure evolutions, the three starters, event eggs, Eleons not in the game yet)
are not in the list. When a newer app version ships a newer list, the app
backs up the local file to `eleons.backup.json` and writes the new one once.

- The **Wiki** tab is the live site, shown in the app window. The Hunt button
  is added to the page inside the app; nothing is copied from the page except
  the name, type, rarity, location and sprite link of the Eleon you press it on.
- **Sprites are not bundled.** Each entry links to the image on the site, for
  example `https://eleonadventure.com/images/eleons/puppetear.webp`, and the
  app loads it live, the same way a browser does. If a link does not load, the
  card shows a letter tile.
- Add or remove entries in the same format (see [data/README.md](data/README.md)).
- The Wiki's Hunt button works for **any** Eleon page that shows where it can
  be found in the wild, even if it is not in your `eleons.json`.

Note: eleonadventure.com asks people not to copy its tables or data collection
into other apps ([terms](https://eleonadventure.com/terms.txt)). The bundled
list is factual game data (names, types, spawn places); no images, pages or
descriptions from the site are stored in this repository. If the site owners
ask for the list to be removed, it will be.

## Updating

Eleon Hunter has its own updater; you do not need to download anything again.

- When a newer release exists on GitHub, a green **Update vX** button shows in
  the top bar. **Check for updates** in the sidebar does the same check by hand
  and opens the dialog. (The check runs quietly when the app starts.)
- **Update now** downloads `EleonHunter-Setup-x64.exe` into the temp folder.
  The dialog shows a progress bar with the downloaded size in MB.
- Then the setup runs with the flags `/S /UPDATE /R` (silent: no Next or
  Install clicks, update in place, start the app again when done). The old
  window closes; the new version opens by itself. Your data file and your
  selected settings stay.
- The setup installs the normal (current-user) version to
  `%LOCALAPPDATA%\Eleon Hunter`, so no administrator prompt appears. If you
  run the portable exe, the update switches you to that installed copy.
- If the download fails (no internet, GitHub down), the dialog says why and
  you can press **Try again**. The old version keeps working.

## Why this is not malware

Game macros can look suspicious to scanners, so this project is built to be
boring on purpose:

- **Readable source.** Rust and plain JavaScript. No obfuscated code, no packed
  executable, no embedded binary blobs or base64 screenshots.
- **Small, visible network use.** No analytics, no telemetry, no hidden
  requests. The app talks to the network in three places only: the wiki
  webview loading eleonadventure.com (with its fonts/ads, like a normal
  browser), the Hunter loading the sprite images linked in `eleons.json` from
  eleonadventure.com, and the updater: it asks GitHub for the latest release
  of this repository, and only accepts a setup file whose link starts with
  `https://github.com/doomAWL2/EleonHunter/releases/download/`. The UI font is
  bundled in the app.
- **No files touched outside the app's own data folder and the temp folder.**
  It reads and writes `eleons.json` in its data folder; the updater saves the
  setup file to `%TEMP%\EleonHunter-Setup-x64.exe` and runs it.
- **Normal input only.** It sends ordinary keyboard and mouse input
  (`SendInput`) and reads the screen pixels with GDI and Windows OCR.
- **Narrow permissions.** The remote wiki page may call exactly one command,
  `request_hunt`, which only selects an Eleon name in the local UI. Every other
  command is available to the local UI only (see
  `src-tauri/capabilities/`).
- **Easy to audit.** The hunt loop is one file:
  [crates/eleon-core/src/engine.rs](crates/eleon-core/src/engine.rs).

It is still a macro for an online game. Use it at your own risk and follow the
game's rules.

## Build from source

Requirements: Node.js 20+, Rust (stable) with the MSVC toolchain on Windows,
and Microsoft Edge WebView2 (already on Windows 10/11).

```bash
npm install
npm run tauri dev      # run the app with hot reload
npm run tauri build    # make the installers (NSIS / MSI) in src-tauri/target/release/bundle
```

The Tauri CLI is installed by `npm install`. The UI can also be opened alone
in a browser with `npm run dev` (port 3000); it then uses a small built-in mock
instead of the Rust side, so you can look at the layout without building the
app.

### Project layout

| Path | What it is |
|------|------------|
| `src/`, `index.html` | Local UI: top bar, sidebar, Hunter page, type icons (SVG), mock bridge for the browser preview. |
| `src-tauri/src/lib.rs` | Window, the two webviews (local UI + live wiki), layout, F6/F7 hotkeys, commands, catalog loading. |
| `src-tauri/src/wiki.js` | Script injected into the live wiki page: reads the current Eleon and adds the Hunt button only when the page shows a wild location. |
| `crates/eleon-core/src/` | Macro core: `engine.rs` (hunt loop), `vision.rs` (pixel checks), `name.rs` (name matching), `trail.rs` (walk-back), `sound.rs` (chime), `win/` (screen capture, input, OCR, audio). |
| `src-tauri/data/eleons.json` | Starter catalog copied to the app data folder on first start. |
| `scripts/make_icons.py` | Generates the app icons (no image libraries needed). |

### Tests

```bash
cargo test --manifest-path crates/eleon-core/Cargo.toml
```

The pure parts (name matching, walk-back trail, "!" marker detection, grass
detection, chime synthesis) have unit tests and run on any platform. The
Windows-only parts (screen capture, input, OCR, audio) are type-checked with
`cargo check --target x86_64-pc-windows-msvc`.

## How the macro finds things

| Thing | How |
|-------|-----|
| "!" marker | Orange colour blobs in the game view; a tall bar with a small dot under it. |
| Grass | Green pixels with edge texture, checked in 8 directions around the character. |
| Run / Yes / Continue / No | Windows OCR over the screen area where each button appears; clicks the centre of the word. |
| Eleon name | Windows OCR over the *"Run away from ...?"* box, compared with the target using a fuzzy match (60% or a substring match counts). |
| Enraged | Windows OCR over the name panel in the top right. |
| Stuck | Small screenshots are compared once per second; no change means it backs off. |

The auto-walk never claims to be perfect. If something on screen cannot be
read, the macro stops and tells you why instead of clicking blindly.

## License

[GNU Affero General Public License v3.0 or later](LICENSE).

Eleon Hunter is a fan-made tool. It is not affiliated with or endorsed by
Eleon Co. or Eleons Wiki. Eleons, its names and artwork belong to Eleon Co.
Eleons Wiki content belongs to eleonadventure.com.

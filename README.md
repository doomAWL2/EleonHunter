# Eleon Hunter

**Download page:** [Installer, Portable zip and a link to this source code](https://doomawl2.github.io/EleonHunter/).

A desktop program for **Eleons** on Roblox that puts the Eleons wiki and a
catch macro in one window.

> **Eleon Hunter is a macro, not an exploit.** It sends normal keyboard and
> mouse input (Windows `SendInput`) and reads the screen (pixels and Windows
> OCR), the same way a person at the keyboard does. It does not inject code
> into Roblox, does not hook Roblox or any other program, does not read or
> write game memory, and uses no executors, scripts or game files. Everything
> it knows comes from the screen and from the public wiki. It works nothing
> like a Roblox exploit and cannot run scripts.

- **Wiki** — loads <https://eleonadventure.com/> live in the app window. On any
  Eleon page that shows where it can be found in the wild, a
  **Hunt with Eleon Hunter** button appears. Press it and the Hunter page opens
  with that Eleon already selected.
- **Hunter** — shows all 52 Eleons that can be caught in the wild at once,
  sorted by rarity (Common, Rare, Legendary, Mythical, Epic, Limited) and then
  by name A to Z. Pick up to **2 type** chips at a time (Eleons with either
  type), click rarity chips on or off (Common, Rare, Legendary, Mythical, Epic,
  Limited, or **All rarities** to turn them all on or off), search by name, and
  let the macro do the walking.
  **Pick up to 4 Eleons at once** as targets: click a card to add it, click it
  again (or press × in the Targets list) to take it out. The hunt stops for
  any of them.
- **Saved routes and route recorder** — the Hunter page has a **Saved
  routes** box: the list of your routes, **New route** and **Delete**, plus
  the walking choice **In the grass** (normal pacing) or **Saved route**.
  Recording uses the Start and Stop keys (F6 and F7 by default) as **Record**
  and **Stop recording**: with **no saved route selected** (for example on a
  fresh install) the big buttons are **Record** and **Stop recording**, and
  pressing **New route** makes them do that even when a saved route is picked.
  Walk a loop yourself in Roblox (for example a circle around your hunting
  spot; WASD and the mouse, hold the right mouse button to turn the camera),
  press the Stop key, give the route a name and press **Save route**. With
  **Saved route** on, the hunter **repeats that route in a loop** and starts
  again from the first step after the last step. If it sees a **!** or clock
  marker on the way, it leaves the loop and walks to it, and afterwards
  repeats the moves it made off the route in reverse (opposite keys, opposite
  camera turns) to stand on the route spot again, then carries on with the
  route step it was in and the loop continues. A wall that blocks a route step
  is stepped around. Routes are saved in `routes.json` (up to 30); pick one in
  the list, or press **Delete** to remove it.
- **Shiny protection** — when the wild Eleon's name text says **Shiny**
  (also *Shiny Enraged* or *Enraged Shiny*), the hunt stops with the chime and
  keeps the battle box open for you, even if the Eleon is not one of your
  targets. Eleon Hunter reads the screen only (pixels and Windows OCR); it
  does not read game memory or the game model, so a shiny is only spotted
  when the game's own text says Shiny. This can be turned off in Settings.
- **Discord alerts** — in Settings you can paste a Discord webhook URL, type
  your Discord username and your Roblox username (optional; not case
  sensitive) and turn on **Send hunt reports to Discord**. A short message
  goes to that channel when a hunt starts and when it ends (found, shiny,
  paused or stopped), with the targets, encounter count and hunt time. When
  an Eleon is found, the message is a card with the Eleon's sprite (the same
  wiki link the Hunter list uses), rarity, place, encounters, time and
  “found by” you. Your Roblox display name is looked up on the Roblox website
  and shown as Display[Username]. When the app can find your Discord user
  from your username (or you add your Discord user ID), the found and paused
  messages ping you. **Test webhook** sends one message right away.
- **Save log** — the **Save log** button above the Activity log writes the log
  to `eleon-hunter-log-*.txt` in the app data folder and shows the full path.
- **Hunt stats and past hunts** — a small always-on-top bar over the game
  shows the time, encounters, encounters per hour and the targets while a hunt
  runs. Every finished hunt (found, stopped or paused) is saved in
  `hunts.json` and listed under **Past hunts** on the Hunter page.
- **One window** — sidebar with Wiki, Hunter and Settings, a close button for
  the sidebar, fullscreen (F11 or the top bar button), resizable, no
  File/View/Help menu bar. **Ctrl+1 / Ctrl+2 / Ctrl+3** jump to Hunter, Wiki
  and Settings. The sidebar always shows the page that is really open, also
  when the tray menu or the start page changed it. The window title and the
  tray tooltip show the live hunt state (for example *Hunting Swordvereign
  (12 encounters)* or *Found Swordvereign!*), so you can see it from the
  taskbar while the wiki page is open.
- **Wiki page controls** — on the Wiki page the top bar shows **Back**,
  **Reload** and **Open in browser** buttons for the live wiki page.
- **Keybinds (Start and Stop)** — F6 and F7 by default. What they do follows
  the **Saved routes** box: with **no saved route selected** (or after **New
  route**) the Start key records a route and the Stop key stops the recording;
  with a saved route selected they start and stop the hunt. The big buttons
  show the same (**Record** / **Stop recording** or **Play** / **Stop**).
  Change the keys in **Settings**: click Change, press the new key (for example
  Numpad 3 or Page Down), then press **Confirm** or **Cancel**. The new keys
  show on the buttons and in the notes, and they work for recording too. The
  recorder never writes the Start or Stop key into a route, whatever keys you
  pick (even W, A, S or D). They are saved in `settings.ini`, so they stay
  through updates.
- **Tray icon** — the minimize button and the X button hide the window to the
  tray (both can be turned off in Settings). With **close to tray** off, the X
  button quits the app completely, tray icon and stats bar included. With
  **minimize to tray** off, the minimize button works like any normal window.
  Right-click the tray icon for **Wiki**, **Hunter**, **Settings**, **Edit
  Eleon data** and **Exit**; left-click opens the window.
- **Settings page** — keybinds, tray behavior, the start page, the chime and its
  volume, walk-back on/off and minutes, keep the screen awake while hunting,
  pause when not sure what it found, anti-AFK Jump on/off and minutes, **stop
  and alert on shiny Eleons** (on by default), **also stop for these rarities**
  (Common, Rare, Legendary, Mythical, Epic, Limited), Discord alerts (on/off and webhook
  URL), the stats overlay on/off, and the update check on start. Every change
  saves by itself.
  The page reads the settings file again every time it opens, shows
  `· saved HH:MM:SS` next to the file path, and **Reset to defaults** puts
  every setting back.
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
   (or the Start key, F6 by default).
2. It watches the screen for the orange **"!"** marker above wild Eleons. When
   it sees one, it walks toward it (turning the camera when nothing is in
   sight).
   - **Clock / countdown markers:** a little clock or countdown (3, 2, 1 or a
     clock icon) over the grass shows how long until that spot turns into a
     **"!"**. The hunter walks to it too and waits there for the **"!"** to
     appear. A real **"!"** always comes first.
   - **Stays in the grass patch:** when there is nothing to walk to, it paces
     with short steps and rests. It only steps where the ground is green, the
     camera turns only while it stands still, and after a few seconds it walks
     back along its own steps to the spot it came from. So it does not wander
     out of the patch or into a portal.
   - **Saved route instead:** with **Walking** set to **Saved route**, the
     hunter walks the saved steps in order and **repeats them in a loop**: after
     the last step it starts again from the first step. Record a closed loop
     (for example a circle around your hunting spot). If it sees a **!** or
     clock marker on the way, it leaves the route and walks to it. Everything
     it walks from that moment on (to the marker, through the battle and the
     cooldown) is remembered, and when the marker is done it replays those
     moves newest first with the keys swapped (W↔S, A↔D) and the camera turns
     reversed (for example 2 s of W forward, then 2 s of S back). That puts it
     back on the route spot it left, then it finishes the part of the route
     step it was in and keeps looping. A battle that starts on the route or on
     the way back pauses the step; the rest of the step is walked after that
     battle with the same camera heading, and the loop continues. In Saved
     route mode the hunter stands still during the short cooldown after a
     battle and does not use the 5-minute walk-back, so it stays on the loop.
     When held keys do not change the screen for 2 s, a wall is in the way: the
     hunter backs off, steps sideways around it and carries on with the step.
     Start the hunt where you started the recording, facing the same way.
3. When a battle starts it clicks **Run**, then **Yes**. It clicks the middle
   of each button (the centre of the button text found by OCR), not its side:
   the mouse moves there, waits a little longer, moves a few pixels and back,
   then clicks. If the Yes box does not show up, it clicks **Run** again (up
   to 8 tries). A one-letter OCR slip on a button word (*Ves* for *Yes*,
   *Continuo* for *Continue*) still counts, and each button area is read in a
   few image versions.
4. It reads the Eleon's name from the *"Are you sure you want to run away
   from ...?"* box. If that text cannot be read, it reads the wild Eleon's
   name from the top-right battle panel instead.
   - **Not your target:** it clicks **Yes**, clicks **Continue** (its middle,
     with the same longer settle), waits for the
     cooldown (about 3.5 seconds) with short pacing steps on the grass so the
     game does not mark you as away, and starts again. The hunter knows the name of
     every catchable Eleon in your data file, so another Eleon that looks a bit
     like a target (for example **Merringe** and **Serrukey**) counts as “not
     your target” and is run from.
   - **Your target** (any of the picked Eleons, and any Eleon with a rarity
     chosen under **Also stop for these rarities**): it clicks **No** (so the
     box stays open for you), plays the chime, and stops the macro.
   - **Shiny** (the name text starts with *Shiny*, for example *Shiny
     Puppetear*, *Shiny Enraged Puppetear* or *Enraged Shiny Puppetear*, or
     the battle panel says *Shiny*): with **Stop and alert on shiny Eleons** on
     (default), it is treated as a target: it clicks **No**, plays the chime
     and stops, even if the Eleon is not one of your targets. The log shows
     `FOUND SHINY <name>!`. Enraged Eleons are still run from. The game does
     not always print the word *Shiny*, and Eleon Hunter reads only the screen,
     so a shiny is spotted only when the text says so.
   - **Not sure** (the name could not be read, has 1–2 letters, or is only a
     few letters off a target and does not match any other Eleon in your data
     file, or is at least 45% like a target while matching no other Eleon):
     the macro reads the name again, up to 4 times with a short wait in
     between (it also reads the top-right battle panel). If it is still not
     sure, then with **Pause when not sure what it found** on (default) it
     clicks nothing, plays a two-tone warning and stops with the box open so
     you can look at it.
5. **Anti-AFK:** when you give no keyboard or mouse input for a while (5
   minutes by default), it taps Space (Jump) once so Roblox does not kick you
   from the server. Any input from you resets the wait; it can be turned off.
6. In **In the grass** mode: if there was no normal (non-enraged) battle for
   the time set in Settings (5 minutes by default), it walks back along the
   path it came from to the place of the last real encounter and tries again.
   This can be turned off. The walk back replays at most the newest 2 minutes
   of moves. In **Saved route** mode the route loop itself is the walk, so
   this walk-back does not run.

The first battle is ignored for the walk-back timer only when it is a normal
encounter; enraged encounters do not reset it. The Stop key or **Stop** stops at any
time. The macro releases every key and mouse button when it stops. When
Discord alerts are on, the app sends a start message and one end message
(found, shiny, paused or stopped).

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

The bundled list has **all 52 Eleons that can be caught in the wild**, taken
from their pedia pages on eleonadventure.com (the same Eleons the site's
"Lives in" filter shows for an area): name, pedia number, types, rarity,
where it spawns, and a sprite link. Eleons that cannot be caught in the grass
(pure evolutions, the three starters, event eggs, Eleons not in the game yet)
are not in the list. When a newer app version ships a newer list, the app
backs up the local file to `eleons.backup.json` and writes the new one once.

The limited New Year's event Eleon **Popver** (Epic rarity in the game,
Electric type, anywhere in Lush Longtrail) is in the list under the new
**Limited** rarity. The new **Epic** rarity tier is there too, empty for now,
for when more Epic Eleons are added.

- The **Wiki** tab is the live site, shown in the app window. The Hunt button
  is added to the page inside the app; nothing is copied from the page except
  the name, type, rarity, location and sprite link of the Eleon you press it on.
- **Sprites load from the site.** Each entry links to the image on the site,
  for example `https://eleonadventure.com/images/eleons/puppetear.webp`, and
  the app loads it live, the same way a browser does. If a link does not load,
  the card shows a letter tile. Popver's sprite ships inside the app
  (`bundled/popver.png`) because the wiki has no image for it yet.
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
- The dialog opens over every page, the Wiki page included: the live wiki
  page steps aside while the dialog is open and comes back when it closes.
- If the download fails (no internet, GitHub down), the dialog says why and
  you can press **Try again**. The old version keeps working.

## Settings

The **Settings** page (in the sidebar and in the tray menu) has five cards:

- **Keybinds** — **Start hunt** (F6) and **Stop hunt** (F7). Click **Change**,
  press the key you want, then press **Confirm** (or **Cancel**). Esc, F11,
  Shift/Ctrl/Alt, mouse buttons and the lock keys cannot be used. Start and
  Stop must be different keys.
- **Window and tray** — minimize to tray, close button hides to tray, and the
  page to open on start (Hunter or Wiki).
- **Hunting** — chime on or off, chime volume, walk back after no encounter
  (on/off and 1–30 minutes), pause when not sure, anti-AFK Jump, **stop and
  alert on shiny Eleons** (on by default), **also stop for these rarities**,
  and keep the screen awake while hunting.
- **Discord alerts** — send hunt reports on or off, the webhook URL with
  **Save URL** and **Test webhook**, and your names with **Save names**:
  **Your Discord username** (pinged in the found and paused messages when the
  app can find your Discord user), **Your Roblox username** (the app looks up
  your display name on the Roblox website and shows you as Display[Username]),
  and **Discord user ID** (optional; only needed when the ping does not work).
  Names are not case sensitive. Only Discord webhook links
  (`https://discord.com/api/webhooks/…`) are saved. In
  Discord: Edit Channel, Integrations, Webhooks, New Webhook, Copy Webhook
  URL. For the ID: in Discord turn on Settings, Advanced, Developer Mode,
  right-click your name, Copy User ID. The app never reads your names from
  Roblox; it only looks up the public display name of the username you type.
- **Updates** — check for updates when Eleon Hunter starts.

Every change saves at once to a plain text INI file:
`%APPDATA%\com.eleonhunter.app\settings.ini`, next to `eleons.json`, so the
updater never touches it. A `settings.json` from older versions is read once
and moved into `settings.ini` automatically.

```ini
[keys]
start_key=117
start_label=F6

[hunt]
chime=true
chime_volume=70
shiny_alert=true

[alerts]
discord_alerts=false
discord_webhook=
discord_name=
roblox_name=
roblox_display=
discord_id=
```

`roblox_display` is filled in by the app (the display name it looked up on
the Roblox website). A `player_name` line from v0.5.1 is read once and used
as both usernames.

The Settings page shows this path and the file's save time at the top, and
the Activity log shows the path and a one-line summary (start page, close to
tray, minimize to tray) when the app starts. Each save is written straight to
the file, read back, and compared with what the page asked for: if the write
is blocked or the file does not keep the change, the page shows an error in
red and switches back to what the file really has. A save that takes longer
than 8 seconds also shows an error instead of hanging. The last good file is
kept as `settings.bak.ini`. Missing or mistyped lines fall back to the default
value. Delete the file, or press **Reset to defaults**, to go back to the
defaults. The tray menu's **Edit Eleon data** opens the same folder. You can
read or change the settings there by hand while the app is closed.

Only one copy of Eleon Hunter runs at a time. Starting the exe again brings
the window of the running copy to the front instead of starting a second
hunter (or a second tray icon).

## Why this is not malware

Game macros can look suspicious to scanners, so this project is built to be
boring on purpose:

- **A macro, not an exploit.** It clicks and presses keys with normal Windows
  input (`SendInput`) and reads the screen with GDI and Windows OCR. It does
  not inject code into any program, does not install a hook or a driver, does
  not open another program's memory, does not use executors, scripts or
  Roblox files, and cannot run code inside Roblox. It works like a person at
  the keyboard who looks at the screen.
- **Readable source.** Rust and plain JavaScript. No obfuscated code, no packed
  executable, no embedded binary blobs or base64 screenshots.
- **Small, visible network use.** No analytics, no telemetry, no hidden
  requests. The app talks to the network in four places only: the wiki
  webview loading eleonadventure.com (with its fonts/ads, like a normal
  browser), the Hunter loading the sprite images linked in `eleons.json` from
  eleonadventure.com, the updater: it asks GitHub for the latest release of
  this repository, and only accepts a setup file whose link starts with the
  release download address of this repository (`…/releases/download/`), the
  Roblox website (`users.roblox.com`) when you press **Save names** with a
  Roblox username, to read its public display name, and, only when you turn on
  Discord alerts and save a webhook URL, the hunt reports to that Discord
  webhook (`discord.com`, `discordapp.com`, `canary.discord.com` or
  `ptb.discord.com`) plus, when you set a Discord username, the Discord API
  on the same host to find your Discord user id for the ping (the server's
  public widget list, or your saved Discord user ID). No other site gets a
  request. The UI font is bundled in the app.
- **No files touched outside the app's own data folder and the temp folder.**
  It reads and writes `eleons.json`, `routes.json` and the saved
  `eleon-hunter-log-*.txt` logs in its data folder; the updater saves the setup
  file to `%TEMP%\EleonHunter-Setup-x64.exe` and runs it. Route recording uses
  Windows Raw Input to read WASD keys and mouse movement while you walk; it
  only runs while a route is recording (between **Record** and **Stop
  recording**), and the Start and Stop keys are left out. The usernames
  in the Discord card are typed in Settings; the app does not read them from
  Roblox or game memory. It sends no Roblox password, cookie or token.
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
| `crates/eleon-core/src/` | Macro core: `engine.rs` (hunt loop), `vision.rs` (pixel checks), `name.rs` (name matching and shiny labels), `route.rs` (route steps), `trail.rs` (walk-back), `sound.rs` (chime), `win/` (screen capture, input, OCR, audio, `recorder.rs` Raw Input route recorder). |
| `src-tauri/src/routes.rs`, `webhook.rs` | Saved routes file (`routes.json`) and the Discord webhook sender (WinHTTP in the Windows build). |
| `src-tauri/data/eleons.json` | Starter catalog copied to the app data folder on first start. |
| `scripts/make_icons.py` | Generates the app icons (no image libraries needed). |

### Tests

```bash
cargo test --manifest-path crates/eleon-core/Cargo.toml
```

The pure parts (name matching and shiny labels, route cleaning, walk-back
trail, "!" marker detection, clock / countdown detection, grass detection,
chime synthesis, saved route file, webhook URL check, Display[Username]
label, message text and the Roblox and Discord answer parsing) have unit
tests and run on any platform. The
Windows-only parts (screen capture, input, OCR, audio, Raw Input route
recorder, WinHTTP webhook POST/GET) are type-checked with
`cargo check --target x86_64-pc-windows-msvc`.

## How the macro finds things

| Thing | How |
|-------|-----|
| "!" marker | Orange colour blobs in the game view; a tall bar with a small dot under it. |
| Clock / countdown | A small white (or orange) clock or digit floating over green ground in the play area of the screen. White text, the HUD, tiny flowers and the player do not count. It is followed like the "!" while that spot is coming back. |
| Grass | Green ground (short or tall), checked in 8 directions around the character, near and a bit further out. Stone, purple walls, tan paths, water and flowers do not count. |
| Stay in the patch | Pacing is short steps with rests, on green ground only; the camera turns only while standing still. Every few seconds the hunter replays its steps backwards to the spot it came from. |
| Run / Yes / Continue / No | Windows OCR over the screen area where each button appears; the click goes to the centre of the word's box (middle of the button, not its side) after a longer settle: move there, wait, wiggle a few pixels and back, click. |
| Eleon name | Windows OCR over the *"Are you sure you want to run away from ...?"* box (the top-right battle panel is a fallback). The read is compared with your targets (60% or a substring counts as a match) and with every catchable Eleon in your data file; a closer known Eleon wins, and the rest uses similarity plus letter-change distance to the closest target. |
| Enraged | Windows OCR over the name panel in the top right. |
| Shiny | The word *Shiny* before the name (in the run-away box or the top-right battle panel, in any order with *Enraged*); the target match uses the name without *Shiny* and *Enraged*. Eleon Hunter cannot read the game model's skin (that needs game memory), so it cannot spot a shiny that has no *Shiny* text on screen. |
| Saved route | Steps recorded with Windows Raw Input while you walk: WASD keys held, seconds, and camera turn in pixels while the right mouse button is held. The Start and Stop keys from Settings are never written into a route. The hunter replays the steps in order with the same key and mouse input it uses for walking and repeats them in a loop. If a **!** or clock marker takes it off the route, it records the moves it makes (the cooldown after a battle is spent standing still) and replays them in reverse (opposite keys, opposite camera turns) to return to the route spot, then carries on with the time that was left of the step it was in. A battle that starts while it walks the route or walks back pauses the step and the rest is walked after the battle, with the same camera heading. A route step blocked by a wall is stepped around. |
| Stuck | Small screenshots are compared once per second while keys are held. On the saved route (and on the way back to it), 2 s with no change on screen means a wall: the hunter backs off, turns the camera, walks a short step sideways, turns the camera back and carries on with the rest of the step. While walking to a marker in the grass, no change means it backs off and, if it keeps hitting the same wall, turns the camera and walks another way. When no grass is in view for a few seconds while pacing, it takes a short step forward to get out of a corner or a wall. |

The auto-walk never claims to be perfect: the route walk back puts the hunter
back on the recorded spot only as long as the game moves the same way it did
when the moves were recorded, and the game can still block a step, a lag
spike or a respawn can move you. If something on screen cannot be read, the
macro stops and tells you why instead of clicking blindly. A short
screen capture error (a fullscreen switch, a locked screen) is retried for a
few seconds before the hunt gives up, and an unexpected error inside the hunt
releases every key and mouse button.

## License

[GNU Affero General Public License v3.0 or later](LICENSE).

Eleon Hunter is a fan-made tool. It is not affiliated with or endorsed by
Eleon Co. or Eleons Wiki. Eleons, its names and artwork belong to Eleon Co.
Eleons Wiki content belongs to eleonadventure.com.

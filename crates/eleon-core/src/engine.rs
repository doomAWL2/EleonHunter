//! The hunt loop: look for "!", walk to it, read the battle, run from wrong
//! Eleons, and stop with a chime when the target shows up.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::name;
use crate::rng::Rng;
use crate::sound;
use crate::vision::{self, Frame};
use crate::win::{audio, focus, input, ocr, power, screen};

pub const VOLUME: f32 = 0.7; // chime volume, 0 to 1
pub const STUCK_LEVEL: f32 = 2.0; // raise if it keeps walking into walls
pub const GRASS_LEVEL: f32 = 0.3; // higher = fussier about what counts as grass
pub const TURN_SPEED: f32 = 220.0; // camera turn while searching, pixels per second
/// Seconds to back off when a wall blocks the way to a marker.
pub const UNSTUCK_BACK: f32 = 0.28;
/// Seconds of pacing before the direction flips (A+S becomes D+W, and back).
pub const PACE_FLIP_SECONDS: f32 = 5.0;
/// Seconds with no grass in view while pacing before stepping out of a corner.
pub const GRASS_LOST_SECONDS: f32 = 2.5;
/// Seconds to walk to and wait at a clock marker before looking elsewhere.
pub const TIMER_WAIT: f32 = 10.0;
/// Seconds to leave clock markers alone after that wait ran out.
pub const TIMER_REST: f32 = 4.0;
/// Seconds to give the battle screen to close after an escape.
pub const AFTER_BATTLE_WAIT: f32 = 0.45;
/// Seconds of one A/D tap while walking in place on a clock marker.
pub const JITTER: f32 = 0.11;
/// Seconds between the A/D taps.
pub const JITTER_GAP: f32 = 0.10;
/// How many times the name is read again before the hunt pauses.
pub const NAME_TRIES: u32 = 4;

/// Where each button appears on screen: left, top, right, bottom (0..1).
const RUN_AREA: (f32, f32, f32, f32) = (0.6, 0.6, 1.0, 1.0);
const YES_AREA: (f32, f32, f32, f32) = (0.25, 0.2, 0.8, 0.8);
const CONT_AREA: (f32, f32, f32, f32) = (0.35, 0.5, 0.9, 0.95);

/// Messages the hunt thread sends to the app.
#[derive(Clone, Debug)]
pub enum HuntEvent {
    Log(String),
    Encounters(u32),
    /// What the hunter is doing right now ("Looking around", "Waiting for the !", ...).
    Phase(String),
    Finished {
        found: bool,
        /// True when the hunt stopped because it was not sure what it found.
        paused: bool,
        target: String,
        reason: String,
    },
}

/// Options for one hunt, taken from the app settings.
#[derive(Clone, Debug)]
pub struct HuntOptions {
    /// Play the chime when the target is found.
    pub chime: bool,
    /// Chime volume, 0.0 to 1.0.
    pub chime_volume: f32,
    /// Keep the screen and PC awake while hunting.
    pub keep_awake: bool,
    /// Pause while another window (not the game) is in front.
    pub focus_guard: bool,
    /// Stop with a warning noise when the name read from the box is unclear.
    pub pause_unclear: bool,
    /// Press Space (Jump) when the user gives no input for a while.
    pub anti_afk: bool,
    /// Seconds without user input before the anti-AFK Jump press.
    pub anti_afk_seconds: f32,
    /// Stop and chime when a Shiny Eleon shows up, even if it is not a target.
    pub shiny_alert: bool,
    /// Names of all Eleons that can be caught in the wild. Used to tell an
    /// unclear read from a different Eleon that looks a bit like a target.
    pub known_names: Vec<String>,
}

impl Default for HuntOptions {
    fn default() -> Self {
        HuntOptions {
            chime: true,
            chime_volume: VOLUME,
            keep_awake: true,
            focus_guard: true,
            pause_unclear: true,
            anti_afk: true,
            anti_afk_seconds: 300.0,
            shiny_alert: true,
            known_names: Vec::new(),
        }
    }
}

/// Handle used to stop a running hunt.
pub struct HuntControl {
    stop: Arc<AtomicBool>,
}

impl HuntControl {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// "merringe" -> "Merringe" for log lines.
fn title_case(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

enum Halt {
    Stopped,
    Message(String),
    /// Stopped because the name read from the box was unclear.
    Unclear(String),
}

enum BattleEnd {
    Escaped,
    Found(String),
}

type Sink = Arc<dyn Fn(HuntEvent) + Send + Sync>;

/** Start hunting for `target` on a background thread with the default options. */
pub fn start(target: &str, sink: impl Fn(HuntEvent) + Send + Sync + 'static) -> Result<HuntControl, String> {
    start_with(&[target.to_string()], sink, HuntOptions::default())
}

/// Start hunting for any Eleon in `targets` on a background thread.
pub fn start_with(
    targets: &[String],
    sink: impl Fn(HuntEvent) + Send + Sync + 'static,
    options: HuntOptions,
) -> Result<HuntControl, String> {
    let mut wanted: Vec<String> = Vec::new();
    for target in targets {
        let target = name::normalize(target);
        if !target.is_empty() && !wanted.contains(&target) {
            wanted.push(target);
        }
    }
    if wanted.is_empty() {
        return Err("Pick a catchable Eleon first.".to_string());
    }
    let options = HuntOptions {
        chime_volume: options.chime_volume.clamp(0.0, 1.0),
        anti_afk_seconds: if options.anti_afk {
            options.anti_afk_seconds.clamp(20.0, 3600.0)
        } else {
            0.0
        },
        ..options
    };
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let sink: Sink = Arc::new(sink);
    let sink_thread = sink.clone();
    std::thread::Builder::new()
        .name("eleon-hunt".to_string())
        .spawn(move || {
            if options.keep_awake {
                power::keep_awake(true);
            }
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut hunt = Hunt::new(wanted.clone(), stop_thread, sink_thread.clone(), options.clone());
                hunt.run()
            }));
            if options.keep_awake {
                power::keep_awake(false);
            }
            if result.is_err() {
                // An unexpected error inside the hunt must never leave a key
                // or mouse button held down.
                input::release_all();
            }
            let (found, paused, target, reason) = match result {
                Ok(done) => done,
                Err(_) => (
                    false,
                    false,
                    String::new(),
                    "The hunter hit an unexpected error and stopped.".to_string(),
                ),
            };
            sink_thread(HuntEvent::Finished {
                found,
                paused,
                target,
                reason,
            });
        })
        .map_err(|e| format!("Could not start the hunter: {e}"))?;
    Ok(HuntControl { stop })
}

struct Hunt {
    targets: Vec<String>,
    stop: Arc<AtomicBool>,
    sink: Sink,
    options: HuntOptions,
    screen: (i32, i32),
    held: Vec<char>,
    turning: bool,
    rng: Rng,
    encounters: u32,
    next_wander: Instant,
    /// When the keys of the current pacing tap or jitter tap are let go.
    pace_stop: Option<Instant>,
    /// Last phase sent to the app ("Looking around", "In battle", ...).
    phase: String,
    /// True while the hunt waits for the game window to come back to front.
    focus_paused: bool,
    /// Last time the front window was checked.
    focus_checked: Instant,
    /// Until when a clock marker is walked to and waited at.
    timer_until: Option<Instant>,
    /// Until when clock markers are left alone.
    timer_ignore_until: Instant,
    timer_logged: bool,
    /// True once a clock marker is the target and no "!" has shown yet.
    timer_waiting: bool,
    /// Next A/D tap time and which key (true = D) while walking in place.
    jitter_next: Instant,
    jitter_right: bool,
    /// Pacing direction: 0 up-right, 1 down-right, 2 down-left, 3 up-left.
    /// It flips to the opposite every few seconds so the hunter walks back.
    pace_diag: usize,
    /// Seconds spent pacing since the last direction flip.
    pace_seconds: f32,
    /// First moment no grass was in view while pacing (None = grass in view).
    grass_lost: Option<Instant>,
    /// Last time the user touched the keyboard or mouse.
    last_user: Instant,
    /// Last time the anti-AFK Jump was pressed.
    last_afk: Instant,
    /// Last Windows input tick that was looked at.
    seen_input: u32,
}

impl Hunt {
    fn new(targets: Vec<String>, stop: Arc<AtomicBool>, sink: Sink, options: HuntOptions) -> Self {
        screen::init_dpi();
        let now = Instant::now();
        let mut rng = Rng::from_time();
        let pace_diag = rng.below(4) as usize;
        let jitter_right = rng.below(2) == 0;
        Hunt {
            targets,
            stop,
            sink,
            options,
            screen: screen::screen_size(),
            held: Vec::new(),
            turning: false,
            rng,
            encounters: 0,
            next_wander: now,
            pace_stop: None,
            phase: String::new(),
            focus_paused: false,
            focus_checked: now - Duration::from_secs(1),
            timer_until: None,
            timer_ignore_until: now,
            timer_logged: false,
            timer_waiting: false,
            jitter_next: now,
            jitter_right,
            pace_diag,
            pace_seconds: 0.0,
            grass_lost: None,
            last_user: now,
            last_afk: now,
            seen_input: input::last_input_tick(),
        }
    }

    fn log(&self, message: &str) {
        (self.sink)(HuntEvent::Log(message.to_string()));
    }

    /// Tell the app what the hunter is doing now, when it changed.
    fn set_phase(&mut self, phase: &str) {
        if self.phase != phase {
            self.phase = phase.to_string();
            (self.sink)(HuntEvent::Phase(self.phase.clone()));
        }
    }

    fn check(&self) -> Result<(), Halt> {
        if self.stop.load(Ordering::SeqCst) {
            Err(Halt::Stopped)
        } else {
            Ok(())
        }
    }

    /// Wait while another window (not the game) is in front, so keys and
    /// clicks never go to the wrong program. Keys are let go at once. The
    /// front window is only asked a few times a second to keep it cheap.
    fn ensure_focus(&mut self) -> Result<(), Halt> {
        if !self.options.focus_guard {
            return Ok(());
        }
        let now = Instant::now();
        if !self.focus_paused && now.duration_since(self.focus_checked) < Duration::from_millis(200) {
            return Ok(());
        }
        self.focus_checked = now;
        if focus::game_in_front() {
            if self.focus_paused {
                self.focus_paused = false;
                self.log("Roblox is back in front. Continuing.");
            }
            return Ok(());
        }
        self.stop_moving();
        if !self.focus_paused {
            self.focus_paused = true;
            self.log("Paused: Roblox is not the front window. Click the game to continue.");
        }
        loop {
            self.check()?;
            std::thread::sleep(Duration::from_millis(200));
            self.focus_checked = Instant::now();
            if focus::game_in_front() {
                self.focus_paused = false;
                self.log("Roblox is back in front. Continuing.");
                return Ok(());
            }
        }
    }

    /// Stop moving, say why, and beep a warning.
    fn fail(&mut self, message: &str) -> Halt {
        self.stop_moving();
        self.log(message);
        let beep = sound::tone_wav(1200.0, 0.3, VOLUME);
        for _ in 0..5 {
            audio::play_sync(&beep);
        }
        Halt::Message(message.to_string())
    }

    /// Stop moving, say why, and play a two-tone warning. The battle box stays
    /// open so the player can look at it before anything else happens.
    fn pause(&mut self, message: &str) -> Halt {
        self.stop_moving();
        self.log(message);
        for i in 0..8 {
            let freq = if i % 2 == 0 { 700.0 } else { 1300.0 };
            audio::play_sync(&sound::tone_wav(freq, 0.12, VOLUME));
        }
        Halt::Unclear(message.to_string())
    }

    /// The closest target to the name read from the box, and its score.
    fn closest_target(&self, read: &str) -> (Option<String>, f64) {
        let mut best: Option<(String, f64)> = None;
        for target in &self.targets {
            let score = name::similarity(read, target);
            if best.as_ref().map(|(_, b)| score > *b).unwrap_or(true) {
                best = Some((target.clone(), score));
            }
        }
        best.map(|(t, s)| (Some(t), s)).unwrap_or((None, 0.0))
    }

    /// Press Space (Jump) when the user has not touched the keyboard or mouse
    /// for a while, so Roblox does not kick the player for being away. Any
    /// input from the user resets the wait.
    fn anti_afk(&mut self, now: Instant) {
        if !self.options.anti_afk {
            return;
        }
        let last = input::last_input_tick();
        if last != 0 && last != self.seen_input {
            self.seen_input = last;
            let own = input::own_input_tick();
            let diff = last.wrapping_sub(own);
            // Input that is not one of our own synthetic events is the user.
            if diff > 40 && diff < 0x8000_0000 {
                self.last_user = now;
            }
        }
        let due = self.options.anti_afk_seconds;
        if due <= 0.0 {
            return;
        }
        if now.duration_since(self.last_user.max(self.last_afk)).as_secs_f32() >= due {
            self.last_afk = now;
            input::tap_key(' ');
            let minutes = (due / 60.0).round().max(1.0) as u32;
            self.log(&format!(
                "Anti-AFK: pressed Jump after {minutes} minute{} with no input from you.",
                if minutes == 1 { "" } else { "s" }
            ));
        }
    }

    // ---------- movement ----------

    fn hold(&mut self, keys: &[char]) {
        let mut want: Vec<char> = keys.to_vec();
        want.sort_unstable();
        want.dedup();
        if want != self.held {
            for key in &self.held {
                if !want.contains(key) {
                    input::key_up(*key);
                }
            }
            for key in &want {
                if !self.held.contains(key) {
                    input::key_down(*key);
                }
            }
            self.held = want;
        }
    }

    fn turn_camera(&mut self, on: bool, seconds: f32) {
        if on != self.turning {
            if on {
                input::right_down();
            } else {
                input::right_up();
            }
            self.turning = on;
        }
        if on {
            let pixels = ((TURN_SPEED * seconds) as i32).max(1);
            input::move_rel(pixels, 0);
        }
    }

    fn stop_moving(&mut self) {
        self.pace_stop = None;
        self.hold(&[]);
        self.turn_camera(false, 0.0);
    }

    /// Sleep for a short time while still listening for the Stop key.
    fn wait(&mut self, seconds: f32) -> Result<(), Halt> {
        self.ensure_focus()?;
        let end = Instant::now() + Duration::from_secs_f32(seconds.max(0.0));
        while Instant::now() < end {
            self.check()?;
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }

    /// Let go of the keys of a pacing or walk-in-place tap when its short
    /// time is over.
    fn end_pace(&mut self, now: Instant) {
        if let Some(stop) = self.pace_stop {
            if now >= stop {
                self.hold(&[]);
                self.pace_stop = None;
            }
        }
    }

    /// Pacing on the spot: short grass-gated steps with pauses between, in
    /// one diagonal direction (for example A+S). The direction flips to the
    /// opposite every few seconds (D+W), so the hunter walks back instead of
    /// drifting one way. When no grass is in view for a while (a wall or a
    /// corner fills the screen), it takes a short step forward to get out.
    fn wander(&mut self, image: Option<&Frame>) -> Result<(), Halt> {
        let now = Instant::now();
        let scores = match image {
            Some(frame) => vision::grass_scores(frame),
            None => [0.0; 8],
        };
        // Walk the current diagonal if it has grass; at the edge of the patch
        // step toward thicker grass instead.
        let mut keys = vision::diagonal_keys(&scores, GRASS_LEVEL, self.pace_diag);
        if keys.is_empty() {
            keys = vision::wander_keys(&scores, GRASS_LEVEL, &mut self.rng);
        }
        if keys.is_empty() {
            // No grass to step on: stand still and look around. If it stays
            // that way, step forward to get the camera out of a wall.
            self.hold(&[]);
            self.pace_stop = None;
            let lost = *self.grass_lost.get_or_insert(now);
            if now.duration_since(lost).as_secs_f32() >= GRASS_LOST_SECONDS {
                self.log("No grass in view. Taking a short step out of the corner.");
                self.grass_lost = None;
                self.hold(&['w']);
                self.wait(0.55)?;
                self.hold(&[]);
                self.next_wander = Instant::now() + Duration::from_secs_f32(0.5);
                return Ok(());
            }
            self.next_wander = now + Duration::from_secs_f32(self.rng.between(0.3, 0.6));
            return Ok(());
        }
        self.grass_lost = None;
        self.hold(&keys);
        let tap = self.rng.between(0.10, 0.22);
        self.pace_stop = Some(now + Duration::from_secs_f32(tap));
        self.next_wander = now + Duration::from_secs_f32(tap + self.rng.between(0.35, 0.85));
        Ok(())
    }

    /// Walk somewhere else for a moment when the hunter keeps hitting the
    /// same wall: turn the camera a random amount and take a short grass
    /// step, then carry on with the search.
    fn scramble(&mut self) {
        let turn = self.rng.between(0.5, 1.1);
        self.turn_camera(true, turn);
        self.turn_camera(false, 0.0);
        let frame = screen::full_screen().ok();
        let scores = match frame.as_ref() {
            Some(f) => vision::grass_scores(f),
            None => [0.0; 8],
        };
        let mut keys = vision::diagonal_keys(&scores, GRASS_LEVEL, self.pace_diag);
        if keys.is_empty() {
            keys = vision::wander_keys(&scores, GRASS_LEVEL, &mut self.rng);
        }
        if !keys.is_empty() {
            self.hold(&keys);
            std::thread::sleep(Duration::from_millis(220 + self.rng.below(160) as u64));
        }
        self.stop_moving();
    }

    // ---------- screen reading ----------

    fn area_rect(&self, area: (f32, f32, f32, f32)) -> (i32, i32, i32, i32) {
        let (width, height) = (self.screen.0 as f32, self.screen.1 as f32);
        (
            (area.0 * width) as i32,
            (area.1 * height) as i32,
            ((area.2 - area.0) * width) as i32,
            ((area.3 - area.1) * height) as i32,
        )
    }

    /// OCR a screen area and look for one button word ("run", "yes",
    /// "continue", "no"). The buttons are drawn in several ways and OCR
    /// slips now and then, so the area is read in a few image versions and a
    /// one-letter slip on a longer word still counts.
    fn find_word(&self, area: (f32, f32, f32, f32), wanted: &str, invert: bool) -> Option<ocr::Word> {
        let (ax, ay, aw, ah) = self.area_rect(area);
        let raw = screen::capture(ax, ay, aw, ah).ok()?;
        // Windows OCR accepts images up to about 2600 pixels wide.
        let upscale = raw.width.max(raw.height) * 2 <= 2400;
        let fit = |f: Frame| if upscale { f.upscaled(2) } else { f };
        let mut tries: Vec<Frame> = Vec::new();
        if invert {
            tries.push(fit(raw.thresholded(170)));
            tries.push(fit(raw.clone()));
        } else {
            tries.push(fit(raw.clone()));
            tries.push(raw.clone());
        }
        tries.push(fit(raw.thresholded(170)));
        tries.push(fit(raw.thresholded(120)));
        for prepared in tries {
            let scale = prepared.width as f32 / aw.max(1) as f32;
            let Ok(words) = ocr::words(&prepared) else {
                continue;
            };
            for word in words {
                if ocr::word_like(&word, wanted) {
                    let to_screen = |v: i32| (v as f32 / scale) as i32;
                    return Some(ocr::Word {
                        text: word.text,
                        x: ax + to_screen(word.x),
                        y: ay + to_screen(word.y),
                        w: to_screen(word.w),
                        h: to_screen(word.h),
                    });
                }
            }
        }
        None
    }

    fn find_run(&self) -> Option<ocr::Word> {
        self.find_word(RUN_AREA, "run", false)
    }

    fn find_continue(&self) -> Option<ocr::Word> {
        self.find_word(CONT_AREA, "continue", false)
    }

    fn wait_word(&mut self, area: (f32, f32, f32, f32), wanted: &str, seconds: f32) -> Result<Option<ocr::Word>, Halt> {
        let end = Instant::now() + Duration::from_secs_f32(seconds);
        while Instant::now() < end {
            self.check()?;
            self.ensure_focus()?;
            if let Some(word) = self.find_word(area, wanted, false) {
                return Ok(Some(word));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(None)
    }

    /// Click a point: move there, give the game a little longer to catch up,
    /// move the mouse a few pixels and straight back to the same spot (Roblox
    /// often ignores a click without movement), press the left button, then
    /// move the mouse away so it does not hover over buttons.
    fn press(&mut self, x: i32, y: i32) -> Result<(), Halt> {
        self.check()?;
        self.ensure_focus()?;
        input::move_to(x, y);
        std::thread::sleep(Duration::from_millis(180));
        input::move_rel(3, 0);
        std::thread::sleep(Duration::from_millis(90));
        input::move_rel(-3, 0);
        std::thread::sleep(Duration::from_millis(140));
        input::left_down();
        std::thread::sleep(Duration::from_millis(90));
        input::left_up();
        std::thread::sleep(Duration::from_millis(150));
        input::move_to(x, (y - 300).max(50));
        Ok(())
    }

    /// Click the middle of a word's box (a button found by OCR on screen),
    /// so Yes, Continue and Run are hit in the middle and not on the side.
    fn press_word(&mut self, word: &ocr::Word) -> Result<(), Halt> {
        let (x, y) = word.center();
        self.press(x, y)
    }

    /// Read the Eleon's name from the "Are you sure you want to run away
    /// from ...?\" box above Yes. The box can be light with dark text or
    /// dark with white text, so try a few copies until one gives a name.
    fn read_name(&self, yes: &ocr::Word) -> String {
        let scale = self.screen.1 as f32 / 1080.0;
        let left = (yes.x as f32 - 560.0 * scale) as i32;
        let top = (yes.y as f32 - 245.0 * scale) as i32;
        let width = (880.0 * scale) as i32;
        let height = (140.0 * scale) as i32;
        let Ok(raw) = screen::capture(left, top, width, height) else {
            return String::new();
        };
        // Windows OCR accepts images up to about 2600 pixels wide.
        let upscale = raw.width.max(raw.height) * 2 <= 2400;
        let fit = |f: Frame| if upscale { f.upscaled(2) } else { f };
        let mut tries: Vec<Frame> = Vec::new();
        // Light box with dark text, as in the current game.
        tries.push(fit(raw.clone()));
        tries.push(raw.clone());
        // Dark box with white text, as in older game versions.
        tries.push(fit(raw.thresholded(120)));
        tries.push(fit(raw.thresholded(170)));
        tries.push(fit(raw.thresholded(200)));
        for prepared in tries {
            if let Ok(words) = ocr::words(&prepared) {
                let texts: Vec<String> = words.iter().map(|w| w.text.clone()).collect();
                let refs: Vec<&str> = texts.iter().map(|t| t.as_str()).collect();
                let name = name::name_from_words(&refs);
                if !name.is_empty() {
                    return name;
                }
            }
        }
        String::new()
    }

    /// Read the wild Eleon's name from the top-right battle panel. Used when
    /// the confirm box text cannot be read.
    fn panel_name(&self) -> String {
        let (w, h) = (self.screen.0 as f32, self.screen.1 as f32);
        let left = (0.68 * w) as i32;
        let top = (0.03 * h) as i32;
        let width = (w - 0.68 * w) as i32;
        let height = (0.14 * h) as i32;
        let Ok(raw) = screen::capture(left, top, width, height) else {
            return String::new();
        };
        let upscale = raw.width.max(raw.height) * 2 <= 2400;
        let fit = |f: Frame| if upscale { f.upscaled(2) } else { f };
        let tries: Vec<Frame> = vec![
            fit(raw.thresholded(120)),
            fit(raw.thresholded(170)),
            fit(raw.clone()),
            raw,
        ];
        for prepared in tries {
            let Ok(words) = ocr::words(&prepared) else {
                continue;
            };
            let texts: Vec<String> = words.iter().map(|w| w.text.clone()).collect();
            let refs: Vec<&str> = texts.iter().map(|t| t.as_str()).collect();
            let name = name::name_from_panel(&refs);
            if !name.is_empty() {
                return name;
            }
        }
        String::new()
    }

    /// Look for "No" next to "Yes"; fall back to the known offset.
    fn find_no(&self, yes: &ocr::Word) -> Option<ocr::Word> {
        let scale = self.screen.1 as f32 / 1080.0;
        let (w, h) = (self.screen.0 as f32, self.screen.1 as f32);
        let area = (
            ((yes.x as f32 - 480.0 * scale) / w).clamp(0.0, 1.0),
            ((yes.y as f32 - 55.0 * scale) / h).clamp(0.0, 1.0),
            ((yes.x as f32 + 320.0 * scale) / w).clamp(0.0, 1.0),
            ((yes.y as f32 + 55.0 * scale) / h).clamp(0.0, 1.0),
        );
        self.find_word(area, "no", false)
    }

    /// Does the wild Eleon's name panel, top right, say "Shiny"?
    fn panel_says_shiny(&self) -> bool {
        let (w, h) = (self.screen.0 as f32, self.screen.1 as f32);
        let left = (0.68 * w) as i32;
        let top = (0.03 * h) as i32;
        let width = (w - 0.68 * w) as i32;
        let height = (0.14 * h) as i32;
        let Ok(raw) = screen::capture(left, top, width, height) else {
            return false;
        };
        let prepared = raw.thresholded(170).upscaled(2);
        match ocr::words(&prepared) {
            Ok(words) => name::says_shiny(&ocr::join_text(&words)),
            Err(_) => false,
        }
    }

    // ---------- hunting steps ----------

    /// Walk around until a battle starts, then return the Run button.
    fn seek(&mut self) -> Result<ocr::Word, Halt> {
        let mut last = Instant::now();
        let mut seen = Instant::now() - Duration::from_secs(10);
        let mut keys: Vec<char> = Vec::new();
        let mut checked = Instant::now() - Duration::from_secs(1);
        let mut before: Option<Vec<i32>> = None;
        let mut since = Instant::now();
        let mut stuck_runs = 0u32;
        let mut capture_errors = 0u32;
        self.set_phase("Looking around");
        loop {
            self.check()?;
            self.ensure_focus()?;
            let now = Instant::now();
            self.anti_afk(now);
            let passed = now.duration_since(last).as_secs_f32().min(0.1);
            last = now;
            if now.duration_since(checked).as_secs_f32() > 0.4 {
                checked = now;
                if let Some(run) = self.find_run() {
                    self.stop_moving();
                    return Ok(run);
                }
            }
            let image = match screen::full_screen() {
                Ok(frame) => {
                    capture_errors = 0;
                    frame
                }
                Err(err) => {
                    // A short capture error (a fullscreen switch, a locked
                    // screen) must not stop a long hunt.
                    capture_errors += 1;
                    if capture_errors >= 40 {
                        return Err(self.fail(&err));
                    }
                    std::thread::sleep(Duration::from_millis(250));
                    continue;
                }
            };
            // A real "!" first; if there is none, a clock or countdown over
            // the grass shows a spot that is about to become an "!".
            let marker = vision::find_marker(&image);
            let timer = if marker.is_none() && now >= self.timer_ignore_until {
                vision::find_timer(&image)
            } else {
                None
            };
            let target: Option<(f32, f32, bool)> = match (marker, timer) {
                (Some((x, y)), _) => {
                    if self.timer_waiting {
                        self.timer_waiting = false;
                        self.log("The clock marker turned into a !. Walking over it.");
                    }
                    self.timer_until = None;
                    Some((x, y, false))
                }
                (None, Some((x, y))) => {
                    if self.timer_until.is_none() {
                        self.timer_until = Some(now + Duration::from_secs_f32(TIMER_WAIT));
                        if !self.timer_logged {
                            self.timer_logged = true;
                            self.log("Saw a clock marker. Walking to it and waiting for the !.");
                        }
                    }
                    if self.timer_until.map(|t| now < t).unwrap_or(false) {
                        self.timer_waiting = true;
                        Some((x, y, true))
                    } else {
                        // Waited long enough: look elsewhere for a while and
                        // take small steps.
                        self.timer_until = None;
                        self.timer_waiting = false;
                        self.timer_ignore_until = now + Duration::from_secs_f32(TIMER_REST);
                        self.log("The clock marker did not turn into a !. Looking around for a moment.");
                        seen = now - Duration::from_secs(10);
                        self.pace_stop = None;
                        self.hold(&[]);
                        None
                    }
                }
                (None, None) => {
                    self.timer_until = None;
                    None
                }
            };
            match target {
                Some((marker_x, marker_y, is_timer)) => {
                    if !is_timer {
                        self.timer_until = None;
                    }
                    seen = now;
                    let on_spot = vision::on_spot(marker_x, marker_y);
                    if is_timer {
                        self.set_phase(if on_spot { "Waiting for the !" } else { "Walking to the clock" });
                    } else {
                        self.set_phase("Walking to the !");
                    }
                    if is_timer && on_spot {
                        // Standing on the clock marker: tap A and D in turn to
                        // walk in place. Walking one stud starts the 3-2-1
                        // countdown; the "!" is walked over next.
                        before = None;
                        keys.clear();
                        if self.pace_stop.is_none() {
                            if now >= self.jitter_next {
                                let key = if self.jitter_right { 'd' } else { 'a' };
                                self.jitter_right = !self.jitter_right;
                                self.hold(&[key]);
                                self.pace_stop = Some(now + Duration::from_secs_f32(JITTER));
                                self.jitter_next = now + Duration::from_secs_f32(JITTER + JITTER_GAP);
                            }
                        } else {
                            self.end_pace(now);
                        }
                    } else {
                        // Walking to the marker: hold the keys toward it. A
                        // walk-in-place tap is let go first.
                        if self.pace_stop.is_some() {
                            self.end_pace(now);
                        }
                        if self.pace_stop.is_none() {
                            keys = vision::towards(marker_x, marker_y);
                            self.hold(&keys);
                            if keys.is_empty() {
                                // Standing on the spot: wait for the battle box or "!".
                                before = None;
                            } else if before.is_none() {
                                before = Some(vision::thumbnail(&image));
                                since = now;
                            } else if now.duration_since(since).as_secs_f32() > 1.0 {
                                let after = vision::thumbnail(&image);
                                let still = before
                                    .as_ref()
                                    .map(|b| vision::mean_abs_diff(b, &after) < STUCK_LEVEL)
                                    .unwrap_or(false);
                                if still {
                                    stuck_runs += 1;
                                    if stuck_runs >= 4 {
                                        // The same wall again and again: go
                                        // another way for a moment.
                                        if is_timer {
                                            self.log("Stuck on the way to a clock marker. Trying another way.");
                                        } else {
                                            self.log("Stuck on the way to a marker. Trying another way.");
                                        }
                                        self.scramble();
                                        stuck_runs = 0;
                                    } else {
                                        self.log("Looks stuck, backing off a little.");
                                        let back = vision::towards(1.0 - marker_x, 1.0 - marker_y);
                                        self.hold(&back);
                                        self.wait(UNSTUCK_BACK)?;
                                        self.hold(&[]);
                                    }
                                } else {
                                    stuck_runs = 0;
                                }
                                before = None;
                            }
                        }
                    }
                }
                None => {
                    if now.duration_since(seen).as_secs_f32() < 0.5 && !keys.is_empty() {
                        // Keep going if the marker is hidden for a moment.
                        if self.pace_stop.is_some() {
                            self.end_pace(now);
                        }
                        if self.pace_stop.is_none() {
                            self.hold(&keys);
                        }
                    } else {
                        before = None;
                        self.timer_waiting = false;
                        // Let go of the keys used to walk toward a lost marker.
                        if self.pace_stop.is_some() {
                            self.end_pace(now);
                        } else if !self.held.is_empty() {
                            self.hold(&[]);
                        }
                        if self.pace_stop.is_none() {
                            self.set_phase("Looking around");
                            // Flip the walking direction every few seconds, so
                            // the hunter walks back a little instead of
                            // drifting one way. Timers and "!" pause this.
                            self.pace_seconds += passed;
                            if self.pace_seconds >= PACE_FLIP_SECONDS {
                                self.pace_seconds = 0.0;
                                self.pace_diag = (self.pace_diag + 2) % 4;
                            }
                            // Small steps when nothing is in sight.
                            if now >= self.next_wander {
                                self.wander(Some(&image))?;
                            }
                            if self.pace_stop.is_none() {
                                // Turn the camera only while standing still, so a
                                // step goes straight and stays in the grass.
                                self.turn_camera(true, passed);
                            }
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Give the battle screen a moment to close after an escape, then look
    /// straight for the next clock marker or "!". The clock markers almost
    /// always show up right next to the player after a battle, so the hunter
    /// stays on the spot instead of walking off.
    fn after_battle(&mut self) -> Result<(), Halt> {
        self.stop_moving();
        self.set_phase("After battle");
        let end = Instant::now() + Duration::from_secs_f32(AFTER_BATTLE_WAIT);
        while Instant::now() < end {
            self.check()?;
            self.ensure_focus()?;
            self.anti_afk(Instant::now());
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }

    fn click_continue(&mut self, mut cont: ocr::Word) -> Result<bool, Halt> {
        for _ in 0..12 {
            self.wait(0.7)?;
            self.press_word(&cont)?;
            self.wait(1.2)?;
            match self.find_continue() {
                None => {
                    self.wait(0.8)?;
                    match self.find_continue() {
                        None => return Ok(true),
                        Some(next) => cont = next,
                    }
                }
                Some(next) => cont = next,
            }
            self.log("Continue is still there, clicking again.");
        }
        Ok(false)
    }

    /// Keep the battle open for the player: press No, stop, chime and say
    /// what was found. `label` is the target name saved as the found Eleon.
    fn found(&mut self, yes: &ocr::Word, label: &str, text: &str) -> Result<BattleEnd, Halt> {
        // Press No: keep the box open for the player.
        let scale = self.screen.1 as f32 / 1080.0;
        let (nx, ny) = match self.find_no(yes) {
            Some(no) => no.center(),
            None => {
                let (yx, yy) = yes.center();
                (yx - (393.0 * scale) as i32, yy)
            }
        };
        self.press(nx, ny)?;
        self.stop_moving();
        if self.options.chime {
            audio::play_async(sound::chime_wav(self.options.chime_volume));
        }
        self.log(text);
        Ok(BattleEnd::Found(label.to_string()))
    }

    /// Deal with one battle: read the name, run from wrong Eleons, stop on the
    /// target (or on a Shiny when the shiny alert is on).
    fn battle(&mut self, run: Option<ocr::Word>) -> Result<BattleEnd, Halt> {
        let mut run = run;
        let mut shiny = self.panel_says_shiny();
        for _attempt in 0..6 {
            self.ensure_focus()?;
            let mut yes = None;
            for retry in 0..8 {
                self.check()?;
                self.ensure_focus()?;
                if let Some(button) = run.take() {
                    self.press_word(&button)?;
                }
                yes = self.wait_word(YES_AREA, "yes", 2.5)?;
                if yes.is_some() {
                    break;
                }
                if retry >= 1 {
                    self.log("The Yes box did not show yet, trying the Run button again.");
                }
                run = self.find_run();
            }
            let Some(yes) = yes else {
                return Err(self.fail("The Yes button never appeared. Stopping."));
            };

            // Let the box settle, then read the name. OCR misses a name now
            // and then; a second look after a short wait often reads it, so
            // try a few times before pausing.
            std::thread::sleep(Duration::from_millis(450));
            let mut name = String::new();
            let mut reading = name::Reading::Other(String::new());
            let mut panel_used = false;
            for read_try in 0..NAME_TRIES {
                self.check()?;
                self.ensure_focus()?;
                let mut read = self.read_name(&yes);
                let mut panel = false;
                if read.is_empty() {
                    // The confirm box can be hard to read. The wild Eleon's
                    // name is also in the top-right battle panel.
                    let from_panel = self.panel_name();
                    if !from_panel.is_empty() {
                        read = from_panel;
                        panel = true;
                        if self.panel_says_shiny() {
                            shiny = true;
                        }
                    }
                }
                let (clean, read_shiny, _read_enraged) = name::strip_labels(&read);
                if read_shiny {
                    shiny = true;
                }
                let next = if clean.is_empty() {
                    name::Reading::Other(String::new())
                } else {
                    name::classify(&clean, &self.targets, &self.options.known_names)
                };
                let unsure = clean.is_empty() || matches!(next, name::Reading::Unclear { .. });
                let last = read_try + 1 >= NAME_TRIES;
                if unsure && !last {
                    if clean.is_empty() {
                        self.log(&format!(
                            "Couldn't read the name, trying again ({}/{}).",
                            read_try + 2,
                            NAME_TRIES
                        ));
                    } else {
                        self.log(&format!(
                            "Read '{clean}' but not sure, trying again ({}/{}).",
                            read_try + 2,
                            NAME_TRIES
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(500 + 300 * read_try as u64));
                    name = clean;
                    reading = next;
                    panel_used = panel;
                    continue;
                }
                name = clean;
                reading = next;
                panel_used = panel;
                break;
            }
            if panel_used && !name.is_empty() {
                self.log("Read the name from the battle panel.");
            }
            if !name.is_empty() {
                let (_, score) = self.closest_target(&name);
                let label = if shiny { format!("Shiny {name}") } else { name.clone() };
                self.log(&format!("Read '{label}' (match {:.0}%)", score * 100.0));
            }
            if name.is_empty() {
                let message =
                    "Couldn't read the name after several tries. Paused with the box open — check the screen.";
                return Err(if self.options.pause_unclear {
                    self.pause(message)
                } else {
                    self.fail(message)
                });
            }
            match reading {
                name::Reading::Target(target) => {
                    let (label, text) = if shiny {
                        (
                            format!("shiny {target}"),
                            format!("FOUND SHINY {}! Catch it yourself.", target.to_uppercase()),
                        )
                    } else {
                        (
                            target.clone(),
                            format!("FOUND {}! Catch it yourself.", target.to_uppercase()),
                        )
                    };
                    return self.found(&yes, &label, &text);
                }
                name::Reading::Unclear { closest, score } => {
                    // A Shiny is kept for the player while the shiny alert is
                    // on, even when the name read was not clear.
                    if shiny && self.options.shiny_alert {
                        let who = if name.is_empty() { "eleon" } else { name.as_str() };
                        let label = format!("shiny {who}");
                        let text = format!("FOUND SHINY {}! Catch it yourself.", who.to_uppercase());
                        return self.found(&yes, &label, &text);
                    }
                    // Close to a target and not another known Eleon: do not
                    // click anything, beep and stop so the player can look.
                    if self.options.pause_unclear {
                        let who = if closest.is_empty() {
                            "a target".to_string()
                        } else {
                            closest
                        };
                        let message = format!(
                            "Not sure what it found: '{name}' is {:.0}% like {who}. Paused with the box open — check the screen.",
                            score * 100.0
                        );
                        return Err(self.pause(&message));
                    }
                }
                name::Reading::Other(known) => {
                    if shiny && self.options.shiny_alert {
                        let who = if name.is_empty() { "eleon" } else { name.as_str() };
                        let label = format!("shiny {who}");
                        let text = format!("FOUND SHINY {}! Catch it yourself.", who.to_uppercase());
                        return self.found(&yes, &label, &text);
                    }
                    if !known.is_empty() {
                        self.log(&format!(
                            "It is {}, not a target. Running away.",
                            title_case(&known)
                        ));
                    }
                }
            }

            // Wrong Eleon: run away and get back to the grass.
            self.press_word(&yes)?;
            self.wait(2.0)?;
            let end = Instant::now() + Duration::from_secs(25);
            let mut cont: Option<ocr::Word> = None;
            while Instant::now() < end {
                self.check()?;
                self.ensure_focus()?;
                if let Some(found) = self.find_continue() {
                    cont = Some(found);
                    break;
                }
                if let Some(button) = self.find_run() {
                    // Escaping failed and it is our turn again.
                    run = Some(button);
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            if let Some(cont) = cont {
                if self.click_continue(cont)? {
                    return Ok(BattleEnd::Escaped);
                }
                return Err(self.fail("Continue wouldn't click. Stopping."));
            }
            if run.is_none() {
                // Nothing came up after Yes: the click may have missed or the
                // game lagged. If the box is still open, press Yes again.
                if let Some(again) = self.wait_word(YES_AREA, "yes", 1.0)? {
                    self.press_word(&again)?;
                    self.wait(2.0)?;
                    if let Some(found) = self.find_continue() {
                        if self.click_continue(found)? {
                            return Ok(BattleEnd::Escaped);
                        }
                    }
                }
            }
        }
        Err(self.fail("Couldn't get out of the battle. Stopping."))
    }

    /// (found, paused, found target name, reason)
    fn finish_halt(&mut self, halt: Halt) -> (bool, bool, String, String) {
        self.stop_moving();
        match halt {
            Halt::Stopped => (false, false, String::new(), "Stopped.".to_string()),
            Halt::Message(message) => (false, false, String::new(), message),
            Halt::Unclear(message) => (false, true, String::new(), message),
        }
    }

    /// Hunt until a target is found, the user stops it, or something fails.
    fn run(&mut self) -> (bool, bool, String, String) {
        let intro = format!(
            "Hunting {}. Stand in the grass and keep the game in front.",
            self.targets.join(", ")
        );
        self.log(&intro);
        loop {
            let run_button = match self.seek() {
                Ok(button) => button,
                Err(halt) => return self.finish_halt(halt),
            };
            self.encounters += 1;
            (self.sink)(HuntEvent::Encounters(self.encounters));
            self.log(&format!("Battle found. Encounter #{}", self.encounters));
            self.set_phase("In battle");
            match self.battle(Some(run_button)) {
                Ok(BattleEnd::Escaped) => {
                    self.log("Left the battle. Looking for the next clock or !.");
                    if let Err(halt) = self.after_battle() {
                        return self.finish_halt(halt);
                    }
                }
                Ok(BattleEnd::Found(target)) => {
                    return (
                        true,
                        false,
                        target.clone(),
                        format!("Found {target}! Macro stopped."),
                    );
                }
                Err(halt) => return self.finish_halt(halt),
            }
        }
    }
}

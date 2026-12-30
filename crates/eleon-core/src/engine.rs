//! The hunt loop: look for "!", walk to it, read the battle, run from wrong
//! Eleons, and stop with a chime when the target shows up.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::name;
use crate::rng::Rng;
use crate::route::RouteStep;
use crate::sound;
use crate::trail::{opposite, Step, Trail};
use crate::vision::{self, Frame};
use crate::win::{audio, input, ocr, power, screen};

pub const COOLDOWN: f32 = 3.5; // seconds of moving around between battles
pub const VOLUME: f32 = 0.7; // chime volume, 0 to 1
pub const STUCK_LEVEL: f32 = 2.0; // raise if it keeps walking into walls
pub const NO_ENCOUNTER_LIMIT: f32 = 300.0; // seconds without a real battle before walking back
pub const GRASS_LEVEL: f32 = 0.3; // higher = fussier about what counts as grass
pub const TURN_SPEED: f32 = 220.0; // camera turn while searching, pixels per second
/// Seconds of pacing before the hunter walks back to the spot it came from.
pub const HOME_LEASH: f32 = 5.0;
/// Seconds of held route keys with no change on screen before a wall counts
/// as blocking the route.
pub const ROUTE_STUCK_SECONDS: f32 = 2.0;
/// Seconds to back off and to step sideways when a wall blocks the route.
pub const UNSTUCK_BACK: f32 = 0.45;
pub const UNSTUCK_SIDE: f32 = 0.45;
/// Camera pixels of the sideways step around a wall.
pub const UNSTUCK_TURN: i32 = 200;
/// Seconds with no grass in view while pacing before stepping out of a corner.
pub const GRASS_LOST_SECONDS: f32 = 2.5;
/// Seconds to walk to and wait at a clock marker before looking elsewhere.
pub const TIMER_WAIT: f32 = 8.0;
/// Seconds to leave a clock marker alone after that wait ran out.
pub const TIMER_REST: f32 = 10.0;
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
    /// Walk back to the last normal encounter after a long time with none.
    pub walk_back: bool,
    /// Seconds without a normal encounter before walking back.
    pub walk_back_seconds: f32,
    /// Keep the screen and PC awake while hunting.
    pub keep_awake: bool,
    /// Stop with a warning noise when the name read from the box is unclear.
    pub pause_unclear: bool,
    /// Press Space (Jump) when the user gives no input for a while.
    pub anti_afk: bool,
    /// Seconds without user input before the anti-AFK Jump press.
    pub anti_afk_seconds: f32,
    /// Stop and chime when a Shiny Eleon shows up, even if it is not a target.
    pub shiny_alert: bool,
    /// Steps of a saved route to repeat in a loop. Empty = pace in the grass.
    pub route: Vec<RouteStep>,
    /// Names of all Eleons that can be caught in the wild. Used to tell an
    /// unclear read from a different Eleon that looks a bit like a target.
    pub known_names: Vec<String>,
}

impl Default for HuntOptions {
    fn default() -> Self {
        HuntOptions {
            chime: true,
            chime_volume: VOLUME,
            walk_back: true,
            walk_back_seconds: NO_ENCOUNTER_LIMIT,
            keep_awake: true,
            pause_unclear: true,
            anti_afk: true,
            anti_afk_seconds: 300.0,
            shiny_alert: true,
            route: Vec::new(),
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
        walk_back_seconds: options.walk_back_seconds.clamp(10.0, 3600.0),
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
    trail: Trail,
    rng: Rng,
    encounters: u32,
    last_normal: Instant,
    next_wander: Instant,
    /// When the keys of the current short pacing step are let go.
    pace_stop: Option<Instant>,
    /// Time of the last reset of the walk-back trail (the spot to stay near).
    home_at: Instant,
    /// Until when a clock marker is walked to and waited at.
    timer_until: Option<Instant>,
    /// Until when clock markers are left alone.
    timer_ignore_until: Instant,
    timer_logged: bool,
    /// Saved route steps to repeat in a loop (empty = pace in the grass).
    route: Vec<RouteStep>,
    /// Next route step to start. Wraps back to 0 after the last step.
    route_at: usize,
    /// When the current route step started (None = between steps).
    route_started: Option<Instant>,
    /// How long the current route step lasts.
    route_len: Duration,
    route_announced: bool,
    /// Moves to replay (opposite keys, opposite turns) to walk back to the
    /// saved route after a marker or clock took the hunter off it.
    route_detour: Vec<Step>,
    /// Time left of the route step that was cut short by a battle, a marker
    /// or a wall on the route.
    route_resume: Option<Duration>,
    /// True while the hunter is off the saved route and still has to walk back.
    route_off: bool,
    /// Screen check for a wall while a route step holds keys: the start of
    /// the window, the screenshot then, and if keys were held in the window.
    route_watch: Option<(Instant, Vec<i32>, bool)>,
    /// Seconds of held route keys with no change on screen.
    route_still: f32,
    /// Side of the next sideways step around a wall (true = right).
    route_side: bool,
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
        let route = options.route.clone();
        Hunt {
            targets,
            stop,
            sink,
            options,
            screen: screen::screen_size(),
            held: Vec::new(),
            turning: false,
            trail: Trail::new(),
            rng: Rng::from_time(),
            encounters: 0,
            last_normal: now,
            next_wander: now,
            pace_stop: None,
            home_at: now,
            timer_until: None,
            timer_ignore_until: now,
            timer_logged: false,
            route,
            route_at: 0,
            route_started: None,
            route_len: Duration::ZERO,
            route_announced: false,
            route_detour: Vec::new(),
            route_resume: None,
            route_off: false,
            route_watch: None,
            route_still: 0.0,
            route_side: true,
            grass_lost: None,
            last_user: now,
            last_afk: now,
            seen_input: input::last_input_tick(),
        }
    }

    fn log(&self, message: &str) {
        (self.sink)(HuntEvent::Log(message.to_string()));
    }

    fn check(&self) -> Result<(), Halt> {
        if self.stop.load(Ordering::SeqCst) {
            Err(Halt::Stopped)
        } else {
            Ok(())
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
            self.trail.record(Instant::now(), &self.held, 0);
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
            self.trail.record(Instant::now(), &self.held, pixels);
            input::move_rel(pixels, 0);
        }
    }

    /// Turn the camera by a signed number of pixels, with the right mouse
    /// button held the way the game expects for camera turns.
    fn turn_by(&mut self, pixels: i32) {
        if pixels == 0 {
            return;
        }
        if !self.turning {
            input::right_down();
            self.turning = true;
        }
        self.trail.record(Instant::now(), &self.held, pixels);
        input::move_rel(pixels, 0);
    }

    fn stop_moving(&mut self) {
        self.pace_stop = None;
        self.route_started = None;
        self.route_watch = None;
        self.route_still = 0.0;
        self.hold(&[]);
        self.turn_camera(false, 0.0);
    }

    /// True when the hunter walks a saved route (it repeats in a loop).
    fn on_route(&self) -> bool {
        !self.route.is_empty()
    }

    /// Sleep for a short time while still listening for the Stop key.
    fn wait(&self, seconds: f32) -> Result<(), Halt> {
        let end = Instant::now() + Duration::from_secs_f32(seconds.max(0.0));
        while Instant::now() < end {
            self.check()?;
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }

    /// Back away from a wall that blocks `keys`, take one step to the side
    /// (turn the camera, walk forward, turn back, so the heading stays the
    /// same) and stand still again.
    fn sidestep_around(&mut self, keys: &[char]) -> Result<(), Halt> {
        let back: Vec<char> = keys.iter().map(|k| opposite(*k)).collect();
        self.hold(&[]);
        self.turn_camera(false, 0.0);
        if !back.is_empty() {
            self.hold(&back);
            self.wait(UNSTUCK_BACK)?;
            self.hold(&[]);
        }
        let side = if self.route_side { 1 } else { -1 };
        self.route_side = !self.route_side;
        self.turn_by(side * UNSTUCK_TURN);
        self.hold(&['w']);
        self.wait(UNSTUCK_SIDE)?;
        self.hold(&[]);
        self.turn_by(-side * UNSTUCK_TURN);
        self.turn_camera(false, 0.0);
        Ok(())
    }

    /// A wall blocks the current route step: let go of the step keys, back
    /// off a little, step to the side and pick the step up again for the
    /// time it had left.
    fn step_around_wall(&mut self) -> Result<(), Halt> {
        self.log("Blocked by a wall on the saved route. Stepping around it.");
        let now = Instant::now();
        let left = self
            .route_started
            .map(|started| self.route_len.saturating_sub(now.duration_since(started)))
            .unwrap_or(Duration::ZERO);
        let keys = self.held.clone();
        self.stop_moving();
        self.sidestep_around(&keys)?;
        self.route_resume = Some(left.max(Duration::from_millis(1)));
        self.route_started = None;
        self.route_watch = None;
        self.route_still = 0.0;
        Ok(())
    }

    /// Watch a held route step for a wall: compare small screenshots once a
    /// second. Two seconds of held keys with no change on screen mean a wall
    /// is blocking the route; step around it and carry on with the step.
    fn check_route_stuck(&mut self, now: Instant, image: &Frame) -> Result<(), Halt> {
        let held = !self.held.is_empty();
        let Some((since, before, had_keys)) = self.route_watch.take() else {
            self.route_watch = Some((now, vision::thumbnail(image), held));
            return Ok(());
        };
        let had_keys = had_keys || held;
        let elapsed = now.duration_since(since).as_secs_f32();
        if elapsed < 1.0 {
            self.route_watch = Some((since, before, had_keys));
            return Ok(());
        }
        let after = vision::thumbnail(image);
        let still = vision::mean_abs_diff(&before, &after) < STUCK_LEVEL;
        self.route_watch = Some((now, after, held));
        if !had_keys {
            return Ok(());
        }
        if still {
            self.route_still += elapsed;
        } else {
            self.route_still = 0.0;
        }
        if self.route_still < ROUTE_STUCK_SECONDS {
            return Ok(());
        }
        self.step_around_wall()
    }

    /// One look at the saved route while looking for markers: start the next
    /// step (keys held and camera turn) and end it when its time is over.
    /// Steps run in order and the route repeats in a loop. After a battle, a
    /// marker chase or a wall the current step carries on for the time it had
    /// left. A step that pushes against a wall is stepped around.
    fn follow_route(&mut self, now: Instant, image: &Frame) -> Result<(), Halt> {
        if self.route.is_empty() {
            return Ok(());
        }
        if !self.route_announced {
            self.route_announced = true;
            self.log("On the saved route: repeating the recorded steps in a loop. Keep the game in front.");
        }
        if let Some(started) = self.route_started {
            if now.duration_since(started) >= self.route_len {
                self.hold(&[]);
                self.turn_camera(false, 0.0);
                self.route_started = None;
                self.route_at = (self.route_at + 1) % self.route.len();
            }
        }
        if self.route_started.is_none() {
            if let Some(left) = self.route_resume.take() {
                // Carry on with the part of a step that a battle, a marker or
                // a wall cut short. Its camera turn was made when the step
                // first started, so only its keys are held again.
                let step = self.route[self.route_at].clone();
                self.hold(&step.keys);
                self.route_len = left.max(Duration::from_millis(1));
                self.route_started = Some(now);
                return Ok(());
            }
            let step = self.route[self.route_at].clone();
            let turned = step.turn != 0;
            if turned {
                self.turn_by(step.turn);
            }
            self.hold(&step.keys);
            self.route_len = Duration::from_secs_f32(step.seconds.max(0.0));
            if self.route_len.is_zero() {
                // A step with no time ends on the next look.
                self.route_len = Duration::from_millis(1);
            }
            self.route_started = Some(now);
            if turned {
                // The turn itself changed the screen: compare later.
                self.route_watch = None;
            }
            return Ok(());
        }
        self.check_route_stuck(now, image)
    }

    /// Walk back to the saved route after a marker or clock took the hunter
    /// off it: the moves walked since leaving the route are replayed newest
    /// first with the keys swapped (W↔S, A↔D) and the camera turns reversed.
    /// Then the route step that was cut short carries on for the time it had
    /// left. Returns a Run button when a battle starts on the way back; the
    /// rest of the way back is kept for after that battle. A wall on the way
    /// back is stepped around.
    fn return_to_route(&mut self) -> Result<Option<ocr::Word>, Halt> {
        self.stop_moving();
        if self.route_detour.is_empty() {
            // First call after leaving the route: take the moves out of the
            // trail, so the way back itself is not recorded as a detour.
            self.route_detour = self.trail.undo_plan();
            self.trail.clear(Instant::now());
        }
        let mut checked = Instant::now() - Duration::from_secs(1);
        let mut watch: Option<(Instant, Vec<i32>)> = None;
        let mut still_secs = 0.0f32;
        while !self.route_detour.is_empty() {
            self.check()?;
            let step = self.route_detour[0].clone();
            if step.turn != 0 {
                input::right_down();
                self.turning = true;
                input::move_rel(step.turn, 0);
                // The turn is made once; do not make it again after a battle.
                self.route_detour[0].turn = 0;
                // The turn changed the screen: compare later.
                watch = None;
            }
            self.hold(&step.keys);
            let mut until = Instant::now() + Duration::from_secs_f32(step.seconds.max(0.0));
            loop {
                let now = Instant::now();
                self.check()?;
                if now >= until {
                    break;
                }
                if checked.elapsed().as_secs_f32() > 0.4 {
                    checked = now;
                    if let Some(run) = self.find_run() {
                        // Battle on the way back: keep the time left of this
                        // move for later.
                        let left = until.saturating_duration_since(now).as_secs_f32();
                        self.route_detour[0].seconds = left;
                        self.stop_moving();
                        return Ok(Some(run));
                    }
                }
                if !step.keys.is_empty() {
                    if watch.is_none() {
                        watch = screen::full_screen()
                            .ok()
                            .map(|frame| (Instant::now(), vision::thumbnail(&frame)));
                    }
                    if let Some((since, before)) = watch.as_ref() {
                        if now.duration_since(*since).as_secs_f32() >= 1.0 {
                            match screen::full_screen() {
                                Ok(frame) => {
                                    let after = vision::thumbnail(&frame);
                                    let still = vision::mean_abs_diff(before, &after) < STUCK_LEVEL;
                                    watch = Some((now, after));
                                    if still {
                                        still_secs += 1.0;
                                    } else {
                                        still_secs = 0.0;
                                    }
                                }
                                Err(_) => watch = None,
                            }
                        }
                    }
                    if still_secs >= ROUTE_STUCK_SECONDS {
                        // A wall is in the way: step back and sideways, then
                        // keep walking back for the time that was left.
                        self.log("Blocked by a wall on the way back to the route. Stepping around it.");
                        let left = until.saturating_duration_since(Instant::now());
                        let keys = self.held.clone();
                        self.hold(&[]);
                        self.turn_camera(false, 0.0);
                        self.sidestep_around(&keys)?;
                        self.hold(&step.keys);
                        until = Instant::now() + left;
                        still_secs = 0.0;
                        watch = None;
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            self.route_detour.remove(0);
        }
        self.stop_moving();
        self.route_off = false;
        self.trail.clear(Instant::now());
        self.log("Back on the saved route.");
        Ok(None)
    }

    /// Let go of the keys of a pacing step when its short time is over.
    fn end_pace(&mut self, now: Instant) {
        if let Some(stop) = self.pace_stop {
            if now >= stop {
                self.hold(&[]);
                self.pace_stop = None;
            }
        }
    }

    /// Anchor the spot to stay near: forget the trail walked so far.
    fn clear_home(&mut self) {
        let now = Instant::now();
        self.trail.clear(now);
        self.home_at = now;
    }

    /// Pacing on the spot: short grass-gated steps with pauses between, so
    /// the hunter stays in the same patch instead of walking off. When no
    /// grass is in view for a while (a wall or a corner fills the screen), it
    /// takes a short step forward to get out of the corner.
    fn wander(&mut self, image: Option<&Frame>) -> Result<(), Halt> {
        let now = Instant::now();
        let keys = match image {
            Some(frame) => vision::wander_keys(&vision::grass_scores(frame), GRASS_LEVEL, &mut self.rng),
            None => Vec::new(),
        };
        if keys.is_empty() {
            // No grass to step on: stand still and look around. If it stays
            // that way, step forward to get the camera out of a wall.
            self.hold(&[]);
            self.pace_stop = None;
            let lost = *self.grass_lost.get_or_insert(now);
            if now.duration_since(lost).as_secs_f32() >= GRASS_LOST_SECONDS {
                self.log("No grass in view. Taking a short step out of the corner.");
                self.grass_lost = None;
                self.clear_home();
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
    /// same wall: turn the camera a random amount and step onto grass for a
    /// short moment, then carry on with the search.
    fn scramble(&mut self) {
        let turn = self.rng.between(0.6, 1.6);
        self.turn_camera(true, turn);
        self.turn_camera(false, 0.0);
        let frame = screen::full_screen().ok();
        let keys = match frame.as_ref() {
            Some(f) => vision::wander_keys(&vision::grass_scores(f), GRASS_LEVEL, &mut self.rng),
            None => Vec::new(),
        };
        if !keys.is_empty() {
            self.hold(&keys);
            std::thread::sleep(Duration::from_millis(500 + self.rng.below(400) as u64));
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
    fn press(&self, x: i32, y: i32) -> Result<(), Halt> {
        self.check()?;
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
    fn press_word(&self, word: &ocr::Word) -> Result<(), Halt> {
        let (x, y) = word.center();
        self.press(x, y)
    }

    /// Read the Eleon's name from the "Are you sure you want to run away
    /// from ...?" box above Yes. The box can be light with dark text or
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

    /// Does the wild Eleon's name panel, top right, say "Enraged"?
    fn panel_says_enraged(&self) -> bool {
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
            Ok(words) => name::says_enraged(&ocr::join_text(&words)),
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
        loop {
            self.check()?;
            let now = Instant::now();
            self.anti_afk(now);
            let passed = now.duration_since(last).as_secs_f32().min(0.1);
            last = now;
            if now.duration_since(checked).as_secs_f32() > 0.4 {
                checked = now;
                if let Some(run) = self.find_run() {
                    if self.on_route() && !self.route_off {
                        // A battle cut the route step short: carry on with the
                        // rest of it after the battle, with the same heading.
                        if let Some(started) = self.route_started {
                            self.route_resume = Some(self.route_len.saturating_sub(now.duration_since(started)));
                        }
                    }
                    self.stop_moving();
                    return Ok(run);
                }
            }
            if self.options.walk_back
                && self.route.is_empty()
                && !self.route_off
                && now.duration_since(self.last_normal).as_secs_f32() > self.options.walk_back_seconds
            {
                let minutes = (self.options.walk_back_seconds / 60.0).round().max(1.0) as u32;
                self.log(&format!(
                    "No encounters for {minutes} minute{}. Walking back to the last spot.",
                    if minutes == 1 { "" } else { "s" }
                ));
                if let Some(run) = self.go_back()? {
                    return Ok(run);
                }
                self.last_normal = Instant::now();
                last = Instant::now();
                continue;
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
                (Some((x, y)), _) => Some((x, y, false)),
                (None, Some((x, y))) => {
                    if self.timer_until.is_none() {
                        self.timer_until = Some(now + Duration::from_secs_f32(TIMER_WAIT));
                        if !self.timer_logged {
                            self.timer_logged = true;
                            self.log("Saw a clock marker over the grass. Walking to it and waiting for the !.");
                        }
                    }
                    if self.timer_until.map(|t| now < t).unwrap_or(false) {
                        Some((x, y, true))
                    } else {
                        // Waited long enough: look elsewhere for a while.
                        self.timer_until = None;
                        self.timer_ignore_until = now + Duration::from_secs_f32(TIMER_REST);
                        seen = now - Duration::from_secs(10);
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
                    if self.on_route() && !self.route_off {
                        // Leave the saved route to walk to the marker. The
                        // moves walked from here on are recorded and replayed
                        // in reverse afterwards, so the hunter stands on the
                        // route spot again before it carries on.
                        if let Some(started) = self.route_started {
                            self.route_resume = Some(self.route_len.saturating_sub(now.duration_since(started)));
                        }
                        self.route_off = true;
                        self.hold(&[]);
                        self.turn_camera(false, 0.0);
                        self.trail.clear(now);
                        self.route_watch = None;
                        self.route_still = 0.0;
                    }
                    self.turn_camera(false, 0.0);
                    self.pace_stop = None;
                    self.route_started = None;
                    keys = vision::towards(marker_x, marker_y);
                    seen = now;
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
                            // Pushing against a wall is not movement: keep it
                            // out of the walk back.
                            self.trail.skip(now);
                            stuck_runs += 1;
                            if stuck_runs >= 4 {
                                // The same wall again and again: go another way
                                // for a moment so the hunt never locks up.
                                if is_timer {
                                    self.log("Stuck on the way to a clock marker. Trying another way.");
                                } else {
                                    self.log("Stuck on the way to a marker. Trying another way.");
                                }
                                self.scramble();
                                stuck_runs = 0;
                            } else {
                                self.log("Looks stuck, backing off.");
                                let back = vision::towards(1.0 - marker_x, 1.0 - marker_y);
                                self.hold(&back);
                                std::thread::sleep(Duration::from_millis(600));
                                self.hold(&[]);
                            }
                        } else {
                            stuck_runs = 0;
                        }
                        before = None;
                    }
                }
                None => {
                    if now.duration_since(seen).as_secs_f32() < 0.5 {
                        // Keep going if the marker is hidden for a moment.
                        self.hold(&keys);
                    } else {
                        before = None;
                        if self.route_off {
                            // The marker is gone (or its battle is over): walk
                            // the recorded moves back to the route, then carry
                            // on with the saved route.
                            if let Some(run) = self.return_to_route()? {
                                return Ok(run);
                            }
                            last = Instant::now();
                            continue;
                        }
                        if self.pace_stop.is_none() && !self.on_route() {
                            // Let go of the keys used to walk toward a lost marker.
                            self.hold(&[]);
                        }
                        self.end_pace(now);
                        if self.pace_stop.is_none() && self.on_route() {
                            // Saved route mode: repeat the recorded steps in a loop.
                            self.follow_route(now, &image)?;
                        } else if self.pace_stop.is_none() {
                            // Stay in the area: after a few seconds of pacing
                            // walk the trail back to the spot we came from.
                            if now.duration_since(self.home_at).as_secs_f32() >= HOME_LEASH {
                                if let Some(run) = self.go_back()? {
                                    return Ok(run);
                                }
                                self.home_at = Instant::now();
                                self.next_wander = Instant::now()
                                    + Duration::from_secs_f32(self.rng.between(0.3, 0.8));
                                continue;
                            }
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

    /// Undo the movements made since the last real encounter.
    /// Returns a Run button when a battle starts on the way back.
    fn go_back(&mut self) -> Result<Option<ocr::Word>, Halt> {
        self.stop_moving();
        let plan = self.trail.undo_plan();
        let mut checked = Instant::now() - Duration::from_secs(1);
        for step in plan {
            self.check()?;
            if step.turn != 0 {
                input::right_down();
                self.turning = true;
                input::move_rel(step.turn, 0);
            }
            self.hold(&step.keys);
            let until = Instant::now() + Duration::from_secs_f32(step.seconds.max(0.0));
            while Instant::now() < until {
                self.check()?;
                if checked.elapsed().as_secs_f32() > 0.4 {
                    checked = Instant::now();
                    if let Some(run) = self.find_run() {
                        self.stop_moving();
                        return Ok(Some(run));
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        self.stop_moving();
        self.clear_home();
        Ok(None)
    }

    /// Short WASD pacing with rests for the encounter cooldown.
    fn cooldown(&mut self) -> Result<(), Halt> {
        if self.on_route() {
            // On a saved route: stand still and wait out the cooldown. Any
            // move here would shift the walk back to the route and make the
            // hunter drift off the route loop.
            let end = Instant::now() + Duration::from_secs_f32(COOLDOWN);
            while Instant::now() < end {
                self.check()?;
                self.anti_afk(Instant::now());
                std::thread::sleep(Duration::from_millis(20));
            }
            self.stop_moving();
            return Ok(());
        }
        let end = Instant::now() + Duration::from_secs_f32(COOLDOWN);
        while Instant::now() < end {
            self.check()?;
            let now = Instant::now();
            self.anti_afk(now);
            self.end_pace(now);
            if self.pace_stop.is_none() && now >= self.next_wander {
                let frame = screen::full_screen().ok();
                self.wander(frame.as_ref())?;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        self.stop_moving();
        Ok(())
    }

    fn click_continue(&mut self, mut cont: ocr::Word) -> Result<bool, Halt> {
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(700));
            self.press_word(&cont)?;
            std::thread::sleep(Duration::from_millis(1200));
            match self.find_continue() {
                None => {
                    std::thread::sleep(Duration::from_millis(800));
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
        let mut enraged = self.panel_says_enraged();
        let mut shiny = self.panel_says_shiny();
        for attempt in 0..6 {
            let mut yes = None;
            for retry in 0..8 {
                self.check()?;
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
                let mut read = self.read_name(&yes);
                let mut panel = false;
                if read.is_empty() {
                    // The confirm box can be hard to read. The wild Eleon's
                    // name is also in the top-right battle panel.
                    let from_panel = self.panel_name();
                    if !from_panel.is_empty() {
                        read = from_panel;
                        panel = true;
                        if self.panel_says_enraged() {
                            enraged = true;
                        }
                        if self.panel_says_shiny() {
                            shiny = true;
                        }
                    }
                }
                let (clean, read_shiny, read_enraged) = name::strip_labels(&read);
                if read_shiny {
                    shiny = true;
                }
                if read_enraged {
                    enraged = true;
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
            if attempt == 0 && !name.is_empty() && !enraged {
                // This is a normal encounter: remember this spot to come back to.
                self.last_normal = Instant::now();
                // While off the saved route the trail holds the way back to
                // the route; keep it.
                if !self.route_off {
                    self.clear_home();
                }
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
            std::thread::sleep(Duration::from_secs(2));
            let end = Instant::now() + Duration::from_secs(25);
            let mut cont: Option<ocr::Word> = None;
            while Instant::now() < end {
                self.check()?;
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
                    std::thread::sleep(Duration::from_secs(2));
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
        self.last_normal = Instant::now();
        self.clear_home();
        let intro = if self.route.is_empty() {
            format!(
                "Hunting {}. Stand in the grass and keep the game in front.",
                self.targets.join(", ")
            )
        } else {
            format!(
                "Hunting {}. On the saved route: repeating it in a loop. Keep the game in front.",
                self.targets.join(", ")
            )
        };
        self.log(&intro);
        loop {
            let run_button = match self.seek() {
                Ok(button) => button,
                Err(halt) => return self.finish_halt(halt),
            };
            self.encounters += 1;
            (self.sink)(HuntEvent::Encounters(self.encounters));
            self.log(&format!("Battle found. Encounter #{}", self.encounters));
            match self.battle(Some(run_button)) {
                Ok(BattleEnd::Escaped) => {
                    self.log("Left the battle. Walking off the cooldown.");
                    if let Err(halt) = self.cooldown() {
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

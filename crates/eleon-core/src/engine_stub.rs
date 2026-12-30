//! Non-Windows stub so the app shell and tests can build everywhere.
//! The hunt itself needs Windows screen capture, input and OCR.

use crate::route::RouteStep;

#[derive(Clone, Debug)]
pub enum HuntEvent {
    Log(String),
    Encounters(u32),
    Finished {
        found: bool,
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
    /// Steps of a saved route to walk in a loop. Empty = pace in the grass.
    pub route: Vec<RouteStep>,
    /// Names of all Eleons that can be caught in the wild.
    pub known_names: Vec<String>,
}

impl Default for HuntOptions {
    fn default() -> Self {
        HuntOptions {
            chime: true,
            chime_volume: 0.7,
            walk_back: true,
            walk_back_seconds: 300.0,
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

pub struct HuntControl;

impl HuntControl {
    pub fn stop(&self) {}
}

pub fn start(
    target: &str,
    sink: impl Fn(HuntEvent) + Send + Sync + 'static,
) -> Result<HuntControl, String> {
    start_with(&[target.to_string()], sink, HuntOptions::default())
}

pub fn start_with(
    _targets: &[String],
    sink: impl Fn(HuntEvent) + Send + Sync + 'static,
    _options: HuntOptions,
) -> Result<HuntControl, String> {
    let message = "The hunter only runs on Windows 10 or 11.".to_string();
    sink(HuntEvent::Log(message.clone()));
    sink(HuntEvent::Finished {
        found: false,
        paused: false,
        target: String::new(),
        reason: message.clone(),
    });
    Err(message)
}

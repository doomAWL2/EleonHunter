//! Non-Windows stub so the app shell and tests can build everywhere.
//! The hunt itself needs Windows screen capture, input and OCR.

#[derive(Clone, Debug)]
pub enum HuntEvent {
    Log(String),
    Encounters(u32),
    Finished {
        found: bool,
        target: String,
        reason: String,
    },
}

pub struct HuntControl;

impl HuntControl {
    pub fn stop(&self) {}
}

pub fn start(
    _target: &str,
    sink: impl Fn(HuntEvent) + Send + Sync + 'static,
) -> Result<HuntControl, String> {
    let message = "The hunter only runs on Windows 10 or 11.".to_string();
    sink(HuntEvent::Log(message.clone()));
    sink(HuntEvent::Finished {
        found: false,
        target: String::new(),
        reason: message.clone(),
    });
    Err(message)
}

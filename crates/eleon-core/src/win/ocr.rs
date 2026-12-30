//! Text reading with the OCR engine that ships with Windows 10 and 11
//! (Windows.Media.Ocr). No Tesseract install is needed.

use std::sync::Once;

use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::WinRT::RoInitialize;

use crate::vision::Frame;

static INIT: Once = Once::new();

fn init() {
    INIT.call_once(|| unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
    });
}

/// One word found by OCR, with the centre of its bounding box in frame pixels.
#[derive(Clone, Debug)]
pub struct Word {
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Word {
    /// The middle of the word's box. A click there lands on the middle of a
    /// button, not on its side.
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

/// Read all words in a frame.
pub fn words(frame: &Frame) -> Result<Vec<Word>, String> {
    if frame.width == 0 || frame.height == 0 {
        return Ok(Vec::new());
    }
    init();
    let width = frame.width as i32;
    let height = frame.height as i32;
    unsafe {
        let writer = DataWriter::new().map_err(|e| format!("OCR buffer: {e}"))?;
        writer
            .WriteBytes(&frame.bgra)
            .map_err(|e| format!("OCR buffer: {e}"))?;
        let buffer = writer.DetachBuffer().map_err(|e| format!("OCR buffer: {e}"))?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, width, height)
            .map_err(|e| format!("OCR image: {e}"))?;
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()
            .map_err(|_| "Windows OCR is not ready on this PC. Install the English OCR language pack, then try again.".to_string())?;
        let result = engine
            .RecognizeAsync(&bitmap)
            .map_err(|e| format!("OCR failed: {e}"))?
            .get()
            .map_err(|e| format!("OCR failed: {e}"))?;
        let mut out = Vec::new();
        let lines = result.Lines().map_err(|e| format!("OCR result: {e}"))?;
        for line in lines {
            let mut line_words = Vec::new();
            let words = line.Words().map_err(|e| format!("OCR result: {e}"))?;
            for word in words {
                let rect = word.BoundingRect().map_err(|e| format!("OCR result: {e}"))?;
                let (x, y, w, h) = (
                    rect.X.round() as i32,
                    rect.Y.round() as i32,
                    rect.Width.round() as i32,
                    rect.Height.round() as i32,
                );
                if w <= 0 || h <= 0 {
                    continue;
                }
                line_words.push(Word {
                    text: word.Text().map(|t| t.to_string_lossy()).unwrap_or_default(),
                    x: x + w / 2,
                    y: y + h / 2,
                    w,
                    h,
                });
            }
            out.extend(line_words);
        }
        Ok(out)
    }
}

fn letters(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Does this OCR word read as the given button word ("run", "yes", ...)?
pub fn word_is(word: &Word, wanted: &str) -> bool {
    letters(&word.text) == wanted
}

/// Like [`word_is`], but also accepts a one-letter OCR slip on longer button
/// words ("Ves" for "Yes", "Continuo" for "Continue"), so a small misread
/// does not stop the hunt.
pub fn word_like(word: &Word, wanted: &str) -> bool {
    if word_is(word, wanted) {
        return true;
    }
    let read = letters(&word.text);
    if wanted.len() < 3 || read.is_empty() || read.len() > wanted.len() + 2 {
        return false;
    }
    crate::name::distance(&read, wanted) <= 1
}

/// Join the text of several OCR words with spaces.
pub fn join_text(words: &[Word]) -> String {
    words
        .iter()
        .map(|w| w.text.trim())
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

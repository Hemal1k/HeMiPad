//! Languages: English; Czech when the display language of Windows is Czech.
//! The user can also pick the language by hand (Settings → Language), which is remembered.

use std::sync::atomic::{AtomicU8, Ordering};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

/// The language picked by hand: 0 = as Windows, 1 = English, 2 = Czech.
static CHOICE: AtomicU8 = AtomicU8::new(0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    Windows,
    English,
    Czech,
}

impl Choice {
    pub fn key(self) -> &'static str {
        match self {
            Choice::Windows => "auto",
            Choice::English => "en",
            Choice::Czech => "cs",
        }
    }

    pub fn from_key(k: &str) -> Choice {
        match k {
            "en" => Choice::English,
            "cs" => Choice::Czech,
            _ => Choice::Windows,
        }
    }
}

pub fn set(c: Choice) {
    CHOICE.store(c as u8, Ordering::Relaxed);
}

/// True when Windows shows its texts in Czech (primary language 0x05).
pub fn windows_cz() -> bool {
    // Debug builds only: HEMIPAD_LANG=en / cs to test the other language on this PC
    if cfg!(debug_assertions) {
        match std::env::var("HEMIPAD_LANG").as_deref() {
            Ok("en") => return false,
            Ok("cs") => return true,
            _ => {}
        }
    }
    // SAFETY: no arguments, it only returns the language id.
    (unsafe { GetUserDefaultUILanguage() } & 0x3FF) == 0x05
}

/// True when the app speaks Czech.
pub fn cz() -> bool {
    match CHOICE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => windows_cz(),
    }
}

/// The text in the language of the app.
pub fn tr<'a>(en: &'a str, cs: &'a str) -> &'a str {
    if cz() { cs } else { en }
}

/// The form for a count, by the Czech rules: 1 → `one`, 2–4 → `few`, anything else → `many`
/// ("1 znak", "3 znaky", "5 znaků"). For English give the plural as both `few` and `many`.
pub fn plural<'a>(n: usize, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    match n {
        1 => one,
        2..=4 => few,
        _ => many,
    }
}

/// One language for all HeMi apps (idea from WinRust, MIT/Apache-2.0): %AppData%\HeMi\language.txt holds auto, en or cs.
/// A language picked in any HeMi app is written there, and the running apps switch to it at once, without a restart.
const SHARED_KEYS: [&str; 3] = ["auto", "en", "cs"];

fn shared_file() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|d| {
        std::path::PathBuf::from(d)
            .join("HeMi")
            .join("language.txt")
    })
}

fn shared_time() -> Option<std::time::SystemTime> {
    std::fs::metadata(shared_file()?).ok()?.modified().ok()
}

/// The language shared by the HeMi apps, if one was picked yet.
pub fn read_shared() -> Option<Choice> {
    let text = std::fs::read_to_string(shared_file()?).ok()?;
    SHARED_KEYS
        .iter()
        .position(|k| text.trim().eq_ignore_ascii_case(k))
        .map(|i| Choice::from_key(SHARED_KEYS[i]))
}

/// The language picked in this app, for the other HeMi apps.
pub fn write_shared(choice: Choice) {
    let Some(file) = shared_file() else { return };
    if read_shared() == Some(choice) {
        return;
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, choice.key());
}

/// The language picked now.
pub fn choice() -> Choice {
    match CHOICE.load(Ordering::Relaxed) {
        1 => Choice::English,
        2 => Choice::Czech,
        _ => Choice::Windows,
    }
}

/// At the start: the shared language wins over the app's own setting; the file is made from it when there is none.
pub fn start_shared(own: Choice) -> Choice {
    let choice = match read_shared() {
        Some(c) => c,
        None => {
            write_shared(own);
            own
        }
    };
    set(choice);
    choice
}

/// Follows the shared language: a thread looks at the time of the file once a second; a change switches the texts and redraws.
pub fn watch_shared(ctx: &eframe::egui::Context) {
    let ctx = ctx.clone();
    let _ = std::thread::Builder::new()
        .name("language".into())
        .spawn(move || {
            let mut seen = shared_time();
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let now = shared_time();
                if now == seen {
                    continue;
                }
                seen = now;
                if let Some(c) = read_shared().filter(|&c| c != choice()) {
                    set(c);
                    ctx.request_repaint();
                }
            }
        });
}

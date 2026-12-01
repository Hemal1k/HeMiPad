// HeMiPad – a fast, simple text editor: the classic Notepad in the look of Windows 11.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod doc;
mod i18n;
mod launcher;
mod log;
mod print;
mod settings;
mod shell_menu;
mod spell;
mod syntax;
mod sys;
mod theme;
mod widgets;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    // the file to open: "HeMiPad.exe file" (also how File Explorer starts it with Open with); started instead of
    // Windows Notepad (an option of the installer), the file is read from the command line as Notepad reads it
    let file: Option<PathBuf> = match notepad_file(&command_line()) {
        Some(f) => f,
        None => std::env::args_os()
            .skip(1)
            .map(PathBuf::from)
            .find(|a| !a.as_os_str().is_empty()),
    };
    let mut s = settings::Settings::load();
    s.language = i18n::start_shared(s.language);
    log::set_enabled(s.logging);
    log::catch_panics();
    // the installer after an installation or a move to another folder: the File Explorer item points to this exe
    if file.as_deref().and_then(|f| f.to_str()) == Some("--repair") {
        shell_menu::repair();
        return Ok(());
    }
    shell_menu::repair_if_broken();

    let icon = egui::IconData {
        rgba: include_bytes!("../assets/HeMiPad-64.rgba").to_vec(),
        width: 64,
        height: 64,
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("HeMiPad")
        .with_app_id("HeMiPad")
        .with_inner_size([s.width, s.height])
        .with_min_inner_size([360.0, 240.0])
        .with_maximized(s.maximized)
        .with_icon(icon)
        .with_drag_and_drop(true)
        // transparent, so the Mica of Windows 11 shows around the text
        .with_transparent(true);
    // where the window was last time – only when that place is still on a monitor
    let pos = s
        .position
        .filter(|&(x, y)| on_screen(x * s.scale, y * s.scale));
    if let Some((x, y)) = pos {
        viewport = viewport.with_position([x, y]);
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: pos.is_none(),
        ..Default::default()
    };
    eframe::run_native(
        "HeMiPad",
        options,
        Box::new(move |cc| Ok(Box::new(app::HeMiPadApp::new(cc, file, s)))),
    )
}

/// The switch the installer puts before the command line of Notepad (Image File Execution Options of notepad.exe).
const NOTEPAD: &str = "--notepad";

/// The whole command line of this process, as Windows passed it.
fn command_line() -> String {
    // SAFETY: GetCommandLineW returns a NUL-terminated string owned by the process, valid for its whole life.
    unsafe {
        let p = windows_sys::Win32::System::Environment::GetCommandLineW();
        if p.is_null() {
            return String::new();
        }
        let len = (0..).take_while(|&i| *p.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }
}

/// Started instead of Notepad: `"HeMiPad.exe" --notepad C:\Windows\System32\notepad.exe [switches] [file]`.
/// Some(file) then (None inside when Notepad was started without one), None for any other start. As Notepad does,
/// the rest of the line is one file even with spaces and no quotes; its switches (/A, /W, /P …) are skipped.
fn notepad_file(line: &str) -> Option<Option<PathBuf>> {
    let rest = skip_token(line).trim_start();
    let rest = rest.strip_prefix(NOTEPAD)?;
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    // the path of notepad.exe, then its switches
    let mut rest = skip_token(rest.trim_start()).trim();
    while rest.starts_with('/') {
        rest = skip_token(rest).trim_start();
    }
    let file = rest.trim().trim_matches('"').trim();
    Some((!file.is_empty()).then(|| PathBuf::from(file)))
}

/// The line after its first token ("quoted" or up to the next space).
fn skip_token(s: &str) -> &str {
    if let Some(q) = s.strip_prefix('"') {
        return q.find('"').map_or("", |i| &q[i + 1..]);
    }
    s.find(char::is_whitespace).map_or("", |i| &s[i..])
}

/// True when the top left corner of the title bar (screen pixels) is on a monitor.
fn on_screen(x: f32, y: f32) -> bool {
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
    let p = windows_sys::Win32::Foundation::POINT {
        x: x as i32 + 80,
        y: y as i32 + 16,
    };
    // SAFETY: the point is passed by value; the returned handle is only compared with null.
    !unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONULL) }.is_null()
}

#[cfg(test)]
mod tests {
    use super::notepad_file;
    use std::path::PathBuf;

    #[test]
    fn notepad_command_lines() {
        let f = |s: &str| notepad_file(s);
        let p = |s: &str| Some(Some(PathBuf::from(s)));
        assert_eq!(f(r#""C:\HeMi\HeMiPad.exe" a.txt"#), None);
        assert_eq!(f(r#""C:\HeMi\HeMiPad.exe" --notepadx a.txt"#), None);
        assert_eq!(
            f(r#""C:\HeMi\HeMiPad.exe" --notepad C:\Windows\system32\NOTEPAD.EXE"#),
            Some(None)
        );
        assert_eq!(
            f(
                r#""C:\HeMi\HeMiPad.exe" --notepad C:\Windows\system32\NOTEPAD.EXE C:\My Docs\a b.txt"#
            ),
            p(r"C:\My Docs\a b.txt")
        );
        assert_eq!(
            f(r#""C:\HeMi\HeMiPad.exe" --notepad "C:\Windows\notepad.exe" "C:\x y\a.log""#),
            p(r"C:\x y\a.log")
        );
        assert_eq!(
            f(r#""C:\HeMi\HeMiPad.exe" --notepad notepad /A C:\a.txt"#),
            p(r"C:\a.txt")
        );
        assert_eq!(
            f(r#""C:\HeMi\HeMiPad.exe" --notepad notepad.exe   "#),
            Some(None)
        );
    }
}

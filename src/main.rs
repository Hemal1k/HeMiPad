// HeMiPad – a fast, simple text editor: the classic Notepad in the look of Windows 11.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod checker;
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
mod ui;

use gpui_kit::*;
use std::path::PathBuf;

fn main() {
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
    if file.as_deref().and_then(|f| f.to_str()) == Some("--repair") {
        shell_menu::repair();
        return;
    }
    shell_menu::repair_if_broken();

    // the icons the components draw; without them they stay blank
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            use gpui_kit::component::theme::{Theme, ThemeRegistry};
            // the colors of the components (tooltips, text fields, scroll bars): HeMi Light / HeMi Dark
            if ThemeRegistry::global_mut(cx)
                .load_themes_from_str(include_str!("../assets/hemi-theme.json"))
                .is_ok()
            {
                let themes = ThemeRegistry::global(cx).themes();
                if let (Some(light), Some(dark)) =
                    (themes.get("HeMi Light"), themes.get("HeMi Dark"))
                {
                    let (light, dark) = (light.clone(), dark.clone());
                    Theme::update(cx, |t| {
                        t.light_theme = light;
                        t.dark_theme = dark;
                    });
                }
            }
            app::bind_keys(cx);
            // the window where it was last time (when that place is still on a monitor), else in the middle
            let size = size(px(s.width), px(s.height));
            let pos = s
                .position
                .filter(|&(x, y)| on_screen(x * s.scale, y * s.scale));
            let bounds = match pos {
                Some((x, y)) => Bounds::new(point(px(x), px(y)), size),
                None => Bounds::centered(None, size, cx),
            };
            let options = WindowOptions {
                // Mica on Windows 11 22H2 and newer; older Windows: the plain color of the window (app.rs)
                window_background: if theme::mica() {
                    WindowBackgroundAppearance::MicaBackdrop
                } else {
                    WindowBackgroundAppearance::Opaque
                },
                window_bounds: Some(if s.maximized {
                    WindowBounds::Maximized(bounds)
                } else {
                    WindowBounds::Windowed(bounds)
                }),
                window_min_size: Some(gpui_kit::size(px(360.0), px(240.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some("HeMiPad".into()),
                    ..Default::default()
                }),
                app_id: Some("HeMiPad".into()),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| app::HeMiPadApp::new(file, s, window, cx))
            })
            .detach();
        });
}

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

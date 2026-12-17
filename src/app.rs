//! The window of HeMiPad: the menu bar, the find bar, the editor, the status bar and the dialogs.
//! It does everything the classic Notepad does, plus colors for JSON / YAML / XML / INI / Markdown
//! (coloring only), line numbers and the spell checker of Windows.
//!
//! Light on the system: nothing is drawn while nobody does anything, the theme and the language are looked at
//! a few times a second, and the spelling is checked on a thread of its own.

use crate::checker::{self, Checker, Core};
use crate::doc::{self, Encoding, Eol};
use crate::i18n::{self, plural, tr};
use crate::log;
use crate::settings::Settings;
use crate::syntax::{self, Colors, Kind, Lang};
use crate::sys;
use crate::theme::{self, Color32, Palette, fonts, glyph};
use crate::ui::{self, Btn, Tone, card, row, section, text};
use gpui_kit::component::input::{
    self as input, Editor, EditorState, FoldRange, GutterStyle,
    HighlightStyleResolver, Input, InputEdit, InputEvent, InputHighlighter, InputState,
    Rope, RopeExt, SpellChecker, TabSize,
};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WindowHandle, WindowsDisplayHandle,
};
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// Problems and ideas: the Issues of the project on GitHub – opened in the default browser on a click (HeMiPad itself never goes online).
const CONTACT: &str = "https://github.com/Hemal1k/HeMiPad/issues";
const PROJECT: &str = "https://github.com/Hemal1k/HeMiPad";
const RELEASES: &str = "https://github.com/Hemal1k/HeMiPad/releases";
/// Texts longer than this are not colored (it would slow down typing).
const MAX_COLORED: usize = 4_000_000;
/// Longer texts are not wrapped (the editor wraps all lines at once, which takes seconds in a huge file).
const MAX_WRAPPED: usize = 1_000_000;
/// Set by the spell checker's thread: the window looks at its replies.
static DIRTY: AtomicBool = AtomicBool::new(false);

actions!(
    hemipad,
    [
        New,
        NewWindow,
        Open,
        Save,
        SaveAs,
        PageSetup,
        Print,
        Exit,
        UndoText,
        RedoText,
        CutText,
        CopyText,
        PasteText,
        DeleteText,
        SelectAllText,
        Find,
        ReplaceBar,
        FindNext,
        FindPrevious,
        GoTo,
        TimeDate,
        WordWrap,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        StatusBar,
        LineNumbers,
        Spelling,
        Syntax,
    ]
);

/// The encoding chosen in the status bar (its place in `Encoding::ALL`).
#[derive(Clone, PartialEq, Action)]
#[action(namespace = hemipad, no_json)]
pub struct SetEncoding(pub usize);

/// The line endings chosen in the status bar (their place in `Eol::ALL`).
#[derive(Clone, PartialEq, Action)]
#[action(namespace = hemipad, no_json)]
pub struct SetEol(pub usize);

/// The shortcuts of Notepad (Ctrl+F and Ctrl+H are bound by the editor itself: caught in `render`).
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-n", New, None),
        KeyBinding::new("ctrl-shift-n", NewWindow, None),
        KeyBinding::new("ctrl-o", Open, None),
        KeyBinding::new("ctrl-s", Save, None),
        KeyBinding::new("ctrl-shift-s", SaveAs, None),
        KeyBinding::new("ctrl-p", Print, None),
        KeyBinding::new("ctrl-w", Exit, None),
        KeyBinding::new("ctrl-f", Find, None),
        KeyBinding::new("ctrl-h", ReplaceBar, None),
        KeyBinding::new("f3", FindNext, None),
        KeyBinding::new("shift-f3", FindPrevious, None),
        KeyBinding::new("ctrl-g", GoTo, None),
        KeyBinding::new("f5", TimeDate, None),
        KeyBinding::new("alt-z", WordWrap, None),
        KeyBinding::new("ctrl-=", ZoomIn, None),
        KeyBinding::new("ctrl-+", ZoomIn, None),
        KeyBinding::new("ctrl-shift-=", ZoomIn, None),
        KeyBinding::new("ctrl--", ZoomOut, None),
        KeyBinding::new("ctrl-0", ZoomReset, None),
        KeyBinding::new("ctrl-1", ZoomReset, None),
        KeyBinding::new("ctrl-l", LineNumbers, None),
        KeyBinding::new("f7", Spelling, None),
    ]);
}

/// A fast hash of the text (to know whether it changed, and which text the wrong words belong to).
pub fn hash(s: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ s.len() as u64;
    for c in s.as_bytes().chunks(8) {
        let mut w = [0u8; 8];
        w[..c.len()].copy_from_slice(c);
        h = (h ^ u64::from_le_bytes(w)).wrapping_mul(0x0100_0000_01b3);
        h ^= h >> 29;
    }
    h
}

#[derive(Clone)]
enum Pending {
    New,
    Open,
    OpenPath(PathBuf),
    Close,
}

enum Dialog {
    SaveChanges(Pending),
    Reload,
    GoTo,
    NoPrinter,
    /// A big file (path, size in bytes): open it anyway?
    BigFile(PathBuf, u64),
    /// Another program changed the file since it was opened or saved: overwrite it? (path, what to do after)
    Overwrite(PathBuf, Option<Pending>),
    /// Some characters cannot be written in the encoding: save as UTF-8, anyway, or not? (path, what to do after)
    Lossy(PathBuf, Option<Pending>),
}

struct Toast {
    text: String,
    tone: Tone,
    until: Instant,
}

#[derive(Clone)]
enum Act {
    New,
    NewWindow,
    Open,
    Save,
    SaveAs,
    PageSetup,
    Print,
    Exit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
    Find(bool),
    FindNext(bool),
    ReplaceOne,
    ReplaceAll,
    CloseFind,
    ToggleReplace,
    MatchCase,
    WrapAround,
    GoTo,
    TimeDate,
    WordWrap,
    Zoom(i32),
    StatusBar,
    LineNumbers,
    Spelling,
    Syntax,
    About(bool),
    /// HeMi Launcher, for the updates.
    Launcher,
    Encoding(Encoding),
    Eol(Eol),
    DismissToast,
    Licences,
    OpenUrl(&'static str),
    SpellReplace(Range<usize>, String),
    SpellAdd(String),
    SpellIgnore(String),
    UiLang(i18n::Choice),
    Theme(u8),
    ShellMenu,
    ToggleClassic,
    Logging,
    OpenLog,
    OpenSettingsFolder,
    /// A combo box of the settings opened (0 theme, 1 language) or closed.
    Dropdown(Option<u8>),
    /// A button of a dialog (its number; usize::MAX = closed without a choice).
    DialogChoice(usize),
    /// The menus of the menu bar (0 File, 1 Edit, 2 View) and of the status bar (3 encoding, 4 line endings, 5 zoom).
    Menu(usize),
    CloseMenu,
}

/// The coloring of the text for the editor: the colored ranges of `syntax::spans`, computed again after a change.
struct PadHighlighter {
    lang: Lang,
    colors: Colors,
    spans: Vec<(Range<usize>, Kind)>,
    /// The wrong words are drawn here too (the editor itself underlines them only in plain text fields).
    spell: Rc<RefCell<Core>>,
    wavy: Hsla,
    /// The text found by the find bar (shown also while the find bar has the keyboard).
    found: Rc<RefCell<Option<Range<usize>>>>,
    found_bg: Hsla,
}

impl InputHighlighter for PadHighlighter {
    fn language(&self) -> SharedString {
        "hemipad".into()
    }

    fn update(
        &mut self,
        _: Option<InputEdit>,
        text: &Rope,
        _: bool,
        _: &mut Window,
        _: &mut Context<EditorState>,
    ) {
        self.spans = if self.lang == Lang::Plain || text.len() > MAX_COLORED {
            Vec::new()
        } else {
            syntax::spans(self.lang, &text.to_string())
        };
    }

    fn styles(
        &self,
        range: &Range<usize>,
        _: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        let mut out = Vec::new();
        let mut at = range.start;
        let first = self.spans.partition_point(|(r, _)| r.end <= range.start);
        for (r, k) in &self.spans[first..] {
            if r.start >= range.end {
                break;
            }
            let (s, e) = (r.start.max(range.start), r.end.min(range.end));
            if s > at {
                out.push((at..s, HighlightStyle::default()));
            }
            if e > s {
                out.push((s..e, self.colors.style(*k)));
                at = e;
            }
        }
        if at < range.end {
            out.push((at..range.end, HighlightStyle::default()));
        }
        let out = match self.spell.borrow().shown() {
            Some(wrong) if !wrong.is_empty() => underline(out, &wrong, self.wavy),
            _ => out,
        };
        match self.found.borrow().clone() {
            Some(f) => mark(out, &f, self.found_bg),
            None => out,
        }
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

/// The runs with a red wavy line under the parts that are in `wrong` (sorted byte ranges).
fn underline(
    runs: Vec<(Range<usize>, HighlightStyle)>,
    wrong: &[Range<usize>],
    color: Hsla,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut out = Vec::with_capacity(runs.len() + 4);
    for (r, style) in runs {
        let mut at = r.start;
        let first = wrong.partition_point(|w| w.end <= r.start);
        for w in &wrong[first..] {
            if w.start >= r.end {
                break;
            }
            let (s, e) = (w.start.max(r.start), w.end.min(r.end));
            if s > at {
                out.push((at..s, style));
            }
            if e > s {
                let mut wavy = style;
                wavy.underline = Some(UnderlineStyle {
                    color: Some(color),
                    thickness: px(1.0),
                    wavy: true,
                });
                out.push((s..e, wavy));
                at = e;
            }
        }
        if at < r.end {
            out.push((at..r.end, style));
        }
    }
    out
}

/// The runs with a background under `found`.
fn mark(
    runs: Vec<(Range<usize>, HighlightStyle)>,
    found: &Range<usize>,
    bg: Hsla,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut out = Vec::with_capacity(runs.len() + 2);
    for (r, style) in runs {
        let (s, e) = (found.start.max(r.start), found.end.min(r.end));
        if s >= e {
            out.push((r, style));
            continue;
        }
        if s > r.start {
            out.push((r.start..s, style));
        }
        let mut lit = style;
        lit.background_color = Some(bg);
        out.push((s..e, lit));
        if e < r.end {
            out.push((e..r.end, style));
        }
    }
    out
}

pub struct HeMiPadApp {
    /// The item Open in HeMiPad is in the File Explorer menu.
    shell_menu: bool,
    /// Windows 11 with the full right-click menu of Windows 10 (for this user).
    classic_on: bool,
    /// Windows 11: its new menu shows the item only under "Show more options".
    win11: bool,
    p: Palette,
    source: theme::Source,
    theme_checked: Instant,
    hwnd: isize,
    s: Settings,
    saved_settings: Settings,
    /// Saving the settings failed (told once, until it works again).
    settings_failed: bool,

    editor: Entity<EditorState>,
    find_field: Entity<InputState>,
    replace_field: Entity<InputState>,
    goto_field: Entity<InputState>,
    path: Option<PathBuf>,
    enc: Encoding,
    eol: Eol,
    lang: Lang,
    indent: String,
    /// The hash of the text now and when it was saved.
    hash: u64,
    saved_hash: u64,
    modified: bool,
    mtime: Option<SystemTime>,
    title: String,
    lines: usize,
    chars: usize,
    /// The colors, the language and the zoom the editor was set up with last.
    editor_look: Option<(Colors, Lang, bool)>,

    find: bool,
    show_replace: bool,
    dialog: Option<Dialog>,
    toast: Option<Toast>,
    about: bool,
    dropdown: Option<u8>,
    allow_close: bool,

    spell: Rc<RefCell<Core>>,
    spell_checker: Rc<dyn SpellChecker>,
    spell_attached: bool,
    /// "No dictionary" was told.
    spell_told: bool,
    /// The text is checked this long after typing stops.
    spell_due: Option<Instant>,
    /// "No word wrap in a big file" was told for this file.
    wrap_told: bool,
    found: Rc<RefCell<Option<Range<usize>>>>,
    /// The open menu (of the menu bar, the status bar or a right click).
    menu: Option<ui::PopupMenu>,

    focus: FocusHandle,
    /// Where the menu buttons are (the menus open under them).
    anchors: [Rc<Cell<Bounds<Pixels>>>; 6],
    _subscriptions: Vec<Subscription>,
}

impl HeMiPadApp {
    pub fn new(file: Option<PathBuf>, s: Settings, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let source = theme::read_source(s.theme);
        let p = theme::palette(&source);
        let hwnd = window_hwnd(window);
        theme::style_window(hwnd, &p);
        apply_component_theme(&p, cx);
        i18n::watch_shared();

        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("hemipad")
                .folding(false)
                .indent_guides(false)
                .line_number(s.line_numbers)
                .soft_wrap(s.word_wrap)
                .auto_close(false)
                .context_menu(false)
        });
        let field = |hint: &str, window: &mut Window, cx: &mut Context<Self>| {
            let hint = hint.to_string();
            // the own menu of Windows 11 on a right click (field_input), not the Win32 one of the component
            cx.new(|cx| InputState::new(window, cx).placeholder(hint).context_menu(false))
        };
        let find_field = field(tr("Find", "Najít"), window, cx);
        let replace_field = field(tr("Replace with", "Nahradit čím"), window, cx);
        let goto_field = field("", window, cx);

        let mut subs = Vec::new();
        subs.push(cx.subscribe(&editor, |this, _, e: &InputEvent, cx| {
            if let InputEvent::Change = e {
                this.changed(cx);
            }
        }));
        subs.push(cx.subscribe_in(&find_field, window, |this, _, e: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { shift, .. } = e {
                this.act(vec![Act::FindNext(!shift)], window, cx);
            }
        }));
        subs.push(cx.subscribe_in(&replace_field, window, |this, _, e: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = e {
                this.act(vec![Act::ReplaceOne], window, cx);
            }
        }));
        subs.push(cx.subscribe_in(&goto_field, window, |this, _, e: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = e {
                this.act(vec![Act::DialogChoice(0)], window, cx);
            }
        }));
        // the window gets the focus back: another program may have changed the file
        subs.push(cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.check_disk(window, cx);
            }
        }));

        // closing the window: ask about unsaved changes, remember the window
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| this.close_requested(window, cx))
                .unwrap_or(true)
        });

        // the replies of the spell checker, the language and the theme
        cx.spawn_in(window, async move |this, cx| {
            loop {
                if this.update_in(cx, |app, window, cx| app.tick(window, cx)).is_err() {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
            }
        })
        .detach();

        let spell = Rc::new(RefCell::new(Core::default()));
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| DIRTY.store(true, Ordering::Relaxed));
        let spell_checker: Rc<dyn SpellChecker> = Rc::new(Checker {
            core: spell.clone(),
            wake,
        });
        let focus = cx.focus_handle();
        let mut app = HeMiPadApp {
            shell_menu: crate::shell_menu::is_on(),
            classic_on: crate::shell_menu::classic_is_on(),
            win11: sys::windows_11(),
            p,
            source,
            theme_checked: Instant::now(),
            hwnd,
            saved_settings: s.clone(),
            settings_failed: false,
            s,
            editor,
            find_field,
            replace_field,
            goto_field,
            path: None,
            enc: Encoding::Utf8,
            eol: Eol::CrLf,
            lang: Lang::Plain,
            indent: "\t".into(),
            hash: hash(""),
            saved_hash: hash(""),
            modified: false,
            mtime: None,
            title: String::new(),
            lines: 1,
            chars: 0,
            editor_look: None,
            find: false,
            show_replace: false,
            dialog: None,
            toast: None,
            about: false,
            dropdown: None,
            allow_close: false,
            spell,
            spell_checker,
            spell_attached: false,
            spell_told: false,
            spell_due: None,
            wrap_told: false,
            menu: None,
            found: Rc::default(),
            focus,
            anchors: Default::default(),
            _subscriptions: subs,
        };
        app.setup_editor(window, cx);
        if let Some(f) = file {
            if f.exists() {
                app.open(&f, window, cx);
            } else {
                app.lang = Lang::from_path(&f);
                app.path = Some(f);
                app.toast(
                    tr(
                        "The file does not exist yet – it will be created when you save.",
                        "Soubor zatím neexistuje – vytvoří se při uložení.",
                    ),
                    Tone::Caution,
                );
            }
        }
        app.focus_editor(window, cx);
        app
    }

    /// One look at what changed: the replies of the spell checker, the shared language, the theme, the toast.
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut changed = false;
        // another HeMi app switched the shared language: this app's setting follows it
        if self.s.language != i18n::choice() {
            self.s.language = i18n::choice();
            let _ = self.s.save();
            self.saved_settings.language = self.s.language;
            changed = true;
        }
        if DIRTY.swap(false, Ordering::Relaxed) {
            let fresh = {
                let mut core = self.spell.borrow_mut();
                core.poll();
                std::mem::take(&mut core.fresh)
            };
            if fresh {
                // the editor asks again (and gets the wrong words now)
                self.editor.update(cx, |e, cx| {
                    e.set_spell_checker(Some(self.spell_checker.clone()), cx);
                    e.refresh(cx);
                });
            }
            changed = true;
        }
        let not_added = std::mem::take(&mut self.spell.borrow_mut().not_added);
        for w in not_added {
            self.toast(
                tr(
                    "“{w}” could not be added to the dictionary of Windows.",
                    "„{w}“ se nepodařilo přidat do slovníku Windows.",
                )
                .replace("{w}", &w),
                Tone::Critical,
            );
            changed = true;
        }
        if self.spell.borrow().failed && !self.spell_told {
            self.spell_told = true;
            self.toast(
                tr(
                    "Windows has no spell checking dictionary for Czech or English.",
                    "Windows nemá slovník kontroly pravopisu pro češtinu ani angličtinu.",
                ),
                Tone::Caution,
            );
            changed = true;
        }
        if self.spell_due.is_some_and(|t| Instant::now() >= t) {
            self.spell_due = None;
            if self.spell_attached {
                let text = self.text(cx);
                self.spell_checker.misspelled_words(&text, cx);
            }
        }
        self.spell.borrow_mut().idle();
        changed |= self.follow_theme(window, cx, false);
        if self.toast.as_ref().is_some_and(|t| Instant::now() > t.until) {
            self.toast = None;
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    // ------------------------------------------------------------------ the document

    fn name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| tr("Untitled", "Bez názvu").to_string())
    }

    fn text(&self, cx: &App) -> String {
        self.editor.read(cx).value().to_string()
    }

    /// The text changed (typed, or put there by HeMiPad).
    fn changed(&mut self, cx: &mut Context<Self>) {
        let text = self.text(cx);
        self.hash = hash(&text);
        self.modified = self.hash != self.saved_hash;
        self.lines = text.bytes().filter(|&b| b == b'\n').count() + 1;
        self.chars = text.chars().count();
        self.spell.borrow_mut().current = self.hash;
        *self.found.borrow_mut() = None;
        self.attach_spelling(text.len(), cx);
        if self.spell_attached {
            self.spell_due = Some(Instant::now() + Duration::from_millis(700));
        }
        cx.notify();
    }

    fn spell_on(&self, len: usize) -> bool {
        self.s.spelling
            && self.lang.is_prose()
            && !self.spell.borrow().failed
            && len <= crate::spell::MAX_LEN
    }

    /// The spell checker in the editor while spelling is on for this text, else not (the dictionaries leave the memory).
    fn attach_spelling(&mut self, len: usize, cx: &mut Context<Self>) {
        let on = self.spell_on(len);
        if on == self.spell_attached {
            return;
        }
        self.spell_attached = on;
        if on {
            self.spell_due = Some(Instant::now());
        }
        let checker = on.then(|| self.spell_checker.clone());
        self.editor
            .update(cx, |e, cx| e.set_spell_checker(checker, cx));
        if !on {
            self.spell.borrow_mut().spell = None;
        }
    }

    /// The editor as the settings say: line numbers, word wrap, the indentation of the file, the colors.
    fn setup_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let colors = Colors::new(self.p.light, self.p.text, self.p.text2);
        let lang = if self.s.syntax { self.lang } else { Lang::Plain };
        let len = self.editor.read(cx).text().len();
        let line_numbers = self.s.line_numbers;
        let wrap = self.s.word_wrap && len <= MAX_WRAPPED;
        if self.s.word_wrap && !wrap && !self.wrap_told {
            self.wrap_told = true;
            self.toast(
                tr(
                    "Word wrap is off for files over 1 MB – it would make HeMiPad slow.",
                    "U souborů nad 1 MB je zalamování řádků vypnuté – HeMiPad by se zpomalil.",
                ),
                Tone::Caution,
            );
        }
        let tab = if self.indent == "\t" {
            TabSize {
                tab_size: 4,
                hard_tabs: true,
            }
        } else {
            TabSize {
                tab_size: self.indent.len().max(1),
                hard_tabs: false,
            }
        };
        let (spell, wavy) = (self.spell.clone(), Hsla::from(self.p.critical));
        let (found, found_bg) = (self.found.clone(), Hsla::from(self.p.accent.alpha(0x66)));
        let look = (colors, lang, true);
        let new_look = self.editor_look != Some(look);
        self.editor_look = Some(look);
        self.editor.update(cx, |e, cx| {
            e.set_line_number(line_numbers, window, cx);
            e.set_soft_wrap(wrap, window, cx);
            e.set_tab_size(tab, cx);
            if new_look {
                let factory: input::InputHighlighterFactory = Rc::new(move |_| {
                    Some(Box::new(PadHighlighter {
                        lang,
                        colors,
                        spans: Vec::new(),
                        spell: spell.clone(),
                        wavy,
                        found: found.clone(),
                        found_bg,
                    }) as Box<dyn InputHighlighter>)
                });
                e.set_highlighter_factory(factory, cx);
            }
        });
        self.attach_spelling(len, cx);
    }

    /// The text of a file (or a new one) in the editor: the cursor at `cursor` (bytes), no undo history.
    fn put_text(&mut self, text: &str, cursor: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |e, cx| {
            e.set_value(text, window, cx);
            e.set_selected_range(cursor..cursor, cx);
        });
        self.saved_hash = hash(text);
        self.indent = indent_unit(text, self.lang);
        self.wrap_told = false;
        // the wrong words of the old text are not those of this one
        self.spell_attached = false;
        self.editor.update(cx, |e, cx| e.set_spell_checker(None, cx));
        self.setup_editor(window, cx);
        self.changed(cx);
    }

    fn load(&mut self, path: &Path, forced: Option<Encoding>, window: &mut Window, cx: &mut Context<Self>) {
        match doc::load(path, forced) {
            Ok(l) => {
                // the log itself opened in HeMiPad: not written in it (the window would see it change at once)
                if log::file().is_none_or(|f| !same_file(&f, path)) {
                    log::write(&format!(
                        "Opened {} ({})",
                        path.display(),
                        l.encoding.label()
                    ));
                }
                self.enc = l.encoding;
                self.eol = l.eol;
                self.lang = Lang::from_path(path);
                self.path = Some(std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()));
                self.mtime = doc::modified_time(path);
                let mut text = l.text;
                let saved = hash(&text);
                let mut cursor = 0;
                // .LOG: Notepad adds the time and date at the end on every opening
                if text.starts_with(".LOG") {
                    if !text.ends_with('\n') {
                        text.push('\n');
                    }
                    text.push_str(&sys::time_date());
                    text.push('\n');
                    cursor = text.len();
                }
                self.put_text(&text, cursor, window, cx);
                self.saved_hash = saved;
                self.modified = self.hash != saved;
                if l.lossy {
                    let t = tr(
                        "Some bytes of the file cannot be read as {enc} (they show as “�”) – saving the file will change them.",
                        "Některé bajty souboru nejde přečíst jako {enc} (vidíš je jako „�“) – uložením souboru se změní.",
                    )
                    .replace("{enc}", self.enc.label());
                    self.toast(t, Tone::Caution);
                }
            }
            Err(e) => self.fail(
                format!(
                    "{}: {e}",
                    tr("The file cannot be opened", "Soubor nejde otevřít")
                ),
                Some(path),
            ),
        }
    }

    /// Opens a file the user picked: a big one only after a question (a huge one is refused by doc::load).
    fn open(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let size = doc::size(path);
        if size > doc::ASK_OPEN && size <= doc::MAX_OPEN {
            self.dialog = Some(Dialog::BigFile(path.to_path_buf(), size));
        } else {
            self.load(path, None, window, cx);
        }
    }

    fn new_doc(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.path = None;
        self.enc = Encoding::Utf8;
        self.eol = Eol::CrLf;
        self.lang = Lang::Plain;
        self.mtime = None;
        self.put_text("", 0, window, cx);
    }

    /// Saves; asks for a name when there is none or `as_new`. `then` runs after a successful save
    /// (it may come later, after a question about the file).
    fn save(&mut self, as_new: bool, then: Option<Pending>, window: &mut Window, cx: &mut Context<Self>) {
        let path = match (&self.path, as_new) {
            (Some(p), false) => p.clone(),
            _ => {
                let mut d = rfd::FileDialog::new()
                    .set_parent(&Parent(self.hwnd))
                    .set_title(tr("Save as", "Uložit jako"))
                    .add_filter(
                        tr("Text documents (*.txt)", "Textové dokumenty (*.txt)"),
                        &["txt"],
                    )
                    .add_filter(tr("All files (*.*)", "Všechny soubory (*.*)"), &["*"]);
                d = match &self.path {
                    Some(p) => {
                        let d = d.set_file_name(
                            p.file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        );
                        match p.parent() {
                            Some(dir) => d.set_directory(dir),
                            None => d,
                        }
                    }
                    None => d.set_file_name("*.txt"),
                };
                match d.save_file() {
                    Some(p) => p,
                    None => return,
                }
            }
        };
        self.save_checked(path, then, false, false, window, cx);
    }

    /// Before writing: another program changed the file (`changed_ok` = the user said overwrite), or characters
    /// would be lost in ANSI / OEM (`lossy_ok` = the user said save anyway). Each asks first, as Notepad does.
    fn save_checked(
        &mut self,
        path: PathBuf,
        then: Option<Pending>,
        changed_ok: bool,
        lossy_ok: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !changed_ok && self.path.as_ref() == Some(&path) {
            let now = doc::modified_time(&path);
            if now.is_some() && now != self.mtime {
                self.dialog = Some(Dialog::Overwrite(path, then));
                return;
            }
        }
        let text = self.text(cx);
        if !lossy_ok && doc::loses_characters(&text, self.enc) {
            self.dialog = Some(Dialog::Lossy(path, then));
            return;
        }
        if self.write(&path, &text, window, cx)
            && let Some(p) = then
        {
            self.run_pending(p, window, cx);
        }
    }

    /// Writes the file. False when it failed (told in a message).
    fn write(&mut self, path: &Path, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let path = path.to_path_buf();
        match doc::save(&path, text, self.enc, self.eol) {
            Ok(lossy) => {
                if log::file().is_none_or(|f| !same_file(&f, &path)) {
                    log::write(&format!(
                        "Saved {} ({}, {})",
                        path.display(),
                        self.enc.label(),
                        self.eol.label()
                    ));
                }
                if self.path.as_ref() != Some(&path) {
                    self.lang = Lang::from_path(&path);
                    self.indent = indent_unit(text, self.lang);
                    self.path = Some(path.clone());
                    self.setup_editor(window, cx);
                }
                self.saved_hash = hash(text);
                self.modified = self.hash != self.saved_hash;
                self.mtime = doc::modified_time(&path);
                if lossy {
                    let t = tr(
                        "Some characters cannot be written in {enc} – they were saved as “?”. Choose UTF-8 in the status bar to keep them.",
                        "Některé znaky nejde zapsat v {enc} – uložily se jako „?“. Aby zůstaly, zvol ve stavovém řádku UTF-8.",
                    )
                    .replace("{enc}", self.enc.label());
                    self.toast(t, Tone::Caution);
                }
                true
            }
            Err(e) => {
                self.fail(
                    format!(
                        "{}: {e}",
                        tr("The file cannot be saved", "Soubor nejde uložit")
                    ),
                    Some(&path),
                );
                false
            }
        }
    }

    fn guard(&mut self, p: Pending, window: &mut Window, cx: &mut Context<Self>) {
        if self.modified {
            self.dialog = Some(Dialog::SaveChanges(p));
        } else {
            self.run_pending(p, window, cx);
        }
    }

    fn run_pending(&mut self, p: Pending, window: &mut Window, cx: &mut Context<Self>) {
        match p {
            Pending::New => self.new_doc(window, cx),
            Pending::Open => {
                let mut d = rfd::FileDialog::new()
                    .set_parent(&Parent(self.hwnd))
                    .set_title(tr("Open", "Otevřít"))
                    .add_filter(tr("All files (*.*)", "Všechny soubory (*.*)"), &["*"])
                    .add_filter(
                        tr("Text documents (*.txt)", "Textové dokumenty (*.txt)"),
                        &["txt"],
                    );
                if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
                    d = d.set_directory(dir);
                }
                if let Some(f) = d.pick_file() {
                    self.open(&f, window, cx);
                }
            }
            Pending::OpenPath(f) => self.open(&f, window, cx),
            Pending::Close => {
                self.allow_close = true;
                window.remove_window();
                return;
            }
        }
        self.focus_editor(window, cx);
    }

    fn toast(&mut self, text: impl Into<String>, tone: Tone) {
        self.toast = Some(Toast {
            text: text.into(),
            tone,
            until: Instant::now() + Duration::from_secs(6),
        });
    }

    /// An error: shown, and written in the log (with the file it is about). Never with words of the text.
    fn fail(&mut self, text: String, file: Option<&Path>) {
        match file {
            Some(f) => log::write(&format!("Error: {text} [{}]", f.display())),
            None => log::write(&format!("Error: {text}")),
        }
        self.toast(text, Tone::Critical);
    }

    /// Another HeMiPad window (empty or with a file); a message when it does not start.
    fn new_window(&mut self, file: Option<&Path>) {
        if let Err(e) = sys::new_window(file) {
            self.fail(
                format!(
                    "{}: {e}",
                    tr("A new window cannot be opened", "Nové okno nejde otevřít")
                ),
                None,
            );
        }
    }

    /// Writes the settings when they changed; tells about a failure once a run.
    fn save_settings(&mut self) {
        if self.s == self.saved_settings {
            return;
        }
        self.saved_settings = self.s.clone();
        match self.s.save() {
            Ok(()) => self.settings_failed = false,
            Err(e) if !self.settings_failed => {
                self.settings_failed = true;
                self.fail(
                    format!(
                        "{}: {e}",
                        tr("The settings cannot be saved", "Nastavení nejde uložit")
                    ),
                    None,
                );
            }
            Err(_) => {}
        }
    }

    // ------------------------------------------------------------------ editing

    fn focus_editor(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |e, cx| e.focus(window, cx));
    }

    /// Selects the bytes `r` (the editor scrolls to them).
    fn select(&mut self, r: Range<usize>, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |e, cx| e.set_selected_range(r, cx));
    }

    fn selection(&self, cx: &App) -> Range<usize> {
        self.editor.read(cx).selected_range()
    }

    fn selected_text(&self, cx: &App) -> String {
        self.editor.read(cx).selected_text().to_string()
    }

    /// Replaces the bytes `r` with `with` as one step that Undo takes back.
    fn edit(&mut self, r: Range<usize>, with: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |e, cx| {
            e.set_selected_range(r, cx);
            e.replace(with.to_string(), window, cx);
        });
    }

    /// A command of the editor (Undo, Cut…), as if its shortcut were pressed in the text.
    fn editor_action(&self, a: Box<dyn Action>, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_editor(window, cx);
        window.dispatch_action(a, cx);
    }

    // ------------------------------------------------------------------ find

    fn find_next(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.find_field.read(cx).value().to_string();
        if query.is_empty() {
            self.act(vec![Act::Find(false)], window, cx);
            return;
        }
        let text = self.text(cx);
        let sel = self.selection(cx);
        match find_in(&text, &query, &sel, forward, self.s.match_case, self.s.wrap_around) {
            Some(r) => {
                *self.found.borrow_mut() = Some(r.clone());
                self.select(r, cx);
                self.editor.update(cx, |e, cx| e.refresh(cx));
            }
            None => self.toast(
                tr("Cannot find “{q}”.", "„{q}“ nelze najít.").replace("{q}", &query),
                Tone::Caution,
            ),
        }
    }

    fn matches_selection(&self, query: &str, cx: &App) -> bool {
        let sel = self.selected_text(cx);
        if self.s.match_case {
            sel == query
        } else {
            sel.to_lowercase() == query.to_lowercase()
        }
    }

    fn replace_one(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.find_field.read(cx).value().to_string();
        let r = self.replace_field.read(cx).value().to_string();
        if q.is_empty() {
            return;
        }
        if self.matches_selection(&q, cx) {
            let sel = self.selection(cx);
            self.edit(sel, &r, window, cx);
        }
        self.find_next(true, window, cx);
    }

    fn replace_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.find_field.read(cx).value().to_string();
        let r = self.replace_field.read(cx).value().to_string();
        if q.is_empty() {
            return;
        }
        let text = self.text(cx);
        let (out, n) = replace_in(&text, &q, &r, self.s.match_case);
        if n == 0 {
            self.toast(
                tr("Cannot find “{q}”.", "„{q}“ nelze najít.").replace("{q}", &q),
                Tone::Caution,
            );
            return;
        }
        self.editor.update(cx, |e, cx| {
            e.replace_all(out, window, cx);
            e.set_selected_range(0..0, cx);
        });
        self.toast(
            tr("Replaced: {n}", "Nahrazeno: {n}").replace("{n}", &n.to_string()),
            Tone::Success,
        );
    }

    // ------------------------------------------------------------------ the window

    /// Light / dark or the accent color changed (in Windows or in the settings): the new colors at once.
    fn follow_theme(&mut self, window: &mut Window, cx: &mut Context<Self>, now: bool) -> bool {
        if !now && self.theme_checked.elapsed() < Duration::from_secs(2) {
            return false;
        }
        self.theme_checked = Instant::now();
        let source = theme::read_source(self.s.theme);
        if source == self.source {
            return false;
        }
        self.source = source;
        self.p = theme::palette(&source);
        theme::style_window(self.hwnd, &self.p);
        apply_component_theme(&self.p, cx);
        self.setup_editor(window, cx);
        true
    }

    fn font_px(&self) -> f32 {
        (self.s.font.size * 96.0 / 72.0 * self.s.zoom).max(4.0)
    }

    /// Another program changed the file (checked when the window gets the focus back).
    fn check_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let now = doc::modified_time(&path);
        if now.is_none() || now == self.mtime || self.dialog.is_some() {
            return;
        }
        if self.modified {
            self.dialog = Some(Dialog::Reload);
        } else {
            self.reload(&path, window, cx);
            self.toast(
                tr(
                    "Another program changed the file – it was reloaded.",
                    "Jiný program soubor změnil – byl znovu načten.",
                ),
                Tone::Success,
            );
        }
        cx.notify();
    }

    /// Loads the file again, the cursor where it was.
    fn reload(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let keep = self.editor.read(cx).cursor();
        self.load(path, Some(self.enc), window, cx);
        let text = self.text(cx);
        let mut n = keep.min(text.len());
        while !text.is_char_boundary(n) {
            n -= 1;
        }
        self.select(n..n, cx);
    }

    /// The window is being closed: unsaved changes are asked about first; the size and place are remembered.
    fn close_requested(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.modified && !self.allow_close {
            if self.dialog.is_none() {
                self.dialog = Some(Dialog::SaveChanges(Pending::Close));
            }
            cx.notify();
            return false;
        }
        match window.window_bounds() {
            WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => {
                self.s.maximized = true;
                self.remember(b, window);
            }
            WindowBounds::Windowed(b) => {
                self.s.maximized = false;
                self.remember(b, window);
            }
        }
        // the window is closing: no place left to show a failure (the earlier changes were saved, or told)
        let _ = self.s.save();
        true
    }

    fn remember(&mut self, b: Bounds<Pixels>, window: &Window) {
        self.s.width = f32::from(b.size.width);
        self.s.height = f32::from(b.size.height);
        self.s.position = Some((f32::from(b.origin.x), f32::from(b.origin.y)));
        self.s.scale = window.scale_factor();
    }

    fn update_title(&mut self, window: &mut Window) {
        let t = format!(
            "{}{} - HeMiPad",
            if self.modified { "*" } else { "" },
            self.name()
        );
        if t != self.title {
            window.set_window_title(&t);
            self.title = t;
        }
    }

    // ------------------------------------------------------------------ the parts of the window

    /// A click that does `a`.
    fn on(cx: &Context<Self>, a: Act) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| {
            this.act(vec![a.clone()], window, cx)
        })
    }

    /// A menu item that does `a`.
    fn pick(cx: &Context<Self>, a: Act) -> ui::OnPick {
        let this = cx.weak_entity();
        Rc::new(move |window, cx| {
            let _ = this.update(cx, |app, cx| app.act(vec![a.clone()], window, cx));
        })
    }

    /// The menus of the menu bar and the status bar, in the look of Windows 11, under the button that opened them.
    fn show_menu(&mut self, which: usize, cx: &mut Context<Self>) {
        use ui::MenuEntry as M;
        let has_sel = !self.selection(cx).is_empty();
        let pk = |a: Act| Self::pick(cx, a);
        let zoom = || {
            vec![
                M::item(tr("Zoom in", "Přiblížit"), "Ctrl+Plus", pk(Act::Zoom(1))).glyph('\u{E8A3}'),
                M::item(tr("Zoom out", "Oddálit"), "Ctrl+Minus", pk(Act::Zoom(-1))).glyph('\u{E71F}'),
                M::item(tr("Restore default", "Obnovit výchozí"), "Ctrl+0", pk(Act::Zoom(0))),
            ]
        };
        let items = match which {
            0 => vec![
                M::item(tr("New", "Nový"), "Ctrl+N", pk(Act::New)).glyph('\u{E8A5}'),
                M::item(tr("New window", "Nové okno"), "Ctrl+Shift+N", pk(Act::NewWindow)).glyph('\u{E8A7}'),
                M::item(tr("Open…", "Otevřít…"), "Ctrl+O", pk(Act::Open)).glyph('\u{E838}'),
                M::item(tr("Save", "Uložit"), "Ctrl+S", pk(Act::Save)).glyph('\u{E74E}'),
                M::item(tr("Save as…", "Uložit jako…"), "Ctrl+Shift+S", pk(Act::SaveAs)).glyph('\u{E792}'),
                M::Line,
                M::sub(
                    tr("Print", "Tisk"),
                    vec![
                        M::item(tr("Print…", "Tisk…"), "Ctrl+P", pk(Act::Print)).glyph('\u{E749}'),
                        M::item(tr("Page setup…", "Vzhled stránky…"), "", pk(Act::PageSetup)),
                    ],
                )
                .glyph('\u{E749}'),
                M::Line,
                M::item(tr("Exit", "Konec"), "", pk(Act::Exit)),
            ],
            1 => vec![
                M::item(tr("Undo", "Zpět"), "Ctrl+Z", pk(Act::Undo)).glyph('\u{E7A7}'),
                M::item(tr("Redo", "Znovu"), "Ctrl+Y", pk(Act::Redo)).glyph('\u{E7A6}'),
                M::Line,
                M::item(tr("Cut", "Vyjmout"), "Ctrl+X", pk(Act::Cut)).glyph('\u{E8C6}').enabled(has_sel),
                M::item(tr("Copy", "Kopírovat"), "Ctrl+C", pk(Act::Copy)).glyph('\u{E8C8}').enabled(has_sel),
                M::item(tr("Paste", "Vložit"), "Ctrl+V", pk(Act::Paste)).glyph('\u{E77F}'),
                M::item(tr("Delete", "Odstranit"), "Del", pk(Act::Delete)).glyph('\u{E74D}'),
                M::Line,
                M::item(tr("Find…", "Najít…"), "Ctrl+F", pk(Act::Find(false))).glyph('\u{E721}'),
                M::item(tr("Find next", "Najít další"), "F3", pk(Act::FindNext(true))),
                M::item(tr("Find previous", "Najít předchozí"), "Shift+F3", pk(Act::FindNext(false))),
                M::item(tr("Replace…", "Nahradit…"), "Ctrl+H", pk(Act::Find(true))).glyph('\u{E8AB}'),
                M::item(tr("Go to…", "Přejít na…"), "Ctrl+G", pk(Act::GoTo)),
                M::Line,
                M::item(tr("Select all", "Vybrat vše"), "Ctrl+A", pk(Act::SelectAll)).glyph('\u{E8B3}'),
                M::item(tr("Time/Date", "Čas a datum"), "F5", pk(Act::TimeDate)).glyph('\u{E787}'),
            ],
            2 => vec![
                M::sub(tr("Zoom", "Lupa"), zoom()).glyph('\u{E71E}'),
                M::item(tr("Word wrap", "Zalamování řádků"), "Alt+Z", pk(Act::WordWrap)).checked(self.s.word_wrap),
                M::item(tr("Status bar", "Stavový řádek"), "", pk(Act::StatusBar)).checked(self.s.status_bar),
                M::item(tr("Line numbers", "Čísla řádků"), "Ctrl+L", pk(Act::LineNumbers)).checked(self.s.line_numbers),
                M::item(tr("Colors (JSON, YAML, XML…)", "Barvy (JSON, YAML, XML…)"), "", pk(Act::Syntax)).checked(self.s.syntax),
                M::item(tr("Spell check", "Kontrola pravopisu"), "F7", pk(Act::Spelling)).checked(self.s.spelling),
            ],
            3 => Encoding::ALL
                .iter()
                .map(|e| M::item(e.label(), "", pk(Act::Encoding(*e))).checked(*e == self.enc))
                .collect(),
            4 => Eol::ALL
                .iter()
                .map(|e| M::item(e.label(), "", pk(Act::Eol(*e))).checked(*e == self.eol))
                .collect(),
            _ => zoom(),
        };
        let b = self.anchors[which].get();
        self.menu = Some(if which >= 3 {
            ui::PopupMenu::new(point(b.origin.x, b.origin.y), items).upwards()
        } else {
            ui::PopupMenu::new(point(b.origin.x, b.origin.y + b.size.height + px(4.0)), items)
        });
    }

    /// The menu of a right click in the text: the suggestions for a misspelled word, then the edit commands.
    fn show_context_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        use ui::MenuEntry as M;
        let (offset, _) = self.editor.read(cx).index_for_mouse_position(at);
        let sel = self.selection(cx);
        // a click beside the selection moves the cursor there
        if !(sel.start <= offset && offset <= sel.end && !sel.is_empty()) {
            self.select(offset..offset, cx);
        }
        let has_sel = !self.selection(cx).is_empty();
        let pk = |a: Act| Self::pick(cx, a);
        let mut items = Vec::new();
        let wrong = self
            .spell_attached
            .then(|| self.spell.borrow().shown())
            .flatten()
            .and_then(|w| w.iter().find(|r| r.start <= offset && offset <= r.end).cloned());
        if let Some(r) = wrong {
            let word = self.editor.read(cx).text().slice(r.clone()).to_string();
            let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| DIRTY.store(true, Ordering::Relaxed));
            let guesses = checker::guesses(&self.spell, &wake, &word);
            if guesses.is_empty() {
                items.push(M::item(tr("No suggestions", "Žádné návrhy"), "", Rc::new(|_, _| {})).enabled(false));
            }
            for g in guesses.into_iter().take(8) {
                items.push(M::item(g.clone(), "", pk(Act::SpellReplace(r.clone(), g))).bold());
            }
            items.push(M::Line);
            items.push(M::item(tr("Add to dictionary", "Přidat do slovníku"), "", pk(Act::SpellAdd(word.clone()))).glyph('\u{E82D}'));
            items.push(M::item(tr("Ignore", "Ignorovat"), "", pk(Act::SpellIgnore(word))));
            items.push(M::Line);
        }
        items.extend([
            M::item(tr("Undo", "Zpět"), "Ctrl+Z", pk(Act::Undo)).glyph('\u{E7A7}'),
            M::Line,
            M::item(tr("Cut", "Vyjmout"), "Ctrl+X", pk(Act::Cut)).glyph('\u{E8C6}').enabled(has_sel),
            M::item(tr("Copy", "Kopírovat"), "Ctrl+C", pk(Act::Copy)).glyph('\u{E8C8}').enabled(has_sel),
            M::item(tr("Paste", "Vložit"), "Ctrl+V", pk(Act::Paste)).glyph('\u{E77F}'),
            M::item(tr("Delete", "Odstranit"), "Del", pk(Act::Delete)).glyph('\u{E74D}').enabled(has_sel),
            M::Line,
            M::item(tr("Select all", "Vybrat vše"), "Ctrl+A", pk(Act::SelectAll)).glyph('\u{E8B3}'),
        ]);
        self.menu = Some(ui::PopupMenu::new(at, items));
        cx.notify();
    }

    /// A button of the menu bar or the status bar; where it is, is kept for its menu.
    fn menu_button(&self, which: usize, label: String, size: f32, tip: Option<&str>, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.p;
        let anchor = self.anchors[which].clone();
        div()
            .id(("menu", which))
            .relative()
            .flex_none()
            .h(px(if size < 13.0 { 24.0 } else { 30.0 }))
            .px(px(if size < 13.0 { 8.0 } else { 10.0 }))
            .flex()
            .items_center()
            .rounded(px(ui::CONTROL_RADIUS - 2.0))
            .hover(move |s| s.bg(p.subtle_hover))
            .active(move |s| s.bg(p.subtle_pressed))
            .child(
                canvas(move |b, _, _| anchor.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(text(label, size, if size < 13.0 { p.text2 } else { p.text }).whitespace_nowrap())
            .when_some(tip.map(|t| SharedString::from(t.to_string())), |d, t| {
                d.tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(t.clone()).build(window, cx)
                })
            })
            .on_click(Self::on(cx, Act::Menu(which)))
    }

    fn menu_bar(&self, cx: &Context<Self>) -> Div {
        let p = self.p;
        div()
            .w_full()
            .flex_none()
            .h(px(40.0))
            .px(px(6.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .child(self.menu_button(0, tr("File", "Soubor").into(), 14.0, None, cx))
            .child(self.menu_button(1, tr("Edit", "Úpravy").into(), 14.0, None, cx))
            .child(self.menu_button(2, tr("View", "Zobrazení").into(), 14.0, None, cx))
            .child(div().flex_1())
            .child(
                Btn::new("settings", "")
                    .icon(glyph::SETTINGS)
                    .subtle()
                    .tip(tr("Settings", "Nastavení"))
                    .render(&p, Self::on(cx, Act::About(true))),
            )
    }

    /// A text field with the menu of Windows 11 on a right click.
    fn field_input(&self, state: &Entity<InputState>, cx: &Context<Self>) -> Div {
        let st = state.clone();
        div()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    st.update(cx, |s, cx| s.focus(window, cx));
                    this.menu = Some(ui::field_menu(e.position, &st, cx));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(Input::new(state).cleanable(false))
    }

    fn find_bar(&self, cx: &Context<Self>) -> Div {
        let p = self.p;
        let field = |state: &Entity<InputState>| self.field_input(state, cx).w(px(260.0)).flex_none();
        let tip = if self.show_replace {
            tr("Hide replace", "Skrýt nahrazení")
        } else {
            tr("Replace", "Nahradit")
        };
        let top = row(36.0)
            .child(
                Btn::new("toggle-replace", "")
                    .icon(if self.show_replace {
                        glyph::CHEVRON_DOWN
                    } else {
                        glyph::CHEVRON_RIGHT
                    })
                    .subtle()
                    .tip(tip)
                    .render(&p, Self::on(cx, Act::ToggleReplace)),
            )
            .child(field(&self.find_field))
            .child(
                Btn::new("find-next", "")
                    .icon(glyph::DOWN)
                    .subtle()
                    .tip(tr("Find next (F3)", "Najít další (F3)"))
                    .render(&p, Self::on(cx, Act::FindNext(true))),
            )
            .child(
                Btn::new("find-prev", "")
                    .icon(glyph::UP)
                    .subtle()
                    .tip(tr("Find previous (Shift+F3)", "Najít předchozí (Shift+F3)"))
                    .render(&p, Self::on(cx, Act::FindNext(false))),
            )
            .child(div().w(px(6.0)))
            .child(ui::checkbox(
                "match-case",
                &p,
                self.s.match_case,
                tr("Match case", "Rozlišovat malá a velká písmena"),
                Self::on(cx, Act::MatchCase),
            ))
            .child(ui::checkbox(
                "wrap-around",
                &p,
                self.s.wrap_around,
                tr("Wrap around", "Hledat dokola"),
                Self::on(cx, Act::WrapAround),
            ))
            .child(div().flex_1())
            .child(
                Btn::new("close-find", "")
                    .icon(glyph::CLOSE)
                    .subtle()
                    .tip(tr("Close (Esc)", "Zavřít (Esc)"))
                    .render(&p, Self::on(cx, Act::CloseFind)),
            );
        let mut bar = div()
            .w_full()
            .flex_none()
            .px(px(8.0))
            .pb(px(6.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(top);
        if self.show_replace {
            bar = bar.child(
                row(36.0)
                    .child(div().w(px(32.0)).flex_none())
                    .child(field(&self.replace_field))
                    .child(Btn::new("replace-one", tr("Replace", "Nahradit")).render(&p, Self::on(cx, Act::ReplaceOne)))
                    .child(
                        Btn::new("replace-all", tr("Replace all", "Nahradit vše"))
                            .render(&p, Self::on(cx, Act::ReplaceAll)),
                    ),
            );
        }
        bar
    }

    fn status_bar(&self, cx: &Context<Self>) -> Div {
        let p = self.p;
        let state = self.editor.read(cx);
        let rope = state.text();
        let cursor = state.cursor().min(rope.len());
        let sel = state.selected_range();
        let at = rope.offset_to_point(cursor);
        let line_start = rope.line_start_offset(at.row);
        let col = rope.slice(line_start.min(cursor)..cursor).len_chars() + 1;
        let small = |t: String| text(t, 12.0, p.text2).whitespace_nowrap();
        let sep = || div().flex_none().w(px(1.0)).h(px(14.0)).mx(px(4.0)).bg(p.text3.alpha(0x60));
        let n = group_digits(self.chars);
        let chars = if sel.is_empty() {
            tr(
                plural(self.chars, "{n} character", "{n} characters", "{n} characters"),
                plural(self.chars, "{n} znak", "{n} znaky", "{n} znaků"),
            )
            .replace("{n}", &n)
        } else {
            let s = rope.slice(sel.start.min(rope.len())..sel.end.min(rope.len())).len_chars();
            tr(
                plural(self.chars, "{s} of {n} character", "{s} of {n} characters", "{s} of {n} characters"),
                plural(self.chars, "{s} z {n} znaku", "{s} z {n} znaků", "{s} z {n} znaků"),
            )
            .replace("{s}", &group_digits(s))
            .replace("{n}", &n)
        };
        let wrong = self
            .spell_attached
            .then(|| self.spell.borrow().wrong_count(self.hash))
            .flatten()
            .filter(|&w| w > 0);
        div()
            .w_full()
            .flex_none()
            .h(px(28.0))
            .pl(px(14.0))
            .pr(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .child(small(
                tr("Ln {l}, Col {c}", "Ř {l}, Sl {c}")
                    .replace("{l}", &(at.row + 1).to_string())
                    .replace("{c}", &col.to_string()),
            ))
            .child(sep())
            .child(small(chars))
            .when_some(wrong, |d, w| {
                d.child(sep()).child(
                    text(
                        tr(
                            "{n} misspelled",
                            plural(w, "{n} chyba", "{n} chyby", "{n} chyb"),
                        )
                        .replace("{n}", &w.to_string()),
                        12.0,
                        p.critical,
                    )
                    .whitespace_nowrap(),
                )
            })
            .child(div().flex_1())
            // the type of the file comes from its name (.json, .yaml…); shown, not chosen
            .child(small(self.lang.label().to_string()).px(px(8.0)))
            .child(sep())
            .child(self.menu_button(5, percent((self.s.zoom * 100.0).round() as i32), 12.0, Some(tr("Zoom", "Lupa")), cx))
            .child(sep())
            .child(self.menu_button(4, self.eol.label().to_string(), 12.0, Some(tr("Line endings", "Konce řádků")), cx))
            .child(sep())
            .child(self.menu_button(
                3,
                self.enc.label().to_string(),
                12.0,
                Some(tr("Encoding – it is used when saving", "Kódování – použije se při uložení")),
                cx,
            ))
    }

    /// The text on a card, as the settings of HeMiDock.
    fn editor_view(&self, cx: &Context<Self>) -> Div {
        let p = self.p;
        let face = self.s.font.face.clone();
        let size = self.font_px();
        let editor = Editor::new(&self.editor)
            .appearance(false)
            .bordered(false)
            .gutter_style(
                GutterStyle::default()
                    .with_gap(px(14.0))
                    .with_line_number_color(p.text3.into())
                    .with_active_line_number_color(p.text2.into())
                    .with_line_number_font_family(face.clone())
                    .with_line_number_font_size(px(size)),
            )
            .font_family(face)
            .text_size(px(size))
            .line_height(relative(1.35))
            .h_full()
            // pasted text may bring "\r\n": the editor keeps only "\n"
            .on_paste({
                let state = self.editor.clone();
                move |item, window, cx| match item.text() {
                    Some(t) if t.contains('\r') => {
                        let t = doc::normalize(&t);
                        state.update(cx, |e, cx| e.insert(t, window, cx));
                        true
                    }
                    _ => false,
                }
            });
        div()
            .flex_1()
            .min_h_0()
            .mx(px(10.0))
            .mb(px(2.0))
            .bg(p.card)
            .border_1()
            .border_color(p.card_stroke)
            .rounded(px(ui::CARD_RADIUS))
            .overflow_hidden()
            .pl(px(if self.s.line_numbers { 4.0 } else { 10.0 }))
            .pt(px(6.0))
            // right click: the spelling suggestions and the edit commands
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this: &mut Self, e: &MouseDownEvent, window, cx| {
                    this.focus_editor(window, cx);
                    this.show_context_menu(e.position, cx);
                }),
            )
            .child(editor)
    }

    /// The settings in the whole window: theme, language, File Explorer, logging – and About at the end.
    fn settings_page(&self, cx: &Context<Self>) -> Div {
        let p = self.p;
        let on_off = (tr("On", "Zapnuto"), tr("Off", "Vypnuto"));
        let mut page = div().w_full().flex().flex_col().gap(px(4.0));
        page = page.child(section(&p, tr("Appearance", "Vzhled")));
        let langs = [
            i18n::Choice::Windows,
            i18n::Choice::English,
            i18n::Choice::Czech,
        ];
        let looks: [(u8, &str, usize, [&str; 3]); 2] = [
            (
                0,
                tr("Theme", "Motiv"),
                self.s.theme as usize,
                [
                    tr("Automatic", "Automaticky"),
                    tr("Light", "Světlý"),
                    tr("Dark", "Tmavý"),
                ],
            ),
            (
                1,
                tr("Language", "Jazyk"),
                langs.iter().position(|c| *c == self.s.language).unwrap_or(0),
                [tr("Automatic", "Automaticky"), "English", "Čeština"],
            ),
        ];
        for (which, label, current, items) in looks {
            let open = self.dropdown == Some(which);
            let choose = cx.listener(move |this: &mut Self, i: &usize, window, cx| {
                let a = if which == 0 {
                    Act::Theme(*i as u8)
                } else {
                    Act::UiLang(langs[*i])
                };
                this.act(vec![Act::Dropdown(None), a], window, cx);
            });
            let close = cx.listener(|this: &mut Self, _: &MouseDownEvent, _, cx| {
                this.dropdown = None;
                cx.notify();
            });
            page = page.child(
                card(&p).child(
                    row(44.0)
                        .child(ui::line(label.to_string(), 14.0, p.text).flex_1())
                        .child(ui::dropdown(
                            if which == 0 { "theme" } else { "language" },
                            &p,
                            current,
                            &items,
                            220.0,
                            open,
                            Self::on(cx, Act::Dropdown(if open { None } else { Some(which) })),
                            close,
                            move |i, window, cx| choose(&i, window, cx),
                        )),
                ),
            );
        }
        page = page.child(div().h(px(10.0)));
        page = page.child(section(&p, tr("File Explorer", "Průzkumník souborů")));
        page = page.child(ui::toggle_row(
            "menu",
            &p,
            tr("Context menu", "Kontextová nabídka"),
            None,
            self.shell_menu,
            on_off,
            Self::on(cx, Act::ShellMenu),
        ));
        // Windows 11: the item is under "Show more options" – the full menu of Windows 10 offered instead
        if self.win11 {
            page = page.child(ui::toggle_row(
                "classic",
                &p,
                tr("Full menu (as in Windows 10)", "Celá nabídka (jako ve Windows 10)"),
                Some(tr(
                    "All items at once, without “Show more options” – also those of other apps. For your account; applies after the next sign-in.",
                    "Všechny položky hned, bez „Zobrazit další možnosti“ – i ty z jiných aplikací. Pro tvůj účet; projeví se po dalším přihlášení.",
                )),
                self.classic_on,
                on_off,
                Self::on(cx, Act::ToggleClassic),
            ));
        }
        page = page.child(div().h(px(10.0)));
        page = page.child(section(&p, tr("Troubleshooting", "Řešení problémů")));
        page = page.child(
            card(&p).child(
                row(44.0)
                    .child(ui::two_lines(
                        &p,
                        tr("Logging", "Logování"),
                        tr(
                            "One log a day – opened and saved files (paths only, never the text) and errors",
                            "Jeden log za den – otevřené a uložené soubory (jen cesty, nikdy text) a chyby",
                        ),
                    ))
                    .child(text(
                        if self.s.logging { on_off.0 } else { on_off.1 },
                        14.0,
                        p.text,
                    ))
                    .child(ui::toggle("logging", &p, self.s.logging, Self::on(cx, Act::Logging))),
            ),
        );
        let files: Vec<(SharedString, SharedString, ui::OnClick)> = vec![
            (
                tr("Open log", "Otevřít log").into(),
                r"Logs\log-<day>.txt".into(),
                Box::new(Self::on(cx, Act::OpenLog)),
            ),
            (
                tr("Open app folder", "Otevřít složku aplikace").into(),
                r"%AppData%\HeMi\HeMiPad".into(),
                Box::new(Self::on(cx, Act::OpenSettingsFolder)),
            ),
        ];
        page = page.child(card(&p).child(ui::button_row(&p, files)));
        page = page.child(div().h(px(10.0)));
        page = page.child(section(&p, tr("About", "O aplikaci")));
        for (label, value) in [
            (tr("Author", "Autor"), "Richard Hemala"),
            (tr("Version", "Verze"), env!("CARGO_PKG_VERSION")),
        ] {
            page = page.child(
                card(&p).child(
                    row(44.0)
                        .child(ui::line(label.to_string(), 14.0, p.text).flex_1())
                        .child(text(value, 14.0, p.text2)),
                ),
            );
        }
        // the links side by side in one card (they wrap when the window is narrow)
        let mut links: Vec<(SharedString, SharedString, ui::OnClick)> = vec![
            (
                "GitHub".into(),
                "github.com/Hemal1k/HeMiPad".into(),
                Box::new(Self::on(cx, Act::OpenUrl(PROJECT))),
            ),
            (
                tr("What’s new", "Co je nového").into(),
                "github.com/Hemal1k/HeMiPad/releases".into(),
                Box::new(Self::on(cx, Act::OpenUrl(RELEASES))),
            ),
            (
                tr("Report a problem", "Nahlásit problém").into(),
                "github.com/Hemal1k/HeMiPad/issues".into(),
                Box::new(Self::on(cx, Act::OpenUrl(CONTACT))),
            ),
            (
                tr("Licenses", "Licence").into(),
                "".into(),
                Box::new(Self::on(cx, Act::Licences)),
            ),
        ];
        // HeMi Launcher on this PC: the updates are its job
        if crate::launcher::exe().is_some() {
            links.insert(
                2,
                (
                    "HeMi Launcher".into(),
                    tr("Updates", "Aktualizace").into(),
                    Box::new(Self::on(cx, Act::Launcher)),
                ),
            );
        }
        page = page.child(div().h(px(6.0)));
        page = page.child(section(&p, tr("Links", "Odkazy")));
        page.child(card(&p).child(ui::button_row(&p, links)))
    }

    /// The title of the settings page with the way back to the text.
    fn settings_header(&self, cx: &Context<Self>) -> Div {
        let p = self.p;
        div()
            .w_full()
            .flex_none()
            .h(px(40.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .child(
                Btn::new("back", "")
                    .icon(glyph::BACK)
                    .subtle()
                    .render(&p, Self::on(cx, Act::About(false))),
            )
            .child(ui::title(tr("Settings", "Nastavení"), p.text))
    }

    fn dialog_view(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let d = self.dialog.as_ref()?;
        let p = self.p;
        let name = self.name();
        let (title, body): (String, String) = match d {
            Dialog::SaveChanges(_) => (
                "HeMiPad".into(),
                tr("Do you want to save changes to {name}?", "Uložit změny do souboru {name}?").replace("{name}", &name),
            ),
            Dialog::Reload => (
                tr("The file was changed", "Soubor byl změněn").into(),
                tr(
                    "Another program changed {name}. Reload it and discard your unsaved changes?",
                    "Jiný program změnil soubor {name}. Načíst ho znovu a zahodit neuložené změny?",
                )
                .replace("{name}", &name),
            ),
            Dialog::GoTo => (
                tr("Go to line", "Přejít na řádek").into(),
                tr("Line number (1 – {n}):", "Číslo řádku (1 – {n}):").replace("{n}", &self.lines.to_string()),
            ),
            Dialog::BigFile(_, size) => (
                tr("A big file", "Velký soubor").into(),
                tr(
                    "The file has {n} MB. Opening it can take a while and use a lot of memory. Open it?",
                    "Soubor má {n} MB. Otevírání může chvíli trvat a zabere hodně paměti. Otevřít ho?",
                )
                .replace("{n}", &group_digits((*size >> 20) as usize)),
            ),
            Dialog::Overwrite(..) => (
                tr("The file was changed", "Soubor byl změněn").into(),
                tr(
                    "Another program changed {name} since you opened it. Overwrite it with your version?",
                    "Jiný program od otevření změnil soubor {name}. Přepsat ho tvou verzí?",
                )
                .replace("{name}", &name),
            ),
            Dialog::Lossy(..) => (
                tr("Characters would be lost", "Znaky by se ztratily").into(),
                tr(
                    "Some characters cannot be written in {enc} – they would be saved as “?”. Save as UTF-8 to keep them?",
                    "Některé znaky nejde zapsat v {enc} – uložily by se jako „?“. Uložit v UTF-8, aby zůstaly?",
                )
                .replace("{enc}", self.enc.label()),
            ),
            Dialog::NoPrinter => (
                tr("No printer", "Žádná tiskárna").into(),
                tr(
                    "Windows has no printer, so there is nothing to print to or set up. Add a printer in Windows Settings → Bluetooth & devices → Printers & scanners.",
                    "Ve Windows není žádná tiskárna, takže není kam tisknout ani co nastavit. Tiskárnu přidáš v Nastavení Windows → Bluetooth a zařízení → Tiskárny a skenery.",
                )
                .into(),
            ),
        };
        let buttons: Vec<&str> = match d {
            Dialog::NoPrinter => vec![tr("OK", "OK")],
            Dialog::SaveChanges(_) => vec![
                tr("Save", "Uložit"),
                tr("Don’t save", "Neukládat"),
                tr("Cancel", "Zrušit"),
            ],
            Dialog::Reload => vec![
                tr("Reload", "Načíst znovu"),
                tr("Keep my version", "Ponechat moji verzi"),
            ],
            Dialog::GoTo => vec![tr("Go to", "Přejít"), tr("Cancel", "Zrušit")],
            Dialog::BigFile(..) => vec![tr("Open", "Otevřít"), tr("Cancel", "Zrušit")],
            Dialog::Overwrite(..) => vec![tr("Overwrite", "Přepsat"), tr("Cancel", "Zrušit")],
            Dialog::Lossy(..) => vec![
                tr("Save as UTF-8", "Uložit v UTF-8"),
                tr("Save anyway", "Přesto uložit"),
                tr("Cancel", "Zrušit"),
            ],
        };
        let mut content = div()
            .px(px(24.0))
            .pt(px(22.0))
            .pb(px(24.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(ui::semibold(title, 20.0, p.text))
            .child(text(body, 14.0, p.text));
        if matches!(d, Dialog::GoTo) {
            content = content.child(self.field_input(&self.goto_field, cx));
        }
        let mut foot = div()
            .bg(p.dialog_foot)
            .rounded_b(px(ui::CONTROL_RADIUS))
            .p(px(24.0))
            .flex()
            .flex_row()
            .gap(px(8.0));
        for (i, b) in buttons.into_iter().enumerate() {
            let btn = Btn::new(("dialog-button", i), b);
            let btn = if i == 0 { btn.accent() } else { btn };
            foot = foot.child(btn.render(&p, Self::on(cx, Act::DialogChoice(i))).flex_1());
        }
        Some(
            div()
                .id("smoke")
                .absolute()
                .inset_0()
                .bg(p.smoke)
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id("dialog")
                        .w(px(440.0))
                        .max_w(relative(0.92))
                        .bg(p.dialog)
                        .border_1()
                        .border_color(p.card_stroke)
                        .rounded(px(ui::CONTROL_RADIUS))
                        .shadow_xl()
                        .flex()
                        .flex_col()
                        .child(content)
                        .child(foot),
                ),
        )
    }

    /// While files are dragged over the window: a frame in the accent color.
    fn drop_overlay(&self) -> Div {
        let p = self.p;
        div()
            .absolute()
            .inset(px(14.0))
            .invisible()
            .drag_over::<ExternalPaths>(|s, _, _, _| s.visible())
            .rounded(px(ui::CARD_RADIUS))
            .bg(p.bg.alpha(0xF0))
            .border_2()
            .border_color(p.accent)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(ui::semibold(tr("Drop the file here", "Pusť soubor sem"), 20.0, p.text))
    }

    fn act(&mut self, acts: Vec<Act>, window: &mut Window, cx: &mut Context<Self>) {
        for a in acts {
            if self.dialog.is_some() && !matches!(a, Act::DialogChoice(_) | Act::DismissToast) {
                continue;
            }
            match a {
                Act::New => self.guard(Pending::New, window, cx),
                Act::NewWindow => self.new_window(None),
                Act::Open => self.guard(Pending::Open, window, cx),
                Act::Save => self.save(false, None, window, cx),
                Act::SaveAs => self.save(true, None, window, cx),
                Act::PageSetup | Act::Print if !crate::print::has_printer() => {
                    self.dialog = Some(Dialog::NoPrinter)
                }
                Act::PageSetup => {
                    let mut m = self.s.margins;
                    if crate::print::page_setup(self.hwnd, &mut m) {
                        self.s.margins = m;
                    }
                }
                Act::Print => {
                    let text = self.text(cx);
                    let sel = self.selected_text(cx);
                    let sel = (!sel.is_empty()).then_some(sel.as_str());
                    if let Err(e) = crate::print::print(
                        self.hwnd,
                        &self.name(),
                        &text,
                        sel,
                        &self.s.font,
                        self.s.margins,
                    ) {
                        self.fail(e, None);
                    }
                }
                Act::Exit => {
                    // as the close button: unsaved changes are asked about first
                    if self.close_requested(window, cx) {
                        window.remove_window();
                        return;
                    }
                }
                Act::Undo => self.editor_action(Box::new(input::Undo), window, cx),
                Act::Redo => self.editor_action(Box::new(input::Redo), window, cx),
                Act::Cut => self.editor_action(Box::new(input::Cut), window, cx),
                Act::Copy => self.editor_action(Box::new(input::Copy), window, cx),
                Act::Paste => self.editor_action(Box::new(input::Paste), window, cx),
                Act::Delete => self.editor_action(Box::new(input::Delete), window, cx),
                Act::SelectAll => {
                    self.editor.update(cx, |e, cx| e.select_all(window, cx));
                    self.focus_editor(window, cx);
                }
                Act::Find(replace) => {
                    let sel = self.selected_text(cx);
                    if !sel.is_empty() && !sel.contains('\n') {
                        self.find_field
                            .update(cx, |f, cx| f.set_value(sel, window, cx));
                    }
                    self.find = true;
                    self.show_replace |= replace;
                    self.about = false;
                    let field = if replace { &self.replace_field } else { &self.find_field };
                    let field = if replace && self.find_field.read(cx).value().is_empty() {
                        &self.find_field
                    } else {
                        field
                    };
                    field.update(cx, |f, cx| {
                        f.focus(window, cx);
                        f.select_all(window, cx);
                    });
                }
                Act::FindNext(fwd) => self.find_next(fwd, window, cx),
                Act::ReplaceOne => self.replace_one(window, cx),
                Act::ReplaceAll => self.replace_all(window, cx),
                Act::CloseFind => {
                    self.find = false;
                    *self.found.borrow_mut() = None;
                    self.editor.update(cx, |e, cx| e.refresh(cx));
                    self.focus_editor(window, cx);
                }
                Act::ToggleReplace => self.show_replace = !self.show_replace,
                Act::MatchCase => self.s.match_case = !self.s.match_case,
                Act::WrapAround => self.s.wrap_around = !self.s.wrap_around,
                Act::GoTo => {
                    let line = {
                        let st = self.editor.read(cx);
                        st.text().offset_to_point(st.cursor().min(st.text().len())).row + 1
                    };
                    self.goto_field.update(cx, |f, cx| {
                        f.set_value(line.to_string(), window, cx);
                        f.focus(window, cx);
                        f.select_all(window, cx);
                    });
                    self.dialog = Some(Dialog::GoTo);
                }
                Act::TimeDate => {
                    let t = sys::time_date();
                    self.editor.update(cx, |e, cx| e.insert(t, window, cx));
                    self.focus_editor(window, cx);
                }
                Act::WordWrap => {
                    self.s.word_wrap = !self.s.word_wrap;
                    self.setup_editor(window, cx);
                }
                Act::Zoom(d) => {
                    self.s.zoom = match d {
                        0 => 1.0,
                        d if d > 0 => (self.s.zoom + 0.1).min(5.0),
                        _ => (self.s.zoom - 0.1).max(0.1),
                    };
                    self.s.zoom = (self.s.zoom * 10.0).round() / 10.0;
                }
                Act::StatusBar => self.s.status_bar = !self.s.status_bar,
                Act::LineNumbers => {
                    self.s.line_numbers = !self.s.line_numbers;
                    self.setup_editor(window, cx);
                }
                Act::Syntax => {
                    self.s.syntax = !self.s.syntax;
                    self.setup_editor(window, cx);
                }
                Act::Spelling => {
                    self.s.spelling = !self.s.spelling;
                    self.spell.borrow_mut().failed = false;
                    self.spell_told = false;
                    if self.s.spelling && !self.lang.is_prose() {
                        self.toast(
                            tr(
                                "Spelling is checked in plain text and Markdown only.",
                                "Pravopis se kontroluje jen v prostém textu a Markdownu.",
                            ),
                            Tone::Caution,
                        );
                    }
                    let len = self.editor.read(cx).text().len();
                    self.attach_spelling(len, cx);
                }
                Act::About(on) => {
                    self.about = on;
                    self.dropdown = None;
                    if on {
                        window.focus(&self.focus, cx);
                    } else {
                        // back in the text: the cursor in the editor again
                        self.focus_editor(window, cx);
                    }
                }
                Act::ShellMenu => match crate::shell_menu::set(!self.shell_menu) {
                    Ok(()) => {
                        self.shell_menu = !self.shell_menu;
                        log::write(if self.shell_menu {
                            "File Explorer item on"
                        } else {
                            "File Explorer item off"
                        });
                        // Windows 11 shows it only under "Show more options" (its new menu has no place for it without a
                        // signed package) – unless the full menu of Windows 10 is on, offered below the switch
                        let text = match (self.shell_menu, self.win11 && !self.classic_on) {
                            (true, true) => tr(
                                "“Open in HeMiPad” is in the menu of files, under “Show more options”. To see it at once, turn on “Full menu” below.",
                                "„Otevřít v HeMiPadu“ je v nabídce souborů pod „Zobrazit další možnosti“. Aby bylo vidět hned, zapni níže „Celá nabídka“.",
                            ),
                            (true, false) => tr(
                                "“Open in HeMiPad” is in the menu of files.",
                                "„Otevřít v HeMiPadu“ je v nabídce souborů.",
                            ),
                            _ => tr(
                                "The item was removed from the File Explorer menu.",
                                "Položka byla z nabídky Průzkumníka souborů odebrána.",
                            ),
                        };
                        self.toast(text, Tone::Success);
                    }
                    Err(e) => self.fail(e, None),
                },
                Act::ToggleClassic => match crate::shell_menu::set_classic(!self.classic_on) {
                    Ok(()) => {
                        self.classic_on = crate::shell_menu::classic_is_on();
                        log::write(if self.classic_on {
                            "Full context menu turned on"
                        } else {
                            "Full context menu turned off"
                        });
                        self.toast(
                            tr(
                                "It applies after the next sign-in.",
                                "Projeví se po dalším přihlášení.",
                            ),
                            Tone::Success,
                        );
                    }
                    Err(e) => self.toast(e, Tone::Critical),
                },
                Act::Logging => {
                    self.s.logging = !self.s.logging;
                    log::set_enabled(self.s.logging); // writes "Logging on / off" itself
                }
                Act::OpenLog => match log::file() {
                    Some(f) if f.is_file() => self.new_window(Some(&f)),
                    _ => self.toast(
                        tr(
                            "There is no log yet – turn on Logging first.",
                            "Log zatím není – nejdřív zapni Logování.",
                        ),
                        Tone::Caution,
                    ),
                },
                Act::OpenSettingsFolder => {
                    let r = crate::settings::dir()
                        .ok_or_else(|| std::io::Error::other("APPDATA is not set"))
                        .and_then(|d| {
                            std::fs::create_dir_all(&d).and_then(|()| sys::open_folder(&d))
                        });
                    if let Err(e) = r {
                        self.fail(
                            format!(
                                "{}: {e}",
                                tr(
                                    "The settings folder cannot be opened",
                                    "Složku nastavení nejde otevřít"
                                )
                            ),
                            None,
                        );
                    }
                }
                Act::Theme(m) => {
                    self.s.theme = m;
                    self.follow_theme(window, cx, true);
                }
                Act::UiLang(c) => {
                    self.s.language = c;
                    i18n::set(c);
                    i18n::write_shared(c);
                }
                Act::Encoding(e) => {
                    if e != self.enc {
                        self.enc = e;
                        self.saved_hash = 0;
                        self.modified = true;
                    }
                }
                Act::Eol(e) => {
                    if e != self.eol {
                        self.eol = e;
                        self.saved_hash = 0;
                        self.modified = true;
                    }
                }
                Act::DismissToast => self.toast = None,
                Act::OpenUrl(url) => sys::open_url(url),
                Act::Launcher => {
                    if let Err(e) = crate::launcher::open() {
                        self.fail(
                            format!(
                                "{}: {e}",
                                tr(
                                    "HeMi Launcher cannot be started",
                                    "HeMi Launcher nejde spustit"
                                )
                            ),
                            None,
                        );
                    }
                }
                Act::Licences => {
                    let file = std::env::temp_dir().join("HeMiPad-ThirdPartyNotices.txt");
                    match std::fs::write(&file, include_str!("../assets/ThirdPartyNotices.txt")) {
                        Ok(()) => self.new_window(Some(&file)),
                        Err(e) => self.fail(
                            format!(
                                "{}: {e}",
                                tr("The licenses cannot be opened", "Licence nejde otevřít")
                            ),
                            None,
                        ),
                    }
                }
                Act::SpellReplace(r, w) => {
                    self.edit(r, &w, window, cx);
                    self.focus_editor(window, cx);
                }
                Act::SpellAdd(w) => {
                    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| DIRTY.store(true, Ordering::Relaxed));
                    checker::add(&self.spell, &wake, &w);
                    self.spell_due = Some(Instant::now());
                }
                Act::SpellIgnore(w) => {
                    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| DIRTY.store(true, Ordering::Relaxed));
                    checker::ignore(&self.spell, &wake, &w);
                    self.spell_due = Some(Instant::now());
                }
                Act::Dropdown(which) => self.dropdown = which,
                Act::Menu(which) => self.show_menu(which, cx),
                Act::CloseMenu => self.menu = None,
                Act::DialogChoice(c) => self.dialog_choice(c, window, cx),
            }
        }
        self.save_settings();
        cx.notify();
    }

    fn dialog_choice(&mut self, c: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.dialog.take() else { return };
        match d {
            Dialog::NoPrinter => {}
            Dialog::SaveChanges(pending) => match c {
                0 => self.save(false, Some(pending), window, cx),
                1 => {
                    if matches!(pending, Pending::Close) {
                        self.allow_close = true;
                    }
                    self.run_pending(pending, window, cx);
                    return;
                }
                _ => {}
            },
            Dialog::BigFile(path, _) => {
                if c == 0 {
                    self.load(&path, None, window, cx);
                }
            }
            Dialog::Overwrite(path, then) => {
                if c == 0 {
                    self.save_checked(path, then, true, false, window, cx);
                }
            }
            Dialog::Lossy(path, then) => match c {
                0 => {
                    self.enc = Encoding::Utf8;
                    self.save_checked(path, then, true, true, window, cx);
                }
                1 => self.save_checked(path, then, true, true, window, cx),
                _ => {}
            },
            Dialog::Reload => {
                if c == 0
                    && let Some(f) = self.path.clone()
                {
                    self.reload(&f, window, cx);
                } else {
                    // ask again only after the next change on disk
                    self.mtime = self.path.as_deref().and_then(doc::modified_time);
                }
            }
            Dialog::GoTo => {
                if c == 0 {
                    let n = self.goto_field.read(cx).value().to_string();
                    match n.trim().parse::<usize>() {
                        Ok(l) if l >= 1 && l <= self.lines => {
                            let text = self.text(cx);
                            let b = if l == 1 {
                                0
                            } else {
                                text.match_indices('\n').nth(l - 2).map_or(0, |(i, _)| i + 1)
                            };
                            self.select(b..b, cx);
                        }
                        _ => {
                            self.toast(
                                tr(
                                    "The line number is out of range.",
                                    "Takový řádek v souboru není.",
                                ),
                                Tone::Caution,
                            );
                        }
                    }
                }
            }
        }
        if self.dialog.is_none() && !self.about {
            self.focus_editor(window, cx);
        }
    }
}

/// An action of a menu or a shortcut as a command of the window.
macro_rules! on_actions {
    ($root:expr, $cx:expr, $( $action:ty => $act:expr ),* $(,)?) => {
        $root$(.on_action($cx.listener(|this: &mut HeMiPadApp, _: &$action, window, cx| {
            this.act(vec![$act], window, cx)
        })))*
    };
}

impl Render for HeMiPadApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.update_title(window);
        let p = self.p;
        let root = div()
            .id("root")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .font_family(fonts().body)
            .text_color(p.text)
            .when(!theme::mica(), |d| d.bg(p.bg));
        let root = on_actions!(root, cx,
            New => Act::New,
            NewWindow => Act::NewWindow,
            Open => Act::Open,
            Save => Act::Save,
            SaveAs => Act::SaveAs,
            PageSetup => Act::PageSetup,
            Print => Act::Print,
            Exit => Act::Exit,
            UndoText => Act::Undo,
            RedoText => Act::Redo,
            CutText => Act::Cut,
            CopyText => Act::Copy,
            PasteText => Act::Paste,
            DeleteText => Act::Delete,
            SelectAllText => Act::SelectAll,
            Find => Act::Find(false),
            ReplaceBar => Act::Find(true),
            FindNext => Act::FindNext(true),
            FindPrevious => Act::FindNext(false),
            GoTo => Act::GoTo,
            TimeDate => Act::TimeDate,
            WordWrap => Act::WordWrap,
            ZoomIn => Act::Zoom(1),
            ZoomOut => Act::Zoom(-1),
            ZoomReset => Act::Zoom(0),
            StatusBar => Act::StatusBar,
            LineNumbers => Act::LineNumbers,
            Spelling => Act::Spelling,
            Syntax => Act::Syntax,
        );
        let mut root = root
            .on_action(cx.listener(|this: &mut Self, a: &SetEncoding, window, cx| {
                if let Some(e) = Encoding::ALL.get(a.0) {
                    this.act(vec![Act::Encoding(*e)], window, cx)
                }
            }))
            .on_action(cx.listener(|this: &mut Self, a: &SetEol, window, cx| {
                if let Some(e) = Eol::ALL.get(a.0) {
                    this.act(vec![Act::Eol(*e)], window, cx)
                }
            }))
            // Ctrl+F, Ctrl+H and Esc of the editor: the find bar of HeMiPad instead of the editor's own
            .capture_action(cx.listener(|this: &mut Self, _: &input::Search, window, cx| {
                cx.stop_propagation();
                this.act(vec![Act::Find(false)], window, cx);
            }))
            .capture_action(cx.listener(|this: &mut Self, _: &input::Replace, window, cx| {
                cx.stop_propagation();
                this.act(vec![Act::Find(true)], window, cx);
            }))
            .capture_action(cx.listener(|this: &mut Self, _: &input::Escape, window, cx| {
                if this.menu.is_some() {
                    cx.stop_propagation();
                    this.act(vec![Act::CloseMenu], window, cx);
                } else if this.dialog.is_some() {
                    cx.stop_propagation();
                    this.act(vec![Act::DialogChoice(usize::MAX)], window, cx);
                } else if this.dropdown.is_some() {
                    cx.stop_propagation();
                    this.act(vec![Act::Dropdown(None)], window, cx);
                } else if this.about {
                    cx.stop_propagation();
                    this.act(vec![Act::About(false)], window, cx);
                } else if this.find {
                    cx.stop_propagation();
                    this.act(vec![Act::CloseFind], window, cx);
                }
            }))
            .on_key_down(cx.listener(|this: &mut Self, e: &KeyDownEvent, window, cx| {
                // Esc where no text field has the focus (the settings page, a dialog)
                if e.keystroke.key == "escape" {
                    if this.menu.is_some() {
                        this.act(vec![Act::CloseMenu], window, cx);
                    } else if this.dialog.is_some() {
                        this.act(vec![Act::DialogChoice(usize::MAX)], window, cx);
                    } else if this.dropdown.is_some() {
                        this.act(vec![Act::Dropdown(None)], window, cx);
                    } else if this.about {
                        this.act(vec![Act::About(false)], window, cx);
                    }
                }
            }))
            // files dropped from File Explorer: the first here, each other one in a new window (as Notepad)
            .on_drop(cx.listener(|this: &mut Self, paths: &ExternalPaths, window, cx| {
                let files: Vec<PathBuf> = paths.paths().iter().filter(|p| p.is_file()).cloned().collect();
                if let Some((first, rest)) = files.split_first() {
                    for f in rest {
                        this.new_window(Some(f));
                    }
                    window.activate_window();
                    this.about = false;
                    this.guard(Pending::OpenPath(first.clone()), window, cx);
                    cx.notify();
                }
            }))
            // Ctrl + the mouse wheel zooms (caught before the editor scrolls)
            .child(
                canvas(
                    |_, _, _| {},
                    {
                        let this = cx.weak_entity();
                        move |_, _, window, _| {
                            let this = this.clone();
                            window.on_mouse_event(move |e: &ScrollEvent, phase, _, cx| {
                                if phase == DispatchPhase::Capture && e.modifiers.control {
                                    let dy = f32::from(e.delta.pixel_delta(px(20.0)).y);
                                    if dy != 0.0 {
                                        cx.stop_propagation();
                                        let _ = this.update(cx, |app, cx| {
                                            app.s.zoom = (((app.s.zoom + if dy > 0.0 { 0.1 } else { -0.1 })
                                                .clamp(0.1, 5.0))
                                                * 10.0)
                                                .round()
                                                / 10.0;
                                            app.save_settings();
                                            cx.notify();
                                        });
                                    }
                                }
                            });
                        }
                    },
                )
                .absolute()
                .size_0(),
            );
        if self.about {
            root = root
                .child(div().px(px(28.0)).pt(px(14.0)).pb(px(14.0)).child(self.settings_header(cx)))
                .child(
                    div()
                        .id("settings")
                        .flex_1()
                        .min_h_0()
                        .px(px(28.0))
                        .overflow_y_scrollbar()
                        .child(self.settings_page(cx).pb(px(24.0))),
                );
        } else {
            root = root.child(self.menu_bar(cx));
            if self.find {
                root = root.child(self.find_bar(cx));
            }
            root = root.child(self.editor_view(cx));
            if self.s.status_bar {
                root = root.child(self.status_bar(cx));
            } else {
                root = root.child(div().h(px(8.0)).flex_none());
            }
        }
        let bottom = if self.about || !self.s.status_bar { 20.0 } else { 40.0 };
        let toast = self
            .toast
            .as_ref()
            .map(|t| ui::toast(&p, t.tone, &t.text, bottom, Self::on(cx, Act::DismissToast)));
        let menu = self
            .menu
            .as_ref()
            .map(|m| ui::popup_menu(&p, m, Self::pick(cx, Act::CloseMenu)));
        root.children(toast)
            .child(self.drop_overlay())
            .children(self.dialog_view(cx))
            .children(menu)
    }
}

/// The window of Windows behind the GPUI window (the title bar, the owner of the dialogs of Windows).
fn window_hwnd(window: &Window) -> isize {
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(w)) => w.hwnd.get(),
        _ => 0,
    }
}

/// The light or dark theme of the components (tooltips, the text fields, the scroll bars) with the palette.
fn apply_component_theme(p: &Palette, cx: &mut App) {
    use gpui_kit::component::theme::{Theme, ThemeMode};
    Theme::change(
        if p.light {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        },
        None,
        cx,
    );
}

/// Unused colors of the palette are still part of the look of the other HeMi apps.
#[allow(dead_code)]
fn _palette_colors(p: &Palette) -> [Color32; 4] {
    [p.info_bg, p.control_disabled, p.success_bg, p.caution_bg]
}

// ---------------------------------------------------------------------- helpers

/// The next match of `query` from the selection `sel` (bytes), forward or back, as bytes.
fn find_in(
    text: &str,
    query: &str,
    sel: &Range<usize>,
    forward: bool,
    match_case: bool,
    wrap: bool,
) -> Option<Range<usize>> {
    let fold = |c: char| {
        if match_case {
            c
        } else {
            c.to_lowercase().next().unwrap_or(c)
        }
    };
    let q: Vec<char> = query.chars().map(fold).collect();
    let hay: Vec<(usize, char)> = text.char_indices().map(|(b, c)| (b, fold(c))).collect();
    if q.is_empty() || q.len() > hay.len() {
        return None;
    }
    let last = hay.len() - q.len();
    let at = |i: usize| hay[i..i + q.len()].iter().map(|x| x.1).eq(q.iter().copied());
    let char_of = |b: usize| hay.partition_point(|x| x.0 < b);
    let found = if forward {
        let from = char_of(sel.end).min(last + 1);
        (from..=last)
            .find(|&i| at(i))
            .or_else(|| wrap.then(|| (0..from.min(last + 1)).find(|&i| at(i))).flatten())
    } else {
        let to = char_of(sel.start).min(last + 1);
        (0..to)
            .rev()
            .find(|&i| at(i))
            .or_else(|| wrap.then(|| (to..=last).rev().find(|&i| at(i))).flatten())
    }?;
    let end = hay.get(found + q.len()).map_or(text.len(), |x| x.0);
    Some(hay[found].0..end)
}

/// Every match of `query` replaced: the new text and how many.
fn replace_in(text: &str, query: &str, with: &str, match_case: bool) -> (String, usize) {
    let fold = |c: char| {
        if match_case {
            c
        } else {
            c.to_lowercase().next().unwrap_or(c)
        }
    };
    let qf: Vec<char> = query.chars().map(fold).collect();
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let (mut i, mut n) = (0, 0);
    while i < chars.len() {
        if !qf.is_empty()
            && i + qf.len() <= chars.len()
            && chars[i..i + qf.len()]
                .iter()
                .map(|&c| fold(c))
                .eq(qf.iter().copied())
        {
            out.push_str(with);
            i += qf.len();
            n += 1;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    (out, n)
}

/// How the file indents: a tab, or the spaces it uses most (YAML and JSON: 2 spaces when nothing is indented yet).
fn indent_unit(text: &str, lang: Lang) -> String {
    let (mut tabs, mut spaces, mut min) = (0, 0, usize::MAX);
    for l in text.lines().take(5000) {
        if l.starts_with('\t') {
            tabs += 1;
        } else if l.starts_with(' ') {
            let n = l.chars().take_while(|c| *c == ' ').count();
            if l.trim().is_empty() {
                continue;
            }
            spaces += 1;
            if n >= 2 {
                min = min.min(n);
            }
        }
    }
    if spaces > tabs && min != usize::MAX {
        " ".repeat(min.clamp(2, 8))
    } else if tabs > 0 {
        "\t".into()
    } else if matches!(lang, Lang::Yaml | Lang::Json) {
        "  ".into()
    } else {
        "\t".into()
    }
}

/// The same file, whatever the case of the letters or a relative path (as Windows compares paths).
fn same_file(a: &Path, b: &Path) -> bool {
    let full = |p: &Path| {
        std::path::absolute(p)
            .unwrap_or_else(|_| p.to_path_buf())
            .to_string_lossy()
            .to_lowercase()
    };
    full(a) == full(b)
}

fn group_digits(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{A0}');
        }
        out.push(c);
    }
    out
}

/// A percentage: "120%" in English, "120 %" in Czech.
fn percent(v: i32) -> String {
    if i18n::cz() {
        format!("{v} %")
    } else {
        format!("{v}%")
    }
}

/// The window as the owner of the file dialogs.
struct Parent(isize);

impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let hwnd = std::num::NonZeroIsize::new(self.0).ok_or(HandleError::Unavailable)?;
        let raw = RawWindowHandle::Win32(raw_window_handle::Win32WindowHandle::new(hwnd));
        // SAFETY: the HWND is the main window of this app, which outlives the modal file dialog that borrows it.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

impl HasDisplayHandle for Parent {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: the Windows display handle carries no pointer and is always valid.
        Ok(unsafe {
            DisplayHandle::borrow_raw(RawDisplayHandle::Windows(WindowsDisplayHandle::new()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Lang, find_in, indent_unit, replace_in};
    use std::ops::Range;

    #[test]
    fn find_forward_back_and_around() {
        let t = "Čau ahoj, AHOJ ahoj";
        let s = |r: Range<usize>| &t[r];
        let r = find_in(t, "ahoj", &(0..0), true, false, true).unwrap();
        assert_eq!(s(r.clone()), "ahoj");
        let r2 = find_in(t, "ahoj", &r, true, false, true).unwrap();
        assert_eq!(s(r2.clone()), "AHOJ");
        let r3 = find_in(t, "ahoj", &r2, true, true, true).unwrap();
        assert_eq!(r3.start, t.rfind("ahoj").unwrap());
        // around to the first one
        let r4 = find_in(t, "ahoj", &r3, true, true, true).unwrap();
        assert_eq!(r4, r);
        assert_eq!(find_in(t, "ahoj", &r3, true, true, false), None);
        // back
        let b = find_in(t, "čau", &(t.len()..t.len()), false, false, false).unwrap();
        assert_eq!(b, 0..4);
    }

    #[test]
    fn replace_counts() {
        assert_eq!(replace_in("a A a", "a", "bb", false), ("bb bb bb".into(), 3));
        assert_eq!(replace_in("a A a", "a", "b", true), ("b A b".into(), 2));
        assert_eq!(replace_in("abc", "", "x", true), ("abc".into(), 0));
    }

    #[test]
    fn indentation() {
        assert_eq!(indent_unit("a\n    b\n    c\n", Lang::Plain), "    ");
        assert_eq!(indent_unit("a\n\tb\n", Lang::Plain), "\t");
        assert_eq!(indent_unit("{}", Lang::Json), "  ");
    }
}

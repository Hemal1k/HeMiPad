//! The parts of the window in the look of the other HeMi apps (Fluent, as in Windows 11), built from GPUI elements:
//! buttons, cards, section headers, a toggle switch, a combo box, an info bar, a toast.

use crate::theme::{Color32, Palette, fonts, glyph};
use gpui_kit::component::input::{self, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::rc::Rc;

pub const CONTROL_RADIUS: f32 = 8.0;
pub const CARD_RADIUS: f32 = 10.0;

/// A click handler kept for later (the links of About).
pub type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A glyph of Segoe Fluent Icons.
pub fn glyph_el(g: char, size: f32, color: Color32) -> Div {
    div()
        .font_family(fonts().icons)
        .text_size(px(size))
        .line_height(px(size))
        .text_color(color)
        .child(g.to_string())
}

/// A glyph centred in a box of 32 × 32 (the place of an icon in a row).
#[allow(dead_code)]
pub fn glyph_box(g: char, size: f32, color: Color32) -> Div {
    div()
        .size(px(32.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(glyph_el(g, size, color))
}

/// Text of the body font.
pub fn text(s: impl Into<SharedString>, size: f32, color: Color32) -> Div {
    div()
        .font_family(fonts().body)
        .text_size(px(size))
        .text_color(color)
        .child(s.into())
}

/// Text of the body font on one line, cut with "…" when it does not fit.
pub fn line(s: impl Into<SharedString>, size: f32, color: Color32) -> Div {
    text(s, size, color).min_w_0().truncate()
}

/// Semibold text.
pub fn semibold(s: impl Into<SharedString>, size: f32, color: Color32) -> Div {
    text(s, size, color).font_weight(FontWeight::SEMIBOLD)
}

/// The large title of a page (Segoe UI Variable Display).
pub fn title(s: impl Into<SharedString>, color: Color32) -> Div {
    div()
        .font_family(fonts().display)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(28.0))
        .text_color(color)
        .child(s.into())
}

/// A small semibold header above cards.
pub fn section(p: &Palette, s: impl Into<SharedString>) -> Div {
    semibold(s, 14.0, p.text).pb(px(4.0))
}

/// A card of the settings of HeMiDock: the card color, a thin frame, rounded corners.
pub fn card(p: &Palette) -> Div {
    div()
        .w_full()
        .bg(p.card)
        .border_1()
        .border_color(p.card_stroke)
        .rounded(px(CARD_RADIUS))
        .pl(px(16.0))
        .pr(px(14.0))
        .py(px(10.0))
}

/// A row of a card: at least `height` high, the items centred vertically.
pub fn row(height: f32) -> Div {
    div()
        .w_full()
        .min_h(px(height))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Standard,
    Accent,
    Subtle,
}

/// A button of WinUI: 32 high, a fill, a frame with a darker bottom line, an icon of Segoe Fluent Icons before the
/// text.
pub struct Btn {
    id: ElementId,
    text: SharedString,
    icon: Option<char>,
    kind: Kind,
    enabled: bool,
    tint: Option<Color32>,
    tip: Option<SharedString>,
    width: Option<Length>,
    content: Option<AnyElement>,
}

impl Btn {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Btn {
            id: id.into(),
            text: text.into(),
            icon: None,
            kind: Kind::Standard,
            enabled: true,
            tint: None,
            tip: None,
            width: None,
            content: None,
        }
    }
    pub fn icon(mut self, g: char) -> Self {
        self.icon = Some(g);
        self
    }
    /// Drawn in place of the glyph (the GitHub mark, the icon of the website).
    #[allow(dead_code)]
    pub fn content(mut self, e: impl IntoElement) -> Self {
        self.content = Some(e.into_any_element());
        self
    }
    pub fn accent(mut self) -> Self {
        self.kind = Kind::Accent;
        self
    }
    pub fn subtle(mut self) -> Self {
        self.kind = Kind::Subtle;
        self
    }
    /// The color of the icon (Force quit: the critical color).
    #[allow(dead_code)]
    pub fn tint(mut self, c: Color32) -> Self {
        self.tint = Some(c);
        self
    }
    pub fn tip(mut self, t: impl Into<SharedString>) -> Self {
        let t = t.into();
        if !t.is_empty() {
            self.tip = Some(t);
        }
        self
    }
    #[allow(dead_code)]
    pub fn width(mut self, w: impl Into<Length>) -> Self {
        self.width = Some(w.into());
        self
    }

    pub fn render(
        self,
        p: &Palette,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let p = *p;
        let icon_only = self.text.is_empty();
        let (fill, hover, pressed, stroke, bottom, fg) = match (self.kind, self.enabled) {
            (Kind::Subtle, false) => (
                Color32::TRANSPARENT,
                Color32::TRANSPARENT,
                Color32::TRANSPARENT,
                None,
                None,
                p.text3,
            ),
            (_, false) => (
                p.control_disabled,
                p.control_disabled,
                p.control_disabled,
                Some(p.control_stroke),
                None,
                p.text3,
            ),
            (Kind::Accent, true) => (
                p.accent,
                p.accent_hover,
                p.accent_pressed,
                None,
                Some(Color32(if p.light { 0x0000_003C } else { 0x0000_0028 })),
                p.on_accent,
            ),
            (Kind::Standard, true) => (
                p.control,
                p.control_hover,
                p.control_pressed,
                Some(p.control_stroke),
                Some(p.control_stroke_bottom),
                p.text,
            ),
            (Kind::Subtle, true) => (
                Color32::TRANSPARENT,
                p.subtle_hover,
                p.subtle_pressed,
                None,
                None,
                p.text,
            ),
        };
        let icon_color = if self.enabled {
            self.tint.unwrap_or(fg)
        } else {
            fg
        };
        let enabled = self.enabled;
        div()
            .id(self.id)
            .relative()
            .flex_none()
            .h(px(32.0))
            .min_w(px(32.0))
            .when(icon_only, |d| d.w(px(32.0)))
            .when_some(self.width, |d, w| d.w(w))
            .px(px(if icon_only { 0.0 } else { 12.0 }))
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .rounded(px(CONTROL_RADIUS))
            .bg(fill)
            .when_some(stroke, |d, s| d.border_1().border_color(s))
            .when(enabled, |d| {
                d.hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(pressed))
                    .on_click(on_click)
            })
            .when_some(self.icon, |d, g| d.child(glyph_el(g, 14.0, icon_color)))
            .when_some(self.content, |d, e| d.child(e))
            .when(!icon_only, |d| {
                d.child(
                    div()
                        .font_family(fonts().body)
                        .text_size(px(14.0))
                        .text_color(fg)
                        .whitespace_nowrap()
                        .child(self.text.clone()),
                )
            })
            // the darker line along the bottom of a button of WinUI (ControlElevationBorder)
            .when_some(bottom, |d, b| {
                d.child(
                    div()
                        .absolute()
                        .bottom(px(-1.0))
                        .left(px(CONTROL_RADIUS - 1.0))
                        .right(px(CONTROL_RADIUS - 1.0))
                        .h(px(1.0))
                        .bg(b),
                )
            })
            .when_some(self.tip, |d, t| {
                d.tooltip(move |window, cx| Tooltip::new(t.clone()).build(window, cx))
            })
    }
}

/// A ToggleSwitch of WinUI: a pill 40 × 20 with a knob, the accent color when on.
pub fn toggle(
    id: impl Into<ElementId>,
    p: &Palette,
    on: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let p = *p;
    div()
        .id(id)
        .flex_none()
        .w(px(40.0))
        .h(px(20.0))
        .rounded(px(10.0))
        .flex()
        .items_center()
        .px(px(4.0))
        .when(on, |d| {
            d.bg(p.accent)
                .justify_end()
                .hover(move |s| s.bg(p.accent_hover))
        })
        .when(!on, |d| {
            d.border_1()
                .border_color(p.text2)
                .justify_start()
                .hover(move |s| s.bg(p.subtle_hover))
        })
        .child(
            div()
                .size(px(12.0))
                .rounded(px(6.0))
                .bg(if on { p.on_accent } else { p.text2 }),
        )
        .on_click(on_click)
}

/// A row of a settings card with a toggle switch and "On" / "Off" before it.
pub fn toggle_row(
    id: &'static str,
    p: &Palette,
    label: &str,
    tip: Option<&str>,
    on: bool,
    words: (&str, &str),
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let label_el = div()
        .id(SharedString::from(format!("{id}-label")))
        .flex_1()
        .min_w_0()
        .child(line(label.to_string(), 14.0, p.text))
        .when_some(tip.map(|t| SharedString::from(t.to_string())), |d, t| {
            d.tooltip(move |window, cx| Tooltip::new(t.clone()).build(window, cx))
        });
    card(p).child(
        row(44.0)
            .child(label_el)
            .child(text(
                if on { words.0 } else { words.1 }.to_string(),
                14.0,
                p.text,
            ))
            .child(toggle(id, p, on, on_click)),
    )
}

/// A ComboBox of WinUI: a standard button with the chosen text and a chevron; the list opens below it while `open`.
#[allow(clippy::too_many_arguments)]
pub fn dropdown(
    id: &'static str,
    p: &Palette,
    current: usize,
    items: &[&str],
    width: f32,
    open: bool,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_close: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    on_choose: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Div {
    let p = *p;
    let label = items.get(current).copied().unwrap_or("").to_string();
    let on_choose = std::rc::Rc::new(on_choose);
    let button = div()
        .id(id)
        .relative()
        .w(px(width))
        .h(px(32.0))
        .rounded(px(CONTROL_RADIUS))
        .bg(p.control)
        .border_1()
        .border_color(p.control_stroke)
        .hover(move |s| s.bg(p.control_hover))
        .active(move |s| s.bg(p.control_pressed))
        .pl(px(12.0))
        .pr(px(10.0))
        .flex()
        .flex_row()
        .items_center()
        .child(line(label, 14.0, p.text).flex_1())
        .child(glyph_el(glyph::CHEVRON_DOWN, 12.0, p.text2))
        .child(
            div()
                .absolute()
                .bottom(px(-1.0))
                .left(px(CONTROL_RADIUS - 1.0))
                .right(px(CONTROL_RADIUS - 1.0))
                .h(px(1.0))
                .bg(p.control_stroke_bottom),
        )
        .on_click(on_toggle);
    let mut wrap = div().relative().flex_none().child(button);
    if open {
        let list = div()
            .id(SharedString::from(format!("{id}-list")))
            .occlude()
            .w(px(width))
            .mt(px(4.0))
            .p(px(4.0))
            .rounded(px(CARD_RADIUS))
            .bg(p.dialog)
            .border_1()
            .border_color(p.card_stroke)
            .shadow_lg()
            .on_mouse_down_out(on_close)
            .children(items.iter().enumerate().map(|(i, item)| {
                let chosen = i == current;
                let choose = on_choose.clone();
                div()
                    .id(SharedString::from(format!("{id}-{i}")))
                    .relative()
                    .h(px(34.0))
                    .px(px(14.0))
                    .flex()
                    .items_center()
                    .rounded(px(CONTROL_RADIUS))
                    .when(chosen, |d| d.bg(p.subtle_pressed))
                    .hover(move |s| s.bg(p.subtle_hover))
                    .child(text(item.to_string(), 14.0, p.text))
                    .when(chosen, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left(px(0.0))
                                .top(px(9.0))
                                .w(px(3.0))
                                .h(px(16.0))
                                .rounded(px(2.0))
                                .bg(p.accent),
                        )
                    })
                    .on_click(move |_, window, cx| choose(i, window, cx))
            }));
        wrap = wrap.child(deferred(anchored().snap_to_window().child(list)).with_priority(1));
    }
    wrap
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Success,
    Caution,
    Critical,
}

fn tone_colors(p: &Palette, tone: Tone) -> (Color32, Color32, char) {
    match tone {
        Tone::Success => (p.success_bg, p.success, glyph::COMPLETED),
        Tone::Caution => (p.caution_bg, p.caution, glyph::WARNING),
        Tone::Critical => (p.critical_bg, p.critical, glyph::ERROR),
    }
}

/// A short notice floating above the bottom of the window: a shadow, an icon, the text and a close button.
pub fn toast(
    p: &Palette,
    tone: Tone,
    message: &str,
    bottom: f32,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let (_, fg, g) = tone_colors(p, tone);
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(bottom))
        .flex()
        .justify_center()
        .px(px(24.0))
        .child(
            div()
                .id("toast")
                .occlude()
                .max_w(px(520.0))
                .bg(p.dialog)
                .border_1()
                .border_color(p.card_stroke)
                .rounded(px(CARD_RADIUS))
                .shadow_lg()
                .pl(px(14.0))
                .pr(px(6.0))
                .py(px(6.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(glyph_el(g, 16.0, fg))
                .child(text(message.to_string(), 13.0, p.text).flex_1().min_w_0())
                .child(
                    Btn::new("toast-close", "")
                        .icon(glyph::CLOSE)
                        .subtle()
                        .render(p, on_close),
                ),
        )
}

/// Buttons of the same width side by side, filling the row (the links of About); in a narrow window they wrap.
pub fn button_row(p: &Palette, items: Vec<(SharedString, SharedString, OnClick)>) -> Div {
    div()
        .w_full()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(px(8.0))
        .children(
            items
                .into_iter()
                .enumerate()
                .map(|(i, (label, tip, click))| {
                    Btn::new(SharedString::from(format!("link-{i}")), label)
                        .tip(tip)
                        .render(p, move |e, w, cx| click(e, w, cx))
                        .flex_1()
                        .min_w(px(150.0))
                }),
        )
}

/// Two lines: a title and a detail under it (wrapped).
pub fn two_lines(p: &Palette, title: &str, detail: &str) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(1.0))
        .child(line(title.to_string(), 14.0, p.text))
        .child(text(detail.to_string(), 12.0, p.text2))
}

/// A CheckBox of WinUI: a rounded square, in the accent color with a check when on, and its text.
pub fn checkbox(
    id: impl Into<ElementId>,
    p: &Palette,
    on: bool,
    label: &str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let p = *p;
    let boxed = div()
        .flex_none()
        .size(px(20.0))
        .mt(px(1.0))
        .rounded(px(4.0))
        .flex()
        .items_center()
        .justify_center()
        .when(on, |d| d.bg(p.accent).child(glyph_el(crate::theme::glyph::CHECK, 12.0, p.on_accent)))
        .when(!on, |d| d.bg(p.control).border_1().border_color(p.text2));
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_start()
        .gap(px(8.0))
        .cursor_pointer()
        .child(boxed)
        .child(text(label.to_string(), 14.0, p.text).flex_1().min_w_0())
        .on_click(on_click)
}

/// What a menu item does.
pub type OnPick = Rc<dyn Fn(&mut Window, &mut App)>;

/// An item of a menu, a submenu or a line between groups.
#[derive(Clone)]
pub enum MenuEntry {
    Item {
        glyph: Option<char>,
        text: SharedString,
        key: SharedString,
        enabled: bool,
        checked: bool,
        bold: bool,
        pick: OnPick,
    },
    Sub {
        glyph: Option<char>,
        text: SharedString,
        items: Vec<MenuEntry>,
    },
    Line,
}

impl MenuEntry {
    pub fn item(text: impl Into<SharedString>, key: impl Into<SharedString>, pick: OnPick) -> MenuEntry {
        MenuEntry::Item {
            glyph: None,
            text: text.into(),
            key: key.into(),
            enabled: true,
            checked: false,
            bold: false,
            pick,
        }
    }
    pub fn sub(text: impl Into<SharedString>, items: Vec<MenuEntry>) -> MenuEntry {
        MenuEntry::Sub {
            glyph: None,
            text: text.into(),
            items,
        }
    }
    pub fn glyph(mut self, g: char) -> MenuEntry {
        match &mut self {
            MenuEntry::Item { glyph, .. } | MenuEntry::Sub { glyph, .. } => *glyph = Some(g),
            MenuEntry::Line => {}
        }
        self
    }
    pub fn enabled(mut self, on: bool) -> MenuEntry {
        if let MenuEntry::Item { enabled, .. } = &mut self {
            *enabled = on;
        }
        self
    }
    pub fn checked(mut self, on: bool) -> MenuEntry {
        if let MenuEntry::Item { checked, .. } = &mut self {
            *checked = on;
        }
        self
    }
    /// A suggestion of the spell checker: semibold, as in Windows.
    pub fn bold(mut self) -> MenuEntry {
        if let MenuEntry::Item { bold, .. } = &mut self {
            *bold = true;
        }
        self
    }
}

/// An open menu: where (window coordinates), its items, the submenu open in it.
pub struct PopupMenu {
    pub at: Point<Pixels>,
    pub items: Vec<MenuEntry>,
    /// Opens upwards from `at` (the status bar).
    pub up: bool,
    open_sub: Rc<std::cell::Cell<Option<usize>>>,
}

impl PopupMenu {
    pub fn new(at: Point<Pixels>, items: Vec<MenuEntry>) -> PopupMenu {
        PopupMenu {
            at,
            items,
            up: false,
            open_sub: Rc::default(),
        }
    }
    pub fn upwards(mut self) -> PopupMenu {
        self.up = true;
        self
    }
}

const MENU_ROW: f32 = 34.0;
const MENU_PAD: f32 = 4.0;

/// The box of a menu in the look of Windows 11 (as the menus of HeMiDock): rows of 34, a glyph or a check mark on the
/// left, the shortcut on the right, thin lines between groups, rounded corners and a shadow.
fn menu_box(
    id: SharedString,
    p: &Palette,
    items: &[MenuEntry],
    open_sub: &Rc<std::cell::Cell<Option<usize>>>,
    close: &OnPick,
) -> Stateful<Div> {
    let p = *p;
    let has_key = items
        .iter()
        .any(|i| matches!(i, MenuEntry::Item { key, .. } if !key.is_empty()));
    let mut list = div()
        .id(id.clone())
        .occlude()
        .min_w(px(if has_key { 240.0 } else { 180.0 }))
        .max_w(px(460.0))
        .p(px(MENU_PAD))
        .rounded(px(CONTROL_RADIUS))
        .bg(p.dialog)
        .border_1()
        .border_color(p.card_stroke)
        .shadow_lg()
        .flex()
        .flex_col()
        .font_family(fonts().body);
    for (i, entry) in items.iter().enumerate() {
        match entry {
            MenuEntry::Line => {
                list = list.child(div().h(px(9.0)).flex().items_center().child(
                    div().w_full().h(px(1.0)).bg(p.card_stroke),
                ));
            }
            MenuEntry::Item {
                glyph,
                text: label,
                key,
                enabled,
                checked,
                bold,
                pick,
            } => {
                let (enabled, pick, close) = (*enabled, pick.clone(), close.clone());
                let ink = if enabled { p.text } else { p.text3 };
                let subs = open_sub.clone();
                let mark = if *checked { Some(glyph::CHECK) } else { *glyph };
                list = list.child(
                    div()
                        .id((id.clone(), i))
                        .h(px(MENU_ROW))
                        .flex_none()
                        .px(px(10.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .rounded(px(CONTROL_RADIUS - 2.0))
                        .when(enabled, |d| {
                            d.hover(move |s| s.bg(p.subtle_hover))
                                .active(move |s| s.bg(p.subtle_pressed))
                                .on_click(move |_, window, cx| {
                                    close(window, cx);
                                    pick(window, cx);
                                })
                        })
                        .on_hover(move |on, window, _| {
                            if *on && subs.get().is_some() {
                                subs.set(None);
                                window.refresh();
                            }
                        })
                        .child(
                            div()
                                .w(px(16.0))
                                .flex_none()
                                .when_some(mark, |d, g| d.child(glyph_el(g, if *checked { 12.0 } else { 16.0 }, ink))),
                        )
                        .child(
                            text(label.clone(), 14.0, ink)
                                .when(*bold, |d| d.font_weight(FontWeight::SEMIBOLD))
                                .flex_1()
                                .min_w_0()
                                .truncate(),
                        )
                        .when(!key.is_empty(), |d| {
                            d.child(text(key.clone(), 12.0, p.text2).flex_none().ml(px(16.0)))
                        }),
                );
            }
            MenuEntry::Sub {
                glyph,
                text: label,
                items: sub_items,
            } => {
                let subs = open_sub.clone();
                let open = open_sub.get() == Some(i);
                let mut row = div()
                    .id((id.clone(), i))
                    .relative()
                    .h(px(MENU_ROW))
                    .flex_none()
                    .px(px(10.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .rounded(px(CONTROL_RADIUS - 2.0))
                    .when(open, |d| d.bg(p.subtle_hover))
                    .hover(move |s| s.bg(p.subtle_hover))
                    .on_hover(move |on, window, _| {
                        if *on && subs.get() != Some(i) {
                            subs.set(Some(i));
                            window.refresh();
                        }
                    })
                    .child(div().w(px(16.0)).flex_none().when_some(*glyph, |d, g| d.child(glyph_el(g, 16.0, p.text))))
                    .child(text(label.clone(), 14.0, p.text).flex_1())
                    .child(glyph_el(glyph::CHEVRON_RIGHT, 10.0, p.text2));
                if open {
                    let inner = Rc::new(std::cell::Cell::new(None));
                    row = row.child(
                        div()
                            .absolute()
                            .left(relative(1.0))
                            .top(px(-MENU_PAD - 1.0))
                            .pl(px(2.0))
                            .child(menu_box(
                                format!("{id}-{i}").into(),
                                &p,
                                sub_items,
                                &inner,
                                close,
                            )),
                    );
                }
                list = list.child(row);
            }
        }
    }
    list
}

/// The open menu over the whole window: a click beside it closes it.
pub fn popup_menu(p: &Palette, menu: &PopupMenu, close: OnPick) -> impl IntoElement {
    let rows: f32 = menu
        .items
        .iter()
        .map(|i| if matches!(i, MenuEntry::Line) { 9.0 } else { MENU_ROW })
        .sum::<f32>()
        + 2.0 * MENU_PAD
        + 2.0;
    let close_out = close.clone();
    let at = if menu.up {
        point(menu.at.x, menu.at.y - px(rows + 4.0))
    } else {
        menu.at
    };
    deferred(
        div()
            .id("menu-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| close_out(window, cx))
            .on_mouse_down(MouseButton::Right, {
                let close = close.clone();
                move |_, window, cx| close(window, cx)
            })
            .child(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(px(8.0))
                    .child(menu_box("menu".into(), p, &menu.items, &menu.open_sub, &close)),
            ),
    )
    .with_priority(2)
}

/// The menu of a text field in the look of Windows 11 (in place of the menu of Win32 of the component): Undo, Cut,
/// Copy, Paste, Delete, Select all. Each item puts the focus into the field and runs its action there.
pub fn field_menu(at: Point<Pixels>, state: &Entity<InputState>, cx: &App) -> PopupMenu {
    let s = state.read(cx);
    let has_sel = !s.selected_range().is_empty();
    let copyable = s.is_copyable();
    let run = |a: fn() -> Box<dyn Action>| -> OnPick {
        let state = state.clone();
        Rc::new(move |window, cx| {
            state.update(cx, |s, cx| s.focus(window, cx));
            window.dispatch_action(a(), cx);
        })
    };
    let select_all: OnPick = {
        let state = state.clone();
        Rc::new(move |window, cx| {
            state.update(cx, |s, cx| {
                s.focus(window, cx);
                s.select_all(window, cx);
            });
        })
    };
    use crate::i18n::tr;
    PopupMenu::new(
        at,
        vec![
            MenuEntry::item(tr("Undo", "Zpět"), "Ctrl+Z", run(|| Box::new(input::Undo))).glyph('\u{E7A7}'),
            MenuEntry::Line,
            MenuEntry::item(tr("Cut", "Vyjmout"), "Ctrl+X", run(|| Box::new(input::Cut)))
                .glyph('\u{E8C6}')
                .enabled(copyable),
            MenuEntry::item(tr("Copy", "Kopírovat"), "Ctrl+C", run(|| Box::new(input::Copy)))
                .glyph('\u{E8C8}')
                .enabled(copyable),
            MenuEntry::item(tr("Paste", "Vložit"), "Ctrl+V", run(|| Box::new(input::Paste))).glyph('\u{E77F}'),
            MenuEntry::item(tr("Delete", "Odstranit"), "Del", run(|| Box::new(input::Delete)))
                .glyph('\u{E74D}')
                .enabled(has_sel),
            MenuEntry::Line,
            MenuEntry::item(tr("Select all", "Vybrat vše"), "Ctrl+A", select_all).glyph('\u{E8B3}'),
        ],
    )
}

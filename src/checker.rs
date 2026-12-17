//! The spell checker of Windows (spell.rs, on a thread of its own) as the spell checker of the editor: the editor
//! asks for the wrong words of its text, they come a moment later from the thread and are underlined then.
//!
//! The dictionaries (~60 MB) are loaded only when a text is checked and let go after a while without typing.

use crate::spell::{self, Reply, Spell};
use gpui_kit::component::input::SpellChecker;
use gpui_kit::{App, SharedString};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The spell checker is let go after this long without a check.
pub const IDLE: Duration = Duration::from_secs(180);

/// What the editor and the window share.
#[derive(Default)]
pub struct Core {
    pub spell: Option<Spell>,
    /// Windows has no spell checker for Czech or English.
    pub failed: bool,
    /// The wrong words (UTF-8 byte ranges) of the text with this hash.
    pub found: Option<(u64, Rc<[Range<usize>]>)>,
    /// The text sent to the thread last (its hash and the text, to turn the character ranges of the reply to bytes).
    sent: Option<(u64, String)>,
    /// Words ignored in this run (told again to a restarted spell checker).
    pub ignored: Vec<String>,
    pub used: Option<Instant>,
    /// Words Windows did not take into its dictionary (told by the window).
    pub not_added: Vec<String>,
    /// A reply came, or a word was learned: the editor must ask again.
    pub fresh: bool,
    /// The hash of the text in the editor now (the wrong words are underlined only when they are of it).
    pub current: u64,
}

impl Core {
    /// Starts the spell checker if it is not running (the words ignored before are ignored again).
    pub fn ensure(&mut self, wake: impl Fn() + Send + 'static) -> bool {
        if self.spell.is_some() {
            return true;
        }
        if self.failed {
            return false;
        }
        self.spell = Spell::start(wake);
        match &self.spell {
            Some(sp) => {
                for w in &self.ignored {
                    sp.ignore(w.clone());
                }
                self.used = Some(Instant::now());
                true
            }
            None => {
                self.failed = true;
                false
            }
        }
    }

    /// The replies of the thread so far; true when the wrong words changed.
    pub fn poll(&mut self) -> bool {
        let Some(sp) = &self.spell else { return false };
        let mut changed = false;
        let replies: Vec<Reply> = sp.rx.try_iter().collect();
        for r in replies {
            changed |= self.take(r);
        }
        changed
    }

    fn take(&mut self, r: Reply) -> bool {
        match r {
            Reply::Checked(h, chars) => {
                let Some((sent, text)) = &self.sent else {
                    return false;
                };
                if *sent != h {
                    return false;
                }
                let bytes: Rc<[Range<usize>]> = to_bytes(text, &chars).into();
                self.found = Some((h, bytes));
                self.fresh = true;
                true
            }
            Reply::NotAdded(w) => {
                self.not_added.push(w);
                false
            }
            Reply::Suggestions(..) => false,
        }
    }

    /// Lets the dictionaries go after a while without a check.
    pub fn idle(&mut self) {
        if self.spell.is_some() && self.used.is_some_and(|t| t.elapsed() >= IDLE) {
            self.spell = None;
            self.sent = None;
        }
    }

    /// The wrong words of the text in the editor now (none while it is being checked).
    pub fn shown(&self) -> Option<Rc<[Range<usize>]>> {
        self.found
            .as_ref()
            .filter(|(f, _)| *f == self.current)
            .map(|(_, r)| r.clone())
    }

    /// The number of wrong words of the text with this hash (None while it is being checked).
    pub fn wrong_count(&self, h: u64) -> Option<usize> {
        self.found
            .as_ref()
            .filter(|(f, _)| *f == h)
            .map(|(_, r)| r.len())
    }
}

/// The checker the editor gets.
pub struct Checker {
    pub core: Rc<RefCell<Core>>,
    pub wake: std::sync::Arc<dyn Fn() + Send + Sync>,
}

impl SpellChecker for Checker {
    fn misspelled_words(&self, text: &str, _: &App) -> Vec<Range<usize>> {
        let mut core = self.core.borrow_mut();
        let h = crate::app::hash(text);
        if let Some((f, r)) = &core.found
            && *f == h
        {
            return r.to_vec();
        }
        // no words, no dictionary
        if text.len() > spell::MAX_LEN || !text.chars().any(char::is_alphabetic) {
            core.found = Some((h, Rc::new([])));
            return Vec::new();
        }
        if core.sent.as_ref().is_some_and(|(s, _)| *s == h) {
            return Vec::new();
        }
        let wake = self.wake.clone();
        if !core.ensure(move || wake()) {
            return Vec::new();
        }
        if let Some(sp) = &core.spell {
            sp.check(h, text.to_string());
        }
        core.sent = Some((h, text.to_string()));
        core.used = Some(Instant::now());
        Vec::new()
    }

    fn guesses(&self, word: &str, _: &App) -> Vec<SharedString> {
        guesses(&self.core, &self.wake, word)
            .into_iter()
            .map(SharedString::from)
            .collect()
    }

    fn learn(&self, word: &str, _: &mut App) {
        add(&self.core, &self.wake, word);
    }
}

/// What Windows suggests for a word (asked on the thread, waited for a moment).
pub fn guesses(
    core: &Rc<RefCell<Core>>,
    wake: &std::sync::Arc<dyn Fn() + Send + Sync>,
    word: &str,
) -> Vec<String> {
    let mut core = core.borrow_mut();
    let w = wake.clone();
    if !core.ensure(move || w()) {
        return Vec::new();
    }
    core.used = Some(Instant::now());
    let Some(sp) = core.spell.take() else {
        return Vec::new();
    };
    sp.suggest(word.to_string());
    let until = Instant::now() + Duration::from_millis(1500);
    let mut out = Vec::new();
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        match sp.rx.recv_timeout(left) {
            Ok(Reply::Suggestions(w, s)) if w == word => {
                out = s;
                break;
            }
            Ok(other) => {
                core.take(other);
            }
            Err(_) => break,
        }
    }
    core.spell = Some(sp);
    out
}

/// Into the user dictionary of Windows, for good.
pub fn add(core: &Rc<RefCell<Core>>, wake: &std::sync::Arc<dyn Fn() + Send + Sync>, word: &str) {
    let mut core = core.borrow_mut();
    let w = wake.clone();
    if core.ensure(move || w()) {
        if let Some(sp) = &core.spell {
            sp.add(word.to_string());
        }
        recheck(&mut core);
    }
    wake();
}

/// Ignored until HeMiPad is closed.
pub fn ignore(core: &Rc<RefCell<Core>>, wake: &std::sync::Arc<dyn Fn() + Send + Sync>, word: &str) {
    let mut core = core.borrow_mut();
    let w = wake.clone();
    if core.ensure(move || w())
        && let Some(sp) = &core.spell
    {
        sp.ignore(word.to_string());
    }
    core.ignored.push(word.to_string());
    recheck(&mut core);
    wake();
}

/// The text is checked again (after a word was added or ignored).
fn recheck(core: &mut Core) {
    core.found = None;
    core.sent = None;
    core.fresh = true;
}

/// Character ranges of `text` as UTF-8 byte ranges.
fn to_bytes(text: &str, chars: &[Range<usize>]) -> Vec<Range<usize>> {
    let at: Vec<usize> = text
        .char_indices()
        .map(|(b, _)| b)
        .chain(std::iter::once(text.len()))
        .collect();
    let byte = |n: usize| at.get(n).copied().unwrap_or(text.len());
    chars.iter().map(|r| byte(r.start)..byte(r.end)).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn char_ranges_to_bytes() {
        let t = "čau světe ahoj";
        assert_eq!(super::to_bytes(t, &[0..3, 4..9]), vec![0..4, 5..11]);
        assert_eq!(super::to_bytes(t, &[10..14, 14..14]), vec![12..16, 16..16]);
    }
}

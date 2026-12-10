//! The conversion dialogs' own defaults: "Bu ayarlar varsayılan olsun" under a dialog's rows keeps what was chosen in them, for that
//! format. The next dialog of that format opens with those rows, and a plain click on the format (the menu's row, or a convert ring's
//! slice) converts with them too.
//!
//! WHY (the user, 2026-12-10: "add a choose-default to the settings that come with a long hold"). Whoever always wants JPEGs at 80 or
//! MP3s at 192 kb/s had to open the dialog every time. What is kept is the dialog's row choices by their place (`Vec<usize>`), keyed by
//! the family and the format: the dialogs already turn those into options, so a plain click turns the kept ones the same way.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::*;

/// The kept rows of `key`, when there are `n` of them (a dialog whose rows changed since does not get stale ones).
pub fn rows(cx: &App, key: &str, n: usize) -> Option<Vec<usize>> {
    cx.global::<crate::settings::Settings>().convert_defaults.get(key).filter(|v| v.len() == n).cloned()
}

/// Puts the kept rows of `key` into a dialog's cells as it opens.
pub fn apply(cx: &App, key: &str, cells: &[&Rc<Cell<usize>>]) {
    if let Some(v) = rows(cx, key, cells.len()) {
        for (c, i) in cells.iter().zip(v) {
            c.set(i);
        }
    }
}

/// Keeps a dialog's rows as the defaults of `key`.
pub fn save(cx: &mut App, key: &str, cells: &[&Rc<Cell<usize>>]) {
    let v: Vec<usize> = cells.iter().map(|c| c.get()).collect();
    let key = key.to_string();
    crate::settings::update(cx, move |s| {
        s.convert_defaults.insert(key, v);
    });
}

/// The dialog's check box, and the cell that says whether it is ticked.
pub fn check() -> (crate::prompt::Check, Rc<Cell<bool>>) {
    let on = Rc::new(Cell::new(false));
    (crate::prompt::Check { label: crate::t!("Bu ayarlar varsayılan olsun").into(), note: crate::t!("Tek tıkla dönüştürmede de").into(), on: on.clone() }, on)
}

//! PlxTizen fork: **rate and review** (plx-tizen `src/ui/rate.ts`, `style.css` `.rate-*`): a star picker over the Rate button, and
//! the written review's form. Stars go to the server; a review goes to plex.tv, where friends see it. This file holds what is on
//! it and what each key does; the application feeds it and carries the answer out (`src/app/plx_rate.rs`). Stars are 0..10 (halves).
use std::sync::Mutex;

use plx_machine::machine::{Key, Measure};

use crate::icons::Icon;
use crate::{theme, Painter, Rect};

/// The review already on plex.tv.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Mine { pub id: String, pub rating: u8, pub message: String, pub spoiler: bool }

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewOp { Keep, Save { id: Option<String>, rating: u8, message: String, spoiler: bool }, Delete(String) }

/// `server`: the stars to set there, -1 to take them away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change { pub server: Option<i32>, pub review: ReviewOp }

#[derive(Debug, PartialEq, Eq)]
pub enum Do { Nothing, Close, Type(String), Send(Change) }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum At { Stars, Write, Remove, Text, Spoiler, Post, Delete, Cancel }

struct Rate {
    rk: String,
    title: String,
    /// A review can be written: signed in, and the title is in Plex's catalogue.
    reviewable: bool,
    anchor: Rect,
    server: u8,
    stars: u8,
    touched: bool,
    text: String,
    spoiler: bool,
    mine: Option<Mine>,
    write: bool,
    at: At,
    sure: bool,
    busy: bool,
    failed: bool,
}

static RATE: Mutex<Option<Rate>> = Mutex::new(None);
fn rate() -> std::sync::MutexGuard<'static, Option<Rate>> { RATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) }

pub fn open(rk: &str, title: &str, server: u8, reviewable: bool, anchor: Rect) {
    *rate() = Some(Rate {
        rk: rk.into(), title: title.into(), reviewable, anchor, server, stars: server, touched: false, text: String::new(), spoiler: false, mine: None,
        write: false, at: At::Stars, sure: false, busy: false, failed: false,
    });
}
pub fn on() -> bool { rate().is_some() }
/// The review that was already there, which arrives after the box is up.
pub fn filled(rk: &str, mine: Mine) {
    let mut guard = rate();
    let Some(r) = guard.as_mut().filter(|r| r.rk == rk) else { return };
    if !r.touched && mine.rating > 0 { r.stars = mine.rating }
    if r.text.is_empty() { (r.text, r.spoiler) = (mine.message.clone(), mine.spoiler) }
    r.mine = Some(mine);
}
/// What was typed for the review.
pub fn typed(words: String) { if let Some(r) = rate().as_mut() { r.text = words } }
/// Plex answered.
pub fn done(ok: bool) {
    let mut guard = rate();
    if ok { *guard = None } else if let Some(r) = guard.as_mut() { (r.busy, r.failed) = (false, true) }
}
pub fn key(k: Key) -> Do {
    let mut guard = rate();
    let Some(r) = guard.as_mut() else { return Do::Nothing };
    let what = r.key(k);
    if what == Do::Close { *guard = None }
    what
}

impl Rate {
    fn written(&self) -> bool { self.mine.as_ref().is_some_and(|m| !m.message.is_empty()) }

    fn rows(&self) -> Vec<Vec<At>> {
        if !self.write {
            let mut below = Vec::new();
            if self.reviewable { below.push(At::Write) }
            if self.stars > 0 || self.mine.is_some() { below.push(At::Remove) }
            return [vec![At::Stars], below].into_iter().filter(|r| !r.is_empty()).collect();
        }
        let mut buttons = vec![At::Post];
        if self.written() { buttons.push(At::Delete) }
        buttons.push(At::Cancel);
        vec![vec![At::Stars], vec![At::Text], vec![At::Spoiler], buttons]
    }

    /// A half star set elsewhere stays unless the stars are changed here.
    fn value(&self) -> u8 {
        if self.touched { return self.stars }
        self.mine.as_ref().map(|m| m.rating).filter(|v| *v > 0).unwrap_or(self.server)
    }

    fn send(&mut self, server: Option<i32>, review: ReviewOp) -> Do {
        (self.busy, self.failed) = (true, false);
        Do::Send(Change { server, review })
    }

    fn key(&mut self, k: Key) -> Do {
        if k == Key::Back { return Do::Close }
        if self.busy { return Do::Nothing }
        let rows = self.rows();
        let (row, col) = rows.iter().enumerate().find_map(|(y, r)| r.iter().position(|a| *a == self.at).map(|x| (y, x))).unwrap_or((0, 0));
        self.at = rows[row][col];
        match k {
            Key::Ok => return self.press(),
            Key::Up => self.at = rows[row.saturating_sub(1)][0],
            Key::Down => self.at = rows[(row + 1).min(rows.len() - 1)][0],
            Key::Left | Key::Right if self.at == At::Stars => {
                let step = if k == Key::Right { self.stars + 1 } else { self.stars.saturating_sub(1) };
                (self.stars, self.touched) = (step.clamp(1, 10), true);
            }
            Key::Left => self.at = rows[row][col.saturating_sub(1)],
            Key::Right => self.at = rows[row][(col + 1).min(rows[row].len() - 1)],
            _ => return Do::Nothing,
        }
        self.sure = false;
        Do::Nothing
    }

    fn press(&mut self) -> Do {
        if self.at != At::Delete { self.sure = false }
        let mine = self.mine.clone();
        // a written review carries its stars too
        let restar = |rating: u8| match &mine {
            Some(m) if !m.message.is_empty() => ReviewOp::Save { id: Some(m.id.clone()), rating, message: m.message.clone(), spoiler: m.spoiler },
            _ => ReviewOp::Keep,
        };
        match self.at {
            At::Stars if !self.write && self.stars > 0 => {
                let v = self.value();
                return self.send(Some(i32::from(v)), restar(v));
            }
            At::Write => (self.write, self.at) = (true, At::Stars),
            At::Spoiler => self.spoiler = !self.spoiler,
            At::Text => return Do::Type(self.text.clone()),
            At::Cancel => return Do::Close,
            At::Remove => {
                let review = match &mine {
                    Some(m) if m.message.is_empty() => ReviewOp::Delete(m.id.clone()),
                    _ => restar(0),
                };
                return self.send(Some(-1), review);
            }
            At::Delete => {
                if !self.sure { self.sure = true } else if let Some(m) = &mine { return self.send(None, ReviewOp::Delete(m.id.clone())) }
            }
            At::Post => {
                let (message, v) = (self.text.trim().to_owned(), self.value());
                if message.is_empty() && self.stars == 0 { return Do::Nothing }
                let review = ReviewOp::Save { id: mine.map(|m| m.id), rating: v, message, spoiler: self.spoiler };
                return self.send((v > 0).then_some(i32::from(v)), review);
            }
            At::Stars => {}
        }
        Do::Nothing
    }
}

const STAR: f32 = 56.0;
const STEP: f32 = 65.0;
const BTN_H: f32 = 62.0;
const BTN: i32 = 25;

pub fn draw(measure: &dyn Measure) {
    let guard = rate();
    let Some(r) = guard.as_ref() else { return };
    let p = Painter::root();
    let white = |a: f32| theme::with_a(theme::TINT_WHITE, a);
    let written = r.written();
    let label = |at: At| match at {
        At::Write => if written { words::edit_review() } else { words::write_review() },
        At::Remove => words::remove_rating(),
        At::Post => if written { words::save() } else { words::post() },
        At::Delete => if r.sure { words::again() } else { words::delete() },
        At::Cancel => words::cancel(),
        _ => "",
    };
    let width = |at: At| measure.width_str(label(at), BTN, true) + 64.0;
    let text = |s: &str, x: f32, cy: f32, size: i32, bold: bool, color: [f32; 4], w: f32| {
        let (run, _) = measure.fit_line_measured(s, w, size, bold);
        p.text(run.as_ptr(), x, plx_gfx::text::text_vcenter_y(size, i32::from(bold), cy), size, color, 0, i32::from(bold));
    };
    let buttons = |row: &[At], mut x: f32, y: f32| {
        for at in row {
            let b = Rect::new(x, y, width(*at), BTN_H);
            let on = r.at == *at;
            p.rrect(b, BTN_H * 0.5, BTN_H * 0.5, if on { crate::plx_look::FOCUS_FILL } else { white(0.14) });
            text(label(*at), b.x + 32.0, b.cy(), BTN, true, if on { crate::plx_look::FOCUS_INK } else { theme::TINT_WHITE }, b.w - 40.0);
            x += b.w + 15.0;
        }
    };
    let row_width = |row: &[At]| row.iter().map(|a| width(*a)).sum::<f32>() + 15.0 * row.len().saturating_sub(1) as f32;
    let stars = |x: f32, y: f32| {
        for i in 0..5u8 {
            let grow = if r.at == At::Stars { 1.16 } else { 1.0 };
            let size = STAR * grow;
            let cx = x + STEP * f32::from(i) + STAR * 0.5;
            let at = Rect::new(cx - size * 0.5, y + (STAR - size) * 0.5, size, size);
            star(p, at, r.stars.saturating_sub(2 * i), white(0.7));
        }
    };
    let score = words::of_five(r.stars);
    let error = words::failed();
    let rows = r.rows();

    if r.write {
        let (x, w) = (325.0, 1270.0);
        let b = Rect::new(x, 140.0, w, 760.0);
        let shade = [10.0 / 255.0, 8.0 / 255.0, 20.0 / 255.0, 0.6];
        p.rect(Rect::FULL, 0.0, shade, shade, 0.0);
        p.rrect(b, 26.0, 26.0, [34.0 / 255.0, 34.0 / 255.0, 44.0 / 255.0, 0.97]);
        let (x, w) = (b.x + 49.0, b.w - 98.0);
        text(&words::review_of(&r.title), x, b.y + 66.0, 39, true, theme::TINT_WHITE, w);
        stars(x, b.y + 122.0);
        if r.stars > 0 { text(&score, x + 5.0 * STEP + 20.0, b.y + 150.0, 25, true, theme::TINT_WHITE, 200.0) }
        let field = Rect::new(x, b.y + 208.0, w, 240.0);
        let on = r.at == At::Text;
        p.rrect(Rect::new(field.x - 3.0, field.y - 3.0, field.w + 6.0, field.h + 6.0), 22.0, 22.0, white(if on { 1.0 } else { 0.2 }));
        p.rrect(field, 19.0, 19.0, [0.08, 0.08, 0.1, 1.0]);
        let empty = r.text.is_empty();
        let shown = if empty { vec![words::your_review().to_owned()] } else { crate::plx_widgets::lines(&r.text, field.w - 44.0, 26, 5, measure) };
        for (i, line) in shown.iter().enumerate() {
            text(line, field.x + 22.0, field.y + 38.0 + 40.0 * i as f32, 26, false, white(if empty { 0.5 } else { 1.0 }), field.w - 44.0);
        }
        let row = Rect::new(x, b.y + 472.0, 420.0, 56.0);
        if r.at == At::Spoiler { p.rrect(row, 28.0, 28.0, white(0.16)) }
        let tick = Rect::new(x + 16.0, row.cy() - 15.0, 30.0, 30.0);
        p.rrect(tick, 8.0, 8.0, white(if r.spoiler { 1.0 } else { 0.25 }));
        if r.spoiler { crate::icons::draw(p, Icon::Check, tick, crate::plx_look::FOCUS_INK) }
        text(words::spoilers(), tick.x + 48.0, row.cy(), 25, false, theme::TINT_WHITE, 350.0);
        text(words::friends_see(), x, b.y + 570.0, 22, false, white(0.7), w);
        if let Some(row) = rows.last() { buttons(row, x, b.y + 610.0) }
        if r.failed { text(error, x, b.y + 715.0, 22, false, [1.0, 0.541, 0.502, 1.0], w) }
        return;
    }

    let below: Vec<At> = rows.get(1).cloned().unwrap_or_default();
    let w = row_width(&below).max(580.0) + 64.0;
    let h = if r.failed { 260.0 } else { 225.0 };
    let x = (r.anchor.cx() - w * 0.5).clamp(15.0, 1920.0 - w - 15.0);
    let y = if r.anchor.y - h - 15.0 > 15.0 { r.anchor.y - h - 15.0 } else { r.anchor.y + r.anchor.h + 15.0 };
    let b = Rect::new(x, y, w, h);
    p.shadow_outside(b, 26.0, 40.0, 16.0, theme::with_a(theme::CARD_SHADOW, 0.6));
    p.rrect(b, 26.0, 26.0, [34.0 / 255.0, 34.0 / 255.0, 44.0 / 255.0, 0.97]);
    stars(b.cx() - (4.0 * STEP + STAR) * 0.5, b.y + 26.0);
    if r.stars > 0 {
        let sw = measure.width_str(&score, 25, true);
        text(&score, b.cx() - sw * 0.5, b.y + 111.0, 25, true, theme::TINT_WHITE, sw + 2.0);
    }
    if !below.is_empty() { buttons(&below, b.cx() - row_width(&below) * 0.5, b.y + 140.0) }
    if r.failed {
        let ew = measure.width_str(error, 22, false).min(w - 40.0);
        text(error, b.cx() - ew * 0.5, b.y + 232.0, 22, false, [1.0, 0.541, 0.502, 1.0], ew + 2.0);
    }
}

pub mod words {
    use crate::plx_look::{activity::put, library::words::pick};
    pub fn rate() -> &'static str { pick("Rate", "Calificar") }
    pub fn yours(stars: u8) -> String { put("Your rating: {n}", "Tu calificación: {n}", &[("{n}", &number(stars))]) }
    pub(super) fn number(stars: u8) -> String { if stars % 2 == 0 { (stars / 2).to_string() } else { format!("{}.5", stars / 2) } }
    pub(super) fn of_five(stars: u8) -> String { put("{n} of 5", "{n} de 5", &[("{n}", &number(stars))]) }
    pub(super) fn write_review() -> &'static str { pick("Write a review", "Escribir reseña") }
    pub(super) fn edit_review() -> &'static str { pick("Edit review", "Editar reseña") }
    pub(super) fn remove_rating() -> &'static str { pick("Remove rating", "Quitar calificación") }
    pub(super) fn review_of(title: &str) -> String { put("Review {title}", "Reseña de {title}", &[("{title}", title)]) }
    pub fn your_review() -> &'static str { pick("Your review", "Tu reseña") }
    pub(super) fn spoilers() -> &'static str { pick("Contains spoilers", "Contiene spoilers") }
    pub fn friends_see() -> &'static str { pick("Your Plex friends can see this.", "Tus amigos de Plex pueden ver esto.") }
    pub(super) fn post() -> &'static str { pick("Post review", "Publicar reseña") }
    pub(super) fn save() -> &'static str { pick("Save", "Guardar") }
    pub(super) fn delete() -> &'static str { pick("Delete", "Eliminar") }
    pub(super) fn again() -> &'static str { pick("Press again to delete", "Pulsa otra vez para eliminar") }
    pub(super) fn cancel() -> &'static str { pick("Cancel", "Cancelar") }
    pub(super) fn failed() -> &'static str { pick("Couldn’t save. Try again.", "No se pudo guardar. Inténtalo de nuevo.") }
}

/// One star holding `halves` of itself (0, 1 or 2 and more): a half is the outline with its left half painted.
fn star(p: Painter, at: Rect, halves: u8, empty: [f32; 4]) {
    let amber = crate::plx_look::title::AMBER;
    match halves {
        0 => crate::icons::draw(p, Icon::StarOutline, at, empty),
        1 => {
            crate::icons::draw(p, Icon::StarOutline, at, amber);
            crate::icons::draw(p, Icon::StarHalf, at, amber);
        }
        _ => crate::icons::draw(p, Icon::Star, at, amber),
    }
}

/// Five stars showing `of_five`, from `x`, centred on `cy`. Answers their width.
pub fn five(p: Painter, x: f32, cy: f32, size: f32, of_five: f32, empty: [f32; 4]) -> f32 {
    let halves = (of_five * 2.0).round().clamp(0.0, 10.0) as u8;
    for i in 0..5u8 {
        star(p, Rect::new(x + (size + 2.0) * f32::from(i), cy - size * 0.5, size, size), halves.saturating_sub(2 * i), empty);
    }
    five_width(size)
}

pub fn five_width(size: f32) -> f32 { 5.0 * size + 8.0 }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_are_set_in_halves_and_a_review_keeps_them() {
        open("1", "Heat", 0, true, Rect::FULL);
        assert_eq!(key(Key::Ok), Do::Nothing, "no stars yet");
        key(Key::Right);
        key(Key::Right);
        key(Key::Right);
        assert_eq!(key(Key::Ok), Do::Send(Change { server: Some(3), review: ReviewOp::Keep }));
        done(false);
        filled("1", Mine { id: "r".into(), rating: 8, message: "Good".into(), spoiler: false });
        key(Key::Down);
        key(Key::Right);
        assert_eq!(key(Key::Ok), Do::Send(Change { server: Some(-1), review: ReviewOp::Save { id: Some("r".into()), rating: 0, message: "Good".into(), spoiler: false } }));
        done(true);
        assert!(!on());
    }
}

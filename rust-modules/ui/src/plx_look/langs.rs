//! PlxTizen fork: **the language step of a first run** (plx-tizen `src/main.ts` `pickLanguage`): the audio language, then the
//! subtitle one, each followed by "if it isn't available" once a language is picked. Back keeps Automatic. This file holds the
//! list and what each key does; the application opens it and writes the picks (`src/app/plx_rate.rs`).
use std::sync::Mutex;

use plx_machine::machine::{Key, Measure};

use crate::{theme, Painter, Rect};

/// The list on show: audio, audio's second, subtitles, subtitles' second.
pub const AUDIO: u8 = 0;
pub const AUDIO_THEN: u8 = 1;
pub const SUB: u8 = 2;
pub const SUB_THEN: u8 = 3;

struct Langs {
    /// Code and shown name, in the preferences' own order: a pick is an index here. `""` is the default, `"off"` no subtitles.
    all: Vec<(&'static str, String)>,
    step: u8,
    first: usize,
    at: usize,
}

static LANGS: Mutex<Option<Langs>> = Mutex::new(None);
fn langs() -> std::sync::MutexGuard<'static, Option<Langs>> { LANGS.lock().unwrap_or_else(std::sync::PoisonError::into_inner) }

pub fn open(all: Vec<(&'static str, String)>) { *langs() = Some(Langs { all, step: AUDIO, first: 0, at: 0 }) }
pub fn on() -> bool { langs().is_some() }

/// The list and the index picked in it, when a key picked one.
pub fn key(k: Key) -> Option<(u8, u8)> {
    let mut guard = langs();
    let l = guard.as_mut()?;
    let shown = l.shown();
    let pick = match k {
        Key::Up => { l.at = l.at.saturating_sub(1); return None }
        Key::Down => { l.at = (l.at + 1).min(shown.len() - 1); return None }
        Key::Ok => Some(shown[l.at]),
        Key::Back => None,
        _ => return None,
    };
    let step = l.step;
    let language = pick.is_some_and(|i| !matches!(l.all[i].0, "" | "off"));
    if let (AUDIO | SUB, true, Some(i)) = (step, language, pick) {
        (l.step, l.first) = (step + 1, i);
    } else if step < SUB {
        l.step = SUB;
    } else {
        *guard = None;
        return pick.map(|i| (step, i as u8));
    }
    l.at = 0;
    pick.map(|i| (step, i as u8))
}

impl Langs {
    /// Indexes into `all` that this list offers.
    fn shown(&self) -> Vec<usize> {
        let then = self.step == AUDIO_THEN || self.step == SUB_THEN;
        (0..self.all.len()).filter(|&i| (self.all[i].0 != "off" || self.step >= SUB) && !(then && i == self.first)).collect()
    }

    fn name(&self, i: usize) -> String {
        match self.all[i].0 {
            "" if self.step == AUDIO || self.step == SUB => words::automatic().into(),
            "" => words::files_default().into(),
            "off" => words::off().into(),
            _ => self.all[i].1.clone(),
        }
    }
}

const ROW: f32 = 62.0;

pub fn draw(measure: &dyn Measure) {
    let guard = langs();
    let Some(l) = guard.as_ref() else { return };
    let p = Painter::root();
    let white = |a: f32| theme::with_a(theme::TINT_WHITE, a);
    let text = |s: &str, x: f32, cy: f32, size: i32, bold: bool, color: [f32; 4], w: f32| {
        let (run, _) = measure.fit_line_measured(s, w, size, bold);
        p.text(run.as_ptr(), x, plx_gfx::text::text_vcenter_y(size, i32::from(bold), cy), size, color, 0, i32::from(bold));
    };
    let ground = [10.0 / 255.0, 8.0 / 255.0, 20.0 / 255.0, 1.0];
    p.rect(Rect::FULL, 0.0, ground, ground, 0.0);
    let (title, desc) = match l.step {
        AUDIO => (words::audio_title().to_owned(), words::audio_desc().to_owned()),
        SUB => (words::sub_title().to_owned(), words::sub_desc().to_owned()),
        _ => (words::then_title(&l.all[l.first].1), words::then_desc(&l.all[l.first].1)),
    };
    text(&title, 120.0, 220.0, 44, true, theme::TINT_WHITE, 700.0);
    for (i, line) in crate::plx_widgets::lines(&desc, 680.0, 25, 4, measure).iter().enumerate() {
        text(line, 120.0, 300.0 + 38.0 * i as f32, 25, false, white(0.7), 700.0);
    }
    let shown = l.shown();
    let top = (1080.0 - ROW * shown.len() as f32) * 0.5;
    for (y, &i) in shown.iter().enumerate() {
        let row = Rect::new(920.0, top + ROW * y as f32, 820.0, ROW - 8.0);
        let on = y == l.at;
        p.rrect(row, row.h * 0.5, row.h * 0.5, if on { crate::plx_look::FOCUS_FILL } else { white(0.1) });
        text(&l.name(i), row.x + 34.0, row.cy(), 27, on, if on { crate::plx_look::FOCUS_INK } else { theme::TINT_WHITE }, row.w - 68.0);
    }
}

mod words {
    use crate::plx_look::{activity::put, library::words::pick};
    pub fn automatic() -> &'static str { pick("Automatic", "Automático") }
    pub fn files_default() -> &'static str { pick("File's default", "La del archivo") }
    pub fn off() -> &'static str { pick("Off", "Desactivados") }
    pub fn audio_title() -> &'static str { pick("Choose your audio language", "Elige tu idioma de audio") }
    pub fn audio_desc() -> &'static str { pick("Titles start on this audio track when they have it. You can change this later in Settings.", "Los títulos empiezan en esta pista de audio cuando la tienen. Puedes cambiarlo después en Ajustes.") }
    pub fn sub_title() -> &'static str { pick("Choose your subtitle language", "Elige tu idioma de subtítulos") }
    pub fn sub_desc() -> &'static str { pick("Titles start with these subtitles when they have them. You can change this later in Settings.", "Los títulos empiezan con estos subtítulos cuando los tienen. Puedes cambiarlo después en Ajustes.") }
    pub fn then_title(lang: &str) -> String { put("If {lang} isn't available", "Si {lang} no está disponible", &[("{lang}", lang)]) }
    pub fn then_desc(lang: &str) -> String { put("Used when a title has no {lang} track.", "Se usa cuando un título no tiene pista en {lang}.", &[("{lang}", lang)]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_asks_for_a_second_and_back_keeps_automatic() {
        open(["", "off", "en", "es"].into_iter().map(|c| (c, c.to_owned())).collect());
        assert_eq!(key(Key::Down), None);
        assert_eq!(key(Key::Ok), Some((AUDIO, 2)), "no Off among the audio choices");
        assert_eq!(key(Key::Down), None);
        assert_eq!(key(Key::Ok), Some((AUDIO_THEN, 3)), "English is not offered again");
        assert_eq!(key(Key::Back), None);
        assert!(!on(), "Back on the subtitles' list keeps Automatic and ends it");
    }
}

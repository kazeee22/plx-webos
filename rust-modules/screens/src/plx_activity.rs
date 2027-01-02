//! PlxTizen fork: a title's **Activity** (plx-tizen `src/ui/activity.ts`, `style.css` `.act`): what you and your Plex friends did, as a
//! timeline over the title's art, each comment under its activity. The highlighted one offers Add a comment.
use std::borrow::Cow;

use plx_appkit::plx_social::{SocialReq, SocialView};
use plx_appkit::watch_party::WatchPartyReq;
use plx_machine::machine::{Canon, Cx, Delivery, Effects, EntryId, FocusKey, Fx, GroupId, Handled, InstanceId, LogicalState, Machine, MachineId, Measure};
use plx_plex::plex::community::Activity;
use plx_ui::frame::Budget;
use plx_ui::icons::Icon;
use plx_ui::plx_look::activity as words;
use plx_ui::plx_widgets::{face, glass, lines};
use plx_ui::screen::{
    At, AxisMask, Dir, DrawFrame, EdgeRule, ElemKind, Enter, FocusSource, FocusTarget, Focusable, GroupKind, GroupSpec, HitSource, Placed, RenderStrategy, Screen,
    ScreenEvent, Seat, Step,
};
use plx_ui::{theme, Painter, Rect};

use super::family::InnerHost;
use super::registry::AppFx;
use super::registry::word;

// style.css `.act*` at 1080 lines (1vh = 10.8, 1vw = 19.2)
const SIDE_X: f32 = 96.0;
const LIST_X: f32 = 595.0;
const TOP: f32 = 190.0;
const CARD_X: f32 = LIST_X + 200.0;
const CARD_W: f32 = 1920.0 - SIDE_X - CARD_X;
const RAIL_X: f32 = LIST_X + 144.0;
const PAD_X: f32 = 32.0;
const PAD_Y: f32 = 26.0;
const FACE: f32 = 60.0;
const TEXT_X: f32 = PAD_X + FACE + 18.0;
const NAME: i32 = 30;
const NAME_H: f32 = 38.0;
const BODY: i32 = 25;
const BODY_H: f32 = 32.0;
const REPLY_X: f32 = 65.0;
const REPLY_FACE: f32 = 48.0;
const REPLY_PAD: (f32, f32) = (22.0, 13.0);
const SMALL: i32 = 19;
const SMALL_H: f32 = 26.0;
const ADD_H: f32 = 63.0;
const ENTRY_GAP: f32 = 54.0;
const MARGIN: f32 = 130.0;
/// The count's room at a card's right.
const COUNT_W: f32 = 180.0;
/// The comments a card shows until it is opened.
const SHOWN: usize = 2;
const STAR: f32 = 27.0;
/// What can be left on an activity, as in Plex Web.
const REACTIONS: [(&str, &str); 6] = [("LIKE", "👍"), ("LOVE", "❤️"), ("LAUGH", "😂"), ("APPLAUD", "👏"), ("QUESTION", "❓"), ("DISLIKE", "👎")];
/// An entry's elements: its card, Add a comment, the reactions.
const PER: u32 = 2 + REACTIONS.len() as u32;

/// The reactions as an entry offers them: folded, only the first shows, mine or the thumb.
fn kinds(mine: &str) -> Vec<(&'static str, &'static str)> {
    let mut all = REACTIONS.to_vec();
    all.sort_by_key(|(kind, _)| mine != *kind);
    all
}

struct State { sel: u32, scroll: i32, opened: u32 }
impl LogicalState for State {
    fn write(&self, w: &mut Canon) { w.u32(self.sel).u32(self.scroll.unsigned_abs()).u32(self.opened); }
    fn probe(&self, out: &mut String) { out.push_str(&format!("plx-activity sel={}", self.sel)); }
}

fn card(i: usize) -> u32 { 1 + PER * i as u32 }
fn entry_of(e: u32) -> usize { (e.saturating_sub(1) / PER) as usize }
/// 0 the card, 1 Add a comment, then the reactions.
fn slot(e: u32) -> u32 { e.saturating_sub(1) % PER }
/// In the row under the card.
fn is_add(e: u32) -> bool { slot(e) > 0 }

/// Which entry has this id; the first when none does.
fn opened_on(items: &[Activity], id: &str) -> usize { items.iter().position(|a| !id.is_empty() && a.id == id).unwrap_or(0) }

/// The reactions left on an activity, as emoji.
pub(crate) fn faces(a: &Activity) -> Vec<&'static str> {
    REACTIONS.iter().filter(|(kind, _)| a.reaction_types.iter().any(|t| t == kind)).map(|(_, face)| *face).collect()
}

/// The rect of a row's element, from its Add a comment's.
fn in_row(add: Rect, slot: u32) -> Rect {
    if slot < 2 { add } else { Rect::new(add.x + add.w + 12.0 + (slot - 2) as f32 * (ADD_H + 10.0), add.y, ADD_H, ADD_H) }
}

pub struct ActivityPage {
    entry: EntryId,
    me: String,
    title: String,
    sid: u16,
    art: String,
    poster: String,
    items: Vec<Activity>,
    /// The activities (by id) showing all their comments.
    open: Vec<String>,
    unposted: Option<(String, String)>,
    /// The entry it was opened on, once taken.
    at: Option<String>,
    state: State,
    /// How far the highlighted entry's reactions are unfolded, 0 to 1.
    unfold: plx_ui::Spring,
    revision: Option<u32>,
}

struct Reply { bubble: Rect, lines: Vec<String> }
struct Entry { top: f32, card: Rect, head: String, lines: Vec<String>, replies: Vec<Reply>, more: Option<(f32, String)>, add: Option<Rect> }

impl ActivityPage {
    pub fn new(entry: EntryId, social: &SocialView, me: &str) -> Self {
        let mut page = ActivityPage {
            entry, me: me.to_owned(), title: String::new(), sid: 0, art: String::new(), poster: String::new(), items: Vec::new(), open: Vec::new(), unposted: None, at: None,
            state: State { sel: card(0), scroll: 0, opened: 0 }, unfold: plx_ui::Spring::default(), revision: None,
        };
        page.load(social);
        page
    }

    fn load(&mut self, social: &SocialView) -> bool {
        if self.revision == Some(social.revision) { return false }
        self.revision = Some(social.revision);
        self.title = social.shown_title.clone();
        self.art = social.shown_art.clone();
        self.poster = social.shown_poster.clone();
        self.unposted = social.unposted.clone();
        if let Some(title) = social.shown() {
            self.sid = title.sid.raw();
            // mine moves to the front: the highlight stays on the reaction it was on
            let on = |items: &[Activity], e: u32| slot(e).checked_sub(2).and_then(|n| items.get(entry_of(e)).map(|a| kinds(&a.reaction)[n as usize].0));
            let was = on(&self.items, self.state.sel);
            self.items = title.activity.clone();
            let i = entry_of(self.state.sel);
            if let Some(n) = was.and_then(|kind| kinds(&self.items.get(i)?.reaction).iter().position(|k| k.0 == kind)) { self.state.sel = card(i) + 2 + n as u32 }
            if self.at.as_ref() != Some(&social.shown_at) {
                self.at = Some(social.shown_at.clone());
                self.state.sel = card(opened_on(&self.items, &social.shown_at));
            }
        }
        self.state.sel = self.clamp(self.state.sel);
        true
    }

    fn can_add(&self, i: usize) -> bool { self.items.get(i).is_some_and(|a| !a.id.is_empty()) }

    fn clamp(&self, e: u32) -> u32 {
        let i = entry_of(e).min(self.items.len().saturating_sub(1));
        card(i) + if self.can_add(i) { slot(e) } else { 0 }
    }

    /// Every entry's place before scrolling; only the highlighted one has its button.
    fn lay(&self, sel: u32, measure: &dyn Measure) -> Vec<Entry> {
        let mut y = TOP;
        self.items.iter().enumerate().map(|(i, a)| {
            let top = y;
            let count = if a.comments.is_empty() && a.reactions == 0 { 0.0 } else { COUNT_W };
            let (head, said) = super::plx_lists::what(a);
            let room = CARD_W - TEXT_X - PAD_X - count;
            // a rating's first line is what was done and its stars; anything else is one run of text
            let (head, said) = if a.stars > 0.0 { (head, said) } else { (String::new(), [head, said].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" \u{b7} ")) };
            let text = if said.is_empty() { Vec::new() } else { lines(&said, room, BODY, if head.is_empty() { 3 } else { 2 }, measure) };
            let rows = text.len() + usize::from(!head.is_empty());
            let card = Rect::new(CARD_X, y, CARD_W, 2.0 * PAD_Y + FACE.max(NAME_H + BODY_H * rows as f32));
            y += card.h;
            let most = CARD_W - REPLY_X - REPLY_FACE - 18.0 - 2.0 * REPLY_PAD.0;
            let open = self.open.contains(&a.id);
            let replies = a.comments.iter().take(if open { usize::MAX } else { SHOWN }).map(|c| {
                let text = lines(&c.text, most, BODY, 4, measure);
                let head = self.head(&c.who, &c.date);
                let widest = text.iter().map(|l| measure.width_str(l, BODY, false)).fold(measure.width_str(&head, SMALL, false), f32::max).min(most);
                y += 15.0;
                let bubble = Rect::new(CARD_X + REPLY_X + REPLY_FACE + 18.0, y, widest + 2.0 * REPLY_PAD.0, 2.0 * REPLY_PAD.1 + SMALL_H + BODY_H * text.len() as f32);
                y += bubble.h;
                Reply { bubble, lines: text }
            }).collect();
            let more = (a.comments.len() > SHOWN).then(|| {
                let line = (y + 12.0, if open { words::fewer_comments().to_owned() } else { words::more_comments(a.comments.len() - SHOWN) });
                y += 12.0 + BODY_H;
                line
            });
            let add = (i == entry_of(sel) && self.can_add(i)).then(|| {
                let w = measure.width_str(words::add_comment(), BODY, true) + 100.0;
                let r = Rect::new(CARD_X + 129.0, y + 19.0, w, ADD_H);
                y += 19.0 + ADD_H;
                r
            });
            y += ENTRY_GAP;
            Entry { top, card, head, lines: text, replies, more, add }
        }).collect()
    }

    /// As little scrolling as keeps the highlight in sight.
    fn reveal(&mut self, measure: &dyn Measure) {
        let laid = self.lay(self.state.sel, measure);
        let Some(entry) = laid.get(entry_of(self.state.sel)) else { return };
        let r = match entry.add { Some(add) if is_add(self.state.sel) => in_row(add, slot(self.state.sel)), _ => entry.card };
        let mut scroll = self.state.scroll as f32;
        if r.y - MARGIN < scroll { scroll = (r.y - MARGIN).max(0.0) }
        else if r.y + r.h + MARGIN > 1080.0 + scroll { scroll = r.y + r.h + MARGIN - 1080.0 }
        if entry_of(self.state.sel) == 0 && !is_add(self.state.sel) { scroll = 0.0 }
        self.state.scroll = scroll as i32;
    }

    fn who(&self, name: &str) -> String { super::plx_lists::who(name, &self.me) }

    fn head(&self, who: &str, date: &str) -> String {
        let when = day(date);
        if when.is_empty() { self.who(who) } else { format!("{} \u{b7} {when}", self.who(who)) }
    }

    fn draw_all(&self, p: Painter, focus: Option<u32>, measure: &dyn Measure) {
        let ink = |a: f32| [12.0 / 255.0, 12.0 / 255.0, 14.0 / 255.0, a];
        let white = |a: f32| theme::with_a(theme::TINT_WHITE, a);
        p.rect(Rect::FULL, 0.0, ink(1.0), ink(1.0), 0.0);
        let image = |path: &str, w: i32, h: i32| if path.is_empty() { (0, 0.0, 0.0) } else { plx_ui::widgets::resolve_tex_wh_on(self.sid, path, w, h, 0) };
        let (tex, w, h) = image(&self.art, 1920, 1080);
        if tex != 0 && w > 0.0 { p.tex(tex, Rect::FULL.cover(w, h), 0.0, theme::TINT_WHITE) }
        p.grad4(Rect::FULL, [ink(0.94), ink(0.80), ink(0.80), ink(0.94)]);

        let text = |s: &str, x: f32, cy: f32, size: i32, bold: bool, color: [f32; 4], width: f32| {
            let (run, _) = measure.fit_line_measured(s, width, size, bold);
            p.text(run.as_ptr(), x, plx_gfx::text::text_vcenter_y(size, i32::from(bold), cy), size, color, 0, i32::from(bold));
        };
        text(&format!("\u{2039} {}", self.title), SIDE_X, 144.0, 28, false, white(0.7), 460.0);
        text(words::activity(), SIDE_X, 210.0, 80, true, theme::TINT_WHITE, 460.0);
        let (tex, w, h) = image(&self.poster, 380, 570);
        if tex != 0 {
            let r = Rect::new(SIDE_X, 290.0, 380.0, 570.0);
            p.tex_uv(tex, r.cover_uv(w, h, plx_ui::Crop::Centre), r, 24.0, theme::TINT_WHITE);
        }

        let p = p.translate(0.0, -(self.state.scroll as f32));
        let text = |s: &str, x: f32, cy: f32, size: i32, bold: bool, color: [f32; 4], width: f32| {
            let (run, _) = measure.fit_line_measured(s, width, size, bold);
            p.text(run.as_ptr(), x, plx_gfx::text::text_vcenter_y(size, i32::from(bold), cy), size, color, 0, i32::from(bold));
        };
        let rail = white(0.14);
        let accent = plx_ui::plx_look::themes::current().accent;
        let laid = self.lay(self.state.sel, measure);
        for (i, (entry, a)) in laid.iter().zip(&self.items).enumerate() {
            let next = laid.get(i + 1).map_or(1080.0 + self.state.scroll as f32, |n| n.top);
            p.rect(Rect::new(RAIL_X, entry.top, 3.0, next - entry.top), 0.0, rail, rail, 0.0);
            let dot = Rect::new(RAIL_X - 9.5, entry.top + 39.0, 22.0, 22.0);
            p.rrect(Rect::new(dot.x - 7.0, dot.y - 7.0, 36.0, 36.0), 18.0, 18.0, white(0.08));
            p.rrect(dot, 11.0, 11.0, accent);
            let when = day(&a.date);
            let w = measure.width_str(&when, 22, false);
            text(&when, RAIL_X - 30.0 - w, entry.top + 50.0, 22, false, white(0.7), w + 1.0);

            let r = entry.card;
            let on = focus == Some(card(i));
            p.rrect(r, 26.0, 26.0, if on { plx_ui::plx_look::FOCUS_FILL } else { white(0.09) });
            let main = if on { plx_ui::plx_look::FOCUS_INK } else { theme::TINT_WHITE };
            face(p, self.sid, &a.who, &a.avatar, Rect::new(r.x + PAD_X, r.cy() - FACE * 0.5, FACE, FACE), 26, measure);
            let rows = entry.lines.len() + usize::from(!entry.head.is_empty());
            let mut y = r.y + (r.h - NAME_H - BODY_H * rows as f32) * 0.5;
            text(&self.who(&a.who), r.x + TEXT_X, y + NAME_H * 0.5, NAME, true, main, r.w - TEXT_X - PAD_X);
            y += NAME_H;
            let watched = a.stars <= 0.0 && a.text.is_empty() && !a.spoiler;
            if !entry.head.is_empty() {
                let room = r.w - TEXT_X - PAD_X - COUNT_W - plx_ui::plx_look::rate::five_width(STAR);
                text(&entry.head, r.x + TEXT_X, y + BODY_H * 0.5, BODY, false, main, room);
                let w = measure.width_str(&entry.head, BODY, false).min(room);
                plx_ui::plx_look::rate::five(p, r.x + TEXT_X + w + 14.0, y + BODY_H * 0.5, STAR, a.stars, theme::with_a(main, 0.7));
                y += BODY_H;
            }
            for (n, line) in entry.lines.iter().enumerate() {
                let lead = if watched && n == 0 { 32.0 } else { 0.0 };
                if lead > 0.0 { plx_ui::icons::draw(p, Icon::Check, Rect::new(r.x + TEXT_X, y + 4.0, 24.0, 24.0), main) }
                text(line, r.x + TEXT_X + lead, y + BODY_H * 0.5, BODY, false, main, r.w - TEXT_X - PAD_X);
                y += BODY_H;
            }
            // how many comments, and before them who reacted how
            let mut right = r.x + r.w - PAD_X;
            let mut tell = |s: &str| {
                let w = measure.width_str(s, 22, false);
                right -= w;
                text(s, right, r.cy(), 22, false, theme::with_a(main, 0.8), w + 1.0);
                right -= 24.0;
            };
            if !a.comments.is_empty() { tell(&words::comment_count(a.comments.len())) }
            if a.reactions > 0 {
                tell(&format!("{} {}", faces(a).concat(), a.reactions));
            }

            for (reply, c) in entry.replies.iter().zip(&a.comments) {
                let b = reply.bubble;
                face(p, self.sid, &c.who, &c.avatar, Rect::new(CARD_X + REPLY_X, b.y, REPLY_FACE, REPLY_FACE), 21, measure);
                p.rrect(b, 20.0, 20.0, white(0.1));
                let (x, mut y) = (b.x + REPLY_PAD.0, b.y + REPLY_PAD.1);
                text(&self.head(&c.who, &c.date), x, y + SMALL_H * 0.5, SMALL, false, white(0.65), b.w - REPLY_PAD.0);
                y += SMALL_H;
                for line in &reply.lines {
                    text(line, x, y + BODY_H * 0.5, BODY, false, theme::TINT_WHITE, b.w - REPLY_PAD.0);
                    y += BODY_H;
                }
            }

            if let Some((top, line)) = &entry.more {
                text(line, CARD_X + REPLY_X, top + BODY_H * 0.5, BODY, true, white(0.8), CARD_W - REPLY_X);
            }

            if let Some(r) = entry.add {
                let first = in_row(r, 2);
                let open = self.unfold.pos.clamp(0.0, 1.0);
                // the first is drawn last: the others slide out from under it
                for (n, (kind, emoji)) in kinds(&a.reaction).iter().enumerate().rev() {
                    if n > 0 && open < 0.01 { continue }
                    let p = if n > 0 { p.alpha(open) } else { p };
                    let b = in_row(r, n as u32 + 2);
                    let b = Rect::new(first.x + (b.x - first.x) * open, b.y, b.w, b.h);
                    let text = |s: &str, x: f32, cy: f32, size: i32, bold: bool, color: [f32; 4], width: f32| {
                        let (run, _) = measure.fit_line_measured(s, width, size, bold);
                        p.text(run.as_ptr(), x, plx_gfx::text::text_vcenter_y(size, i32::from(bold), cy), size, color, 0, i32::from(bold));
                    };
                    let on = focus == Some(card(i) + n as u32 + 2);
                    // the one I left wears the theme's colour
                    if a.reaction == *kind { p.rrect(Rect::new(b.x - 4.0, b.y - 4.0, b.w + 8.0, b.h + 8.0), b.h * 0.5 + 4.0, b.h * 0.5 + 4.0, accent) }
                    if on { p.rrect(b, b.h * 0.5, b.h * 0.5, plx_ui::plx_look::FOCUS_FILL) } else { glass(p, b, false) }
                    let w = measure.width_str(emoji, BODY, false);
                    text(emoji, b.cx() - w * 0.5, b.cy(), BODY, false, if on { plx_ui::plx_look::FOCUS_INK } else { theme::TINT_WHITE }, w + 1.0);
                }
                let on = focus == Some(card(i) + 1);
                if on { p.rrect(r, r.h * 0.5, r.h * 0.5, plx_ui::plx_look::FOCUS_FILL) } else { glass(p, r, false) }
                let ink = if on { plx_ui::plx_look::FOCUS_INK } else { theme::TINT_WHITE };
                plx_ui::icons::draw(p, Icon::CommentAdd, Rect::new(r.x + 30.0, r.cy() - 14.0, 28.0, 28.0), ink);
                text(words::add_comment(), r.x + 70.0, r.cy(), BODY, true, ink, r.w - 90.0);
            }
        }

        if self.unposted.is_some() {
            let s = words::not_posted();
            let w = measure.width_str(s, 24, false);
            let r = Rect::new(1920.0 - SIDE_X - w - 60.0, 65.0 + self.state.scroll as f32, w + 60.0, 66.0);
            p.rrect(r, 33.0, 33.0, [34.0 / 255.0, 34.0 / 255.0, 44.0 / 255.0, 0.95]);
            text(s, r.x + 30.0, r.cy(), 24, false, theme::TINT_WHITE, w + 1.0);
        }
    }

    fn seat_fx(&self) -> Fx<InnerHost> {
        Fx::Deliver(MachineId::Instance(InstanceId(0)), Delivery::Screen(ScreenEvent::Enter(Enter::Fresh {
            focus: FocusTarget::Elem(FocusKey { entry: self.entry, elem: self.state.sel }),
        })))
    }
}

/// `23 Mar 2024`
fn day(date: &str) -> String {
    plx_appkit::plx_social::local_day(date).map(|[y, m, d]| plx_ui::plx_look::title::words::date(&format!("{y}-{m:02}-{d:02}"))).unwrap_or_default()
}

impl Machine<InnerHost> for ActivityPage {
    type Ev = ScreenEvent<InnerHost>;
    fn step(&mut self, ev: &Self::Ev, cx: &Cx<'_, InnerHost>, fx: &mut Effects<'_, InnerHost>) -> Handled {
        match ev {
            ScreenEvent::Mount => {
                self.reveal(cx.measure);
                fx.push(self.seat_fx());
                Handled::Yes
            }
            ScreenEvent::Tick(t) => {
                let open = f32::from(u8::from(slot(self.state.sel) > 1));
                self.unfold.step(open, 170.0, t.dt());
                self.unfold.land_if_still(open, t.dt());
                if self.load(&cx.views.inputs.watch_party.social) {
                    self.reveal(cx.measure);
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    fx.push(self.seat_fx());
                }
                Handled::Yes
            }
            ScreenEvent::FocusMoved { to, .. } => {
                let to = self.clamp(to.elem);
                if entry_of(to) != entry_of(self.state.sel) { self.unfold.jump(0.0) }
                self.state.sel = to;
                self.reveal(cx.measure);
                fx.invalidate(plx_machine::present::Provenance::Input);
                Handled::Yes
            }
            ScreenEvent::Activate(key) => {
                // the card opens and closes a long thread; only Add a comment writes
                if !is_add(*key) {
                    if let Some(a) = self.items.get(entry_of(*key)).filter(|a| a.comments.len() > SHOWN) {
                        match self.open.iter().position(|id| *id == a.id) {
                            Some(at) => { self.open.remove(at); }
                            None => self.open.push(a.id.clone()),
                        }
                        self.state.opened = self.state.opened.wrapping_add(1);
                        self.reveal(cx.measure);
                        fx.invalidate(plx_machine::present::Provenance::Input);
                    }
                } else if slot(*key) > 1 {
                    if let Some(a) = self.items.get(entry_of(*key)).filter(|a| !a.id.is_empty()) {
                        let kind = kinds(&a.reaction)[slot(*key) as usize - 2].0;
                        let kind = (a.reaction != kind).then_some(kind); // mine again takes it back
                        fx.push(Fx::App(AppFx::WatchParty(WatchPartyReq::Social(SocialReq::React { id: a.id.clone(), kind }))));
                    }
                } else if let Some(a) = self.items.get(entry_of(*key)).filter(|a| !a.id.is_empty()) {
                    if !self.open.contains(&a.id) { self.open.push(a.id.clone()) } // so the new one shows
                    let draft = self.unposted.as_ref().filter(|(at, _)| *at == a.id).map_or("", |(_, text)| text.as_str());
                    plx_ui::plx_look::ask::open_tagged(&a.id, words::add_comment(), words::friends_see(), words::add_comment(), draft);
                }
                Handled::Yes
            }
            _ => Handled::No,
        }
    }
}

impl Focusable<InnerHost> for ActivityPage {
    fn groups(&self, _cx: &Cx<'_, InnerHost>, out: &mut Vec<GroupSpec>) {
        out.push(GroupSpec {
            id: GroupId(0),
            kind: GroupKind::Column,
            seat: Seat::Nearest,
            reachable: AxisMask::BOTH,
            edge: [EdgeRule::Geometric; 4],
            extent: Rect::new(CARD_X, TOP, CARD_W, 1080.0 - TOP),
            len: self.items.len() * PER as usize,
            elem: ElemKind::Bare, // OK activates, as on a row
        });
    }
    fn group_of(&self, key: &u32, _cx: &Cx<'_, InnerHost>) -> Option<GroupId> { (entry_of(*key) < self.items.len()).then_some(GroupId(0)) }
    fn neighbour(&self, key: FocusKey<u32>, dir: Dir, _cx: &Cx<'_, InnerHost>) -> Step<u32> {
        let (i, add) = (entry_of(key.elem), is_add(key.elem));
        // card, its button, the next card
        let to = match dir {
            Dir::Down if !add && self.can_add(i) => Some(card(i) + 1),
            Dir::Down => (i + 1 < self.items.len()).then(|| card(i + 1)),
            Dir::Up if add => Some(card(i)),
            Dir::Left if slot(key.elem) > 1 => Some(key.elem - 1),
            Dir::Right if add && slot(key.elem) + 1 < PER => Some(key.elem + 1),
            Dir::Up => i.checked_sub(1).map(|p| card(p) + u32::from(self.can_add(p))),
            _ => None,
        };
        to.map_or(Step::Edge, |elem| Step::Move(FocusKey { entry: self.entry, elem }))
    }
    fn place(&self, key: &u32, cx: &Cx<'_, InnerHost>, _at: At) -> Option<Placed> {
        let i = entry_of(*key);
        let laid = self.lay(*key, cx.measure);
        let entry = laid.get(i)?;
        // folded away: nothing there to point at
        if slot(*key) > 2 && (entry_of(self.state.sel) != i || slot(self.state.sel) < 2) { return None }
        let mut rect = if is_add(*key) { in_row(entry.add?, slot(*key)) } else { entry.card };
        rect.y -= self.state.scroll as f32;
        Some(Placed { rect, rest_rect: rect, clip: Rect::FULL, index: Some(key.saturating_sub(1)) })
    }
    fn reconcile(&self, want: FocusKey<u32>, _cx: &Cx<'_, InnerHost>) -> FocusKey<u32> { FocusKey { entry: self.entry, elem: self.clamp(want.elem) } }
    fn seat(&self, _g: GroupId, _from: Placed, _cx: &Cx<'_, InnerHost>) -> FocusKey<u32> { FocusKey { entry: self.entry, elem: self.state.sel } }
}

impl Screen<InnerHost> for ActivityPage {
    fn name(&self) -> &'static str { word::WATCH_PARTY }
    fn state(&self) -> &dyn LogicalState { &self.state }
    fn crumb(&self, _cx: &Cx<'_, InnerHost>) -> Option<Cow<'_, str>> { Some(Cow::Borrowed(&self.title)) }
    fn prepare(&mut self, _b: &mut Budget, _cx: &Cx<'_, InnerHost>) {}
    fn draw(&mut self, f: &mut DrawFrame<'_, '_, InnerHost>) {
        let on = f.focus.current.filter(|k| k.entry == self.entry).map(|k| k.elem);
        self.draw_all(f.painter.alpha(f.page_alpha), on, f.cx.measure);
    }
    fn render(&self) -> RenderStrategy { RenderStrategy::Page }
    fn focus_source(&self) -> FocusSource { FocusSource::Engine }
    fn hit_source(&self) -> HitSource { HitSource::Engine }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_its_card_and_its_row() {
        assert_eq!((card(0), card(2), entry_of(17), entry_of(18), is_add(17), slot(18), slot(24)), (1, 17, 2, 2, false, 1, 7));
    }

    #[test]
    fn it_opens_on_the_entry_asked_for() {
        let of = |id: &str| Activity {
            who: "ana".into(), avatar: String::new(), did: plx_plex::plex::community::Did::Rated, episode: None, stars: 0.5, text: String::new(), spoiler: false, date: String::new(), id: id.into(),
            count: 0, comments: Vec::new(), reaction: String::new(), reactions: 2, reaction_types: vec!["LAUGH".into(), "LIKE".into()],
        };
        let all = [of(""), of("b"), of("c")];
        assert_eq!([opened_on(&all, "c"), opened_on(&all, ""), opened_on(&all, "gone")], [2, 0, 0]);
        assert_eq!(faces(&all[1]), ["👍", "😂"]);
    }

    #[test]
    fn mine_comes_first() {
        assert_eq!(kinds("LAUGH").iter().map(|k| k.0).collect::<Vec<_>>(), ["LAUGH", "LIKE", "LOVE", "APPLAUD", "QUESTION", "DISLIKE"]);
    }
}

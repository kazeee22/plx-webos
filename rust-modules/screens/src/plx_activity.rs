//! PlxTizen fork: a title's **Activity** (plx-tizen `src/ui/activity.ts`, `style.css` `.act`): what you and your Plex friends did, as a
//! timeline over the title's art, each comment under its activity. The highlighted one offers Add a comment.
use std::borrow::Cow;

use plx_appkit::plx_social::SocialView;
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

struct State { sel: u32, scroll: i32 }
impl LogicalState for State {
    fn write(&self, w: &mut Canon) { w.u32(self.sel).u32(self.scroll.unsigned_abs()); }
    fn probe(&self, out: &mut String) { out.push_str(&format!("plx-activity sel={}", self.sel)); }
}

/// Two elements to an entry: its card, then its Add a comment.
fn card(i: usize) -> u32 { 1 + 2 * i as u32 }
fn entry_of(e: u32) -> usize { (e.saturating_sub(1) / 2) as usize }
fn is_add(e: u32) -> bool { e % 2 == 0 }

pub struct ActivityPage {
    entry: EntryId,
    me: String,
    title: String,
    sid: u16,
    art: String,
    poster: String,
    items: Vec<Activity>,
    unposted: Option<(String, String)>,
    state: State,
    revision: Option<u32>,
}

struct Reply { bubble: Rect, lines: Vec<String> }
struct Entry { top: f32, card: Rect, lines: Vec<String>, replies: Vec<Reply>, add: Option<Rect> }

impl ActivityPage {
    pub fn new(entry: EntryId, social: &SocialView, me: &str) -> Self {
        let mut page = ActivityPage {
            entry, me: me.to_owned(), title: String::new(), sid: 0, art: String::new(), poster: String::new(), items: Vec::new(), unposted: None,
            state: State { sel: card(0), scroll: 0 }, revision: None,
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
            self.items = title.activity.clone();
        }
        self.state.sel = self.clamp(self.state.sel);
        true
    }

    fn can_add(&self, i: usize) -> bool { self.items.get(i).is_some_and(|a| !a.id.is_empty()) }

    fn clamp(&self, e: u32) -> u32 {
        let i = entry_of(e).min(self.items.len().saturating_sub(1));
        card(i) + u32::from(is_add(e) && self.can_add(i))
    }

    /// Every entry's place before scrolling; only the highlighted one has its button.
    fn lay(&self, sel: u32, measure: &dyn Measure) -> Vec<Entry> {
        let mut y = TOP;
        self.items.iter().enumerate().map(|(i, a)| {
            let top = y;
            let count = if a.comments.is_empty() { 0.0 } else { COUNT_W };
            let text = lines(&super::plx_lists::what(a), CARD_W - TEXT_X - PAD_X - count, BODY, 3, measure);
            let card = Rect::new(CARD_X, y, CARD_W, 2.0 * PAD_Y + FACE.max(NAME_H + BODY_H * text.len() as f32));
            y += card.h;
            let most = CARD_W - REPLY_X - REPLY_FACE - 18.0 - 2.0 * REPLY_PAD.0;
            let replies = a.comments.iter().map(|c| {
                let text = lines(&c.text, most, BODY, 4, measure);
                let head = self.head(&c.who, &c.date);
                let widest = text.iter().map(|l| measure.width_str(l, BODY, false)).fold(measure.width_str(&head, SMALL, false), f32::max).min(most);
                y += 15.0;
                let bubble = Rect::new(CARD_X + REPLY_X + REPLY_FACE + 18.0, y, widest + 2.0 * REPLY_PAD.0, 2.0 * REPLY_PAD.1 + SMALL_H + BODY_H * text.len() as f32);
                y += bubble.h;
                Reply { bubble, lines: text }
            }).collect();
            let add = (i == entry_of(sel) && self.can_add(i)).then(|| {
                let w = measure.width_str(words::add_comment(), BODY, true) + 100.0;
                let r = Rect::new(CARD_X + 129.0, y + 19.0, w, ADD_H);
                y += 19.0 + ADD_H;
                r
            });
            y += ENTRY_GAP;
            Entry { top, card, lines: text, replies, add }
        }).collect()
    }

    /// As little scrolling as keeps the highlight in sight.
    fn reveal(&mut self, measure: &dyn Measure) {
        let laid = self.lay(self.state.sel, measure);
        let Some(entry) = laid.get(entry_of(self.state.sel)) else { return };
        let r = if is_add(self.state.sel) { entry.add.unwrap_or(entry.card) } else { entry.card };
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
            let mut y = r.y + (r.h - NAME_H - BODY_H * entry.lines.len() as f32) * 0.5;
            text(&self.who(&a.who), r.x + TEXT_X, y + NAME_H * 0.5, NAME, true, main, r.w - TEXT_X - PAD_X);
            y += NAME_H;
            let watched = a.stars <= 0.0 && a.text.is_empty() && !a.spoiler;
            for (n, line) in entry.lines.iter().enumerate() {
                let lead = if watched && n == 0 { 32.0 } else { 0.0 };
                if lead > 0.0 { plx_ui::icons::draw(p, Icon::Check, Rect::new(r.x + TEXT_X, y + 4.0, 24.0, 24.0), main) }
                text(line, r.x + TEXT_X + lead, y + BODY_H * 0.5, BODY, false, main, r.w - TEXT_X - PAD_X);
                y += BODY_H;
            }
            if !a.comments.is_empty() {
                let count = words::comment_count(a.comments.len());
                let w = measure.width_str(&count, 22, false);
                text(&count, r.x + r.w - PAD_X - w, r.cy(), 22, false, theme::with_a(main, 0.8), w + 1.0);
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

            if let Some(r) = entry.add {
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
                fx.push(self.seat_fx());
                Handled::Yes
            }
            ScreenEvent::Tick(_) => {
                if self.load(&cx.views.inputs.watch_party.social) {
                    self.reveal(cx.measure);
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    fx.push(self.seat_fx());
                }
                Handled::Yes
            }
            ScreenEvent::FocusMoved { to, .. } => {
                self.state.sel = self.clamp(to.elem);
                self.reveal(cx.measure);
                fx.invalidate(plx_machine::present::Provenance::Input);
                Handled::Yes
            }
            ScreenEvent::Activate(key) => {
                if let Some(a) = self.items.get(entry_of(*key)).filter(|a| !a.id.is_empty()) {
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
            len: self.items.len() * 2,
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
            Dir::Up => i.checked_sub(1).map(|p| card(p) + u32::from(self.can_add(p))),
            _ => None,
        };
        to.map_or(Step::Edge, |elem| Step::Move(FocusKey { entry: self.entry, elem }))
    }
    fn place(&self, key: &u32, cx: &Cx<'_, InnerHost>, _at: At) -> Option<Placed> {
        let i = entry_of(*key);
        let laid = self.lay(*key, cx.measure);
        let entry = laid.get(i)?;
        let mut rect = if is_add(*key) { entry.add? } else { entry.card };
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
    fn an_entry_is_its_card_and_its_button() {
        assert_eq!((card(0), card(2), entry_of(5), entry_of(6), is_add(5), is_add(6)), (1, 5, 2, 2, false, true));
    }
}

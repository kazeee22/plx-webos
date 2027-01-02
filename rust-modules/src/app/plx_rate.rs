//! PlxTizen fork: the application's side of [`plx_ui::plx_look::rate`]: the keys while it is up, and what they ask of Plex.
use plx_appkit::{plx_social::SocialReq, watch_party::WatchPartyReq};
use plx_machine::machine::{Edge, Fx, InputKind, MachineId};
use plx_screens::registry::AppFx;
use plx_ui::plx_look::{ask, langs, rate};
use plx_plex::plex::session::PlxPrefs;
use plx_screens::registry::PreferenceCmd;

/// Before the pages get their keys. The keyboard's box, when it is over this one, comes first (`plx_ask`).
pub(super) fn inputs(app: &mut super::App) {
    if !rate::on() || ask::on() { return }
    let mut keys = Vec::new();
    app.inputs.retain(|e| match &e.kind {
        InputKind::Key { edge: Edge::Up, .. } => true,
        InputKind::Key { key, .. } => { keys.push(*key); false }
        InputKind::SystemKeyboard(_) => true,
        _ => false,
    });
    for key in keys {
        app.note_presentation_damage(plx_machine::present::Provenance::Input);
        match rate::key(key) {
            rate::Do::Type(text) => {
                ask::open_tagged("review", rate::words::your_review(), rate::words::friends_see(), rate::words::your_review(), &text);
                break;
            }
            rate::Do::Send(change) => app.pages.emit(MachineId::Nav, Fx::App(AppFx::WatchParty(WatchPartyReq::Social(SocialReq::Rate(change))))),
            rate::Do::Close | rate::Do::Nothing => {}
        }
    }
}

/// The language step, once for each profile, after a first run's library question: as in the Samsung app.
pub(super) fn ask_languages() {
    let session = plx_plex::plex::session::peek();
    let p = session.plx();
    if p.langs_asked { return }
    // from Automatic, which Back on a list then keeps
    write(|p, _| (p.langs_asked, p.audio_lang, p.sub_lang) = (true, Default::default(), Default::default()), 0);
    langs::open(PlxPrefs::LANGS.iter().map(|&code| (code, if code.len() < 2 || code == "off" { String::new() } else { plx_plex::plex::languages::label(code).to_string() })).collect());
}

fn write(change: fn(&mut PlxPrefs, u8), value: u8) {
    super::preferences::execute(PreferenceCmd::Plx { change, value, reply: std::sync::mpsc::channel().0 });
}

/// The keys while the language list is up.
pub(super) fn language_inputs(app: &mut super::App) {
    if !langs::on() { return }
    let mut keys = Vec::new();
    app.inputs.retain(|e| match &e.kind {
        InputKind::Key { edge: Edge::Up, .. } => true,
        InputKind::Key { key, .. } => { keys.push(*key); false }
        _ => false,
    });
    for key in keys {
        app.note_presentation_damage(plx_machine::present::Provenance::Input);
        let Some((list, i)) = langs::key(key) else { continue };
        match list {
            langs::AUDIO => write(|p, i| p.audio_lang[0] = lang(i), i),
            langs::AUDIO_THEN => write(|p, i| p.audio_lang[1] = lang(i), i),
            langs::SUB => write(|p, i| p.sub_lang[0] = lang(i), i),
            _ => write(|p, i| p.sub_lang[1] = lang(i), i),
        }
    }
}

fn lang(i: u8) -> String { PlxPrefs::LANGS.get(usize::from(i)).copied().unwrap_or_default().to_owned() }

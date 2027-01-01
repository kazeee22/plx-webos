//! PlxTizen fork: the application's side of [`plx_ui::plx_look::rate`]: the keys while it is up, and what they ask of Plex.
use plx_appkit::{plx_social::SocialReq, watch_party::WatchPartyReq};
use plx_machine::machine::{Edge, Fx, InputKind, MachineId};
use plx_screens::registry::AppFx;
use plx_ui::plx_look::{ask, rate};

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

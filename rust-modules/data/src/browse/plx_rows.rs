//! PlxTizen fork: the rows of our Movies / TV Shows tab (plx-tizen `src/plex/servers.ts`
//! `listSectionHubs`), published where upstream publishes the server's own hubs for the library.
//!
//! Continue Watching, Recently Released, Recently Added, the rows Plex picks, Recently Watched. Released,
//! Added and Watched are ordinary listings of the library, so each pages by its own key like any hub's.
use super::*;
use plx_plex::plex::MediaContainer;

/// Our rows instead of the server's hubs.
pub const OUR_ROWS: bool = true;

/// A TV library's Recently Added is read whole up to here, so a show's run of new episodes is grouped over
/// the whole stretch (`servers.ts` RECENT_WINDOW). The row ends at it.
const RECENT_WINDOW: usize = 100;

/// The rows Plex picks for a library (`/hubs/sections/<key>`) that ours adds, in our order (the Samsung app's
/// `pickedrows.ts`). An identifier goes on after these: "tv.rediscover.2", "movie.genre.1.628".
const PICKED_SHOW: [&str; 4] = ["tv.startwatching", "tv.rediscover", "tv.toprated", "tv.moreingenre"];
const PICKED_MOVIE: [&str; 3] = ["movie.topunwatched", "movie.curated", "movie.genre"];
/// Their titles are a random sample, so a second page can't be asked for: this many are read at once.
pub(super) const PICKED_SIZE: i64 = 40;
/// How long the tab waits for them, from when they were asked. Later, it opens without them.
pub(super) const PICKED_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

fn es() -> bool { plx_os::i18n::current().language() == plx_os::i18n::Language::Es }
fn released() -> &'static str { if es() { "Estrenos recientes" } else { "Recently Released" } }
fn watched() -> &'static str { if es() { "Visto recientemente" } else { "Recently Watched" } }

/// The rows of library `section`, a TV one when `show`; `read(key, start, size)` is one page of a listing.
/// `None` when any of them could not be read: the store asks for the list again. A row with nothing is left out.
pub(super) fn rows(sid: ServerId, section: i64, show: bool, tidy: fn(Vec<PmsMovie>) -> Vec<PmsMovie>,
    mut read: impl FnMut(&str, usize, usize) -> Option<MediaContainer>,
    picked: impl FnOnce() -> Option<MediaContainer>) -> Option<Parsed> {
    use plx_os::i18n::msg;
    // A TV library lists shows by default; `type=4` lists its episodes, so a new episode of an old show counts.
    let episodes = if show { "&type=4" } else { "" };
    let all = |terms: &str| format!("/library/sections/{section}/all?sort={terms}{episodes}");
    let page = HUB_FETCH_COUNT as usize;
    let mut shelves = Vec::new();
    for (id, title, key, size) in [
        // the id is what says "this is the deck" (`shelf_is_continue`)
        ("section.inprogress", msg::browse_home_continue_watching(), format!("/hubs/sections/{section}/continueWatching/items"), page),
        ("section.released", released(), all("originallyAvailableAt:desc"), page),
        ("section.added", msg::browse_library_hub_recently_added(), all("addedAt:desc"), if show { RECENT_WINDOW } else { page }),
        ("section.watched", watched(), all("lastViewedAt:desc&lastViewedAt%3E%3E=1"), page),
    ] {
        let mc = read(&key, 0, size)?;
        let sent = mc.metadata.len();
        let total = usize::try_from(mc.total_size).unwrap_or(0).max(sent);
        let (positions, items): (Vec<usize>, Vec<PmsMovie>) = mc.metadata.iter().enumerate()
            .filter_map(|(i, item)| crate::pms::shelf_card(item, sid).map(|card| (i, card))).unzip();
        let mut shelf = Shelf {
            is_continue: id == "section.inprogress", id: format!("{id}.{section}"), title: title.to_owned(), key,
            total, items, positions, end: sent, more: sent >= size && sent < total, ..Shelf::default()
        };
        if size == RECENT_WINDOW {
            // grouped tiles have no place in the listing: the row is its window, never paged
            shelf.items = tidy(std::mem::take(&mut shelf.items));
            shelf.positions = (0..shelf.items.len()).collect();
            shelf.end = shelf.items.len();
            shelf.total = shelf.end;
            shelf.more = false;
            shelf.key = String::new();
        }
        if !shelf.items.is_empty() { shelves.push(shelf); }
    }
    // ahead of Recently Watched; a failed or late read only leaves these out
    let at = shelves.len() - usize::from(shelves.last().is_some_and(|s| s.id.starts_with("section.watched")));
    let extra = picked().map_or_else(Vec::new, |mc| picked_rows(&mc, sid, show));
    shelves.splice(at..at, extra);
    Some(Parsed { shelves })
}

fn picked_rows(mc: &MediaContainer, sid: ServerId, show: bool) -> Vec<Shelf> {
    let wanted: &[&str] = if show { &PICKED_SHOW } else { &PICKED_MOVIE };
    wanted.iter().flat_map(|want| mc.hub.iter().filter(move |hub| {
        hub.hub_identifier.strip_prefix(want).is_some_and(|rest| rest.starts_with('.'))
    })).filter_map(|hub| {
        let (positions, items): (Vec<usize>, Vec<PmsMovie>) = hub.metadata.iter().enumerate()
            .filter_map(|(i, item)| crate::pms::shelf_card(item, sid).map(|card| (i, card))).unzip();
        (!items.is_empty()).then(|| Shelf {
            id: hub.hub_identifier.clone(), title: hub.title.clone(), total: items.len(), end: hub.metadata.len(),
            items, positions, ..Shelf::default()
        })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(kind: &str, n: usize, total: usize) -> MediaContainer {
        let items = (0..n).map(|i| format!(r#"{{"ratingKey":"{i}","type":"{kind}","title":"T{i}","thumb":"/t{i}"}}"#)).collect::<Vec<_>>().join(",");
        serde_json::from_str(&format!(r#"{{"totalSize":{total},"Metadata":[{items}]}}"#)).unwrap()
    }

    #[test]
    fn four_rows_in_our_order_with_the_empty_one_left_out() {
        let mut asked = Vec::new();
        let got = rows(ServerId::default(), 7, true, |items| items.into_iter().take(3).collect(), |key, _, size| {
            asked.push((key.to_owned(), size));
            Some(if key.contains("continueWatching") { page("episode", 0, 0) } else { page("episode", size, 500) })
        }, || None).unwrap().shelves;
        let shape: Vec<_> = got.iter().map(|s| (s.id.as_str(), s.items.len(), s.more, s.landscape)).collect();
        assert_eq!(shape, [("section.released.7", 12, true, false), ("section.added.7", 3, false, false), ("section.watched.7", 12, true, false)]);
        assert_eq!(asked[1], ("/library/sections/7/all?sort=originallyAvailableAt:desc&type=4".into(), 12));
        assert_eq!(asked[2].1, 100);
        assert_eq!(asked[3].0, "/library/sections/7/all?sort=lastViewedAt:desc&lastViewedAt%3E%3E=1&type=4");
    }

    #[test]
    fn a_row_that_cannot_be_read_fails_the_list() {
        assert!(rows(ServerId::default(), 7, false, |items| items, |key, _, size|
            (!key.contains("addedAt")).then(|| page("movie", size, 500)), || None).is_none());
    }

    #[test]
    fn picked_rows_go_in_our_order_before_recently_watched() {
        let hub = |id: &str, n: usize| {
            let items = (0..n).map(|i| format!(r#"{{"ratingKey":"{i}","type":"movie","title":"T{i}","thumb":"/t{i}"}}"#)).collect::<Vec<_>>().join(",");
            format!(r#"{{"hubIdentifier":"{id}","title":"{id}","Metadata":[{items}]}}"#)
        };
        let hubs = [hub("movie.genre.7.628", 2), hub("movie.by.actor.7", 2), hub("movie.topunwatched.7", 2), hub("movie.curated.7", 0)].join(",");
        let mc: MediaContainer = serde_json::from_str(&format!(r#"{{"Hub":[{hubs}]}}"#)).unwrap();
        let got = rows(ServerId::default(), 7, false, |items| items, |key, _, size|
            Some(page("movie", if key.contains("continueWatching") { 0 } else { size }, 500)), || Some(mc)).unwrap().shelves;
        let ids: Vec<_> = got.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["section.released.7", "section.added.7", "movie.topunwatched.7", "movie.genre.7.628", "section.watched.7"]);
    }
}

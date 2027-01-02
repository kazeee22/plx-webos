//! PlxTizen fork: plex.tv's social side, the API Plex Web uses (plx-tizen `src/plex/community.ts`): who watched, rated or reviewed a title,
//! and the signed-in profile's own history, ratings and reviews. Asked with the profile's plex.tv token; the one thing written is a comment.
use super::account::{discover_read_allowed, plex_tv, AccountClient, COMMUNITY};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did { Watched, Watchlisted, Rated, Reviewed, Commented }

/// What someone did with a title, newest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    /// Their Plex username.
    pub who: String,
    pub avatar: String,
    pub did: Did,
    /// Of a show: season, number, title.
    pub episode: Option<(i64, i64, String)>,
    /// Out of five, 0 for none.
    pub stars: f32,
    /// A review's or a comment's words; empty when they give the title away.
    pub text: String,
    pub spoiler: bool,
    /// ISO 8601, UTC.
    pub date: String,
    /// What a comment is posted under; empty: none can be.
    pub id: String,
    /// How many the feed counts, and what was read of them.
    pub count: i64,
    pub comments: Vec<Comment>,
    /// Mine (`LIKE`, `LOVE`…), empty for none; how many there are and of which kinds.
    pub reaction: String,
    pub reactions: u64,
    pub reaction_types: Vec<String>,
}

/// What someone wrote under an activity.
#[derive(Clone, Debug, PartialEq)]
pub struct Comment {
    pub who: String,
    pub avatar: String,
    pub text: String,
    /// ISO 8601, UTC; empty for one just posted.
    pub date: String,
}

/// A title of the profile's own page: an episode stands as its show.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Entry {
    /// `plex://movie/<hex>`.
    pub guid: String,
    pub show: bool,
    pub title: String,
    pub episode: Option<(i64, i64, String)>,
    pub year: i64,
    pub poster: String,
    /// Wide.
    pub art: String,
    pub date: String,
    pub stars: f32,
    pub text: String,
    pub spoiler: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Profile {
    pub uuid: String,
    /// The Plex Pass plan (`lifetime`…), while there is one.
    pub plan: Option<String>,
    /// Seconds since 1970; 0 when unknown.
    pub joined: i64,
}

const FEED: &str = "query GetActivityFeed($first: PaginationInt!, $types: [ActivityType!]!, $metadataID: ID, $includeDescendants: Boolean) { \
activityFeed(first: $first, types: $types, metadataID: $metadataID, includeDescendants: $includeDescendants) { nodes { __typename id commentCount reaction reactionsCount reactionsTypes date \
userV2 { username avatar } metadataItem { type title index parent { index } } \
... on ActivityReview { reviewRating: rating reviewText: message reviewSpoilers: hasSpoilers } \
... on ActivityWatchReview { watchReviewRating: rating watchReviewText: message watchReviewSpoilers: hasSpoilers } \
... on ActivityRating { ratingValue: rating } ... on ActivityWatchRating { watchRatingValue: rating } \
... on ActivityPost { postText: message } ... on ActivityMetadataMessage { messageText: message } } } }";
const COMMENTS: &str = "query getActivityComments($id: ID!, $first: PaginationInt) { \
activityCommentsV2(first: $first, id: $id) { nodes { date message user { username avatar } } } }";
const ADD_COMMENT: &str = "mutation createComment($input: CreateCommentInput!) { createComment(input: $input) { __typename } }";
const REACT: &str = "mutation reactToActivity($input: ReactToActivityInput!) { reactToActivity(input: $input) { reaction reactionsCount reactionsTypes } }";
const MY_REVIEW: &str = "query MyReview($metadataID: ID!) { metadataReviewV2(metadata: {id: $metadataID}, ignoreFutureMetadata: true) { \
... on ActivityRating { id a: rating } ... on ActivityWatchRating { id b: rating } \
... on ActivityReview { id c: rating cm: message cs: hasSpoilers } ... on ActivityWatchReview { id d: rating dm: message ds: hasSpoilers } } }";
const CREATE_REVIEW: &str = "mutation createReview($input: CreateReviewInput!) { createReview(input: $input) { __typename } }";
const UPDATE_REVIEW: &str = "mutation updateReview($id: ID!, $input: UpdateReviewInput!) { updateReview(id: $id, input: $input) { __typename } }";
const REMOVE_ACTIVITY: &str = "mutation removeActivity($input: RemoveActivityInput!) { removeActivity(input: $input) }";
const FEED_TYPES: [&str; 8] = ["WATCH_HISTORY", "RATING", "WATCHLIST", "REVIEW", "WATCH_REVIEW", "WATCH_RATING", "POST", "METADATA_MESSAGE"];
const META: &str = "type title index year guid parent { index } grandparent { title guid images { coverPoster coverArt background art } } \
images { coverPoster coverArt background art }";
/// A page of the watch history.
const HISTORY_PAGE: i64 = 20;

impl AccountClient {
    /// The answer's `data`. `None`: Plex didn't answer, or refused (the log says how).
    fn community(&self, query: &str, variables: Value) -> Option<Value> {
        let url = format!("{COMMUNITY}/api");
        if !discover_read_allowed(&url) { return None }
        let mut headers = self.headers_for(&url)?;
        headers.push("Content-Type: application/json".to_owned());
        let body = json!({ "query": query, "variables": variables }).to_string();
        let answer = plx_net::net::request_evidence(&url, &headers, "POST", Some(body.as_bytes()), plx_net::net::API, false, Some(1 << 21), None).ok()?;
        let read: Value = serde_json::from_slice(&answer.body).unwrap_or_default();
        if answer.status != 200 || read.get("errors").is_some() {
            let why: String = read["errors"][0]["message"].as_str().unwrap_or_default().chars().take(120).collect();
            plx_base::eventlog::log(&format!("community: HTTP {} {why}", answer.status));
        }
        read.get("data").filter(|d| !d.is_null()).cloned()
    }

    /// What this profile and its Plex friends did with a catalogue title, its episodes included. `hex`: the end of its `plex://` guid.
    pub fn title_activity(&self, hex: &str) -> Option<Vec<Activity>> {
        let data = self.community(FEED, json!({ "first": 50, "types": FEED_TYPES, "metadataID": hex, "includeDescendants": true }))?;
        let mut read: Vec<Activity> = data["activityFeed"]["nodes"].as_array()?.iter().filter_map(activity).collect();
        // asked for only where the feed counts some; a refusal leaves that activity without them
        for a in read.iter_mut().filter(|a| a.count > 0 && !a.id.is_empty()) {
            a.comments = self.community(COMMENTS, json!({ "id": a.id, "first": 20 })).map_or_else(Vec::new, |d| comments(&d["activityCommentsV2"]["nodes"]));
        }
        Some(read)
    }

    /// Post a comment under an activity; the friends see it. Whether Plex took it.
    pub fn add_comment(&self, activity: &str, text: &str) -> bool {
        self.community(ADD_COMMENT, json!({ "input": { "activity": activity, "message": text } })).is_some_and(|d| !d["createComment"].is_null())
    }

    /// Leave `kind` on an activity, or take mine back with `None`. The activity's reactions as they now are: mine, how many, which.
    pub fn react(&self, activity: &str, kind: Option<&str>) -> Option<(String, u64, Vec<String>)> {
        let d = self.community(REACT, json!({ "input": { "activity": activity, "type": kind } }))?;
        let n = &d["reactToActivity"];
        (!n.is_null()).then(|| (text(n, "reaction"), reaction_count(n), reaction_types(n)))
    }

    /// This profile's own review or rating of a title: its id, stars (0..10), words and spoiler mark.
    pub fn my_review(&self, hex: &str) -> Option<(String, u8, String, bool)> {
        let data = self.community(MY_REVIEW, json!({ "metadataID": hex }))?;
        let r = &data["metadataReviewV2"];
        let rating = ["a", "b", "c", "d"].iter().find_map(|k| r[*k].as_f64()).unwrap_or(0.0);
        let message = [text(r, "cm"), text(r, "dm")].into_iter().find(|m| !m.is_empty()).unwrap_or_default();
        Some((text(r, "id"), rating.round().clamp(0.0, 10.0) as u8, message, r["cs"] == true || r["ds"] == true)).filter(|r| !r.0.is_empty())
    }

    /// `id`: the review or rating already there; without it a new one. Friends see it.
    pub fn save_review(&self, hex: &str, id: Option<&str>, rating: u8, message: &str, spoiler: bool) -> bool {
        let input = json!({ "metadata": hex, "hasSpoilers": spoiler, "message": message, "rating": (rating > 0).then_some(rating) });
        match id {
            Some(id) => self.community(UPDATE_REVIEW, json!({ "id": id, "input": input })).is_some_and(|d| !d["updateReview"].is_null()),
            None => self.community(CREATE_REVIEW, json!({ "input": input })).is_some_and(|d| !d["createReview"].is_null()),
        }
    }

    pub fn delete_review(&self, id: &str) -> bool {
        self.community(REMOVE_ACTIVITY, json!({ "input": { "id": id } })).is_some_and(|d| !d["removeActivity"].is_null())
    }

    /// The app's last lines into a server's own log (`POST /log`, as the Samsung app's `sendLogs`). Only its owner may
    /// write there, so the token is this account's for that server, not the profile's. Whether every part landed.
    pub fn send_log(&self, base: &str, machine_id: &str, lines: &[&str]) -> bool {
        let Ok(all) = self.resources() else { return false };
        let Some(token) = all.into_iter().find(|r| r.client_identifier == machine_id).map(|r| r.access_token) else { return false };
        let headers = [format!("X-Plex-Token: {token}"), "Content-Type: text/plain".to_owned()];
        lines.chunks(50).all(|part| {
            let body = part.iter().map(|l| format!("level=2&source=PlxTizen&message={}", form_encoded(l))).collect::<Vec<_>>().join("\n");
            plx_net::net::request_evidence(&format!("{base}/log"), &headers, "POST", Some(body.as_bytes()), plx_net::net::API, false, Some(1 << 16), None)
                .is_ok_and(|answer| (200..300).contains(&answer.status))
        })
    }

    pub fn profile(&self) -> Option<Profile> {
        let url = format!("{}/api/v2/user", plex_tv());
        let user: Value = self.get_evidence(&url).ok()?;
        let plan = user["subscription"]["active"].as_bool().unwrap_or(false).then(|| text(&user["subscription"], "plan"));
        Some(Profile { uuid: text(&user, "uuid"), plan, joined: user["joinedAt"].as_i64().unwrap_or(0) }).filter(|p| !p.uuid.is_empty())
    }

    /// A page of what `id` watched, and where the next one starts (`None`: no more).
    pub fn watch_history(&self, id: &str, after: Option<&str>) -> Option<(Vec<Entry>, Option<String>)> {
        let query = format!("query MyHistory($id: ID!, $first: PaginationInt!, $after: String) {{ user(id: $id) {{ watchHistory(first: $first, after: $after) \
{{ nodes {{ date metadataItem {{ {META} }} }} pageInfo {{ hasNextPage endCursor }} }} }} }}");
        let data = self.community(&query, json!({ "id": id, "first": HISTORY_PAGE, "after": after }))?;
        let history = &data["user"]["watchHistory"];
        let next = history["pageInfo"]["hasNextPage"].as_bool().unwrap_or(false).then(|| text(&history["pageInfo"], "endCursor")).filter(|c| !c.is_empty());
        Some((entries(&history["nodes"]), next))
    }

    pub fn ratings(&self, id: &str) -> Option<Vec<Entry>> {
        let query = format!("query MyRatings($id: ID!, $first: PaginationInt!) {{ user(id: $id) {{ ratingsV2(first: $first) {{ nodes {{ ... on ActivityRating \
{{ date rating metadataItem {{ {META} }} }} }} }} }} }}");
        let data = self.community(&query, json!({ "id": id, "first": 30 }))?;
        Some(entries(&data["user"]["ratingsV2"]["nodes"]).into_iter().filter(|e| e.stars > 0.0).collect())
    }

    /// Only those with words: the same list holds ratings given while watching.
    pub fn reviews(&self, id: &str) -> Option<Vec<Entry>> {
        let node = format!("date rating message hasSpoilers metadataItem {{ {META} }}");
        let query = format!("query MyReviews($id: ID!, $first: PaginationInt!) {{ user(id: $id) {{ reviews(first: $first) {{ nodes {{ ... on ActivityReview \
{{ {node} }} ... on ActivityWatchReview {{ {node} }} }} }} }} }}");
        let data = self.community(&query, json!({ "id": id, "first": 20 }))?;
        Some(entries(&data["user"]["reviews"]["nodes"]).into_iter().filter(|e| !e.text.is_empty() || e.spoiler).collect())
    }
}

fn form_encoded(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

fn text(v: &Value, key: &str) -> String { v.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_owned() }

/// Plex keeps 0–10 (five stars are 10).
fn stars(rating: f64) -> f32 { (rating / 2.0) as f32 }

fn episode(item: &Value) -> Option<(i64, i64, String)> {
    text(item, "type").eq_ignore_ascii_case("episode").then(|| (item["parent"]["index"].as_i64().unwrap_or(0), item["index"].as_i64().unwrap_or(0), text(item, "title")))
}

fn activity(node: &Value) -> Option<Activity> {
    let kind = text(node, "__typename");
    let did = if kind.contains("Watchlist") { Did::Watchlisted } else if kind.contains("Review") { Did::Reviewed } else if kind.contains("Rating") { Did::Rated }
        else if ["Message", "Post", "Comment"].iter().any(|w| kind.contains(w)) { Did::Commented } else { Did::Watched };
    let first = |keys: &[&str]| keys.iter().map(|k| text(node, k)).find(|t| !t.is_empty()).unwrap_or_default();
    let rating = ["reviewRating", "watchReviewRating", "ratingValue", "watchRatingValue"].iter().find_map(|k| node[*k].as_f64().filter(|r| *r > 0.0)).unwrap_or(0.0);
    let words = first(&["reviewText", "watchReviewText", "postText", "messageText"]);
    let spoiler = !words.is_empty() && (node["reviewSpoilers"] == true || node["watchReviewSpoilers"] == true);
    Some(Activity {
        who: Some(text(&node["userV2"], "username")).filter(|n| !n.is_empty())?, avatar: text(&node["userV2"], "avatar"), did,
        episode: episode(&node["metadataItem"]), stars: stars(rating), text: words, spoiler, date: text(node, "date"),
        id: text(node, "id"), count: node["commentCount"].as_i64().unwrap_or(0), comments: Vec::new(),
        reaction: text(node, "reaction"), reactions: reaction_count(node), reaction_types: reaction_types(node),
    })
}

/// A number or its text, as the API gives it.
fn reaction_count(node: &Value) -> u64 { let n = &node["reactionsCount"]; n.as_u64().or_else(|| n.as_str().and_then(|t| t.parse().ok())).unwrap_or(0) }
fn reaction_types(node: &Value) -> Vec<String> { node["reactionsTypes"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(str::to_owned)).collect() }

fn comments(nodes: &Value) -> Vec<Comment> {
    nodes.as_array().into_iter().flatten().map(|n| Comment { who: text(&n["user"], "username"), avatar: text(&n["user"], "avatar"), text: text(n, "message"), date: text(n, "date") })
        .filter(|c| !c.text.is_empty()).collect()
}

fn entries(nodes: &Value) -> Vec<Entry> {
    nodes.as_array().into_iter().flatten().filter_map(|node| {
        let item = &node["metadataItem"];
        let episode = episode(item);
        let title = if episode.is_some() { &item["grandparent"] } else { item };
        let guid = text(title, "guid");
        let show = guid.starts_with("plex://show/");
        if !show && !guid.starts_with("plex://movie/") { return None } // a season, a clip
        let images = &title["images"];
        let wide = ["background", "art", "coverArt"].iter().map(|k| text(images, k)).find(|u| !u.is_empty()).unwrap_or_default();
        let words = text(node, "message");
        let spoiler = !words.is_empty() && node["hasSpoilers"] == true;
        Some(Entry {
            guid, show, title: text(title, "title"), year: item["year"].as_i64().unwrap_or(0), poster: text(images, "coverPoster"), art: wide, episode,
            date: text(node, "date"), stars: stars(node["rating"].as_f64().unwrap_or(0.0)), text: if spoiler { String::new() } else { words }, spoiler,
        })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feed_says_who_did_what() {
        let feed = json!([
            { "__typename": "ActivityReview", "date": "2026-09-26T01:02:03Z", "userV2": { "username": "ana", "avatar": "https://p/a" }, "metadataItem": { "type": "MOVIE", "title": "Heat" }, "reviewRating": 9, "reviewText": " Great ", "reviewSpoilers": false },
            { "__typename": "ActivityWatchReview", "date": "d", "userV2": { "username": "leo" }, "metadataItem": {}, "watchReviewText": "He dies", "watchReviewSpoilers": true },
            { "__typename": "ActivityWatchHistory", "date": "d", "userV2": { "username": "ana" }, "metadataItem": { "type": "EPISODE", "title": "Pilot", "index": 1, "parent": { "index": 2 } } },
            { "__typename": "ActivityWatchlist", "date": "d", "userV2": {} }]);
        let got: Vec<_> = feed.as_array().unwrap().iter().filter_map(activity).collect();
        assert_eq!(got.len(), 3, "nobody's is left out");
        assert_eq!((got[0].who.as_str(), got[0].did, got[0].stars, got[0].text.as_str()), ("ana", Did::Reviewed, 4.5, "Great"));
        assert_eq!((got[1].text.as_str(), got[1].spoiler), ("He dies", true), "a spoiler is kept, and drawn only when asked for");
        assert_eq!((got[2].did, got[2].episode.clone()), (Did::Watched, Some((2, 1, "Pilot".into()))));
    }

    #[test]
    fn comments_are_who_and_what_with_the_empty_ones_left_out() {
        let got = comments(&json!([{ "date": "d", "message": " Nice ", "user": { "username": "ana" } }, { "message": "  ", "user": {} }]));
        assert_eq!(got, [Comment { who: "ana".into(), avatar: String::new(), text: "Nice".into(), date: "d".into() }]);
        assert!(comments(&Value::Null).is_empty());
    }

    #[test]
    fn an_episode_stands_as_its_show() {
        let nodes = json!([
            { "date": "2026-12-24T01:00:00Z", "metadataItem": { "type": "EPISODE", "title": "Pilot", "index": 1, "parent": { "index": 2 }, "guid": "plex://episode/9",
                "grandparent": { "title": "Lost", "guid": "plex://show/5d9c0850aa", "images": { "coverPoster": "https://p/s", "art": "https://p/wide" } } } },
            { "date": "d", "rating": 4, "message": "Nice", "metadataItem": { "type": "MOVIE", "title": "Heat", "year": 1995, "guid": "plex://movie/5d7768", "images": null } },
            { "date": "d", "metadataItem": { "type": "SEASON", "title": "Season 1", "guid": "plex://season/1" } }]);
        let got = entries(&nodes);
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].title.as_str(), got[0].show, got[0].art.as_str(), got[0].episode.as_ref().map(|e| (e.0, e.1))), ("Lost", true, "https://p/wide", Some((2, 1))));
        assert_eq!((got[1].guid.as_str(), got[1].stars, got[1].text.as_str(), got[1].year), ("plex://movie/5d7768", 2.0, "Nice", 1995));
        assert_eq!(stars(1.0), 0.5, "half a star is a half");
    }
}

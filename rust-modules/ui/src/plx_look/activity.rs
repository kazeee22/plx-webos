//! PlxTizen fork: words of friends' activity, a film's editions and the profile's page (plx-tizen `src/i18n-es.ts`).
use super::library::words::pick;

pub(super) fn put(en: &'static str, es: &'static str, with: &[(&str, &str)]) -> String {
    with.iter().fold(pick(en, es).to_owned(), |text, (name, value)| text.replace(name, value))
}

pub fn you() -> &'static str { pick("You", "Tú") }
pub fn activity() -> &'static str { pick("Activity", "Actividad") }
/// "Activity by You, Ana and 2 more".
pub fn by(names: &[&str]) -> String {
    // "you" is a name only where it comes first
    let small = you().to_lowercase();
    let names: Vec<&str> = names.iter().enumerate().map(|(i, name)| if i > 0 && *name == you() { small.as_str() } else { name }).collect();
    match names.as_slice() {
        [] => String::new(),
        [a] => put("Activity by {a}", "Actividad de {a}", &[("{a}", a)]),
        [a, b] => put("Activity by {a} and {b}", "Actividad de {a} y {b}", &[("{a}", a), ("{b}", b)]),
        [a, b, rest @ ..] => put("Activity by {a}, {b} and {n} more", "Actividad de {a}, {b} y {n} más", &[("{n}", &rest.len().to_string()), ("{a}", a), ("{b}", b)]),
    }
}
pub fn comment_count(n: usize) -> String {
    if n == 1 { pick("1 comment", "1 comentario").to_owned() } else { put("{n} comments", "{n} comentarios", &[("{n}", &n.to_string())]) }
}
pub fn no_comments() -> &'static str { pick("No comments yet", "Sin comentarios") }
pub fn open_activity() -> &'static str { pick("Open activity", "Ver actividad") }
pub fn activity_copy(title: &str) -> String {
    put("What you and your Plex friends did with {title}.", "Lo que tú y tus amigos de Plex hicieron con {title}.", &[("{title}", title)])
}
pub fn watched() -> &'static str { pick("Watched", "Vio") }
pub fn watchlisted() -> &'static str { pick("Added to Watchlist", "Añadió a su lista") }
pub fn rated() -> &'static str { pick("Rated it", "Calificó") }
pub fn reviewed() -> &'static str { pick("Reviewed", "Reseñó") }
pub fn more_comments(n: usize) -> String {
    if n == 1 { pick("View 1 more comment", "Ver 1 comentario más").to_owned() } else { put("View {n} more comments", "Ver {n} comentarios más", &[("{n}", &n.to_string())]) }
}
pub fn not_reacted() -> &'static str { pick("The reaction couldn’t be sent. Try again.", "No se pudo enviar la reacción. Inténtalo de nuevo.") }
pub fn ratings_reviews() -> &'static str { pick("Ratings & Reviews", "Calificaciones y reseñas") }
pub fn spoiler_hidden() -> &'static str { pick("Contains spoilers · OK to show", "Contiene spoilers · OK para mostrar") }
pub fn fewer_comments() -> &'static str { pick("Show fewer comments", "Ver menos comentarios") }
pub fn add_comment() -> &'static str { pick("Add a comment", "Añadir un comentario") }
pub fn press_to_comment() -> &'static str { pick("Press OK to add a comment.", "Pulsa OK para añadir un comentario.") }
pub fn friends_see() -> &'static str { pick("Your Plex friends see what you write here.", "Tus amigos de Plex ven lo que escribes aquí.") }
pub fn not_posted() -> &'static str { pick("The comment couldn’t be posted. Press OK to try again.", "No se pudo publicar el comentario. Pulsa OK para reintentarlo.") }
pub fn commented() -> &'static str { pick("Commented", "Comentó") }
pub fn spoilers() -> &'static str { pick("Contains spoilers", "Contiene spoilers") }

pub fn edition() -> &'static str { pick("Edition", "Edición") }
pub fn edition_c() -> &'static std::ffi::CStr {
    if plx_os::i18n::current().language() == plx_os::i18n::Language::Es { c"Edición" } else { c"Edition" }
}
pub fn standard() -> &'static str { pick("Standard", "Estándar") }
pub fn editions(n: usize) -> String { put("{n} editions", "{n} ediciones", &[("{n}", &n.to_string())]) }
pub fn editions_copy(n: usize) -> String {
    put("{n} editions of this movie. Pick one to open it.", "{n} ediciones de esta película. Elige cuál abrir.", &[("{n}", &n.to_string())])
}

pub fn profile() -> &'static str { pick("Your profile", "Tu perfil") }
pub fn history() -> &'static str { pick("Watch history", "Historial de reproducción") }
pub fn rated_row() -> &'static str { pick("Ratings and reviews", "Calificaciones y reseñas") }
pub fn watchlist() -> &'static str { pick("Watchlist", "Mi lista") }
pub fn today() -> &'static str { pick("Today", "Hoy") }
pub fn yesterday() -> &'static str { pick("Yesterday", "Ayer") }
pub fn since(date: &str) -> String { put("Member since {date}", "Miembro desde {date}", &[("{date}", date)]) }
pub fn reviews(n: usize) -> String { put("{n} reviews", "{n} reseñas", &[("{n}", &n.to_string())]) }
pub fn friends(n: usize) -> String { put("{n} friends", "{n} amigos", &[("{n}", &n.to_string())]) }
pub fn failed() -> &'static str { pick("Couldn't load your profile", "No se pudo cargar tu perfil") }
pub fn nothing_yet() -> &'static str { pick("Nothing watched yet.", "Todavía no hay nada visto.") }
pub fn pass(plan: &str) -> String {
    let plan = match plan { "lifetime" => pick("Lifetime", "De por vida"), "yearly" => pick("Yearly", "Anual"), "monthly" => pick("Monthly", "Mensual"), _ => "" };
    if plan.is_empty() { "Plex Pass".to_owned() } else { format!("Plex Pass · {plan}") }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_line_names_two_and_counts_the_rest() {
        assert_eq!([super::by(&["You"]), super::by(&["You", "Ana"]), super::by(&["You", "Ana", "Leo", "Zoe"])],
            ["Activity by You", "Activity by You and Ana", "Activity by You, Ana and 2 more"]);
        assert_eq!(super::by(&["Ana", "You"]), "Activity by Ana and you");
    }
}

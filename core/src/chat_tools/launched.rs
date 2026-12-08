//! A request launched from the chat, until its session appears. Mirador opens the editor with
//! the request pre-filled; the user sends it there and a new session starts. Until the core
//! links a launch to its session (as it does for Linear), the launched one is the first
//! conversation that was not there at launch, active since then, in the launch's workspace (or
//! folder, for « Sans workspace ») or titled after its request. Past 30 minutes, the request is
//! taken as left unsent.

/// After this long without its session, the launched request is let go.
pub const EXPIRY_MS: i64 = 30 * 60_000;
/// The session's first line may be written a little before the chat noted the launch.
const CLOCK_SLACK_MS: i64 = 5_000;
/// A conversation's title is its first prompt, shortened: its first characters tell it.
const TITLE_PREFIX_CHARS: usize = 24;

/// What the chat noted when it launched the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch<'a> {
    /// The request as it went to the editor.
    pub text: &'a str,
    /// The workspace it went to; `None` for « Sans workspace ».
    pub workspace_id: Option<i64>,
    /// The folder of « Sans workspace » (`~/…`, as the lists write it).
    pub folder: Option<&'a str>,
    /// Milliseconds.
    pub at: i64,
    /// The conversations listed at launch: the request's session is none of them.
    pub known: &'a [String],
}

/// A conversation of the chat's list, as far as finding the launched one needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate<'a> {
    pub session_id: &'a str,
    pub workspace_id: Option<i64>,
    /// `~/…`, as the lists write it.
    pub folder: &'a str,
    pub title: &'a str,
    pub last_activity_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Not there yet: the chat keeps showing the request.
    Waiting,
    /// Its session: the chat moves to it.
    Found(String),
    /// Too long ago: the request is left to the editor.
    Expired,
}

/// Where the launched request stands among `candidates` (the chat's list, in its order).
pub fn follow<'a>(
    launch: &Launch<'_>,
    candidates: impl IntoIterator<Item = Candidate<'a>>,
    now: i64,
) -> Outcome {
    if now - launch.at > EXPIRY_MS {
        return Outcome::Expired;
    }
    let prefix = title_prefix(launch.text);
    candidates
        .into_iter()
        .find(|c| {
            !launch.known.iter().any(|known| known == c.session_id)
                && c.last_activity_at >= launch.at - CLOCK_SLACK_MS
                && ((launch.workspace_id.is_some() && c.workspace_id == launch.workspace_id)
                    || launch.folder.is_some_and(|folder| c.folder == folder)
                    || (!prefix.is_empty() && c.title.to_lowercase().starts_with(&prefix)))
        })
        .map_or(Outcome::Waiting, |c| {
            Outcome::Found(c.session_id.to_string())
        })
}

/// The first characters of the request's first line, lowercased: how its title starts.
fn title_prefix(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    line.chars()
        .take(TITLE_PREFIX_CHARS)
        .collect::<String>()
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: i64 = 1_000_000;

    fn candidate<'a>(
        id: &'a str,
        workspace: Option<i64>,
        title: &'a str,
        at: i64,
    ) -> Candidate<'a> {
        Candidate {
            session_id: id,
            workspace_id: workspace,
            folder: "~/w",
            title,
            last_activity_at: at,
        }
    }

    #[test]
    fn finds_the_new_session_of_the_workspace() {
        let known = vec!["old".to_string()];
        let launch = Launch {
            text: "Corrige le bug du panier",
            workspace_id: Some(3),
            folder: None,
            at: AT,
            known: &known,
        };
        let list = [
            candidate("old", Some(3), "Autre chose", AT + 10),
            candidate("elsewhere", Some(4), "Sans rapport", AT + 10),
            candidate("new", Some(3), "Autre titre", AT + 20),
        ];
        assert_eq!(
            follow(&launch, list, AT + 60_000),
            Outcome::Found("new".into())
        );
    }

    #[test]
    fn finds_it_by_its_title_outside_the_workspace() {
        let launch = Launch {
            text: "\n  Corrige le bug du panier quand il est vide\n@src/cart.ts",
            workspace_id: Some(3),
            folder: None,
            at: AT,
            known: &[],
        };
        let list = [candidate(
            "s1",
            None,
            "corrige le bug du panier quand il est vide",
            AT - 1_000,
        )];
        assert_eq!(follow(&launch, list, AT + 1), Outcome::Found("s1".into()));
    }

    #[test]
    fn ignores_what_was_there_or_quiet_since() {
        let known = vec!["s1".to_string()];
        let launch = Launch {
            text: "Corrige le bug",
            workspace_id: Some(3),
            folder: None,
            at: AT,
            known: &known,
        };
        let list = [
            candidate("s1", Some(3), "Corrige le bug", AT + 10),
            candidate("s2", Some(3), "Corrige le bug", AT - 60_000),
        ];
        assert_eq!(follow(&launch, list, AT + 10), Outcome::Waiting);
    }

    #[test]
    fn lets_go_after_half_an_hour() {
        let launch = Launch {
            text: "Corrige le bug",
            workspace_id: Some(3),
            folder: None,
            at: AT,
            known: &[],
        };
        let list = [candidate("s1", Some(3), "Corrige le bug", AT + 10)];
        assert_eq!(follow(&launch, list, AT + EXPIRY_MS + 1), Outcome::Expired);
    }

    #[test]
    fn without_workspace_finds_the_new_session_of_the_scratch_folder() {
        let launch = Launch {
            text: "Renomme les photos",
            workspace_id: None,
            folder: Some("~/Mirador"),
            at: AT,
            known: &[],
        };
        let elsewhere = candidate("u", None, "Autre chose", AT + 10);
        let mut scratch = candidate("s", None, "Autre titre", AT + 20);
        scratch.folder = "~/Mirador";
        assert_eq!(follow(&launch, [elsewhere], AT + 30), Outcome::Waiting);
        assert_eq!(
            follow(&launch, [elsewhere, scratch], AT + 30),
            Outcome::Found("s".into())
        );
    }

    #[test]
    fn an_empty_request_matches_by_workspace_only() {
        let launch = Launch {
            text: "   ",
            workspace_id: Some(3),
            folder: None,
            at: AT,
            known: &[],
        };
        let list = [candidate("s1", Some(4), "Quoi que ce soit", AT + 10)];
        assert_eq!(follow(&launch, list, AT + 10), Outcome::Waiting);
    }
}

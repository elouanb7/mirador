//! The words shown to the user, shared by every interface (macOS, Windows and Linux, CLI), so
//! each one only draws them. French, without pronouns: « Claude pose une question. »

use crate::answer::questions;
use crate::hook_event::{ASK_USER_QUESTION, EXIT_PLAN_MODE};
use crate::model::{
    Request, RequestKind, Session, SessionGroup, SessionState, Snapshot, Workspace, WorkspaceStatus,
};
use crate::util::{first_line, truncate};
use serde_json::Value;

/// A session whose folder no workspace covers.
pub fn unsorted() -> &'static str {
    tr!("Non classé")
}
/// A session no workspace covers, set apart by the user (`one_off`): « Ponctuelle » where
/// « Non classé » was shown.
pub fn one_off() -> &'static str {
    tr!("Ponctuelle")
}
/// The row of « Journée » that gathers the one-off sessions, last.
pub fn one_off_row() -> &'static str {
    tr!("Ponctuel")
}

/// Letters kept from the client in a callsign.
const CALLSIGN_CLIENT_LETTERS: usize = 3;
/// Longest name part of a callsign, cut between words when it can be.
const CALLSIGN_NAME_LETTERS: usize = 14;
/// Small words a callsign leaves out (« Gestion de flotte » → « GESTION-FLOTTE »).
const CALLSIGN_SKIPPED_WORDS: [&str; 20] = [
    "DE", "DU", "DES", "D", "LA", "LE", "LES", "L", "UN", "UNE", "ET", "À", "AU", "AUX", "EN",
    "POUR", "SUR", "THE", "OF", "AND",
];

/// A workspace's callsign, in capitals like a flight's (charter, « tour de contrôle »): the
/// client's first three letters, a middle dot, then the name, « COO·TOURNÉES ». Without a
/// client, the name alone. Words are joined by hyphens, small words (« de », « la ») and other
/// signs dropped, and a long name keeps its first whole words.
pub fn callsign(name: &str, client: Option<&str>) -> String {
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| c.is_whitespace() || matches!(c, '_' | '-' | '\'' | '’'))
            .map(|w| {
                w.chars()
                    .filter(|c| c.is_alphanumeric())
                    .flat_map(char::to_uppercase)
                    .collect::<String>()
            })
            .filter(|w| !w.is_empty())
            .collect()
    };
    let all = words(name);
    let kept: Vec<String> = all
        .iter()
        .filter(|w| !CALLSIGN_SKIPPED_WORDS.contains(&w.as_str()))
        .cloned()
        .collect();
    let mut body = String::new();
    for word in if kept.is_empty() { all } else { kept } {
        let joined = if body.is_empty() {
            word.clone()
        } else {
            format!("{body}-{word}")
        };
        if joined.chars().count() <= CALLSIGN_NAME_LETTERS {
            body = joined;
        } else {
            if body.is_empty() {
                body = word.chars().take(CALLSIGN_NAME_LETTERS).collect();
            }
            break;
        }
    }
    if body.is_empty() {
        body = tr!("SANS-NOM").to_string();
    }
    let prefix: String = words(client.unwrap_or_default())
        .concat()
        .chars()
        .take(CALLSIGN_CLIENT_LETTERS)
        .collect();
    if prefix.is_empty() || body.starts_with(&prefix) {
        body
    } else {
        format!("{prefix}·{body}")
    }
}

/// The notch's words: « Aucune demande », « 1 demande », « 2 demandes ».
pub fn pending_count(count: usize) -> String {
    match count {
        0 => tr!("Aucune demande").to_string(),
        n => state_count_label(SessionState::Waiting, n),
    }
}

/// A counter of one state, for the window's badges and subtitles: « 2 demandes » (what waits
/// is counted in requests), « 1 erreur », « 3 en cours », « 1 à relire », « 2 au repos ».
pub fn state_count_label(state: SessionState, count: usize) -> String {
    match state {
        SessionState::Waiting => trn!(count, "{0} demande", "{0} demandes"),
        SessionState::Error => trn!(count, "{0} erreur", "{0} erreurs"),
        SessionState::Running => tr!("{0} en cours", count),
        SessionState::Review => tr!("{0} à relire", count),
        SessionState::Idle => tr!("{0} au repos", count),
    }
}

/// A workspace's place in the registry: « Suggéré » (found by detection), « Validé »,
/// « Écarté ».
pub fn workspace_status_label(status: WorkspaceStatus) -> &'static str {
    match status {
        WorkspaceStatus::Suggested => tr!("Suggéré"),
        WorkspaceStatus::Validated => tr!("Validé"),
        WorkspaceStatus::Ignored => tr!("Masqué"),
    }
}

/// « à l'instant », « il y a 5 min », « il y a 2 h », « il y a 3 j ».
pub fn ago(now: i64, at: i64) -> String {
    let secs = (now - at).max(0) / 1000;
    match secs {
        0..=59 => tr!("à l'instant").to_string(),
        60..=3599 => tr!("il y a {0} min", secs / 60),
        3600..=86_399 => tr!("il y a {0} h", secs / 3600),
        _ => tr!("il y a {0} j", secs / 86_400),
    }
}

/// How long something lasted: « < 1 min », « 48 min », « 1 h 25 », « 3 h »; past a
/// day, « 2 j », « 7 j 20 h »; past 30 days, « 2 mois ».
pub fn duration(ms: i64) -> String {
    const DAY: i64 = 24 * 60;
    let minutes = ms.max(0) / 60_000;
    match minutes {
        0 => "< 1 min".to_string(),
        1..=59 => format!("{minutes} min"),
        _ if minutes < DAY && minutes % 60 == 0 => format!("{} h", minutes / 60),
        _ if minutes < DAY => tr!("{0} h {1}", minutes / 60, format!("{:02}", minutes % 60)),
        _ if minutes < 30 * DAY => match (minutes / DAY, minutes % DAY / 60) {
            (days, 0) => tr!("{0} j", days),
            (days, hours) => tr!("{0} j {1} h", days, hours),
        },
        _ => tr!("{0} mois", minutes / (30 * DAY)),
    }
}

/// The local time of a moment: « 18:20 ».
pub fn clock(at_ms: i64) -> String {
    clock_in(at_ms, &chrono::Local)
}

pub(crate) fn clock_in<Tz: chrono::TimeZone>(at_ms: i64, tz: &Tz) -> String {
    use chrono::Timelike;
    tz.timestamp_millis_opt(at_ms)
        .single()
        .map(|at| format!("{:02}:{:02}", at.hour(), at.minute()))
        .unwrap_or_default()
}

/// When something last happened, for a list: « 15:07 » today, then « hier », « avant-hier »,
/// « il y a 3 jours », « il y a 2 semaines », « il y a 4 mois » (local calendar days).
pub fn day_or_clock(now_ms: i64, at_ms: i64) -> String {
    day_or_clock_in(now_ms, at_ms, &chrono::Local)
}

pub(crate) fn day_or_clock_in<Tz: chrono::TimeZone>(now_ms: i64, at_ms: i64, tz: &Tz) -> String {
    let (Some(now), Some(at)) = (
        tz.timestamp_millis_opt(now_ms).single(),
        tz.timestamp_millis_opt(at_ms).single(),
    ) else {
        return String::new();
    };
    let days = (now.date_naive() - at.date_naive()).num_days();
    match days {
        ..=0 => clock_in(at_ms, tz),
        1 => tr!("hier").to_string(),
        2 => tr!("avant-hier").to_string(),
        3..=6 => tr!("il y a {0} jours", days),
        7..=13 => tr!("il y a 1 semaine").to_string(),
        14..=29 => tr!("il y a {0} semaines", days / 7),
        30..=59 => tr!("il y a 1 mois").to_string(),
        60..=364 => tr!("il y a {0} mois", days / 30),
        _ => tr!("il y a plus d'un an").to_string(),
    }
}

/// The day of a moment, in local time: « lundi 7 décembre » (English: "Monday, December 7").
pub fn day(at_ms: i64) -> String {
    day_in(at_ms, &chrono::Local)
}

/// The line between two messages of different days: « Aujourd’hui », « Hier », « lundi 7
/// décembre », with the year when it is not the current one. The same words for two moments
/// of the same day, and only then.
pub fn thread_day(now_ms: i64, at_ms: i64) -> String {
    thread_day_in(now_ms, at_ms, &chrono::Local)
}

fn thread_day_in<Tz: chrono::TimeZone>(now_ms: i64, at_ms: i64, tz: &Tz) -> String {
    use chrono::Datelike;
    let (Some(now), Some(at)) = (
        tz.timestamp_millis_opt(now_ms).single(),
        tz.timestamp_millis_opt(at_ms).single(),
    ) else {
        return String::new();
    };
    let (today, day) = (now.date_naive(), at.date_naive());
    match (today - day).num_days() {
        0 => tr!("Aujourd’hui").to_string(),
        1 => tr!("Hier").to_string(),
        _ if day.year() == today.year() => date_words(day),
        _ => format!("{} {}", date_words(day), day.year()),
    }
}

fn day_in<Tz: chrono::TimeZone>(at_ms: i64, tz: &Tz) -> String {
    tz.timestamp_millis_opt(at_ms)
        .single()
        .map(|at| date_words(at.date_naive()))
        .unwrap_or_default()
}

/// A date: « lundi 7 décembre », « mardi 1er décembre » (English: "Monday, December 7").
pub fn date_words(date: chrono::NaiveDate) -> String {
    use crate::i18n::Language;
    use chrono::Datelike;
    let day = weekday_name(date.weekday());
    let month = month_name(date.month0());
    let number = date.day();
    // The words' order is each language's.
    match crate::i18n::current() {
        Language::Fr if number == 1 => format!("{day} 1er {month}"),
        Language::Fr => format!("{day} {number} {month}"),
        Language::En => format!("{day}, {month} {number}"),
    }
}

/// A date without its weekday: « 12 décembre », « 1er mars 2027 » when it is not this year's
/// (English: "December 12", "March 1, 2027").
pub fn date_in_year(date: chrono::NaiveDate, today: chrono::NaiveDate) -> String {
    use crate::i18n::Language;
    use chrono::Datelike;
    let month = month_name(date.month0());
    let day = date.day();
    let year = Some(date.year()).filter(|year| *year != today.year());
    match crate::i18n::current() {
        Language::Fr => {
            let day = if day == 1 {
                "1er".into()
            } else {
                day.to_string()
            };
            let year = year.map(|y| format!(" {y}")).unwrap_or_default();
            format!("{day} {month}{year}")
        }
        Language::En => {
            let year = year.map(|y| format!(", {y}")).unwrap_or_default();
            format!("{month} {day}{year}")
        }
    }
}

/// « lundi » (English: "Monday").
pub fn weekday_name(day: chrono::Weekday) -> &'static str {
    match day {
        chrono::Weekday::Mon => tr!("lundi"),
        chrono::Weekday::Tue => tr!("mardi"),
        chrono::Weekday::Wed => tr!("mercredi"),
        chrono::Weekday::Thu => tr!("jeudi"),
        chrono::Weekday::Fri => tr!("vendredi"),
        chrono::Weekday::Sat => tr!("samedi"),
        chrono::Weekday::Sun => tr!("dimanche"),
    }
}

/// « décembre » for 11 (English: "December"); 0 is January.
pub fn month_name(month0: u32) -> &'static str {
    match month0 {
        0 => tr!("janvier"),
        1 => tr!("février"),
        2 => tr!("mars"),
        3 => tr!("avril"),
        4 => tr!("mai"),
        5 => tr!("juin"),
        6 => tr!("juillet"),
        7 => tr!("août"),
        8 => tr!("septembre"),
        9 => tr!("octobre"),
        10 => tr!("novembre"),
        _ => tr!("décembre"),
    }
}

/// What stands for a session's project: its workspace's name, « Ponctuelle » or « Non classé ».
pub fn project_name<'a>(snapshot: &'a Snapshot, session: &Session) -> &'a str {
    match snapshot.group(session) {
        SessionGroup::Workspace(_) => snapshot
            .workspace(session.workspace_id)
            .map_or(unsorted(), |w| w.name.as_str()),
        SessionGroup::OneOff => one_off(),
        SessionGroup::Unsorted => unsorted(),
    }
}

/// « Projet · session », the charter's way of naming a session.
pub fn session_label(project: Option<&str>, title: Option<&str>) -> String {
    let project = project.unwrap_or(unsorted());
    match title {
        Some(title) if !title.is_empty() => format!("{project} · {title}"),
        _ => project.to_string(),
    }
}

/// What Claude waits for: one sentence, and the detail shown as code (command, path, URL).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestWords {
    pub sentence: String,
    pub detail: Option<String>,
}

pub fn request_words(request: &Request) -> RequestWords {
    match request.kind {
        // A permission waiting in the editor, its call known: worded like the permission.
        RequestKind::Notice if request.is_editor_prompt_of_a_call() => permission_words(request),
        RequestKind::Notice => RequestWords {
            sentence: notice_sentence(&request.text),
            detail: None,
        },
        RequestKind::Question => {
            let asked = questions(&request.tool_input);
            let sentence = match asked.len() {
                0 | 1 => tr!("Claude pose une question.").to_string(),
                n => tr!("Claude pose {0} questions.", n),
            };
            RequestWords {
                sentence,
                detail: None,
            }
        }
        RequestKind::Permission => permission_words(request),
    }
}

/// Claude Code's words on a notice, in French when they are known: « Claude needs your
/// permission to use Bash » → « Claude demande à utiliser Bash. ». Any other message as is.
fn notice_sentence(text: &str) -> String {
    if let Some(tool) = crate::engine::prompt_tool(text) {
        return tr!("Claude demande à utiliser {0}.", tool);
    }
    match text.trim().trim_end_matches('.') {
        // Claude Code's words, or Mirador's when Claude Code gave none (stored in French).
        "Claude is waiting for your input" | "Claude attend une réponse" => {
            tr!("Claude attend une réponse.").to_string()
        }
        _ => text.to_string(),
    }
}

/// A permission Claude Code shows in the editor, which Mirador cannot give: « Autorisation à
/// donner dans Cursor. », with the app its session runs in (« l'éditeur » when unknown).
pub fn editor_prompt_label(opens_in: &str) -> String {
    match opens_in.trim() {
        "" => tr!("Autorisation à donner dans l'éditeur.").to_string(),
        app => tr!("Autorisation à donner dans {0}.", app),
    }
}

fn permission_words(request: &Request) -> RequestWords {
    let tool = request.tool_name.as_deref().unwrap_or_default();
    let detail = (!request.text.is_empty()).then(|| request.text.clone());
    let sentence = match tool {
        "Bash" => tr!("Claude veut lancer une commande.").to_string(),
        "Write" => tr!("Claude veut écrire un fichier.").to_string(),
        "Edit" | "MultiEdit" => tr!("Claude veut modifier un fichier.").to_string(),
        "NotebookEdit" => tr!("Claude veut modifier un notebook.").to_string(),
        "Read" => tr!("Claude veut lire un fichier.").to_string(),
        "WebFetch" => tr!("Claude veut ouvrir une page web.").to_string(),
        "WebSearch" => tr!("Claude veut faire une recherche sur le web.").to_string(),
        "Glob" | "Grep" => tr!("Claude veut chercher dans les fichiers.").to_string(),
        "Task" | "Agent" => tr!("Claude veut lancer un sous-agent.").to_string(),
        EXIT_PLAN_MODE => {
            return RequestWords {
                sentence: tr!("Claude a fini son plan et veut commencer.").to_string(),
                detail: request
                    .tool_input
                    .get("plan")
                    .and_then(Value::as_str)
                    .map(|p| first_line(p, 200)),
            };
        }
        ASK_USER_QUESTION => tr!("Claude pose une question.").to_string(),
        other => match other.strip_prefix("mcp__").and_then(|r| r.split_once("__")) {
            Some((server, name)) => tr!("Claude veut utiliser {0} ({1}).", name, server),
            None if other.is_empty() => tr!("Claude veut utiliser un outil.").to_string(),
            None => tr!("Claude veut utiliser {0}.", other),
        },
    };
    RequestWords { sentence, detail }
}

/// A rule Claude Code suggests for « Toujours » : « Bash(npm test) · ce projet ».
pub fn rule_label(rule: &Value) -> String {
    let scope = match rule.get("destination").and_then(Value::as_str) {
        Some("session") => tr!("cette session"),
        Some("localSettings") => tr!("ce projet"),
        Some("projectSettings") => tr!("ce projet, partagé"),
        Some("userSettings") => tr!("tous les projets"),
        _ => "",
    };
    let what = match rule.get("type").and_then(Value::as_str) {
        Some("addRules") | Some("replaceRules") => rule
            .get("rules")
            .and_then(Value::as_array)
            .map(|rules| {
                rules
                    .iter()
                    .map(|r| {
                        let tool = r.get("toolName").and_then(Value::as_str).unwrap_or("?");
                        match r.get("ruleContent").and_then(Value::as_str) {
                            Some(content) => format!("{tool}({content})"),
                            None => tool.to_string(),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default(),
        Some("setMode") => match rule.get("mode").and_then(Value::as_str) {
            Some("acceptEdits") => tr!("accepter les modifications").to_string(),
            Some(mode) => tr!("mode {0}", mode),
            None => tr!("changer de mode").to_string(),
        },
        Some("addDirectories") => {
            let dirs: Vec<String> = rule
                .get("directories")
                .and_then(Value::as_array)
                .map(|d| d.iter().filter_map(Value::as_str).map(tilde).collect())
                .unwrap_or_default();
            tr!("accès à {0}", dirs.join(", "))
        }
        Some(other) => other.to_string(),
        None => rule.to_string(),
    };
    if scope.is_empty() {
        what
    } else {
        format!("{what} · {scope}")
    }
}

/// `/Users/me/Code/app` → `~/Code/app`. Under Windows, `~\Code\app`: a path built from
/// `a/b` pieces mixes both separators there, and only one is shown.
pub fn tilde(path: &str) -> String {
    let home = crate::paths::home().to_string_lossy().into_owned();
    match path.strip_prefix(&home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with(['/', '\\'])) => {
            if cfg!(windows) {
                format!("~{}", rest.replace('/', "\\"))
            } else {
                format!("~{rest}")
            }
        }
        _ => path.to_string(),
    }
}

/// Maximum length of a workspace card's last line.
const LAST_LINE_CHARS: usize = 200;

/// How urgent a state is, most urgent first: waiting (0), error, running, review, idle (4).
pub fn urgency(state: SessionState) -> u8 {
    match state {
        SessionState::Waiting => 0,
        SessionState::Error => 1,
        SessionState::Running => 2,
        SessionState::Review => 3,
        SessionState::Idle => 4,
    }
}

/// The order of the lists (sessions, workspaces, conversations): what waits for an answer
/// first, then by the user's last message, most recent first. Claude's activity does not move
/// a line: only a question or a permission brings it up.
///
/// The sessions' order, as indices into `sessions`.
pub fn session_order(sessions: &[Session]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..sessions.len()).collect();
    order.sort_by_key(|&i| {
        let s = &sessions[i];
        (
            s.state != SessionState::Waiting,
            std::cmp::Reverse(s.order_at()),
        )
    });
    order
}

/// When the user last wrote in one of these sessions (ms); `None` without any session.
pub fn last_prompt_of(sessions: &[&Session]) -> Option<i64> {
    sessions.iter().map(|s| s.order_at()).max()
}

/// The sidebar's order of the workspaces given as (waits, the user's last message, name,
/// client): what waits first, then the most recent message, then by name (case and accents
/// ignored), then by client. Returns their indices.
pub fn sidebar_order(items: &[(bool, Option<i64>, &str, Option<&str>)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_cached_key(|&i| {
        let (waits, last_prompt, name, client) = items[i];
        (
            !waits,
            std::cmp::Reverse(last_prompt),
            crate::picker::normalize(name),
            client.map(crate::picker::normalize).unwrap_or_default(),
        )
    });
    order
}

/// The overview's order of its workspaces, given as (waits, runs, has an editor window open)
/// in the core's order (what waits, the pinned ones, the user's last message): what waits
/// first, then what runs, then what has a window open, then the rest; the core's order within
/// each. Returns their indices.
pub fn overview_order(items: &[(bool, bool, bool)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    // Stable: the given order stays within each group.
    order.sort_by_key(|&i| {
        let (waits, runs, open) = items[i];
        (!waits, !runs, !open)
    });
    order
}

/// A workspace's state: the most urgent among its open sessions (ended ones do not count),
/// « Au repos » when none is open.
pub fn workspace_state(sessions: &[&Session]) -> SessionState {
    sessions
        .iter()
        .filter(|s| s.ended_at.is_none())
        .map(|s| s.state)
        .min_by_key(|&state| urgency(state))
        .unwrap_or(SessionState::Idle)
}

/// The line under a workspace card's name: client then folder names, « Atelier Nord · portail ·
/// studio ».
pub fn repos_label(workspace: &Workspace) -> String {
    let client = workspace
        .client
        .iter()
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty());
    let folders = folder_names(workspace);
    // A client named like one of the folders says nothing more (« nord-connect · nord-connect »).
    let client: Vec<String> = client.filter(|c| !folders.contains(c)).collect();
    client
        .into_iter()
        .chain(folders)
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The names of a workspace's folders, without a folder that holds another listed one: an
/// opened folder « Commissions » that lists its repos reads « backend · frontend ».
pub fn folder_names(workspace: &Workspace) -> Vec<String> {
    let folders = &workspace.folders;
    folders
        .iter()
        .filter(|folder| {
            !folders
                .iter()
                .any(|other| other != *folder && other.starts_with(folder))
        })
        .map(|folder| {
            folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| folder.to_string_lossy().into_owned())
        })
        .collect()
}

/// The last line of a workspace card: its most recent open session, « titre — résumé », or
/// « Aucune session ouverte. ».
pub fn workspace_last_line(sessions: &[&Session]) -> String {
    let Some(latest) = sessions
        .iter()
        .filter(|s| s.ended_at.is_none())
        .max_by_key(|s| s.last_activity_at)
    else {
        // None of its sessions is open.
        return tr!("Aucune session ouverte.").to_string();
    };
    let title = latest
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let summary = latest
        .summary
        .as_deref()
        .map(|s| first_line(s, LAST_LINE_CHARS))
        .filter(|s| !s.is_empty());
    let line = match (title, summary) {
        (Some(title), Some(summary)) => format!("{title} — {summary}"),
        (Some(title), None) => title.to_string(),
        (None, Some(summary)) => summary,
        // The open session has neither title nor summary yet.
        (None, None) => tr!("Session ouverte.").to_string(),
    };
    truncate(&line, LAST_LINE_CHARS)
}

#[cfg(test)]
mod tests {
    #[test]
    fn durations_clocks_and_days_read_in_french() {
        use super::{clock_in, day_in, duration};
        assert_eq!(duration(20_000), "< 1 min");
        assert_eq!(duration(48 * 60_000), "48 min");
        assert_eq!(duration(85 * 60_000), "1 h 25");
        assert_eq!(duration(3 * 3_600_000), "3 h");
        assert_eq!(duration(-5), "< 1 min");
        assert_eq!(duration((23 * 60 + 59) * 60_000), "23 h 59");
        assert_eq!(duration(48 * 3_600_000 + 10 * 60_000), "2 j");
        assert_eq!(duration((188 * 60 + 36) * 60_000), "7 j 20 h");
        assert_eq!(duration(29 * 24 * 3_600_000), "29 j");
        assert_eq!(duration(65 * 24 * 3_600_000), "2 mois");
        // 7 December 2026, 18:20 UTC.
        let at = 1_796_667_600_000;
        assert_eq!(clock_in(at, &chrono::Utc), "18:20");
        assert_eq!(day_in(at, &chrono::Utc), "lundi 7 décembre");
        assert_eq!(
            day_in(at - 6 * 86_400_000, &chrono::Utc),
            "mardi 1er décembre"
        );
    }

    #[test]
    fn the_thread_names_its_days() {
        use super::thread_day_in;
        // 7 December 2026, 18:20 UTC.
        let now = 1_796_667_600_000;
        let day = 86_400_000;
        let words = |at| thread_day_in(now, at, &chrono::Utc);
        assert_eq!(words(now - 18 * 3_600_000), "Aujourd’hui");
        // The day before, though less than 24 hours ago.
        assert_eq!(words(now - 19 * 3_600_000), "Hier");
        assert_eq!(words(now - 6 * day), "mardi 1er décembre");
        assert_eq!(words(now - 365 * day), "dimanche 7 décembre 2025");
    }

    use super::*;

    #[test]
    fn callsigns_read_like_flights() {
        assert_eq!(
            callsign("Tournées", Some("Coopérative du Vallon")),
            "COO·TOURNÉES"
        );
        assert_eq!(
            callsign("Site vitrine", Some("Atelier Brunet")),
            "ATE·SITE-VITRINE"
        );
        assert_eq!(
            callsign("Gestion de flotte", Some("Atelier Nord")),
            "ATE·GESTION-FLOTTE"
        );
        assert_eq!(
            callsign("Refonte du portail client", Some("Studio Bleu")),
            "STU·REFONTE"
        );
        assert_eq!(callsign("L'atelier", None), "ATELIER");
        assert_eq!(callsign("De la", None), "DE-LA");
        assert_eq!(
            callsign("Infrastructure-monitoring", None),
            "INFRASTRUCTURE"
        );
        assert_eq!(callsign("Observabilité", None), "OBSERVABILITÉ");
        assert_eq!(
            callsign("Anticonstitutionnellement", None),
            "ANTICONSTITUTI"
        );
        assert_eq!(callsign("mirador", None), "MIRADOR");
        assert_eq!(callsign("portail_rh", Some("")), "PORTAIL-RH");
        // A client that the name already starts with adds nothing.
        assert_eq!(
            callsign("Kiosque caisse", Some("Kiosque")),
            "KIOSQUE-CAISSE"
        );
        assert_eq!(callsign("  ", None), "SANS-NOM");
    }
    use crate::model::RequestStatus;
    use serde_json::json;
    use std::path::PathBuf;

    fn request(kind: RequestKind, tool: &str, input: Value, text: &str) -> Request {
        Request {
            id: 1,
            session_id: "s".into(),
            agent_id: None,
            kind,
            tool_name: Some(tool.into()),
            tool_input: input,
            suggestions: vec![],
            text: text.into(),
            received_at: 0,
            status: RequestStatus::Pending,
            answer: None,
            answered_at: None,
            channel: None,
            in_editor: false,
        }
    }

    #[test]
    fn counts_and_times() {
        assert_eq!(pending_count(0), "Aucune demande");
        assert_eq!(pending_count(1), "1 demande");
        assert_eq!(pending_count(3), "3 demandes");
        assert_eq!(state_count_label(SessionState::Waiting, 1), "1 demande");
        assert_eq!(state_count_label(SessionState::Waiting, 2), "2 demandes");
        assert_eq!(state_count_label(SessionState::Error, 0), "0 erreur");
        assert_eq!(state_count_label(SessionState::Error, 2), "2 erreurs");
        assert_eq!(state_count_label(SessionState::Running, 3), "3 en cours");
        assert_eq!(state_count_label(SessionState::Review, 1), "1 à relire");
        assert_eq!(state_count_label(SessionState::Idle, 2), "2 au repos");
        assert_eq!(
            workspace_status_label(WorkspaceStatus::Suggested),
            "Suggéré"
        );
        assert_eq!(workspace_status_label(WorkspaceStatus::Validated), "Validé");
        assert_eq!(workspace_status_label(WorkspaceStatus::Ignored), "Masqué");
        assert_eq!(ago(120_000, 100_000), "à l'instant");
        assert_eq!(ago(10 * 60_000, 0), "il y a 10 min");
        assert_eq!(ago(3 * 3_600_000, 0), "il y a 3 h");
        assert_eq!(ago(50 * 3_600_000, 0), "il y a 2 j");
    }

    #[test]
    fn labels_sessions() {
        assert_eq!(
            session_label(Some("pointage"), Some("Export CSV")),
            "pointage · Export CSV"
        );
        assert_eq!(session_label(None, None), "Non classé");
    }

    #[test]
    fn words_for_requests() {
        let bash = request(
            RequestKind::Permission,
            "Bash",
            json!({"command": "npm run migrate"}),
            "npm run migrate",
        );
        assert_eq!(
            request_words(&bash),
            RequestWords {
                sentence: "Claude veut lancer une commande.".into(),
                detail: Some("npm run migrate".into())
            }
        );
        let mcp = request(
            RequestKind::Permission,
            "mcp__linear__get_issue",
            json!({}),
            "{}",
        );
        assert_eq!(
            request_words(&mcp).sentence,
            "Claude veut utiliser get_issue (linear)."
        );
        let question = request(
            RequestKind::Question,
            ASK_USER_QUESTION,
            json!({"questions": [{"question": "A ?", "options": []}, {"question": "B ?", "options": []}]}),
            "A ?",
        );
        assert_eq!(
            request_words(&question).sentence,
            "Claude pose 2 questions."
        );
    }

    #[test]
    fn words_for_a_permission_waiting_in_the_editor() {
        // Its call known: read like the permission, the command as is.
        let mut notice = request(
            RequestKind::Notice,
            "Bash",
            json!({"command": "npm run migrate"}),
            "npm run migrate",
        );
        notice.in_editor = true;
        assert_eq!(
            request_words(&notice),
            RequestWords {
                sentence: "Claude veut lancer une commande.".into(),
                detail: Some("npm run migrate".into())
            }
        );
        // Unknown: Claude Code's words, in French when they are known.
        notice.tool_name = None;
        notice.text = "Claude needs your permission to use Bash".into();
        assert_eq!(
            request_words(&notice),
            RequestWords {
                sentence: "Claude demande à utiliser Bash.".into(),
                detail: None
            }
        );
        notice.text = "Claude is waiting for your input".into();
        assert_eq!(
            request_words(&notice).sentence,
            "Claude attend une réponse."
        );
        notice.text = "Le serveur MCP demande un jeton".into();
        assert_eq!(
            request_words(&notice).sentence,
            "Le serveur MCP demande un jeton"
        );
        assert_eq!(
            editor_prompt_label("Cursor"),
            "Autorisation à donner dans Cursor."
        );
        assert_eq!(
            editor_prompt_label(" "),
            "Autorisation à donner dans l'éditeur."
        );
    }

    #[test]
    fn labels_rules() {
        assert_eq!(
            rule_label(
                &json!({"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "npm test"}],
                               "behavior": "allow", "destination": "localSettings"})
            ),
            "Bash(npm test) · ce projet"
        );
        assert_eq!(
            rule_label(
                &json!({"type": "setMode", "mode": "acceptEdits", "destination": "session"})
            ),
            "accepter les modifications · cette session"
        );
    }

    fn session(state: SessionState, last_activity_at: i64, ended: bool) -> Session {
        Session {
            session_id: format!("s{last_activity_at}"),
            workspace_id: Some(1),
            title: None,
            state,
            cwd: PathBuf::from("/tmp"),
            transcript_path: None,
            entrypoint: None,
            started_at: 0,
            last_activity_at,
            summary: None,
            ended_at: ended.then_some(last_activity_at),
            last_prompt_at: None,
            agent: Default::default(),
            mode: None,
        }
    }

    #[test]
    fn workspace_state_is_the_most_urgent_open_session() {
        let idle = session(SessionState::Idle, 1, false);
        let review = session(SessionState::Review, 2, false);
        let running = session(SessionState::Running, 3, false);
        let error = session(SessionState::Error, 4, false);
        let waiting = session(SessionState::Waiting, 5, false);
        let ended_waiting = session(SessionState::Waiting, 6, true);
        assert_eq!(workspace_state(&[]), SessionState::Idle);
        assert_eq!(workspace_state(&[&idle, &review]), SessionState::Review);
        assert_eq!(
            workspace_state(&[&review, &running, &idle]),
            SessionState::Running
        );
        assert_eq!(workspace_state(&[&running, &error]), SessionState::Error);
        assert_eq!(
            workspace_state(&[&error, &waiting, &running]),
            SessionState::Waiting
        );
        assert_eq!(workspace_state(&[&ended_waiting]), SessionState::Idle);
        assert_eq!(
            workspace_state(&[&ended_waiting, &review]),
            SessionState::Review
        );
    }

    #[test]
    fn labels_repos() {
        let mut workspace = Workspace {
            id: 1,
            key: "/code/atelier.code-workspace".into(),
            name: "Atelier".into(),
            client: Some("Atelier Nord".into()),
            folders: vec![
                PathBuf::from("/code/atelier/portail"),
                PathBuf::from("/code/atelier/studio/"),
            ],
            code_workspace: None,
            keywords: vec![],
            description: None,
            linear_team: None,
            linear_label: None,
            last_opened_at: None,
            status: WorkspaceStatus::Validated,
            sources: vec![],
            pinned: false,
            tags: Vec::new(),
        };
        assert_eq!(repos_label(&workspace), "Atelier Nord · portail · studio");
        workspace.client = None;
        assert_eq!(repos_label(&workspace), "portail · studio");
        // An opened folder that lists its repos: the repos, not the folder again.
        workspace.folders = vec![
            PathBuf::from("/code/commissions"),
            PathBuf::from("/code/commissions/backend"),
            PathBuf::from("/code/commissions/frontend"),
            PathBuf::from("/code/commissions-docs"),
        ];
        assert_eq!(
            repos_label(&workspace),
            "backend · frontend · commissions-docs"
        );
        workspace.client = Some("backend".into());
        assert_eq!(
            repos_label(&workspace),
            "backend · frontend · commissions-docs"
        );
        workspace.client = Some("  ".into());
        workspace.folders.clear();
        assert_eq!(repos_label(&workspace), "");
    }

    #[test]
    fn last_line_of_a_workspace() {
        assert_eq!(workspace_last_line(&[]), "Aucune session ouverte.");
        let ended = Session {
            title: Some("Ancienne".into()),
            ..session(SessionState::Idle, 9, true)
        };
        assert_eq!(workspace_last_line(&[&ended]), "Aucune session ouverte.");
        let older = Session {
            title: Some("Export CSV".into()),
            ..session(SessionState::Running, 3, false)
        };
        let newer = Session {
            title: Some("Corrige le login".into()),
            summary: Some("Fait — formulaire corrigé\nÀ valider — la PR".into()),
            ..session(SessionState::Review, 5, false)
        };
        assert_eq!(
            workspace_last_line(&[&older, &newer, &ended]),
            "Corrige le login — Fait — formulaire corrigé"
        );
        assert_eq!(workspace_last_line(&[&older]), "Export CSV");
        let blank = session(SessionState::Running, 1, false);
        assert_eq!(workspace_last_line(&[&blank]), "Session ouverte.");
    }

    #[test]
    fn the_overview_puts_what_waits_runs_or_is_open_first() {
        // (waits, runs, open), in the core's order.
        let items = [
            (false, false, false),
            (false, false, true),
            (false, true, false),
            (true, false, false),
            (false, false, true),
            (false, true, true),
        ];
        // Among those that run, the open one first.
        assert_eq!(overview_order(&items), vec![3, 5, 2, 1, 4, 0]);
    }

    #[test]
    fn lists_follow_the_users_messages_and_what_waits() {
        let items = [
            (false, None, "assets-icon", None),
            (false, Some(50), "Zèbre", None),
            (true, Some(10), "atelier", None),
            (false, None, "Écran", None),
            (false, Some(90), "atlas", None),
            (false, None, "frontend", Some("Maison Ocre")),
            (false, None, "frontend", Some("Coopérative du Vallon")),
        ];
        let names: Vec<String> = sidebar_order(&items)
            .into_iter()
            .map(|i| {
                let (_, _, name, client) = items[i];
                client.map_or(name.to_string(), |c| format!("{name} {c}"))
            })
            .collect();
        assert_eq!(
            names,
            [
                "atelier",
                "atlas",
                "Zèbre",
                "assets-icon",
                "Écran",
                "frontend Coopérative du Vallon",
                "frontend Maison Ocre"
            ]
        );

        // Claude's activity does not reorder sessions: the user's last message does.
        let mut busy = session(SessionState::Running, 1_000, false);
        busy.session_id = "busy".into();
        busy.last_prompt_at = Some(10);
        let mut recent = session(SessionState::Review, 20, false);
        recent.session_id = "recent".into();
        recent.last_prompt_at = Some(20);
        let mut asks = session(SessionState::Waiting, 5, false);
        asks.session_id = "asks".into();
        asks.last_prompt_at = Some(5);
        let sessions = [busy, recent, asks];
        let ids: Vec<&str> = session_order(&sessions)
            .into_iter()
            .map(|i| sessions[i].session_id.as_str())
            .collect();
        assert_eq!(ids, ["asks", "recent", "busy"]);
    }

    #[test]
    fn says_the_day_when_it_is_not_today() {
        use chrono::TimeZone;
        let tz = chrono::FixedOffset::east_opt(3600).unwrap();
        let at = |d: u32, h: u32, m: u32| {
            tz.with_ymd_and_hms(2026, 12, d, h, m, 0)
                .unwrap()
                .timestamp_millis()
        };
        let now = at(7, 9, 30);
        let label = |ms: i64| day_or_clock_in(now, ms, &tz);
        assert_eq!(label(at(7, 0, 5)), "00:05");
        assert_eq!(label(at(6, 23, 50)), "hier");
        assert_eq!(label(at(5, 8, 0)), "avant-hier");
        assert_eq!(label(at(4, 8, 0)), "il y a 3 jours");
        assert_eq!(label(at(1, 8, 0)), "il y a 6 jours");
        assert_eq!(label(at(7, 9, 30) - 8 * 86_400_000), "il y a 1 semaine");
        assert_eq!(label(at(7, 9, 30) - 20 * 86_400_000), "il y a 2 semaines");
        assert_eq!(label(at(7, 9, 30) - 70 * 86_400_000), "il y a 2 mois");
        assert_eq!(
            label(at(7, 9, 30) - 400 * 86_400_000),
            "il y a plus d'un an"
        );
        // Later today (a clock set back): the time.
        assert_eq!(label(at(7, 10, 0)), "10:00");
    }

    #[test]
    fn reads_in_english() {
        use crate::i18n::{Language, with_language};
        use chrono::TimeZone;
        with_language(Language::En, || {
            assert_eq!(pending_count(0), "No requests");
            assert_eq!(pending_count(1), "1 request");
            assert_eq!(state_count_label(SessionState::Waiting, 0), "0 requests");
            assert_eq!(state_count_label(SessionState::Error, 1), "1 error");
            assert_eq!(state_count_label(SessionState::Running, 3), "3 running");
            assert_eq!(state_count_label(SessionState::Review, 1), "1 to review");
            assert_eq!(state_count_label(SessionState::Idle, 2), "2 idle");
            assert_eq!(
                workspace_status_label(WorkspaceStatus::Validated),
                "Confirmed"
            );
            assert_eq!(session_label(None, None), "Unsorted");
            assert_eq!(ago(120_000, 100_000), "just now");
            assert_eq!(ago(5 * 60_000, 0), "5 min ago");
            assert_eq!(ago(3 * 3_600_000, 0), "3h ago");
            assert_eq!(duration(85 * 60_000), "1 h 25 min");
            assert_eq!(duration((188 * 60 + 36) * 60_000), "7 d 20 h");
            assert_eq!(duration(65 * 24 * 3_600_000), "2 mo");
            // 7 December 2026, 18:20 UTC.
            let at = 1_796_667_600_000;
            assert_eq!(day_in(at, &chrono::Utc), "Monday, December 7");
            assert_eq!(
                day_in(at - 6 * 86_400_000, &chrono::Utc),
                "Tuesday, December 1"
            );
            let tz = chrono::FixedOffset::east_opt(3600).unwrap();
            let now = tz
                .with_ymd_and_hms(2026, 12, 7, 9, 30, 0)
                .unwrap()
                .timestamp_millis();
            let label = |days: i64| day_or_clock_in(now, now - days * 86_400_000, &tz);
            assert_eq!(label(1), "yesterday");
            assert_eq!(label(4), "4 days ago");
            assert_eq!(label(8), "1 week ago");
            assert_eq!(label(40), "1 month ago");
            assert_eq!(label(70), "2 months ago");
            assert_eq!(label(400), "over a year ago");
            let bash = request(RequestKind::Permission, "Bash", json!({}), "ls");
            assert_eq!(
                request_words(&bash).sentence,
                "Claude wants to run a command."
            );
            let mcp = request(
                RequestKind::Permission,
                "mcp__linear__get_issue",
                json!({}),
                "",
            );
            assert_eq!(
                request_words(&mcp).sentence,
                "Claude wants to use get_issue (linear)."
            );
            assert_eq!(editor_prompt_label(""), "Permission to give in the editor.");
            assert_eq!(
                rule_label(
                    &json!({"type": "setMode", "mode": "acceptEdits", "destination": "session"})
                ),
                "accept edits · this session"
            );
            assert_eq!(callsign("  ", None), "UNNAMED");
        });
    }
}

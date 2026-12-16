//! One issue in full, as its panel shows it: the card, then its description, its parent and
//! sub-issues, its comments, what is attached. Read when the user opens it, never stored.

use super::api::{field, nodes, parse_issue, parse_user};
use super::board::Card;
use super::{Issue, IssueState, User, look};
use crate::present;
use chrono::TimeZone;
use serde_json::Value;

/// Past this, a comment says its date rather than how long ago.
const RECENT_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// An issue named by another: its parent, a sub-issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Related {
    pub id: String,
    /// « ELO-142 ».
    pub identifier: String,
    pub title: String,
    pub url: String,
    pub state: IssueState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    /// « #12 Scope studio » for a pull request.
    pub title: String,
    pub subtitle: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawComment {
    pub id: String,
    /// A member, or the integration that wrote it (no id then).
    pub author: User,
    /// Markdown.
    pub body: String,
    /// ISO 8601.
    pub created_at: String,
}

/// What Linear answered ([`super::api::detail_request`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawDetail {
    pub issue: Issue,
    /// Markdown; empty without one. The images of Linear's own storage have signed addresses,
    /// good for an hour.
    pub description: String,
    /// ISO 8601.
    pub created_at: String,
    pub creator: Option<User>,
    pub parent: Option<Related>,
    /// In the order the team gave them.
    pub children: Vec<Related>,
    /// Oldest first.
    pub comments: Vec<RawComment>,
    /// Linear has older ones.
    pub more_comments: bool,
    pub attachments: Vec<Attachment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub id: String,
    pub author: User,
    pub body: String,
    /// « il y a 2 h », « 3 décembre ».
    pub at_label: String,
}

/// The issue in words ready to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    pub card: Card,
    pub description: String,
    /// « Créée le 3 décembre par Camille ».
    pub created_label: String,
    /// « Modifiée il y a 2 h ».
    pub updated_label: String,
    pub parent: Option<Related>,
    pub children: Vec<Related>,
    pub comments: Vec<Comment>,
    pub more_comments: bool,
    pub attachments: Vec<Attachment>,
}

/// Who wrote it: a member, someone from another tool, or an integration.
fn author(node: &Value, member: &str, external: &str) -> Option<User> {
    if let Some(user) = node.get(member).and_then(parse_user) {
        return Some(user);
    }
    if let Some(user) = node.get(external).and_then(parse_user) {
        return Some(user);
    }
    let bot = node.get("botActor")?;
    let name = field(bot, "userDisplayName").or_else(|| field(bot, "name"))?;
    Some(look::person("", name, None, None, None))
}

fn related(node: &Value) -> Option<Related> {
    let state = node.get("state")?;
    let kind = field(state, "type")?;
    Some(Related {
        id: field(node, "id")?.into(),
        identifier: field(node, "identifier")?.into(),
        title: field(node, "title")?.into(),
        url: field(node, "url").unwrap_or_default().into(),
        state: IssueState {
            id: field(state, "id").unwrap_or_default().into(),
            name: field(state, "name")?.into(),
            kind: kind.into(),
            color: look::state_color(field(state, "color"), kind),
        },
    })
}

pub fn parse(node: &Value) -> Option<RawDetail> {
    let issue = parse_issue(node)?;
    let mut children: Vec<(f64, Related)> = nodes(node, "/children/nodes")
        .iter()
        .filter_map(|child| {
            let order = child
                .get("subIssueSortOrder")
                .and_then(Value::as_f64)
                .unwrap_or(f64::INFINITY);
            Some((order, related(child)?))
        })
        .collect();
    children.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut comments: Vec<RawComment> = nodes(node, "/comments/nodes")
        .iter()
        .filter_map(|comment| {
            Some(RawComment {
                id: field(comment, "id")?.into(),
                author: author(comment, "user", "externalUser")
                    .unwrap_or_else(|| look::person("", "Linear", None, None, None)),
                body: field(comment, "body")?.into(),
                created_at: field(comment, "createdAt").unwrap_or_default().into(),
            })
        })
        .collect();
    comments.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    Some(RawDetail {
        description: field(node, "description").unwrap_or_default().into(),
        created_at: field(node, "createdAt").unwrap_or_default().into(),
        creator: author(node, "creator", "externalUserCreator"),
        parent: node.get("parent").and_then(related),
        children: children.into_iter().map(|(_, child)| child).collect(),
        comments,
        more_comments: node
            .pointer("/comments/pageInfo/hasNextPage")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        attachments: nodes(node, "/files/nodes")
            .iter()
            .filter_map(|file| {
                let url = field(file, "url")?;
                Some(Attachment {
                    title: field(file, "title").unwrap_or(url).into(),
                    // « Ouverte {createdAt__since} » : a pattern Linear's own app fills in.
                    subtitle: field(file, "subtitle")
                        .filter(|s| !(s.contains('{') && s.contains("__")))
                        .map(str::to_string),
                    url: url.into(),
                })
            })
            .collect(),
        issue,
    })
}

/// A date of Linear's (ISO 8601) in milliseconds.
pub fn millis(text: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|at| at.timestamp_millis())
}

fn day(at: i64) -> chrono::NaiveDate {
    chrono::Local
        .timestamp_millis_opt(at)
        .single()
        .map(|at| at.date_naive())
        .unwrap_or_default()
}

/// « Créée le 3 décembre par Camille », « Créée aujourd'hui »; empty without a date.
fn created_label(raw: &RawDetail, now: i64) -> String {
    let Some(at) = millis(&raw.created_at) else {
        return String::new();
    };
    let (date, today) = (day(at), day(now));
    match (&raw.creator, date == today) {
        (Some(creator), true) => tr!("Créée aujourd'hui par {0}", creator.name),
        (None, true) => tr!("Créée aujourd'hui").to_string(),
        (Some(creator), false) => tr!(
            "Créée le {0} par {1}",
            present::date_in_year(date, today),
            creator.name
        ),
        (None, false) => tr!("Créée le {0}", present::date_in_year(date, today)),
    }
}

/// « il y a 2 h », then « 3 décembre ».
fn at_label(at: &str, now: i64) -> String {
    match millis(at) {
        Some(at) if now - at < RECENT_MS => present::ago(now, at),
        Some(at) => present::date_in_year(day(at), day(now)),
        None => String::new(),
    }
}

/// The answer in words, around the issue's `card`.
pub fn detail(raw: RawDetail, card: Card, now: i64) -> Detail {
    Detail {
        created_label: created_label(&raw, now),
        updated_label: millis(&raw.issue.updated_at)
            .map(|at| tr!("Modifiée {0}", present::ago(now, at)))
            .unwrap_or_default(),
        comments: raw
            .comments
            .into_iter()
            .map(|comment| Comment {
                at_label: at_label(&comment.created_at, now),
                id: comment.id,
                author: comment.author,
                body: comment.body,
            })
            .collect(),
        card,
        description: raw.description,
        parent: raw.parent,
        children: raw.children,
        more_comments: raw.more_comments,
        attachments: raw.attachments,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::i18n::{Language, with_language};
    use crate::linear::api::tests::fixture;
    use crate::linear::board;

    pub const ISSUE_DETAIL: &str = include_str!("fixtures/issue_detail.json");

    fn raw() -> RawDetail {
        parse(&fixture(ISSUE_DETAIL)["data"]["issue"]).unwrap()
    }

    /// Noon in the Mac's time zone, so that « today » does not depend on it.
    fn noon(date: &str) -> i64 {
        let date: chrono::NaiveDate = date.parse().unwrap();
        chrono::Local
            .from_local_datetime(&date.and_hms_opt(12, 0, 0).unwrap())
            .unwrap()
            .timestamp_millis()
    }

    #[test]
    fn reads_an_issue_in_full() {
        let raw = raw();
        assert_eq!(raw.issue.identifier, "ELO-142");
        assert!(raw.description.contains("![maquette](https://uploads"));
        assert_eq!(raw.creator.as_ref().unwrap().name, "Camille Dupont");
        assert_eq!(raw.parent.as_ref().unwrap().identifier, "ELO-100");
        let children: Vec<&str> = raw.children.iter().map(|c| c.identifier.as_str()).collect();
        assert_eq!(children, ["ELO-144", "ELO-145"], "in the team's order");
        assert_eq!(raw.children[0].state.color, "#5e6ad2");
        assert_eq!(raw.children[1].state.color, "#e2e2e2", "none given");
        // Linear answers the latest first.
        let authors: Vec<&str> = raw
            .comments
            .iter()
            .map(|c| c.author.name.as_str())
            .collect();
        assert_eq!(authors, ["Camille Dupont", "GitHub", "Sam (Slack)"]);
        assert_eq!(raw.comments[0].author.initials, "CD");
        assert_eq!(raw.comments[1].author.id, "");
        assert!(raw.more_comments);
        assert_eq!(raw.attachments.len(), 2);
        assert_eq!(raw.attachments[0].title, "#12 Scope studio");
        assert_eq!(
            raw.attachments[0].subtitle, None,
            "a pattern only Linear fills in"
        );
        assert_eq!(raw.attachments[1].subtitle.as_deref(), Some("Maquette"));
        assert_eq!(raw.issue.pull_requests[0].number, Some(12));
    }

    #[test]
    fn a_bare_issue_is_enough() {
        let raw = parse(&fixture(crate::linear::api::tests::ONE_ISSUE)["data"]["issue"]).unwrap();
        assert_eq!(raw.description, "");
        assert!(raw.creator.is_none() && raw.parent.is_none() && !raw.more_comments);
        let card = board::card(&raw.issue, &[], None, &[], &[], 0);
        let detail = detail(raw, card, 0);
        assert_eq!(
            (detail.created_label.as_str(), detail.updated_label.as_str()),
            ("", "")
        );
    }

    #[test]
    fn dates_in_words() {
        let now = noon("2026-12-10");
        let words = |created: i64, creator: bool| {
            let mut raw = raw();
            raw.created_at = chrono::DateTime::from_timestamp_millis(created)
                .unwrap()
                .to_rfc3339();
            if !creator {
                raw.creator = None;
            }
            created_label(&raw, now)
        };
        let old = noon("2026-12-03");
        assert_eq!(words(old, true), "Créée le 3 décembre par Camille Dupont");
        assert_eq!(words(old, false), "Créée le 3 décembre");
        assert_eq!(words(now, true), "Créée aujourd'hui par Camille Dupont");
        assert_eq!(words(now, false), "Créée aujourd'hui");
        with_language(Language::En, || {
            assert_eq!(words(old, true), "Created on December 3 by Camille Dupont");
            assert_eq!(words(now, false), "Created today");
        });

        let iso = |at: i64| {
            chrono::DateTime::from_timestamp_millis(at)
                .unwrap()
                .to_rfc3339()
        };
        assert_eq!(at_label(&iso(now - 2 * 3_600_000), now), "il y a 2 h");
        assert_eq!(at_label(&iso(noon("2026-11-30")), now), "30 novembre");
        assert_eq!(at_label("?", now), "");

        let mut raw = raw();
        raw.issue.updated_at = iso(now - 2 * 3_600_000);
        let card = board::card(&raw.issue, &[], None, &[], &[], now);
        assert_eq!(card.updated_label, "il y a 2 h");
        assert_eq!(detail(raw, card, now).updated_label, "Modifiée il y a 2 h");
    }
}

//! The board's columns, as Linear draws a board: one per state of the teams' workflows. The
//! states of the same name and category are merged, so two teams' « In Progress » make one
//! column. In the workflow's order: triage, backlog, to do, started, done, canceled; within a
//! category, as the teams order their states.

use super::IssueState;
use super::api::WorkflowState;
use super::filter::Source;

/// A column and the states it gathers, in each Linear workspace.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    /// `started:in progress`: the category and the name, case ignored.
    pub key: String,
    /// « In Progress », as the first team spells it.
    pub title: String,
    /// Linear's category: `triage`, `backlog`, `unstarted`, `started`, `completed`, `canceled`.
    pub kind: String,
    /// The first team's, `#rrggbb`.
    pub color: String,
    /// (Linear workspace's id, a team's state).
    pub states: Vec<(String, WorkflowState)>,
}

/// The column of a state.
pub fn key(kind: &str, name: &str) -> String {
    format!("{kind}:{}", name.trim().to_lowercase())
}

/// The column an issue stands in.
pub fn key_of(state: &IssueState) -> String {
    key(&state.kind, &state.name)
}

fn rank(kind: &str) -> u8 {
    match kind {
        "triage" => 0,
        "backlog" => 1,
        "unstarted" => 2,
        "started" => 3,
        "completed" => 4,
        "canceled" => 5,
        _ => 6,
    }
}

/// The columns of the teams `keep` lets through (Linear workspace's id, team's id).
pub fn columns(sources: &[Source], keep: impl Fn(&str, &str) -> bool) -> Vec<Column> {
    let mut columns: Vec<Column> = Vec::new();
    for source in sources {
        let organization = &source.organization.id;
        for state in &source.catalog.states {
            if !keep(organization, &state.team_id) {
                continue;
            }
            let key = key(&state.kind, &state.name);
            let entry = (organization.clone(), state.clone());
            match columns.iter_mut().find(|c| c.key == key) {
                Some(column) => column.states.push(entry),
                None => columns.push(Column {
                    key,
                    title: state.name.trim().to_string(),
                    kind: state.kind.clone(),
                    color: state.color.clone(),
                    states: vec![entry],
                }),
            }
        }
    }
    columns.sort_by(|a, b| {
        rank(&a.kind)
            .cmp(&rank(&b.kind))
            .then(a.position().total_cmp(&b.position()))
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    columns
}

impl Column {
    /// Where the teams put it, the first of them.
    fn position(&self) -> f64 {
        self.states
            .iter()
            .map(|(_, s)| s.position)
            .fold(f64::INFINITY, f64::min)
    }

    /// Its states' ids in a Linear workspace; empty: none of its teams has it.
    pub fn state_ids(&self, organization: &str) -> Vec<String> {
        self.states
            .iter()
            .filter(|(o, _)| o == organization)
            .map(|(_, s)| s.id.clone())
            .collect()
    }
}

/// The state of a team that a column stands for, among a Linear workspace's states: where an
/// issue of that team goes when it is dropped there.
pub fn state_for<'a>(
    states: &'a [WorkflowState],
    team_id: &str,
    column: &str,
) -> Option<&'a WorkflowState> {
    states
        .iter()
        .find(|s| s.team_id == team_id && key(&s.kind, &s.name) == column)
}

/// The columns an issue of `team_id` can go to, in its team's order.
pub fn keys_of_team(states: &[WorkflowState], team_id: &str) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for state in states.iter().filter(|s| s.team_id == team_id) {
        let key = key(&state.kind, &state.name);
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linear::api::{self, tests::fixture};
    use crate::linear::filter::tests::organization;

    fn atelier() -> Source {
        Source {
            organization: organization("org-atelier", "Atelier Nord", "atelier"),
            catalog: api::parse_catalog(&fixture(api::tests::CATALOG)["data"]),
            viewer_id: None,
        }
    }

    #[test]
    fn one_column_per_state_name_in_the_workflow_order() {
        let columns = columns(&[atelier()], |_, _| true);
        let titles: Vec<&str> = columns.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Backlog",
                "Todo",
                "In Progress",
                "In Review",
                "Bloquée",
                "Done",
                "Canceled"
            ]
        );
        let todo = &columns[1];
        assert_eq!(todo.key, "unstarted:todo");
        assert_eq!(todo.color, "#e2e2e2");
        assert_eq!(columns[0].color, "#bec2c8");
        let mut ids = todo.state_ids("org-atelier");
        ids.sort();
        assert_eq!(
            ids,
            ["state-jal-todo", "state-stu-todo", "state-todo"],
            "« todo » and « Todo » are one column"
        );
        assert!(todo.state_ids("org-other").is_empty());
    }

    #[test]
    fn only_the_teams_kept() {
        let columns = columns(&[atelier()], |_, team| team == "team-jal");
        let titles: Vec<&str> = columns.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(
            titles,
            ["todo", "In Progress", "In Review", "Bloquée", "Done"]
        );
    }

    #[test]
    fn finds_the_state_of_a_team_for_a_column() {
        let states = atelier().catalog.states;
        assert_eq!(
            state_for(&states, "team-jal", "unstarted:todo").map(|s| s.id.as_str()),
            Some("state-jal-todo")
        );
        assert_eq!(state_for(&states, "team-jal", "backlog:backlog"), None);
        assert_eq!(
            keys_of_team(&states, "team-jal"),
            [
                "unstarted:todo",
                "started:in progress",
                "started:in review",
                "started:bloquée",
                "completed:done"
            ]
        );
    }
}

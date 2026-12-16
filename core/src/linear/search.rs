//! The search of the Linear page: Linear is asked for the issues it keeps, as the filters do, so
//! that it reaches those not read yet.
//!
//! The words may come in any order and all have to match, in the title or the description, case
//! and accents aside. « CON-403 », « con 403 » and « 403 » also find the issue of that number.

use super::{Issue, is_identifier};
use crate::util::fold;
use serde_json::{Value, json};

/// Past these, the words are not looked at: Linear bounds how much a question can ask.
const MAX_WORDS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Term {
    /// Any word.
    Word(String),
    /// « 403 », « #403 »: also the issue of this number, in any team.
    Number(String, u32),
    /// « CON-403 », « con 403 »: the words as typed, and what they name.
    Identifier {
        words: Vec<String>,
        key: String,
        number: u32,
    },
}

/// What is typed, ready to compare. `None` when nothing is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Search {
    terms: Vec<Term>,
}

fn number(word: &str) -> Option<u32> {
    let digits = word.strip_prefix('#').unwrap_or(word);
    (!digits.is_empty() && digits.len() <= 9 && digits.chars().all(|c| c.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}

/// « CON »: what could be a team's key.
fn is_key(word: &str) -> bool {
    is_identifier(&format!("{word}-1"))
}

impl Search {
    pub fn parse(text: &str) -> Option<Self> {
        // « l'écran »: two words, whichever apostrophe either side used.
        let words: Vec<String> = text
            .split(|c: char| c.is_whitespace() || matches!(c, '\'' | '’' | 'ʼ'))
            .filter(|w| !w.is_empty())
            .take(MAX_WORDS)
            .map(str::to_string)
            .collect();
        let mut terms = Vec::new();
        let mut index = 0;
        while index < words.len() {
            let word = &words[index];
            index += 1;
            if let Some((key, digits)) = word.split_once('-')
                && is_identifier(word)
                && let Some(number) = number(digits)
            {
                terms.push(Term::Identifier {
                    words: vec![word.clone()],
                    key: key.to_string(),
                    number,
                });
            } else if is_key(word)
                && let Some(next) = words.get(index)
                && let Some(number) = number(next)
            {
                index += 1;
                terms.push(Term::Identifier {
                    words: vec![word.clone(), next.clone()],
                    key: word.clone(),
                    number,
                });
            } else if let Some(number) = number(word) {
                let digits = word.trim_start_matches('#').to_string();
                terms.push(Term::Number(digits, number));
            } else {
                terms.push(Term::Word(word.clone()));
            }
        }
        (!terms.is_empty()).then_some(Self { terms })
    }

    /// Linear's `IssueFilter` conditions, all to be met.
    pub fn conditions(&self) -> Vec<Value> {
        let holds = |word: &String| {
            [
                json!({ "title": { "containsIgnoreCaseAndAccent": word } }),
                json!({ "description": { "containsIgnoreCaseAndAccent": word } }),
            ]
        };
        self.terms
            .iter()
            .map(|term| {
                let alternatives: Vec<Value> = match term {
                    Term::Word(word) => holds(word).into(),
                    Term::Number(word, number) => holds(word)
                        .into_iter()
                        .chain([json!({ "number": { "eq": number } })])
                        .collect(),
                    Term::Identifier { words, key, number } => {
                        let named = json!({
                            "team": { "key": { "eqIgnoreCase": key } },
                            "number": { "eq": number },
                        });
                        match words.as_slice() {
                            [only] => holds(only).into_iter().chain([named]).collect(),
                            several => {
                                let each: Vec<Value> = several
                                    .iter()
                                    .map(|word| json!({ "or": holds(word) }))
                                    .collect();
                                vec![json!({ "and": each }), named]
                            }
                        }
                    }
                };
                json!({ "or": alternatives })
            })
            .collect()
    }

    /// Whether an issue already read is kept, by its title and its identifier: its description
    /// is not read with it, Linear alone knows.
    pub fn matches(&self, issue: &Issue) -> bool {
        let title = fold(&issue.title);
        let (key, digits) = issue.identifier.split_once('-').unwrap_or_default();
        let own: Option<u32> = digits.parse().ok();
        let holds = |word: &String| title.contains(&fold(word));
        self.terms.iter().all(|term| match term {
            Term::Word(word) => holds(word),
            Term::Number(word, number) => own == Some(*number) || holds(word),
            Term::Identifier {
                words,
                key: asked,
                number,
            } => {
                (own == Some(*number) && key.eq_ignore_ascii_case(asked)) || words.iter().all(holds)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linear::routing::tests::issues;

    fn kept(text: &str) -> Vec<String> {
        let search = Search::parse(text).unwrap();
        issues()
            .into_iter()
            .filter(|i| search.matches(i))
            .map(|i| i.identifier)
            .collect()
    }

    #[test]
    fn nothing_typed_is_no_search() {
        assert_eq!(Search::parse(""), None);
        assert_eq!(Search::parse("  \t "), None);
        // Typing a space asks nothing new.
        assert_eq!(Search::parse("import "), Search::parse("import"));
    }

    #[test]
    fn every_word_in_any_order_case_and_accents_aside() {
        assert_eq!(kept("STUDIO portail"), ["ELO-142"]);
        assert_eq!(kept("synthese"), ["MIR-7"]);
        assert_eq!(kept("Réponses usb"), ["ELO-143"]);
        assert!(kept("studio usb").is_empty());
        assert_eq!(Search::parse("l’écran"), Search::parse("l'écran"));
    }

    #[test]
    fn identifiers_and_numbers() {
        assert_eq!(kept("ELO-142"), ["ELO-142"]);
        assert_eq!(kept("elo 142"), ["ELO-142"]);
        assert_eq!(kept("142"), ["ELO-142"]);
        assert_eq!(kept("#142"), ["ELO-142"]);
        assert!(kept("STU-142").is_empty(), "another team's");
        assert!(kept("ELO-14").is_empty());
        assert_eq!(kept("elo 142 studio"), ["ELO-142"]);
    }

    #[test]
    fn asks_linear_the_same() {
        let conditions = |text: &str| Search::parse(text).unwrap().conditions();
        let holds = |word: &str| {
            [
                json!({ "title": { "containsIgnoreCaseAndAccent": word } }),
                json!({ "description": { "containsIgnoreCaseAndAccent": word } }),
            ]
        };
        let [title, description] = holds("import");
        assert_eq!(
            conditions("import CSV"),
            [
                json!({ "or": [title, description] }),
                json!({ "or": holds("CSV") })
            ]
        );
        let named =
            json!({ "team": { "key": { "eqIgnoreCase": "con" } }, "number": { "eq": 403 } });
        let [title, description] = holds("con-403");
        assert_eq!(
            conditions("con-403"),
            [json!({ "or": [title, description, named] })]
        );
        assert_eq!(
            conditions("con 403"),
            [json!({ "or": [
                { "and": [{ "or": holds("con") }, { "or": holds("403") }] },
                named,
            ] })]
        );
        let [title, description] = holds("403");
        assert_eq!(
            conditions("#403"),
            [json!({ "or": [title, description, { "number": { "eq": 403 } }] })]
        );
        let long = "mot ".repeat(40);
        assert_eq!(conditions(&long).len(), MAX_WORDS);
    }
}

use super::*;
use crate::usage::RateLimits;
use chrono::FixedOffset;

const MINUTE: i64 = 60 * 1000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// Monday 7 December 2026, 0:00 UTC.
const MONDAY: i64 = 1_796_601_600_000;

fn watch(steps: Vec<Step>) -> Vec<Alert> {
    let mut watch = SessionWatch::default();
    for (index, what) in steps.into_iter().enumerate() {
        watch.take(AgentStep {
            at: index as i64,
            what,
        });
    }
    watch.alerts("s")
}

fn failed(command: &str) -> Step {
    Step::CommandEnded {
        command: command.into(),
        failed: true,
    }
}

fn passed(command: &str) -> Step {
    Step::CommandEnded {
        command: command.into(),
        failed: false,
    }
}

fn edit(path: &str, before: &str, after: &str) -> Step {
    Step::FileEdited {
        path: path.into(),
        before: before.into(),
        after: after.into(),
    }
}

fn summary(tokens_before: u64) -> Step {
    Step::ContextSummarized {
        tokens_before,
        automatic: true,
    }
}

#[test]
fn ordinary_work_raises_nothing() {
    assert!(
        watch(vec![
            Step::UserMessage,
            // Try, correct, try again, then it passes.
            failed("cargo test"),
            edit("a.rs", "one", "two"),
            failed("cargo test"),
            passed("cargo test"),
            failed("cargo test"),
            // Three commands that fail, each once.
            failed("cargo clippy"),
            failed("cargo fmt --check"),
            // An attempt taken back, and many edits of one file.
            edit("b.rs", "x", "y"),
            edit("b.rs", "y", "x"),
            edit("a.rs", "two", "three"),
            edit("a.rs", "three", "four"),
            edit("a.rs", "four", "five"),
        ])
        .is_empty()
    );
}

#[test]
fn the_same_command_failing_again_and_again_is_an_alert_until_the_user_writes() {
    let mut steps = vec![
        Step::UserMessage,
        failed("cargo  test -p core"),
        failed("sed -i '' s/a/b/ a.rs; cargo test -p core"),
        // The filter's success, not the command's.
        passed("cargo test -p core | tail -5"),
        failed("cargo test -p core 2>&1"),
    ];
    let alerts = watch(steps.clone());
    assert_eq!(
        alerts,
        [Alert {
            session_id: Some("s".into()),
            kind: AlertKind::RepeatedFailure {
                command: "cargo test -p core 2>&1".into(),
                times: 3
            },
            since: 1
        }]
    );
    steps.push(Step::UserMessage);
    assert!(watch(steps).is_empty());
}

#[test]
fn a_search_that_finds_nothing_is_no_failure() {
    let steps = [
        "grep -rn total src",
        "npm run build 2>&1 | grep -i error",
        "ls dist",
    ];
    let steps = steps.iter().flat_map(|line| vec![failed(line); 4]);
    assert!(watch(steps.collect()).is_empty());
}

#[test]
fn edits_back_and_forth_in_one_file_are_an_alert() {
    let alerts = watch(vec![
        Step::UserMessage,
        edit("/w/app/a.rs", "x", "y"),
        edit("/w/app/b.rs", "y", "x"),
        edit("/w/app/a.rs", "y", "x"),
        edit("/w/app/a.rs", "x", "y"),
    ]);
    assert_eq!(
        alerts,
        [Alert {
            session_id: Some("s".into()),
            kind: AlertKind::BackAndForth {
                path: "/w/app/a.rs".into(),
                times: 2
            },
            since: 3
        }]
    );
}

#[test]
fn the_context_limit_is_never_guessed() {
    let read = |tokens| Step::ContextRead { tokens };
    // Never summarized, or once only.
    assert!(watch(vec![read(950_000)]).is_empty());
    assert!(watch(vec![summary(200_000), read(195_000)]).is_empty());
    // Two that do not agree.
    assert!(watch(vec![summary(200_000), summary(367_000), read(360_000)]).is_empty());
    // Two that agree: below the share, close, and past it (they were wrong).
    let at = |tokens| watch(vec![summary(360_000), summary(367_000), read(tokens)]).len();
    assert_eq!((at(320_000), at(335_000), at(390_000)), (0, 1, 0));
}

fn reading(period: PlanPeriod, used: f64, resets_at: i64, received_at: i64) -> Reading {
    let window = Some(RateWindow {
        used_percentage: Some(used),
        resets_at: Some(resets_at / 1000),
    });
    let mut limits = RateLimits::default();
    match period {
        PlanPeriod::FiveHours => limits.five_hour = window,
        PlanPeriod::Week => limits.seven_day = window,
    }
    Reading {
        received_at,
        limits,
    }
}

#[test]
fn a_plan_used_too_fast_is_told_with_the_hour_it_runs_out() {
    let resets = MONDAY + 14 * HOUR;
    let at = |used, elapsed: i64| {
        let now = resets - FIVE_HOURS_MS + elapsed;
        plan_alerts(&reading(PlanPeriod::FiveHours, used, resets, now), now)
    };
    // 60 % after 2 h: 100 % after 3 h 20, 1 h 40 before the reset.
    let alerts = at(60.0, 2 * HOUR);
    assert_eq!(alerts.len(), 1);
    assert_eq!(
        alerts[0].sentence_in(MONDAY, &FixedOffset::east_opt(3600).unwrap()),
        "À ce rythme, la limite des 5 heures sera atteinte vers 13:20, avant sa reprise à 15:00."
    );
    // Too early, too little used, a few minutes before the reset only, already reached.
    assert!(at(55.0, 50 * MINUTE).is_empty());
    assert!(at(45.0, 90 * MINUTE).is_empty());
    assert!(at(82.0, 4 * HOUR).is_empty());
    assert!(at(100.0, 3 * HOUR).is_empty());
    // An old reading says nothing of now.
    let now = resets - 3 * HOUR;
    let old = reading(PlanPeriod::FiveHours, 60.0, resets, now - HOUR);
    assert!(plan_alerts(&old, now).is_empty());
}

#[test]
fn five_days_of_work_before_a_weekend_raise_nothing() {
    let resets = MONDAY + 7 * DAY;
    let at = |used, now| plan_alerts(&reading(PlanPeriod::Week, used, resets, now), now);
    // 80 % on Friday evening: the weekend leaves it there.
    assert!(at(80.0, MONDAY + 5 * DAY).is_empty());
    // 80 % on Wednesday evening: used up on Thursday.
    let now = MONDAY + 3 * DAY;
    let alerts = at(80.0, now);
    assert_eq!(alerts.len(), 1);
    assert_eq!(
        alerts[0].sentence_in(now - HOUR, &FixedOffset::east_opt(0).unwrap()),
        "À ce rythme, la limite de la semaine sera atteinte demain, avant sa reprise lundi."
    );
}

#[test]
fn a_dismissed_alert_stays_hidden_and_a_new_one_shows() {
    let store = Store::open_in_memory().unwrap();
    let failure = |since| Alert {
        session_id: Some("s".into()),
        kind: AlertKind::RepeatedFailure {
            command: "npm test".into(),
            times: 3,
        },
        since,
    };
    let dismissal = |alert: &Alert| Dismissal {
        session_id: alert.session_id.clone().unwrap_or_default(),
        kind: alert.kind.as_str().into(),
        since: alert.since,
    };
    dismiss(&store, &dismissal(&failure(10)), MONDAY).unwrap();
    // It goes on failing: the same alert. After the user's next message: another one.
    assert_eq!(
        not_dismissed(&store, vec![failure(10), failure(50)]).unwrap(),
        [failure(50)]
    );

    // The plan's window, its reset read a minute apart; then the next window.
    let resets = MONDAY + 14 * HOUR;
    let pace = |resets_at| Alert {
        session_id: None,
        kind: AlertKind::PlanPace {
            period: PlanPeriod::FiveHours,
            reached_at: resets_at - HOUR,
            resets_at,
        },
        since: resets_at,
    };
    dismiss(&store, &dismissal(&pace(resets)), MONDAY).unwrap();
    let next = pace(resets + FIVE_HOURS_MS);
    assert_eq!(
        not_dismissed(&store, vec![pace(resets + MINUTE), next.clone()]).unwrap(),
        [next]
    );

    // Forgotten after a while.
    dismiss(&store, &dismissal(&failure(60)), MONDAY + 100 * DAY).unwrap();
    assert_eq!(
        not_dismissed(&store, vec![failure(10)]).unwrap(),
        [failure(10)]
    );
}

#[test]
fn each_alert_says_what_was_seen() {
    let words = |kind| {
        Alert {
            session_id: Some("s".into()),
            kind,
            since: 0,
        }
        .sentence(MONDAY)
    };
    assert_eq!(
        words(AlertKind::RepeatedFailure {
            command: "npm test\n# tout".into(),
            times: 4
        }),
        "La commande « npm test » a échoué 4 fois de suite."
    );
    assert_eq!(
        words(AlertKind::BackAndForth {
            path: r"C:\w\portail\panier.ts".into(),
            times: 2
        }),
        "Dans panier.ts, le même passage a été remplacé puis rétabli 2 fois."
    );
    assert_eq!(
        words(AlertKind::ContextNearlyFull {
            tokens: 338_000,
            limit: 367_000
        }),
        "La conversation approche de sa limite : 338\u{a0}k tokens de contexte, pour un résumé automatique vers 367\u{a0}k."
    );
}

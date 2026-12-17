//! Measures the transcript scan on this machine's Claude Code folder, read only. Ignored by
//! default: `cargo test -p mirador-core --release --test live_transcripts -- --ignored --nocapture`.

use mirador_core::conversation::MessageReader;
use mirador_core::transcript::scan::Scanner;
use mirador_core::{paths, util};
use std::time::Instant;

#[test]
#[ignore]
fn live_scan_of_this_machine() {
    let projects = paths::claude_home().join("projects");
    let ignored = vec![std::env::temp_dir(), "/tmp".into(), "/var/folders".into()];
    let mut scanner = Scanner::new(projects.clone(), &ignored);
    let now = util::now_ms();

    let started = Instant::now();
    let read = scanner.scan(now);
    let first = started.elapsed();
    let started = Instant::now();
    let again = scanner.scan(now);
    let second = started.elapsed();
    let updates = scanner.take_updates(now);
    let shown = scanner.transcripts();
    let bytes: u64 = shown.iter().map(|t| t.size).sum();
    println!(
        "transcripts of the last 7 days read: {read} (first scan {first:?}); unchanged scan: {again} read in {second:?}"
    );
    println!(
        "sessions shown: {} ({} MB of transcripts), updates: {}",
        shown.len(),
        bytes / 1_000_000,
        updates.len()
    );
    let mut states = std::collections::BTreeMap::new();
    for update in &updates {
        *states.entry(update.state.label()).or_insert(0) += 1;
    }
    println!("states: {states:?}");
    let mut rows: Vec<_> = shown
        .iter()
        .map(|t| {
            (
                (now - t.modified_at) / 1000,
                (now - t.last_activity_at()) / 1000,
                t.last,
                t.state(now).label(),
                t.entrypoint.clone().unwrap_or_default(),
                t.title.is_some(),
            )
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    for row in rows.iter().take(8) {
        println!(
            "  written {}s ago, last entry {}s ago, {:?} → {} ({}, title: {})",
            row.0, row.1, row.2, row.3, row.4, row.5
        );
    }

    if let Some(biggest) = shown.iter().max_by_key(|t| t.size) {
        let mut reader = MessageReader::default();
        let started = Instant::now();
        let messages = reader
            .read(&biggest.path, biggest.cwd.as_deref(), 100)
            .unwrap();
        let cold = started.elapsed();
        let started = Instant::now();
        reader
            .read(&biggest.path, biggest.cwd.as_deref(), 100)
            .unwrap();
        println!(
            "last 100 messages of the biggest transcript ({} MB): {} in {cold:?}, again in {:?}",
            biggest.size / 1_000_000,
            messages.len(),
            started.elapsed()
        );
    }
}

/// The alerts every transcript of this machine would have raised, replayed as it was written
/// (line by line), and the time a first reading takes: to set `alerts`' thresholds. Prints
/// counts only.
#[test]
#[ignore]
fn live_alerts_of_this_machine() {
    use mirador_core::alerts::claude_code::AlertReader;
    use std::collections::{BTreeMap, BTreeSet};
    use std::io::{BufRead, BufReader, Write};

    let projects = paths::claude_home().join("projects");
    let dir = tempfile::tempdir().unwrap();
    let mut raised: BTreeMap<&str, usize> = BTreeMap::new();
    let (mut transcripts, mut bytes, mut now_shown) = (0, 0, 0);
    let mut first_reading = std::time::Duration::ZERO;
    for folder in std::fs::read_dir(projects).unwrap().flatten() {
        let Ok(files) = std::fs::read_dir(folder.path()) else {
            continue;
        };
        for path in files.flatten().map(|f| f.path()) {
            if path.extension().is_none_or(|e| e != "jsonl") {
                continue;
            }
            transcripts += 1;
            let started = Instant::now();
            now_shown += AlertReader::default().update("s", &path).len();
            first_reading += started.elapsed();

            let copy = dir.path().join("copy.jsonl");
            let mut written = std::fs::File::create(&copy).unwrap();
            let mut source = BufReader::new(std::fs::File::open(&path).unwrap());
            let mut reader = AlertReader::default();
            let mut seen = BTreeSet::new();
            let mut line = Vec::new();
            while let Ok(read @ 1..) = source.read_until(b'\n', &mut line) {
                bytes += read;
                written.write_all(&line).unwrap();
                line.clear();
                for alert in reader.update("s", &copy) {
                    if seen.insert((alert.kind.as_str(), alert.since)) {
                        *raised.entry(alert.kind.as_str()).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    println!(
        "{transcripts} transcripts, {} MB; raised over their whole life: {raised:?}; at their end: {now_shown}; first reading of all: {first_reading:?}",
        bytes / 1_000_000
    );
}

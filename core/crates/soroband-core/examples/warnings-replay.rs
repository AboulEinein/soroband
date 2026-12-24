//! Plays the minute record of a usage database through the warnings, and prints each one it would
//! have raised: to check the thresholds against days of real use.
//!
//! The record holds a minute's lowest available memory and its highest pressure, so a memory
//! problem shorter than half a minute counts here as one that lasted the minute.
//!
//! Usage: cargo run --release --example warnings-replay -- <usage.sqlite>

use soroband_core::meter::App;
use soroband_core::resources::warnings::Warnings;
use soroband_core::resources::{AppResources, Counters, Gauges, Reading, Source, Volume};
use std::collections::BTreeMap;

fn count(row: &rusqlite::Row<'_>, column: usize) -> Option<u64> {
    let value: Option<i64> = row.get(column).unwrap();
    value.and_then(|value| u64::try_from(value).ok())
}

fn main() {
    let path = std::env::args().nth(1).expect("a usage database");
    let database =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    let mut busiest: BTreeMap<i64, Vec<(App, AppResources)>> = BTreeMap::new();
    let mut statement = database
        .prepare(
            "SELECT minute, key, name, value FROM resource_minute_apps a
             JOIN apps ON apps.id = a.app WHERE measure = 0",
        )
        .unwrap();
    let mut rows = statement.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        let app = App {
            id: row.get(1).unwrap(),
            name: row.get(2).unwrap(),
        };
        let used = AppResources {
            counters: Counters {
                cpu: count(row, 3).unwrap_or(0),
                ..Counters::default()
            },
            footprint: 0,
        };
        busiest
            .entry(row.get(0).unwrap())
            .or_default()
            .push((app, used));
    }
    let mut statement = database
        .prepare(
            "SELECT minute, pressure, memory_level, free, size FROM resource_minutes
             LEFT JOIN resource_minute_volumes USING (minute)
             WHERE volume IS NULL OR volume = '/' ORDER BY minute",
        )
        .unwrap();
    let mut rows = statement.query([]).unwrap();
    let mut warnings = Warnings::default();
    let (mut minutes, mut raised) = (0, 0);
    let mut last = 0;
    while let Some(row) = rows.next().unwrap() {
        let minute: i64 = row.get(0).unwrap();
        if minute - last > 60 {
            warnings.restart();
        }
        last = minute;
        minutes += 1;
        let gauges = Gauges {
            pressure: row.get(1).unwrap(),
            memory_level: row.get(2).unwrap(),
            ..Gauges::default()
        };
        let before = warnings.active().to_vec();
        for now in [minute, minute + 59] {
            warnings.memory(&gauges, None, now);
        }
        let volume = count(row, 3).map(|free| Volume {
            path: "/".into(),
            free,
            size: count(row, 4).unwrap_or(0),
        });
        warnings.disk(volume.as_ref(), minute);
        let reading = Reading {
            seconds: 60.0,
            apps: busiest.remove(&minute).unwrap_or_default(),
            source: Source::Coalitions,
        };
        warnings.cpu(&reading, minute + 60);
        for warning in warnings.active() {
            if !before.contains(warning) {
                raised += 1;
                println!("{warning:?}");
            }
        }
    }
    println!("{minutes} minutes, {raised} warnings");
}

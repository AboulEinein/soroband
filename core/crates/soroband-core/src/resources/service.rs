//! The resource meter in the engine's loop: the gauges at every poll, a resource read when one is
//! due ([`super::read_due`]), each local volume's free space once a minute, what these say is wrong
//! ([`super::warnings`]), and a write to the store once a minute and when the engine stops.

use super::ledger::ResourceLedger;
use super::warnings::Warnings;
use super::{AppResources, Gauges, Reading, ResourceHost, ResourceMeter, Source, Volume, read_due};
use crate::meter::App;
use crate::meter::process::SERVICES;
use crate::service::WRITE_INTERVAL;
use crate::settings::STARTUP_VOLUME;
use crate::store::{self, DAY, Store};
use std::sync::{Arc, Mutex, PoisonError};

/// Seconds between reads of the volumes' free space.
const VOLUME_INTERVAL: i64 = 60;

/// The app that used the most CPU and memory at the last read; `None` while none used any.
/// macOS & Services is left out: it is many processes, and leads most reads without naming anything
/// a person can act on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TopApps {
    /// Cores' worth of CPU time since the read before.
    pub cpu: Option<(App, f64)>,
    /// The footprint in bytes.
    pub memory: Option<(App, u64)>,
}

impl TopApps {
    fn of(reading: &Reading) -> Self {
        let largest = |value: fn(&AppResources) -> u64| {
            reading
                .apps
                .iter()
                .map(|(app, used)| (app, value(used)))
                .filter(|&(app, value)| value > 0 && app.id != SERVICES)
                .max_by_key(|&(_, value)| value)
                .map(|(app, value)| (app.clone(), value))
        };
        #[allow(clippy::cast_precision_loss)] // shown rounded
        let cores = |nanoseconds: u64| nanoseconds as f64 / 1e9 / reading.seconds;
        Self {
            // The first read is only the baseline: nothing is known per second yet.
            cpu: largest(|used| used.counters.cpu)
                .filter(|_| reading.seconds > 0.0)
                .map(|(app, nanoseconds)| (app, cores(nanoseconds))),
            memory: largest(|used| used.footprint),
        }
    }
}

#[derive(Debug)]
pub struct ResourceService<R: ResourceHost> {
    meter: ResourceMeter<R>,
    ledger: ResourceLedger,
    store: Arc<Mutex<Store>>,
    gauges: Option<Gauges>,
    /// The CPU busy share between the last two polls.
    busy: Option<f64>,
    /// The local volumes as last read.
    volumes: Vec<Volume>,
    top: TopApps,
    warnings: Warnings,
    last_read: Option<i64>,
    last_volumes: Option<i64>,
    last_write: i64,
    minutes_days: u32,
    /// Resource reads made, and the time they took.
    reads: u64,
    read_time: std::time::Duration,
}

impl<R: ResourceHost> ResourceService<R> {
    /// A service writing to `store`, keeping the minute record `minutes_days` days. `now` is the
    /// current Unix time.
    pub fn new(
        meter: ResourceMeter<R>,
        store: Arc<Mutex<Store>>,
        minutes_days: u32,
        now: i64,
    ) -> Self {
        Self {
            meter,
            ledger: ResourceLedger::default(),
            store,
            gauges: None,
            busy: None,
            volumes: Vec::new(),
            top: TopApps::default(),
            warnings: Warnings::default(),
            last_read: None,
            last_volumes: None,
            last_write: now,
            minutes_days,
            reads: 0,
            read_time: std::time::Duration::ZERO,
        }
    }

    /// Starts reading again with `meter`, after the service was kept through a stop because its
    /// last write failed: the rows that write could not store are kept for the next, and nothing
    /// of the time it did not read is booked.
    pub fn restart(&mut self, meter: ResourceMeter<R>) {
        self.meter = meter;
        self.ledger.rebase();
        self.gauges = None;
        self.busy = None;
        self.top = TopApps::default();
        self.warnings.restart();
        self.last_read = None;
        self.last_volumes = None;
    }

    pub fn set_minutes_days(&mut self, days: u32) {
        self.minutes_days = days;
    }

    /// Warns only of the problems in `words` ([`crate::settings::WARNINGS`]).
    pub fn set_warnings(&mut self, words: &[String]) {
        self.warnings.watch(words);
    }

    #[must_use]
    pub fn warnings(&self) -> &Warnings {
        &self.warnings
    }

    #[must_use]
    pub fn source(&self) -> &Source {
        self.meter.source()
    }

    /// Resource reads made since the service started, and the time they took.
    #[must_use]
    pub fn reads(&self) -> (u64, std::time::Duration) {
        (self.reads, self.read_time)
    }

    /// The gauges at the last poll.
    #[must_use]
    pub fn gauges(&self) -> Option<Gauges> {
        self.gauges
    }

    /// The CPU busy share between the last two polls; `None` before the second.
    #[must_use]
    pub fn busy(&self) -> Option<f64> {
        self.busy
    }

    /// The local volumes as last read, once a minute.
    #[must_use]
    pub fn volumes(&self) -> &[Volume] {
        &self.volumes
    }

    /// The top app per resource at the last read, which can be a minute old ([`read_due`]).
    #[must_use]
    pub fn top(&self) -> &TopApps {
        &self.top
    }

    /// Reads the gauges at Unix time `now`, the resources when a read is due, and writes once a
    /// minute has passed since the last write.
    ///
    /// # Errors
    /// When the write fails; its rows are kept for the next one.
    pub fn poll(&mut self, now: i64) -> Result<(), store::Error> {
        let gauges = self.meter.host_mut().gauges();
        let busy = self.gauges.and_then(|before| gauges.busy_since(&before));
        self.busy = busy;
        self.gauges = Some(gauges);
        self.ledger.poll(gauges, now);
        if self
            .last_volumes
            .is_none_or(|last| now - last >= VOLUME_INTERVAL)
        {
            self.last_volumes = Some(now);
            self.volumes = self.meter.host_mut().volumes();
            self.ledger.volumes(self.volumes.clone(), now);
            let startup = self.volumes.iter().find(|v| v.path == STARTUP_VOLUME);
            self.warnings.disk(startup, now);
        }
        if read_due(now, self.last_read, busy, &gauges) {
            self.last_read = Some(now);
            let started = std::time::Instant::now();
            let reading = self.meter.read(now);
            self.reads += 1;
            self.read_time += started.elapsed();
            // A read that listed nothing (a failed coalition list) says nothing about the apps.
            if !reading.apps.is_empty() {
                self.top = TopApps::of(&reading);
            }
            self.warnings.cpu(&reading, now);
            self.ledger.book(&reading, now);
        }
        self.warnings.memory(&gauges, self.top.memory.as_ref(), now);
        if now - self.last_write >= WRITE_INTERVAL {
            self.write(now, false)?;
        }
        Ok(())
    }

    /// Writes every hour row and the finished minutes (all of them when `all`), and drops the
    /// minutes older than the days kept.
    ///
    /// # Errors
    /// When the write fails; its rows are kept for the next one.
    pub fn write(&mut self, now: i64, all: bool) -> Result<(), store::Error> {
        self.last_write = now;
        if self.ledger.is_empty() {
            return Ok(());
        }
        let (hours, minutes) = self.ledger.take(now, all);
        let keep_since = now - i64::from(self.minutes_days) * DAY;
        let result = self
            .store
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .add_resources(&hours, &minutes, keep_since);
        if let Err(error) = result {
            self.ledger.restore(hours, minutes);
            return Err(error);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::Counters;
    use crate::resources::record::{RecordedProcess, RecordedRead, Recording, Replay};

    fn read(time: u64, pressure: u8, free: u64) -> RecordedRead {
        RecordedRead {
            time,
            coalitions: Some(Vec::new()),
            processes: Vec::new(),
            gauges: Gauges {
                pressure: Some(pressure),
                ..Gauges::default()
            },
            volumes: vec![
                Volume {
                    path: "/Volumes/Backup".into(),
                    free: 1,
                    size: 2,
                },
                Volume {
                    path: "/".into(),
                    free,
                    size: free * 2,
                },
            ],
        }
    }

    fn minutes(store: &Mutex<Store>) -> Vec<(i64, Option<i64>)> {
        let store = store.lock().unwrap();
        let mut statement = store
            .connection()
            .prepare(
                "SELECT minute, free FROM resource_minutes
                 LEFT JOIN resource_minute_volumes USING (minute)
                 WHERE volume IS NULL OR volume = '/' ORDER BY minute",
            )
            .unwrap();
        statement
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn polls_read_the_volumes_once_a_minute_and_write_once_a_minute() {
        let path = crate::store::tests::temp_db("resource-service");
        let store = Arc::new(Mutex::new(Store::open(&path).unwrap()));
        let reads = (0..6).map(|i| read(i, 1, 100 + i)).collect();
        let meter = ResourceMeter::trusting(Replay::new(Recording {
            timebase: (1, 1),
            reads,
        }));
        let mut service = ResourceService::new(meter, Arc::clone(&store), 7, 0);
        assert_eq!(service.gauges(), None);
        // Quiet: the first poll reads; the next reads come a minute on.
        for now in [0, 30, 59, 60, 61, 125] {
            service.poll(now).unwrap();
        }
        assert_eq!(service.gauges().unwrap().pressure, Some(1));
        assert_eq!(
            service.volumes().iter().map(|v| v.free).collect::<Vec<_>>(),
            [1, 101],
            "the volumes read at 125"
        );
        // The debug state's read count: the polls at 0, 60 and 125 read.
        assert_eq!(service.reads().0, 3);
        // Written at 60 (the minute from 0) and at 125 (the minute from 60). The volumes were read
        // at 0, 60 and 125, each before that poll's resource read moved the replay on: at 0 and 60
        // from its first read, at 125 from its second.
        assert_eq!(minutes(&store), [(0, Some(100)), (60, Some(100))]);
        service.write(130, true).unwrap();
        assert_eq!(
            minutes(&store),
            [(0, Some(100)), (60, Some(100)), (120, Some(101))]
        );
    }

    /// The menu bar's CPU reading: the busy share between the last two polls, not since the
    /// first.
    #[test]
    fn busy_is_the_share_between_the_last_two_polls() {
        let path = crate::store::tests::temp_db("resource-busy");
        let store = Arc::new(Mutex::new(Store::open(&path).unwrap()));
        let ticks = |time, busy, idle| RecordedRead {
            gauges: Gauges {
                cpu_ticks: Some([busy, 0, idle, 0]),
                ..Gauges::default()
            },
            ..read(time, 1, 100)
        };
        // The replay answers the gauges from its current read, which a resource read moves on after
        // the poll's gauges: the polls at 0, 60, 120 and 180 see reads 0, 0, 1 and 2.
        let reads = vec![ticks(0, 0, 100), ticks(1, 25, 175), ticks(2, 100, 200)];
        let meter = ResourceMeter::trusting(Replay::new(Recording {
            timebase: (1, 1),
            reads,
        }));
        let mut service = ResourceService::new(meter, Arc::clone(&store), 7, 0);
        service.poll(0).unwrap();
        assert_eq!(service.busy(), None, "one poll has no interval");
        service.poll(60).unwrap();
        assert_eq!(service.busy(), None, "no tick between the polls");
        service.poll(120).unwrap();
        // 25 busy ticks and 75 idle since the poll before.
        assert_eq!(service.busy(), Some(0.25));
        service.poll(180).unwrap();
        // 75 busy and 25 idle since the poll before, not 100 and 100 since the first.
        assert_eq!(service.busy(), Some(0.75));
    }

    /// The peek names the app behind CPU and memory: a different app may lead each, CPU is a rate
    /// over the time between the reads, and macOS & Services never leads.
    #[test]
    fn the_top_apps_lead_by_their_own_resource() {
        let app = |name: &str| App {
            id: format!("/Applications/{name}.app"),
            name: name.into(),
        };
        let used = |cpu, footprint| AppResources {
            counters: Counters {
                cpu,
                ..Counters::default()
            },
            footprint,
        };
        let mut reading = Reading {
            seconds: 10.0,
            apps: vec![
                (App::services(), used(u64::MAX, u64::MAX)),
                (app("Xcode"), used(15_000_000_000, 100)),
                (app("Docker"), used(1, 9_000)),
            ],
            source: Source::Coalitions,
        };
        let memory = Some((app("Docker"), 9_000));
        assert_eq!(
            TopApps::of(&reading),
            TopApps {
                cpu: Some((app("Xcode"), 1.5)),
                memory: memory.clone(),
            }
        );
        reading.seconds = 0.0;
        assert_eq!(
            TopApps::of(&reading),
            TopApps { cpu: None, memory },
            "the first read is only the baseline"
        );
        reading.apps = vec![(app("Idle"), used(0, 0))];
        assert_eq!(TopApps::of(&reading), TopApps::default());
    }

    /// A scripted load, read as the engine reads it: an app holding three cores, memory running
    /// out and the disk filling up each raise their warning; the quiet minutes before raise none.
    #[test]
    fn each_warning_comes_from_what_a_poll_reads() {
        use crate::resources::warnings::Kind;
        use crate::resources::{LAYOUT, RAW_WORDS};
        const MINUTE: u64 = 60_000_000_000;
        let path = crate::store::tests::temp_db("resource-warnings");
        let store = Arc::new(Mutex::new(Store::open(&path).unwrap()));
        let read = |minute: u64| {
            let busy = minute.saturating_sub(5);
            let mut raw = [0; RAW_WORDS];
            raw[LAYOUT.cpu] = 3 * MINUTE * busy + 1;
            RecordedRead {
                time: minute * MINUTE,
                coalitions: Some(vec![(7, raw)]),
                processes: vec![RecordedProcess {
                    pid: 70,
                    coalition: Some(7),
                    path: Some("/Applications/Load.app/Contents/MacOS/Load".into()),
                    responsible: None,
                    usage: Vec::new(),
                }],
                gauges: Gauges {
                    pressure: Some(if minute < 20 { 1 } else { 4 }),
                    ..Gauges::default()
                },
                volumes: vec![Volume {
                    path: "/".into(),
                    free: if minute < 25 {
                        100_000_000_000
                    } else {
                        1_000_000_000
                    },
                    size: 500_000_000_000,
                }],
            }
        };
        let meter = ResourceMeter::trusting(Replay::new(Recording {
            timebase: (1, 1),
            reads: (0..30).map(read).collect(),
        }));
        let mut service = ResourceService::new(meter, store, 7, 0);
        let mut raised: Vec<(Kind, i64)> = Vec::new();
        for minute in 0..30 {
            service.poll(minute * 60).unwrap();
            for warning in service.warnings().active() {
                if !raised.iter().any(|(kind, _)| *kind == warning.kind) {
                    raised.push((warning.kind, minute));
                }
            }
        }
        // Read 6 is the first with a busy minute behind it, so 15 the tenth. A poll sees the gauges
        // and volumes of the read before it.
        assert_eq!(
            raised,
            [(Kind::Cpu, 15), (Kind::Memory, 22), (Kind::Disk, 26)]
        );
        service.set_warnings(&["memory".into()]);
        assert_eq!(service.warnings().active().len(), 1);
    }

    /// A service kept through a stop restarts with a fresh meter: its unwritten minute is still
    /// written, and its busy share starts again rather than spanning the time it did not read.
    #[test]
    fn a_restart_keeps_the_rows_not_yet_written_and_reads_afresh() {
        let path = crate::store::tests::temp_db("resource-restart");
        let store = Arc::new(Mutex::new(Store::open(&path).unwrap()));
        let ticks = |busy, idle| RecordedRead {
            gauges: Gauges {
                cpu_ticks: Some([busy, 0, idle, 0]),
                ..Gauges::default()
            },
            ..read(0, 1, 100)
        };
        let replay = |reads| {
            ResourceMeter::trusting(Replay::new(Recording {
                timebase: (1, 1),
                reads,
            }))
        };
        let mut service =
            ResourceService::new(replay(vec![ticks(0, 100)]), Arc::clone(&store), 7, 0);
        service.poll(0).unwrap();
        service.restart(replay(vec![ticks(900, 1000)]));
        assert_eq!(service.gauges(), None);
        service.poll(3000).unwrap();
        assert_eq!(
            service.busy(),
            None,
            "no busy share across the time not read"
        );
        service.write(3100, true).unwrap();
        let written: Vec<i64> = minutes(&store).into_iter().map(|(m, _)| m).collect();
        assert_eq!(
            written,
            [0, 3000],
            "the minute from before the restart kept"
        );
    }

    #[test]
    fn nothing_is_written_before_a_minute_has_passed() {
        let path = crate::store::tests::temp_db("resource-first-minute");
        let store = Arc::new(Mutex::new(Store::open(&path).unwrap()));
        let meter = ResourceMeter::trusting(Replay::new(Recording {
            timebase: (1, 1),
            reads: vec![read(0, 1, 100)],
        }));
        let mut service = ResourceService::new(meter, Arc::clone(&store), 7, 1_000);
        service.poll(1_000).unwrap();
        service.poll(1_059).unwrap();
        assert_eq!(minutes(&store), []);
        service.poll(1_060).unwrap();
        assert_eq!(minutes(&store), [(960, Some(100))]);
    }

    #[test]
    fn the_minute_record_keeps_the_days_set() {
        let path = crate::store::tests::temp_db("resource-days");
        let store = Arc::new(Mutex::new(Store::open(&path).unwrap()));
        let reads = (0..3).map(|i| read(i, 1, 100)).collect();
        let meter = ResourceMeter::trusting(Replay::new(Recording {
            timebase: (1, 1),
            reads,
        }));
        let mut service = ResourceService::new(meter, Arc::clone(&store), 7, 0);
        service.poll(0).unwrap();
        service.write(60, false).unwrap();
        assert_eq!(minutes(&store).len(), 1);
        // Two days on, with one day kept: the minute from 0 goes.
        service.set_minutes_days(1);
        service.poll(2 * DAY).unwrap();
        service.write(2 * DAY + 60, false).unwrap();
        assert_eq!(minutes(&store), [(2 * DAY, Some(100))]);
    }
}

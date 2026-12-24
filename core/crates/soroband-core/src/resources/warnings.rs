//! What is wrong with the Mac now: memory running low, the start-up disk nearly full, an app that
//! has held the CPU for minutes. [`Warnings`] is fed what the resource service reads anyway and
//! reads nothing itself.

use super::{Gauges, Reading, Volume};
use crate::meter::App;
use crate::meter::process::SERVICES;
use std::collections::HashMap;

/// Seconds memory has to stay low before it is a warning.
const MEMORY_SECONDS: i64 = 30;
/// Two polls further apart than this are not one stretch: the Mac slept between them.
const MEMORY_GAP: i64 = 60;
/// `kern.memorystatus_vm_pressure_level` when memory is critical. The level below it is no
/// warning: a Mac doing heavy work can sit there for half an hour with nothing wrong.
const PRESSURE_CRITICAL: u8 = 4;
/// Percent of memory available below which it is low, and from which it no longer is.
const MEMORY_LOW: u8 = 15;
const MEMORY_FINE: u8 = 20;

/// The start-up disk is nearly full with less free than this, or than a twentieth of a small disk.
const DISK_LOW: u64 = 10_000_000_000;

/// Cores' worth of CPU time, averaged over each [`CPU_WINDOW`], that count as holding the CPU.
const CPU_CORES: f64 = 2.0;
/// Seconds an app has to hold it.
const CPU_SECONDS: f64 = 600.0;
/// Seconds an app's CPU time is averaged over: reads come every few seconds on a busy Mac, and
/// one quiet read in a build does not end it.
const CPU_WINDOW: f64 = 60.0;

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

/// In order of urgency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Memory,
    Disk,
    Cpu,
}

impl Kind {
    /// The word of [`crate::settings::WARNINGS`] that turns it on.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Disk => "disk",
            Self::Cpu => "cpu",
        }
    }

    /// Seconds after a notification during which the same problem coming back sends none.
    fn quiet(self) -> i64 {
        match self {
            Self::Memory => HOUR,
            Self::Disk | Self::Cpu => DAY,
        }
    }
}

/// A problem that lasts.
#[derive(Debug, Clone, PartialEq)]
pub struct Warning {
    pub kind: Kind,
    /// Unix time it began.
    pub since: i64,
    /// The app holding the CPU, with its cores' worth, or the one using the most memory, with its
    /// bytes, when the warning was raised.
    pub app: Option<(App, f64)>,
    /// Bytes free on the start-up disk when the warning was raised, for [`Kind::Disk`].
    pub free: Option<u64>,
    /// Whether to send a notification: false for a problem that came back soon after its last.
    pub notify: bool,
}

/// An app at or above [`CPU_CORES`] in every window so far.
#[derive(Debug)]
struct Streak {
    app: App,
    seconds: f64,
    nanoseconds: u64,
}

#[derive(Debug)]
pub struct Warnings {
    on: Vec<Kind>,
    active: Vec<Warning>,
    /// Goes up with each change of `active`.
    revision: u64,
    memory_low_since: Option<i64>,
    /// The last poll that found memory low.
    memory_low_at: i64,
    /// The window being filled: its seconds, and each app's CPU time in it.
    window: f64,
    used: HashMap<App, u64>,
    streaks: Vec<Streak>,
    /// When each problem last sent a notification.
    notified: HashMap<(Kind, Option<String>), i64>,
}

impl Default for Warnings {
    fn default() -> Self {
        Self {
            on: vec![Kind::Memory, Kind::Disk, Kind::Cpu],
            active: Vec::new(),
            revision: 0,
            memory_low_since: None,
            memory_low_at: 0,
            window: 0.0,
            used: HashMap::new(),
            streaks: Vec::new(),
            notified: HashMap::new(),
        }
    }
}

impl Warnings {
    /// The problems now, the most urgent first.
    #[must_use]
    pub fn active(&self) -> &[Warning] {
        &self.active
    }

    /// A number that changes with [`Self::active`]; 0 while nothing is wrong.
    #[must_use]
    pub fn revision(&self) -> u64 {
        if self.active.is_empty() {
            0
        } else {
            self.revision
        }
    }

    /// Watches only for the kinds in `words` ([`Kind::word`]).
    pub fn watch(&mut self, words: &[String]) {
        self.on = [Kind::Memory, Kind::Disk, Kind::Cpu]
            .into_iter()
            .filter(|kind| words.iter().any(|word| word == kind.word()))
            .collect();
        let (on, count) = (&self.on, self.active.len());
        self.active.retain(|warning| on.contains(&warning.kind));
        if self.active.len() != count {
            self.revision += 1;
        }
        if !on.contains(&Kind::Memory) {
            self.memory_low_since = None;
        }
        if !on.contains(&Kind::Cpu) {
            self.forget_cpu();
        }
    }

    /// Forgets every problem and what led to it, after a time nothing was read. What was notified
    /// stays known.
    pub fn restart(&mut self) {
        self.active.clear();
        self.memory_low_since = None;
        self.forget_cpu();
    }

    fn forget_cpu(&mut self) {
        self.window = 0.0;
        self.used.clear();
        self.streaks.clear();
    }

    /// Each poll's gauges; `top` is the app using the most memory.
    pub fn memory(&mut self, gauges: &Gauges, top: Option<&(App, u64)>, now: i64) {
        if !self.on.contains(&Kind::Memory) {
            return;
        }
        let critical = gauges.pressure == Some(PRESSURE_CRITICAL);
        let below = |percent| gauges.memory_level.is_some_and(|level| level < percent);
        if self.is_active(Kind::Memory) {
            if !critical && !below(MEMORY_FINE) {
                self.memory_low_since = None;
                self.clear(Kind::Memory);
            }
            return;
        }
        if !critical && !below(MEMORY_LOW) {
            self.memory_low_since = None;
            return;
        }
        if !(0..=MEMORY_GAP).contains(&(now - self.memory_low_at)) {
            self.memory_low_since = None;
        }
        self.memory_low_at = now;
        let since = *self.memory_low_since.get_or_insert(now);
        if now - since >= MEMORY_SECONDS {
            #[allow(clippy::cast_precision_loss)] // shown rounded
            let app = top.map(|(app, bytes)| (app.clone(), *bytes as f64));
            self.raise(Kind::Memory, since, app, None, now);
        }
    }

    /// The start-up disk, each time the volumes are read.
    pub fn disk(&mut self, startup: Option<&Volume>, now: i64) {
        let Some(volume) = startup.filter(|v| v.size > 0 && self.on.contains(&Kind::Disk)) else {
            return;
        };
        let low = DISK_LOW.min(volume.size / 20);
        if self.is_active(Kind::Disk) {
            if volume.free >= low + low / 4 {
                self.clear(Kind::Disk);
            }
        } else if volume.free < low {
            self.raise(Kind::Disk, now, None, Some(volume.free), now);
        }
    }

    /// Each resource read. macOS & Services is left out: nobody can quit it.
    pub fn cpu(&mut self, reading: &Reading, now: i64) {
        if !self.on.contains(&Kind::Cpu) || reading.seconds <= 0.0 {
            return;
        }
        self.window += reading.seconds;
        for (app, used) in &reading.apps {
            if used.counters.cpu == 0 || app.id == SERVICES {
                continue;
            }
            if let Some(sum) = self.used.get_mut(app) {
                *sum = sum.saturating_add(used.counters.cpu);
            } else {
                self.used.insert(app.clone(), used.counters.cpu);
            }
        }
        if self.window >= CPU_WINDOW {
            self.end_window(now);
        }
    }

    fn end_window(&mut self, now: i64) {
        let seconds = std::mem::take(&mut self.window);
        let mut before = std::mem::take(&mut self.streaks);
        for (app, nanoseconds) in self.used.drain() {
            if cores(nanoseconds, seconds) < CPU_CORES {
                continue;
            }
            let at = before.iter().position(|streak| streak.app == app);
            let mut streak = at.map_or(
                Streak {
                    app,
                    seconds: 0.0,
                    nanoseconds: 0,
                },
                |at| before.swap_remove(at),
            );
            streak.seconds += seconds;
            streak.nanoseconds = streak.nanoseconds.saturating_add(nanoseconds);
            self.streaks.push(streak);
        }
        let count = self.active.len();
        let streaks = &self.streaks;
        self.active.retain(|warning| {
            warning.kind != Kind::Cpu
                || streaks
                    .iter()
                    .any(|s| warning.app.as_ref().is_some_and(|(app, _)| *app == s.app))
        });
        if self.active.len() != count {
            self.revision += 1;
        }
        let long: Vec<(App, f64, i64)> = streaks
            .iter()
            .filter(|s| s.seconds >= CPU_SECONDS)
            .filter(|s| !self.holds_cpu(&s.app))
            .map(|s| {
                #[allow(clippy::cast_possible_truncation)] // whole seconds of a streak
                let since = now - s.seconds as i64;
                (s.app.clone(), cores(s.nanoseconds, s.seconds), since)
            })
            .collect();
        for (app, cores, since) in long {
            self.raise(Kind::Cpu, since, Some((app, cores)), None, now);
        }
    }

    fn holds_cpu(&self, app: &App) -> bool {
        self.active
            .iter()
            .any(|w| w.kind == Kind::Cpu && w.app.as_ref().is_some_and(|(a, _)| a == app))
    }

    fn is_active(&self, kind: Kind) -> bool {
        self.active.iter().any(|warning| warning.kind == kind)
    }

    fn clear(&mut self, kind: Kind) {
        self.active.retain(|warning| warning.kind != kind);
        self.revision += 1;
    }

    fn raise(
        &mut self,
        kind: Kind,
        since: i64,
        app: Option<(App, f64)>,
        free: Option<u64>,
        now: i64,
    ) {
        self.notified
            .retain(|(kind, _), at| now - *at < kind.quiet());
        // Only a CPU warning is about its app: whichever app uses the most memory, it is the same
        // memory that is low.
        let about = app
            .as_ref()
            .filter(|_| kind == Kind::Cpu)
            .map(|(app, _)| app.id.clone());
        let notify = !self.notified.contains_key(&(kind, about.clone()));
        if notify {
            self.notified.insert((kind, about), now);
        }
        self.active.push(Warning {
            kind,
            since,
            app,
            free,
            notify,
        });
        self.active.sort_by_key(|warning| warning.kind);
        self.revision += 1;
    }
}

fn cores(nanoseconds: u64, seconds: f64) -> f64 {
    #[allow(clippy::cast_precision_loss)] // compared with whole cores, and shown rounded
    let used = nanoseconds as f64;
    used / 1e9 / seconds
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::{AppResources, Counters, Source};

    const GB: u64 = 1_000_000_000;

    fn app(name: &str) -> App {
        App {
            id: format!("/Applications/{name}.app"),
            name: name.into(),
        }
    }

    fn gauges(pressure: u8, level: u8) -> Gauges {
        Gauges {
            pressure: Some(pressure),
            memory_level: Some(level),
            ..Gauges::default()
        }
    }

    fn startup(free: u64, size: u64) -> Volume {
        Volume {
            path: "/".into(),
            free,
            size,
        }
    }

    /// `apps` using that many cores' worth for `seconds`.
    fn reading(seconds: f64, apps: &[(&App, f64)]) -> Reading {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let apps = apps
            .iter()
            .map(|&(app, cores)| {
                let used = AppResources {
                    counters: Counters {
                        cpu: (cores * seconds * 1e9) as u64,
                        ..Counters::default()
                    },
                    footprint: 0,
                };
                (app.clone(), used)
            })
            .collect();
        Reading {
            seconds,
            apps,
            source: Source::Coalitions,
        }
    }

    fn kinds(warnings: &Warnings) -> Vec<Kind> {
        warnings.active().iter().map(|w| w.kind).collect()
    }

    /// The kernel's "warning" pressure lasts for half an hour at a time on a busy Mac that works
    /// fine: 233 minutes of a recorded week, with 30 percent or more available throughout.
    #[test]
    fn memory_under_pressure_but_not_critical_is_no_warning() {
        let mut warnings = Warnings::default();
        for now in 0..3600 {
            warnings.memory(&gauges(2, 30), None, now);
        }
        assert_eq!(warnings.active(), []);
        assert_eq!(warnings.revision(), 0);
    }

    /// One low poll before the lid closes and one after it opens, or a clock set anew, say nothing
    /// about the time between them.
    #[test]
    fn memory_low_on_both_sides_of_a_sleep_or_a_clock_change_is_no_warning() {
        for later in [100 + 8 * 3600, 100 - 3600] {
            let mut warnings = Warnings::default();
            warnings.memory(&gauges(4, 5), None, 100);
            warnings.memory(&gauges(4, 5), None, later);
            assert_eq!(warnings.active(), []);
            warnings.memory(&gauges(4, 5), None, later + 30);
            assert_eq!(warnings.active()[0].since, later);
        }
    }

    #[test]
    fn memory_low_for_half_a_minute_warns_and_names_the_app_using_the_most() {
        let docker = (app("Docker"), 9_000);
        for low in [gauges(4, 40), gauges(2, 14)] {
            let mut warnings = Warnings::default();
            warnings.memory(&low, Some(&docker), 100);
            warnings.memory(&low, Some(&docker), 129);
            assert_eq!(warnings.active(), [], "a spike");
            warnings.memory(&gauges(2, 40), Some(&docker), 129);
            warnings.memory(&low, Some(&docker), 131);
            assert_eq!(warnings.active(), [], "the half minute starts again");
            warnings.memory(&low, Some(&docker), 161);
            assert_eq!(
                warnings.active(),
                [Warning {
                    kind: Kind::Memory,
                    since: 131,
                    app: Some((app("Docker"), 9_000.0)),
                    free: None,
                    notify: true,
                }]
            );
            let raised = warnings.revision();
            assert_ne!(raised, 0);
            warnings.memory(&gauges(2, 19), Some(&docker), 200);
            assert_eq!(warnings.revision(), raised, "not over at the first percent");
            warnings.memory(&gauges(2, 20), Some(&docker), 205);
            assert_eq!(warnings.active(), []);
            assert_eq!(warnings.revision(), 0);
        }
    }

    #[test]
    fn memory_low_again_within_the_hour_warns_without_another_notification() {
        let mut warnings = Warnings::default();
        let mut low_at = |now| {
            warnings.memory(&gauges(1, 80), None, now);
            warnings.memory(&gauges(4, 10), None, now);
            warnings.memory(&gauges(4, 10), None, now + 30);
            warnings.active()[0].notify
        };
        assert!(low_at(0));
        assert!(!low_at(1_800));
        assert!(low_at(3_700));
    }

    #[test]
    fn the_startup_disk_nearly_full_warns_until_there_is_room_again() {
        let mut warnings = Warnings::default();
        warnings.disk(Some(&startup(10 * GB, 1_000 * GB)), 0);
        assert_eq!(warnings.active(), []);
        warnings.disk(Some(&startup(9 * GB, 1_000 * GB)), 60);
        assert_eq!(warnings.active()[0].kind, Kind::Disk);
        assert_eq!(warnings.active()[0].free, Some(9 * GB));
        // Going back and forth over the line is one warning.
        warnings.disk(Some(&startup(11 * GB, 1_000 * GB)), 120);
        warnings.disk(None, 180);
        assert_eq!(warnings.active().len(), 1);
        warnings.disk(Some(&startup(13 * GB, 1_000 * GB)), 240);
        assert_eq!(warnings.active(), []);
        // A small disk is not nearly full with a tenth of it free.
        warnings.disk(Some(&startup(6 * GB, 60 * GB)), 300);
        assert_eq!(warnings.active(), []);
        warnings.disk(Some(&startup(2 * GB, 60 * GB)), 360);
        assert_eq!(kinds(&warnings), [Kind::Disk]);
        assert!(!warnings.active()[0].notify, "once a day");
    }

    #[test]
    fn an_app_holding_two_cores_for_ten_minutes_warns_until_it_stops() {
        let (xcode, chrome) = (app("Xcode"), app("Chrome"));
        let mut warnings = Warnings::default();
        for minute in 1..10 {
            warnings.cpu(
                &reading(60.0, &[(&xcode, 3.0), (&chrome, 1.9)]),
                minute * 60,
            );
        }
        assert_eq!(warnings.active(), [], "nine minutes");
        warnings.cpu(&reading(60.0, &[(&xcode, 3.0), (&chrome, 1.9)]), 600);
        let [warning] = warnings.active() else {
            panic!("{:?}", warnings.active())
        };
        assert_eq!((warning.kind, warning.since), (Kind::Cpu, 0));
        let (by, cores) = warning.app.as_ref().unwrap();
        assert_eq!(*by, xcode);
        assert!((cores - 3.0).abs() < 1e-6);
        let raised = warnings.revision();
        warnings.cpu(&reading(60.0, &[(&xcode, 2.5)]), 660);
        assert_eq!(warnings.revision(), raised, "still the same warning");
        warnings.cpu(&reading(60.0, &[(&xcode, 1.0)]), 720);
        assert_eq!(warnings.active(), []);
        // The next ten minutes the same day show in the peek but send nothing.
        for minute in 13..23 {
            warnings.cpu(&reading(60.0, &[(&xcode, 3.0)]), minute * 60);
        }
        assert!(!warnings.active()[0].notify);
    }

    /// A busy Mac is read every few seconds, where a build dips between its steps.
    #[test]
    fn a_dip_shorter_than_a_minute_does_not_end_the_ten_minutes() {
        let xcode = app("Xcode");
        let mut warnings = Warnings::default();
        for read in 1..=120 {
            let cores = if read % 6 == 0 { 0.0 } else { 3.0 };
            warnings.cpu(&reading(5.0, &[(&xcode, cores)]), read * 5);
        }
        assert_eq!(kinds(&warnings), [Kind::Cpu]);
    }

    #[test]
    fn macos_and_services_never_warns() {
        let mut warnings = Warnings::default();
        for minute in 1..=60 {
            warnings.cpu(&reading(60.0, &[(&App::services(), 8.0)]), minute * 60);
        }
        assert_eq!(warnings.active(), []);
    }

    #[test]
    fn the_most_urgent_problem_comes_first_and_a_kind_turned_off_goes() {
        let xcode = app("Xcode");
        let mut warnings = Warnings::default();
        for minute in 1..=10 {
            warnings.cpu(&reading(60.0, &[(&xcode, 3.0)]), minute * 60);
        }
        warnings.disk(Some(&startup(GB, 1_000 * GB)), 600);
        warnings.memory(&gauges(4, 5), None, 600);
        warnings.memory(&gauges(4, 5), None, 630);
        assert_eq!(kinds(&warnings), [Kind::Memory, Kind::Disk, Kind::Cpu]);
        let raised = warnings.revision();
        warnings.watch(&["disk".into()]);
        assert_ne!(warnings.revision(), raised);
        assert_eq!(kinds(&warnings), [Kind::Disk]);
        warnings.memory(&gauges(4, 5), None, 700);
        warnings.memory(&gauges(4, 5), None, 730);
        warnings.cpu(&reading(900.0, &[(&xcode, 3.0)]), 1_600);
        assert_eq!(kinds(&warnings), [Kind::Disk]);
    }
}

//! The `soroband` command against a database and settings file in a temporary data directory
//! (`SOROBAND_DATA_DIR`), as the app leaves them.

use serde_json::{Value, json};
use soroband_core::day::{hour_start, now};
use soroband_core::meter::{App, Bytes};
use soroband_core::store::{AppUsage, InterfaceUsage, NetworkKind, Store};
use std::ffi::{CString, c_char, c_int};
use std::path::{Path, PathBuf};
use std::process::Output;

const H: i64 = 3600;

fn data_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("soroband-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn soroband(dir: &Path, args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_soroband"))
        .args(args)
        .env("SOROBAND_DATA_DIR", dir)
        .output()
        .unwrap()
}

fn json_of(output: &Output) -> Value {
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn app(name: &str) -> App {
    App {
        id: format!("/Applications/{name}.app"),
        name: name.into(),
    }
}

/// Two networks with usage in the current hour, and Home with older usage two days ago that
/// "today" must leave out whatever the reset hour.
fn seed(dir: &Path) -> (i64, i64) {
    let mut store = Store::open(&dir.join("usage.sqlite")).unwrap();
    let home = store
        .join_network("wifi:Home", "Home", NetworkKind::Wifi)
        .unwrap()
        .id;
    let phone = store
        .join_network("wifi:iPhone", "iPhone", NetworkKind::Hotspot)
        .unwrap()
        .id;
    let hour = hour_start(now());
    let row = |hour, network, name: &str, rx, tx| AppUsage {
        hour,
        network,
        app: app(name),
        bytes: Bytes { rx, tx },
    };
    store
        .add(
            &[
                row(hour, home, "Safari", 3_000, 300),
                row(hour, home, "Mail", 1_000, 100),
                row(hour, phone, "Mail", 500, 50),
                row(hour - 48 * H, home, "Safari", 9_999_999, 0),
            ],
            &[
                InterfaceUsage {
                    hour,
                    network: home,
                    bytes: Bytes { rx: 4_400, tx: 450 },
                },
                InterfaceUsage {
                    hour,
                    network: phone,
                    bytes: Bytes { rx: 560, tx: 60 },
                },
            ],
        )
        .unwrap();
    (home, phone)
}

/// An empty `SOROBAND_DATA_DIR` is unset, as the app reads it: the command uses the Debug app's
/// directory under `HOME`, not the working directory.
#[test]
fn an_empty_data_dir_variable_means_the_default_directory() {
    let home = data_dir("empty-dir-home");
    let cwd = data_dir("empty-dir-cwd");
    let default = home.join("Library/Application Support/Soroband Debug");
    std::fs::create_dir_all(&default).unwrap();
    std::fs::write(default.join("settings.json"), r#"{ "reset_hour": 4 }"#).unwrap();
    std::fs::write(cwd.join("settings.json"), r#"{ "reset_hour": 9 }"#).unwrap();
    let get = std::process::Command::new(env!("CARGO_BIN_EXE_soroband"))
        .args(["config", "get", "reset_hour"])
        .env("SOROBAND_DATA_DIR", "")
        .env("HOME", &home)
        .current_dir(&cwd)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&get.stdout), "4\n", "{get:?}");
}

#[test]
fn today_reports_each_network_and_the_total() {
    let dir = data_dir("today");
    let (home, phone) = seed(&dir);
    let today = json_of(&soroband(&dir, &["today", "--json"]));
    assert_eq!(today["reset_hour"], 0);
    assert_eq!(
        today["networks"],
        json!([
            { "id": home, "name": "Home", "kind": "wifi",
              "apps": { "rx": 4_000, "tx": 400 }, "interfaces": { "rx": 4_400, "tx": 450 } },
            { "id": phone, "name": "iPhone", "kind": "hotspot",
              "apps": { "rx": 500, "tx": 50 }, "interfaces": { "rx": 560, "tx": 60 } },
        ])
    );
    assert_eq!(
        today["total"],
        json!({ "apps": { "rx": 4_500, "tx": 450 }, "interfaces": { "rx": 4_960, "tx": 510 } })
    );
    let text = soroband(&dir, &["today"]);
    assert!(text.status.success());
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(text.contains("iPhone"), "{text}");
    assert!(text.contains("All networks"), "{text}");
}

#[test]
fn apps_lists_todays_apps_on_the_named_network() {
    let dir = data_dir("apps");
    let (home, _) = seed(&dir);
    let apps = json_of(&soroband(&dir, &["apps", "--network", "home", "--json"]));
    assert_eq!(
        apps["network"],
        json!({ "id": home, "name": "Home", "kind": "wifi" })
    );
    assert_eq!(
        apps["apps"],
        json!([
            { "id": "/Applications/Safari.app", "name": "Safari", "rx": 3_000, "tx": 300 },
            { "id": "/Applications/Mail.app", "name": "Mail", "rx": 1_000, "tx": 100 },
        ])
    );
    // Without --network: every network, Mail's two rows summed.
    let all = json_of(&soroband(&dir, &["apps", "--json"]));
    assert_eq!(all["network"], Value::Null);
    assert_eq!(
        all["apps"][1],
        json!({ "id": "/Applications/Mail.app", "name": "Mail", "rx": 1_500, "tx": 150 })
    );

    // Bytes booked while no network was identified.
    let mut store = Store::open(&dir.join("usage.sqlite")).unwrap();
    let row = AppUsage {
        hour: hour_start(now()),
        network: 0,
        app: app("Mail"),
        bytes: Bytes { rx: 70, tx: 7 },
    };
    store.add(&[row], &[]).unwrap();
    let nowhere = json_of(&soroband(&dir, &["apps", "--network", "0", "--json"]));
    assert_eq!(
        nowhere["network"],
        json!({ "id": 0, "name": "Unknown network", "kind": null })
    );
    assert_eq!(
        nowhere["apps"],
        json!([{ "id": "/Applications/Mail.app", "name": "Mail", "rx": 70, "tx": 7 }])
    );

    let unknown = soroband(&dir, &["apps", "--network", "Cafe"]);
    assert!(!unknown.status.success());
    let message = String::from_utf8(unknown.stderr).unwrap();
    assert!(
        message.contains(r#"known networks: "Home", "iPhone""#),
        "{message}"
    );
}

#[test]
fn today_without_a_database_says_the_app_has_not_run() {
    let dir = data_dir("empty");
    let output = soroband(&dir, &["today", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8(output.stderr).unwrap();
    assert!(message.contains("no usage recorded yet"), "{message}");
}

#[test]
fn today_and_apps_refuse_an_unreadable_settings_file() {
    // The running app keeps the reset hour it last read, so guessing hour 0 would count a
    // different day from the one the app shows.
    let dir = data_dir("usage-unreadable");
    seed(&dir);
    std::fs::write(dir.join("settings.json"), "{ reset_hour: 4").unwrap();
    for args in [&["today", "--json"][..], &["apps", "--json"]] {
        let output = soroband(&dir, args);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
        assert!(output.stdout.is_empty(), "{args:?}: {output:?}");
        let message = String::from_utf8(output.stderr).unwrap();
        assert!(
            message.contains("set each value again with `soroband config set`"),
            "{message}"
        );
    }
}

unsafe extern "C" {
    fn notify_register_check(name: *const c_char, token: *mut c_int) -> u32;
    fn notify_check(token: c_int, check: *mut c_int) -> u32;
    fn notify_cancel(token: c_int) -> u32;
    fn notify_post(name: *const c_char) -> u32;
}

/// Whether the notification was posted since the last call, like the app's listener sees it.
///
/// `notify_post` only queues a post for `notifyd`, so a command can exit before its post is
/// delivered. Each check first posts a fence of the listener's own and waits until it is
/// delivered: `notifyd` delivers posts in the order they were queued, so every post queued
/// before the fence has been delivered too.
struct Listener {
    token: c_int,
    fence_name: CString,
    fence: c_int,
}

fn register(name: &CString) -> c_int {
    let mut token = 0;
    // SAFETY: valid string and output pointer.
    let status = unsafe { notify_register_check(name.as_ptr(), &raw mut token) };
    assert_eq!(status, 0);
    // The first check after registering always reports a post.
    check(token);
    token
}

fn check(token: c_int) -> bool {
    let mut check = 0;
    // SAFETY: valid token and output pointer.
    assert_eq!(unsafe { notify_check(token, &raw mut check) }, 0);
    check != 0
}

impl Listener {
    fn new(name: &str) -> Self {
        let fence_name = CString::new(format!("{name}.test-fence.{}", std::process::id())).unwrap();
        Self {
            token: register(&CString::new(name).unwrap()),
            fence: register(&fence_name),
            fence_name,
        }
    }

    fn posted(&self) -> bool {
        // SAFETY: valid string.
        assert_eq!(unsafe { notify_post(self.fence_name.as_ptr()) }, 0);
        // Only bounds a hang: a delivered fence ends the wait, within milliseconds.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !check(self.fence) {
            assert!(
                std::time::Instant::now() < deadline,
                "notifyd did not deliver the fence"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        check(self.token)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // SAFETY: tokens from notify_register_check.
        unsafe {
            notify_cancel(self.token);
            notify_cancel(self.fence);
        }
    }
}

/// The notification a test build of the command (a debug build) posts for data directory `dir`:
/// its own name, so a test run never reaches a running Debug app.
fn settings_changed(dir: &Path) -> String {
    format!(
        "io.github.abouleinein.soroband.debug.settings-changed:{}",
        dir.display()
    )
}

/// Held by the tests that watch the notification, so one test's post is not seen by another.
static NOTIFICATIONS: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn config_set_saves_the_value_and_tells_the_app() {
    let _serial = NOTIFICATIONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = data_dir("config-set");
    let listener = Listener::new(&settings_changed(&dir));
    let set = soroband(&dir, &["config", "set", "reset_hour", "4"]);
    assert!(set.status.success(), "{set:?}");
    assert_eq!(String::from_utf8(set.stdout).unwrap(), "reset_hour = 4\n");
    assert!(listener.posted(), "the app was not notified");
    let saved = std::fs::read_to_string(dir.join("settings.json")).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&saved).unwrap(),
        json!({ "reset_hour": 4 })
    );

    let get = soroband(&dir, &["config", "get", "reset_hour"]);
    assert_eq!(String::from_utf8(get.stdout).unwrap(), "4\n");
    let described = json_of(&soroband(&dir, &["config", "get", "reset_hour", "--json"]));
    assert_eq!(described["value"], 4);
    assert_eq!(described["is_default"], false);
    assert_eq!(described["default"], 0);
    assert_eq!(
        (described["min"].clone(), described["max"].clone()),
        (json!(0), json!(23))
    );
    // `today` counts from the new reset hour.
    seed(&dir);
    assert_eq!(
        json_of(&soroband(&dir, &["today", "--json"]))["reset_hour"],
        4
    );
}

#[test]
fn config_set_refuses_a_bad_value_and_leaves_the_file_alone() {
    let _serial = NOTIFICATIONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = data_dir("config-bad");
    assert!(
        soroband(&dir, &["config", "set", "reset_hour", "6"])
            .status
            .success()
    );
    let listener = Listener::new(&settings_changed(&dir));
    for (args, expected) in [
        (["config", "set", "reset_hour", "24"], "24 is outside 0-23"),
        (
            ["config", "set", "reset_hour", "noon"],
            "is not a whole number",
        ),
        (["config", "set", "reset_houre", "4"], "unknown setting"),
    ] {
        let output = soroband(&dir, &args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let message = String::from_utf8(output.stderr).unwrap();
        assert!(message.contains(expected), "{args:?}: {message}");
    }
    assert!(!listener.posted(), "a refused value notified the app");
    assert_eq!(
        soroband(&dir, &["config", "get", "reset_hour"]).stdout,
        b"6\n"
    );
}

#[test]
fn config_set_menu_bar_readings_takes_words_from_its_options() {
    let _serial = NOTIFICATIONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = data_dir("config-menu-bar");
    let described = json_of(&soroband(
        &dir,
        &["config", "get", "menu_bar_readings", "--json"],
    ));
    assert_eq!(described["type"], "list");
    assert_eq!(
        described["options"],
        json!([
            "total",
            "download",
            "upload",
            "speed_down",
            "speed_up",
            "cpu",
            "memory",
            "disk"
        ])
    );
    assert_eq!(described["max"], 4);
    assert_eq!(described["value"], "total");

    let listener = Listener::new(&settings_changed(&dir));
    let set = soroband(
        &dir,
        &["config", "set", "menu_bar_readings", "download, upload"],
    );
    assert!(set.status.success(), "{set:?}");
    assert_eq!(
        String::from_utf8(set.stdout).unwrap(),
        "menu_bar_readings = download,upload\n"
    );
    assert!(listener.posted(), "the app was not notified");
    // Printed as typed, without JSON quotes, so scripts can compare it.
    let get = soroband(&dir, &["config", "get", "menu_bar_readings"]);
    assert_eq!(String::from_utf8(get.stdout).unwrap(), "download,upload\n");
    let saved = std::fs::read_to_string(dir.join("settings.json")).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&saved).unwrap(),
        json!({ "menu_bar_readings": "download,upload" })
    );

    let bad = soroband(&dir, &["config", "set", "menu_bar_readings", "rainbow"]);
    assert_eq!(bad.status.code(), Some(2));
    assert_eq!(
        soroband(&dir, &["config", "get", "menu_bar_readings"]).stdout,
        b"download,upload\n"
    );
}

#[test]
fn config_list_shows_every_setting_with_its_schema() {
    let dir = data_dir("config-list");
    let list = json_of(&soroband(&dir, &["config", "list", "--json"]));
    let keys: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        soroband_core::settings::SCHEMA
            .iter()
            .map(|s| s.key)
            .collect::<Vec<_>>()
    );
    for setting in list.as_array().unwrap() {
        assert!(
            setting["description"]
                .as_str()
                .is_some_and(|d| !d.is_empty())
        );
        assert_eq!(setting["is_default"], true);
    }
}

#[test]
fn config_reports_an_unreadable_settings_file_without_replacing_it() {
    let dir = data_dir("config-unreadable");
    std::fs::write(dir.join("settings.json"), "{ reset_hour: 4").unwrap();
    let output = soroband(&dir, &["config", "set", "reset_hour", "5"]);
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8(output.stderr).unwrap();
    assert!(
        message.contains("set each value again with `soroband config set`"),
        "{message}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("settings.json")).unwrap(),
        "{ reset_hour: 4"
    );
}

/// Runs git in `dir`.
fn git_in(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// Runs git in the repository the command was built from.
fn git(args: &[&str]) -> String {
    git_in(Path::new(env!("CARGO_MANIFEST_DIR")), args)
}

#[test]
fn version_names_the_commit_the_command_was_built_from() {
    // The user compares this with `git rev-parse --short origin/main` to tell which build runs.
    let output = soroband(&data_dir("version"), &["version"]);
    assert!(output.status.success(), "{output:?}");
    let printed = String::from_utf8(output.stdout).unwrap();
    let rest = printed
        .strip_prefix(&format!("soroband {} (", soroband_core::version()))
        .unwrap_or_else(|| panic!("{printed}"));
    let (build, stamp) = rest
        .split_once(") · ")
        .unwrap_or_else(|| panic!("{printed}"));
    assert!(build.parse::<u64>().is_ok(), "{printed}");
    let expected = [
        git(&["rev-parse", "--short", "HEAD"]),
        git(&["branch", "--show-current"]),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" ");
    assert_eq!(stamp.trim_end(), expected);
}

/// Runs a copy of `scripts/build-stamp.sh` placed in `root`, which stamps the checkout at `root`.
fn build_stamp(root: &Path) -> String {
    let script = root.join("scripts/build-stamp.sh");
    let output = std::process::Command::new(&script).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn build_stamp_is_unknown_outside_this_checkout_and_dirty_with_untracked_files() {
    // A source archive, alone or extracted inside another project's checkout, still builds, and
    // does not take that project's commit.
    let outer = data_dir("build-stamp");
    let root = outer.join("soroband");
    std::fs::create_dir_all(root.join("scripts")).unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/build-stamp.sh"),
        root.join("scripts/build-stamp.sh"),
    )
    .unwrap();
    let unknown = "build=0\ncommit=unknown\nbranch=\n";
    assert_eq!(build_stamp(&root), unknown);
    git_in(&outer, &["init", "-q"]);
    git_in(
        &outer,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "outer",
        ],
    );
    assert_eq!(build_stamp(&root), unknown);

    // In this project's checkout, an untracked file marks the app's stamp dirty, also when git is
    // set to hide untracked files.
    let git_root = |args: &[&str]| {
        let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@t"];
        all.extend_from_slice(args);
        git_in(&root, &all)
    };
    git_root(&["init", "-q", "-b", "trunk"]);
    git_root(&["add", "-A"]);
    git_root(&["commit", "-q", "-m", "one"]);
    git_root(&["config", "status.showUntrackedFiles", "no"]);
    let head = git_root(&["rev-parse", "--short", "HEAD"]);
    assert_eq!(
        build_stamp(&root),
        format!("build=1\ncommit={head}\nbranch=trunk\n")
    );
    std::fs::write(root.join("new"), "x").unwrap();
    assert_eq!(
        build_stamp(&root),
        format!("build=1\ncommit={head}-dirty\nbranch=trunk\n")
    );
    // A status git cannot read is not taken for a clean checkout.
    std::fs::remove_file(root.join("new")).unwrap();
    std::fs::write(root.join(".git/index"), "not an index").unwrap();
    assert_eq!(
        build_stamp(&root),
        format!("build=1\ncommit={head}-dirty\nbranch=trunk\n")
    );
}

/// Resources of Mail and Xcode in the current hour, and Xcode's two days ago that today leaves
/// out; Mail's hour came from the fallback.
fn seed_resources(dir: &Path) {
    use soroband_core::resources::Counters;
    use soroband_core::resources::ledger::ResourceHour;
    let mut store = Store::open(&dir.join("usage.sqlite")).unwrap();
    let hour = hour_start(now());
    let row = |hour, name: &str, cpu: u64, footprint: u64, fallback| ResourceHour {
        hour,
        app: app(name),
        counters: Counters {
            cpu,
            billed: 0,
            read: cpu / 1_000,
            written: cpu / 100,
            energy: cpu * 2,
        },
        footprint_seconds: footprint * 60,
        seconds: 60,
        peak: footprint,
        fallback,
    };
    store
        .add_resources(
            &[
                row(hour, "Mail", 2_000_000_000, 300_000_000, true),
                row(hour, "Xcode", 9_000_000_000, 100_000_000, false),
                row(hour - 48 * H, "Xcode", 99_000_000_000, 1, false),
            ],
            &[],
            0,
        )
        .unwrap();
}

#[test]
fn apps_by_a_resource_orders_todays_apps_by_it() {
    let dir = data_dir("apps-by");
    seed_resources(&dir);
    let by_cpu = json_of(&soroband(&dir, &["apps", "--by", "cpu", "--json"]));
    let names: Vec<&str> = by_cpu["apps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Xcode", "Mail"]);
    assert_eq!(by_cpu["apps"][0]["cpu_ns"], 9_000_000_000_u64, "today only");
    assert_eq!(by_cpu["fallback"], true);
    assert_eq!(by_cpu["apps"][1]["fallback"], true);
    let by_memory = json_of(&soroband(&dir, &["apps", "--by", "memory", "--json"]));
    assert_eq!(by_memory["apps"][0]["name"], "Mail");
    assert_eq!(by_memory["apps"][0]["footprint"], 300_000_000_u64);
    let text = soroband(&dir, &["apps", "--by", "cpu"]);
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(text.contains("0:00:09"), "{text}");
    assert!(text.contains("your own processes only"), "{text}");
}

#[test]
fn apps_by_takes_a_range_of_local_dates() {
    let dir = data_dir("apps-range");
    seed_resources(&dir);
    // From long before both rows to today: Xcode's older hour is in.
    let all = json_of(&soroband(
        &dir,
        &["apps", "--by", "cpu", "--from", "2000-01-01", "--json"],
    ));
    assert_eq!(all["apps"][0]["cpu_ns"], 108_000_000_000_u64);
    let none = json_of(&soroband(
        &dir,
        &[
            "apps",
            "--by",
            "cpu",
            "--from",
            "2000-01-01",
            "--to",
            "2000-01-02",
            "--json",
        ],
    ));
    assert_eq!(none["apps"], json!([]));
    for bad in [
        &["apps", "--by", "gpu"][..],
        &["apps", "--by", "cpu", "--from", "2026-02-30"],
        &["apps", "--by", "cpu", "--network", "Home"],
    ] {
        assert_eq!(soroband(&dir, bad).status.code(), Some(2), "{bad:?}");
    }
    let backwards = soroband(
        &dir,
        &[
            "apps",
            "--by",
            "cpu",
            "--from",
            "2026-01-02",
            "--to",
            "2026-01-01",
        ],
    );
    assert!(!backwards.status.success());
    assert!(String::from_utf8_lossy(&backwards.stderr).contains("--to is before --from"));
    // Without --from the range starts today, so a past --to asks for --from rather than
    // blaming a --from the user never gave.
    let past = soroband(&dir, &["apps", "--by", "cpu", "--to", "2000-01-01"]);
    assert!(!past.status.success());
    let message = String::from_utf8_lossy(&past.stderr);
    assert!(message.contains("give --from too"), "{message}");
}

/// A walk that ended early leaves a table behind: it is not shown as the disk.
#[test]
fn disk_shows_a_finished_walk_only() {
    let dir = data_dir("disk");
    let table = |complete: u8| {
        let rows = "80000000000\t9\t\n50000000000\t2\tUsers/Shared/films\n";
        let head = format!("soroband-disk-1\t100\t200\t90000000000\t80000000000\t{complete}\t1\n");
        std::fs::write(dir.join("disk.tsv"), head + rows).unwrap();
        soroband(&dir, &["disk"])
    };
    for output in [soroband(&dir, &["disk"]), table(0)] {
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.starts_with("Not measured yet"), "{text}");
    }
    let text = String::from_utf8(table(1).stdout).unwrap();
    for line in [
        "50.00 GB  /Users/Shared",
        "10.00 GB  Snapshots and unreadable",
    ] {
        assert!(text.lines().any(|l| l.trim() == line), "{line} in {text}");
    }
    let json = json_of(&soroband(&dir, &["disk", "--json"]));
    assert_eq!(json["refreshed"], 200);
    let rows = json["rows"].as_array().unwrap();
    let row = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap();
    assert_eq!(
        row("/Users/Shared")["parts"][0]["path"],
        "/Users/Shared/films"
    );
    // The 30 GB left over, and this Mac's own system volumes.
    assert!(row("macOS")["bytes"].as_u64().unwrap() > 30_000_000_000);
}

#[test]
fn system_reports_the_gauges_now() {
    let dir = data_dir("system");
    let system = json_of(&soroband(&dir, &["system", "--json"]));
    let busy = system["cpu_busy"].as_f64().unwrap();
    assert!((0.0..=1.0).contains(&busy), "{system}");
    assert!(system["memory_used"].as_u64().unwrap() < system["memory_total"].as_u64().unwrap());
    let volumes = system["volumes"].as_array().unwrap();
    assert!(volumes.iter().any(|v| v["path"] == "/"), "{system}");
}

/// `top` measures a command this test runs: its rate for `yes` matches the rate `yes` ran at over
/// the same call, by the kernel's own count, whatever share of a core the Mac gives it.
#[test]
#[allow(clippy::cast_precision_loss)] // rates of a few seconds of CPU
fn top_finds_a_busy_command() {
    use soroband_core::resources::ResourceHost;
    use soroband_core::resources::kernel::SystemResources;
    /// Stops the busy child however the test ends, so a failed assertion leaves no core spinning.
    struct Busy(std::process::Child);
    impl Drop for Busy {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let dir = data_dir("top");
    let yes = Busy(
        std::process::Command::new("/usr/bin/yes")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut host = SystemResources::new();
    let (numer, denom) = host.timebase();
    let cpu_ns = |host: &mut SystemResources| {
        host.process_usage(yes.0.id()).unwrap().cpu * u64::from(numer) / u64::from(denom)
    };
    let before = cpu_ns(&mut host);
    let started = std::time::Instant::now();
    let top = soroband(&dir, &["top", "--for", "2", "--json"]);
    let own_rate = (cpu_ns(&mut host) - before) as f64 / started.elapsed().as_nanos() as f64;
    drop(yes);
    let top = json_of(&top);
    let seconds = top["seconds"].as_f64().unwrap();
    let yes_row = top["apps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "yes")
        .unwrap_or_else(|| panic!("yes is missing: {top}"));
    let top_rate = yes_row["cpu_ns"].as_u64().unwrap() as f64 / 1e9 / seconds;
    assert!(
        (top_rate / own_rate - 1.0).abs() < 0.15,
        "top {top_rate} of a core, yes's own {own_rate}"
    );
    assert!(["coalitions", "processes"].contains(&top["source"].as_str().unwrap()));
}

/// `top` measures for 1 to 60 seconds: none is no rate, and more holds the terminal too long.
#[test]
fn top_takes_one_to_sixty_seconds() {
    let dir = data_dir("top-args");
    for bad in [
        &["top", "--for", "0"][..],
        &["top", "--for", "61"],
        &["top", "--for", "ten"],
        &["top", "--for"],
        &["top", "--by", "gpu"],
    ] {
        assert_eq!(soroband(&dir, bad).status.code(), Some(2), "{bad:?}");
    }
    let one = soroband(&dir, &["top", "--for", "1", "--json"]);
    assert!(one.status.success(), "{one:?}");
}

/// Where no stored app's energy is above zero (a Mac whose kernel does not count it), `apps --by`
/// shows energy as unavailable: `null` in JSON and "–" in text, not a zero.
#[test]
fn apps_by_shows_uncounted_energy_as_unavailable() {
    use soroband_core::resources::Counters;
    use soroband_core::resources::ledger::ResourceHour;
    let dir = data_dir("apps-no-energy");
    let mut store = Store::open(&dir.join("usage.sqlite")).unwrap();
    let hour = hour_start(now());
    let row = |name: &str, cpu: u64| ResourceHour {
        hour,
        app: app(name),
        counters: Counters {
            cpu,
            ..Counters::default()
        },
        footprint_seconds: 0,
        seconds: 0,
        peak: 1,
        fallback: false,
    };
    store
        .add_resources(
            &[row("Mail", 2_000_000_000), row("Xcode", 1_000_000_000)],
            &[],
            0,
        )
        .unwrap();
    drop(store);
    let json = json_of(&soroband(&dir, &["apps", "--by", "cpu", "--json"]));
    let energies: Vec<&serde_json::Value> = json["apps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| &a["energy_nj"])
        .collect();
    assert_eq!(energies, [&json!(null), &json!(null)], "{json}");
    let text = String::from_utf8(soroband(&dir, &["apps", "--by", "cpu"]).stdout).unwrap();
    let mail = text.lines().find(|l| l.starts_with("Mail")).unwrap();
    assert!(mail.trim_end().ends_with('–'), "{text}");
}

use super::rows::{Bundle, rows_for};
use super::*;
use std::fs;
use std::path::PathBuf;

const MB: u64 = 1_000_000;
const GB: u64 = 1_000 * MB;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("soroband-disk-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes `megabytes` that no compression or hole can shrink on disk.
fn fill(path: &Path, megabytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let block: Vec<u8> = (0..megabytes * 1_048_576)
        .map(|i| u8::try_from((i * 31 + i / 251) % 256).unwrap())
        .collect();
    let file = File::create(path).unwrap();
    io::Write::write_all(&mut &file, &block).unwrap();
    file.sync_all().unwrap();
}

fn walk_all(root: &Path, smallest: u64) -> Folders {
    let mut scan = Scan::new(root, smallest, true);
    scan.measure("").unwrap();
    scan.folders
}

/// Whole MiB, so the few blocks of a folder's small files do not matter.
fn mib(folder: Folder) -> u64 {
    folder.bytes / 1_048_576
}

#[test]
fn a_folder_counts_what_is_under_it_and_small_ones_only_in_the_folder_holding_them() {
    let root = temp_dir("sums");
    fill(&root.join("big/inner/file"), 4);
    fill(&root.join("big/file"), 1);
    fill(&root.join("small/file"), 1);
    let folders = walk_all(&root, 3 << 20);
    assert_eq!(
        folders.keys().collect::<Vec<_>>(),
        ["", "big", "big/inner"],
        "small is under the limit"
    );
    assert_eq!(mib(folders[""]), 6);
    assert_eq!(mib(folders["big"]), 5);
    assert_eq!(mib(folders["big/inner"]), 4);
    // Three files and four folders, the root included.
    assert_eq!(folders[""].entries, 7);
}

/// Chrome keeps clones of itself that read as 120 GB when each counts in full.
#[test]
fn blocks_that_clones_or_names_share_count_once() {
    let root = temp_dir("clones");
    fill(&root.join("a/original"), 6);
    fs::create_dir(root.join("b")).unwrap();
    for name in ["one", "two"] {
        let from = CString::new(root.join("a/original").to_str().unwrap()).unwrap();
        let to = CString::new(root.join("b").join(name).to_str().unwrap()).unwrap();
        // SAFETY: valid NUL-terminated paths.
        assert_eq!(unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), 0) }, 0);
    }
    let folders = walk_all(&root, 0);
    assert_eq!(mib(folders[""]), 6, "three clones of 6 MiB");
    assert_eq!(mib(folders["b"]), 4, "two of the three");

    let root = temp_dir("links");
    fill(&root.join("a/original"), 6);
    fs::create_dir(root.join("b")).unwrap();
    fs::hard_link(root.join("a/original"), root.join("b/name")).unwrap();
    let folders = walk_all(&root, 0);
    assert_eq!(mib(folders[""]), 6);
    assert_eq!(mib(folders["b"]), 3);
}

/// Without Full Disk Access, listing these folders would put a macOS dialog on screen.
#[test]
fn without_full_access_the_folders_macos_asks_about_are_left_alone() {
    let root = temp_dir("asks");
    for folder in [
        "Documents",
        "Library/Containers/app",
        "Library/Calendars",
        "code/Documents",
        // What macOS asked about in a walk of a real disk, and what it may ask about next.
        "Library/Photos/Libraries",
        "Library/com.apple.iTunesCloud",
        "Library/Caches/com.apple.Music",
        "Library/New in the next macOS",
        "code/Trip.photoslibrary",
        "Library/Caches/pip",
    ] {
        fill(&root.join("Users/someone").join(folder).join("file"), 1);
    }
    let mut scan = Scan::new(&root, 0, false);
    scan.measure("").unwrap();
    assert!(!scan.folders.contains_key("Users/someone/Documents"));
    assert!(
        !scan
            .folders
            .contains_key("Users/someone/Library/Containers")
    );
    assert!(!scan.folders.contains_key("Users/someone/Library/Calendars"));
    let read: Vec<_> = scan
        .folders
        .keys()
        .filter_map(|p| p.strip_prefix("Users/someone/"))
        .collect();
    assert_eq!(
        read,
        [
            "Library",
            "Library/Caches",
            "Library/Caches/pip",
            "code",
            "code/Documents"
        ]
    );
    assert_eq!(mib(scan.folders[""]), 2);
    assert_eq!(mib(walk_all(&root, 0)[""]), 10);
}

#[test]
fn a_refresh_finds_what_grew_appeared_and_went_and_carries_it_up() {
    let root = temp_dir("refresh");
    for (path, size) in [("x/grows/f", 2), ("x/goes/f", 3), ("x/stays/f", 1)] {
        fill(&root.join(path), size);
    }
    let smallest = 1 << 19;
    let mut folders = walk_all(&root, smallest);
    fill(&root.join("x/grows/more"), 4);
    fill(&root.join("x/grows/new/f"), 1);
    fs::remove_dir_all(root.join("x/goes")).unwrap();
    // A twentieth of the budget is 4 entries: x, with 7, is refreshed folder by folder.
    scan::refresh(&root, &mut folders, smallest, 80, true);
    assert_eq!(
        folders.keys().collect::<Vec<_>>(),
        ["", "x", "x/grows", "x/grows/new", "x/stays"]
    );
    assert_eq!(mib(folders["x/grows"]), 7);
    assert_eq!(mib(folders["x"]), 8);
    assert_eq!(mib(folders[""]), 8);
    let fresh = walk_all(&root, smallest);
    assert_eq!(folders, fresh, "as a whole walk finds it");
}

#[test]
fn a_refresh_stops_at_its_budget_with_the_most_space_per_file_first() {
    let root = temp_dir("budget");
    fill(&root.join("dense/f"), 4);
    for i in 0..8 {
        fill(&root.join(format!("loose/{i}")), 1);
    }
    let mut folders = walk_all(&root, 0);
    fill(&root.join("dense/more"), 1);
    fill(&root.join("loose/more"), 1);
    let mut with = |budget| {
        scan::refresh(&root, &mut folders, 0, budget, true);
        (mib(folders["dense"]), mib(folders["loose"]))
    };
    // loose holds 9 entries, over a twentieth of 100.
    assert_eq!(with(100), (5, 8));
    assert_eq!(with(400), (5, 9));
}

#[test]
fn a_saved_table_reads_back_and_one_of_another_version_does_not() {
    let dir = temp_dir("file");
    assert_eq!(Table::load(&dir), None);
    let table = Table {
        walked: 5,
        refreshed: 9,
        used: 100,
        found: 80,
        complete: true,
        full_access: true,
        folders: [("", 80, 4), ("Users/a b/\u{e9}\ttab", 60, 2)]
            .map(|(path, bytes, entries)| (path.to_owned(), Folder { bytes, entries }))
            .into(),
    };
    table.save(&dir).unwrap();
    assert_eq!(Table::load(&dir), Some(table));
    let text = fs::read_to_string(dir.join(FILE_NAME)).unwrap();
    assert_eq!(
        Table::parse(&text.replace(VERSION, "soroband-disk-0")),
        None
    );
}

#[test]
fn a_walk_that_never_finished_is_not_taken_for_the_disk() {
    let (root, dir) = (temp_dir("walk"), temp_dir("walk-data"));
    fill(&root.join("a/f"), 2);
    walk(&root, &dir, 0, 7 * MB, true, false).unwrap();
    let table = Table::load(&dir).unwrap();
    assert!(table.complete);
    assert_eq!((table.used, table.found), (7 * MB, table.folders[""].bytes));

    let unfinished = Table {
        complete: false,
        ..table
    };
    assert!(unfinished.needs_walk(unfinished.walked, unfinished.used, true));
}

#[test]
fn the_disk_is_walked_again_once_refreshes_miss_too_much() {
    let table = Table {
        walked: 0,
        refreshed: 0,
        used: 500 * GB,
        found: 450 * GB,
        complete: true,
        full_access: true,
        // The refreshes since found 10 GB more.
        folders: Folders::from([(
            String::new(),
            Folder {
                bytes: 460 * GB,
                entries: 1,
            },
        )]),
    };
    let later = 2 * DAY;
    // 25 GB, a twentieth of the disk, may go unexplained.
    assert!(!table.needs_walk(later, 530 * GB, true));
    assert!(table.needs_walk(later, 540 * GB, true));
    assert!(table.needs_walk(later, 480 * GB, true), "space went unseen");
    assert!(!table.needs_walk(DAY / 2, 540 * GB, true), "at most daily");
    assert!(table.needs_walk(TOO_OLD + 1, 510 * GB, true));
    assert!(table.needs_walk(later, 510 * GB, false), "access changed");
}

#[test]
fn one_process_measures_at_a_time() {
    let dir = temp_dir("lock");
    assert!(!is_measuring(&dir));
    let file = File::create(dir.join(LOCK_NAME)).unwrap();
    assert!(take_lock(&file));
    // A process never sees its own lock: ask from another.
    // SAFETY: the child only reads the lock and leaves without unwinding.
    let child = unsafe { libc::fork() };
    if child == 0 {
        // SAFETY: ends the child at once.
        unsafe { libc::_exit(i32::from(is_measuring(&dir))) };
    }
    let mut status = 0;
    // SAFETY: waits for the child started above.
    unsafe { libc::waitpid(child, &raw mut status, 0) };
    assert_eq!(libc::WEXITSTATUS(status), 1);
}

fn table(folders: &[(&str, u64)]) -> Table {
    Table {
        complete: true,
        folders: folders
            .iter()
            .map(|&(path, bytes)| (path.to_owned(), Folder { bytes, entries: 1 }))
            .collect(),
        ..Table::default()
    }
}

fn bundles() -> Vec<Bundle> {
    [
        ("Docker", "com.docker.docker"),
        ("Google Chrome", "com.google.Chrome"),
        ("Google Drive", "com.google.drivefs"),
        ("Claude", "com.anthropic.claudefordesktop"),
        ("Spark", "com.readdle.smartemail-Mac"),
        ("Slack", "com.tinyspeck.slackmacgap"),
        ("Utilities/Tool", "org.tool.Tool"),
    ]
    .map(|(name, id)| Bundle {
        path: format!("Applications/{name}.app"),
        id: id.into(),
    })
    .into()
}

fn listed(table: &Table) -> Vec<(String, u64)> {
    rows_for(table, "Users/me", &bundles(), &[])
        .into_iter()
        .map(|row| (row.name, row.bytes))
        .collect()
}

fn named(rows: &[(&str, u64)]) -> Vec<(String, u64)> {
    rows.iter().map(|&(n, b)| (n.to_owned(), b)).collect()
}

/// Each way macOS and apps name a data folder, in one home folder.
#[test]
fn an_app_carries_its_data_wherever_it_keeps_it() {
    let table = table(&[
        ("Applications", 21),
        ("Applications/Docker.app", 2),
        ("Applications/Google Chrome.app", 1),
        ("Applications/Utilities", 18),
        ("Applications/Utilities/Tool.app", 18),
        ("Users/me/Library/Containers/com.docker.docker", 40),
        (
            "Users/me/Library/Group Containers/3L68KQB4HG.group.com.readdle.smartemail",
            11,
        ),
        ("Users/me/Library/Application Support/Claude", 9),
        ("Users/me/Library/Application Support/Google", 8),
        ("Users/me/Library/Application Support/Google/Chrome", 7),
        (
            "Users/me/Library/Caches/com.tinyspeck.slackmacgap.ShipIt",
            3,
        ),
        ("Users/me/Library/Containers/com.docker.dockerish", 4),
    ]);
    assert_eq!(
        listed(&table),
        named(&[
            ("Docker", 42),
            ("Tool", 18),
            ("Spark", 11),
            ("Claude", 9),
            ("Google Chrome", 8),
            // Not Docker's: the name only begins alike.
            ("~/Library/Containers/com.docker.dockerish", 4),
            ("Slack", 3),
            // Chrome's maker keeps two apps here: what is not Chrome's names neither.
            ("~/Library/Application Support/Google", 1),
        ])
    );
}

#[test]
fn every_byte_of_the_disk_is_in_one_row() {
    let mut table = table(&[
        ("", 200),
        ("Applications", 5),
        ("Applications/Docker.app", 4),
        ("Library", 20),
        ("Library/Developer", 12),
        ("Library/Developer/CoreSimulator", 10),
        ("System", 30),
        ("System/Library", 30),
        ("System/Library/AssetsV2", 25),
        (
            "System/Library/AssetsV2/com_apple_MobileAsset_iOSSimulatorRuntime",
            15,
        ),
        ("Users", 110),
        ("Users/me", 100),
        ("Users/me/Library", 40),
        ("Users/me/Library/pnpm", 30),
        ("Users/me/code", 50),
        ("Users/other", 8),
        ("opt", 6),
        ("private", 25),
        ("private/var", 24),
        ("private/var/folders", 20),
        ("private/var/db", 3),
    ]);
    (table.used, table.found) = (260, 200);
    // What the largest row usually is, and what would make it smaller.
    assert_eq!(listed(&table)[0].0, "Snapshots and protected folders");
    table.full_access = true;
    let rows = listed(&table);
    assert_eq!(rows.iter().map(|(_, bytes)| bytes).sum::<u64>(), 260);
    assert_eq!(
        rows,
        named(&[
            ("Snapshots and unreadable", 60),
            ("~/code", 50),
            // 4 at the root, 10 in Library, 15 in System, 2 in Users and 5 in
            // private.
            ("macOS", 36),
            ("~/Library/pnpm", 30),
            ("iOS Simulator", 25),
            ("Temporary files", 20),
            // The home folder's own 10 and its Library's.
            ("~", 10),
            ("~/Library", 10),
            ("/Users/other", 8),
            ("/opt", 6),
            ("Docker", 4),
            ("Small apps", 1),
        ])
    );
}

#[test]
fn a_folder_opens_where_its_folders_differ() {
    let table = table(&[
        ("Users/me/work", 100),
        ("Users/me/work/only", 98),
        ("Users/me/work/only/a", 50),
        ("Users/me/work/only/b", 30),
    ]);
    let rows = rows_for(&table, "Users/me", &[], &[]);
    assert_eq!(rows[0].id, "/Users/me/work");
    let parts: Vec<_> = rows[0].parts.iter().map(|p| (&*p.name, p.bytes)).collect();
    assert_eq!(parts, [("only/a", 50), ("only/b", 30)]);
    assert_eq!(rows[0].parts[0].path, "/Users/me/work/only/a");
}

/// Until the first walk is done, a folder it is still in has no size of its own.
#[test]
fn a_walk_under_way_lists_what_it_finished() {
    let mut table = table(&[
        ("Applications/Docker.app", 2),
        ("Users/me/work/done", 7),
        ("Users/me/work/also", 1),
    ]);
    table.complete = false;
    table.used = 500;
    assert_eq!(listed(&table), named(&[("~/work", 8), ("Docker", 2)]));
}

/// Any process of the user's can read the table, so it must not tell what macOS hides from a
/// process without Full Disk Access: the names inside Documents, Mail or an app's container.
#[test]
fn the_table_names_nothing_inside_a_protected_folder() {
    use std::os::unix::fs::PermissionsExt;
    let root = temp_dir("protected");
    let data = temp_dir("protected-data");
    for path in [
        "Users/me/Documents/secret/file",
        "Users/me/Library/Mail/V10/account/file",
        "Users/me/Library/Containers/com.maker.app/Data/file",
        "Users/me/Library/Photos/Libraries/file",
        "Users/me/Library/Caches/com.apple.Music/covers/file",
        "Users/me/code/project/file",
        "opt/Trip.photoslibrary/originals/file",
    ] {
        fill(&root.join(path), 2);
    }
    walk(&root, &data, 1 << 20, 0, true, false).unwrap();
    let table = Table::load(&data).unwrap();
    assert_eq!(
        table.folders.keys().collect::<Vec<_>>(),
        [
            "",
            "Users",
            "Users/me",
            "Users/me/Documents",
            "Users/me/Library",
            "Users/me/Library/Caches",
            "Users/me/Library/Caches/com.apple.Music",
            "Users/me/Library/Containers",
            "Users/me/Library/Containers/com.maker.app",
            "Users/me/Library/Mail",
            "Users/me/Library/Photos",
            "Users/me/code",
            "Users/me/code/project",
            "opt",
            "opt/Trip.photoslibrary",
        ]
    );
    assert_eq!(
        mib(table.folders["Users/me/Documents"]),
        2,
        "its space still counts"
    );
    let mode = fs::metadata(data.join(FILE_NAME))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

/// Full Disk Access can be taken away: a refresh must then leave alone the folders the walk
/// measured with it, or macOS asks the user about each.
#[test]
fn a_refresh_without_full_disk_access_leaves_protected_folders_alone() {
    let root = temp_dir("revoked");
    fill(&root.join("Users/me/Documents/file"), 2);
    fill(&root.join("Users/me/Library/Containers/app/file"), 2);
    fill(&root.join("Users/me/code/file"), 2);
    let mut folders = walk_all(&root, 1 << 20);
    for path in ["Documents", "Library/Containers/app", "code"] {
        fill(&root.join("Users/me").join(path).join("more"), 3);
    }
    // Only folders of one or two entries are cheap enough, so each is measured by itself.
    scan::refresh(&root, &mut folders, 1 << 20, 40, false);
    assert_eq!(mib(folders["Users/me/code"]), 5);
    assert_eq!(mib(folders["Users/me/Documents"]), 2);
    assert_eq!(mib(folders["Users/me/Library/Containers/app"]), 2);
}

/// Any of the user's processes can write the table, and a refresh follows it with Soroband's Full
/// Disk Access: it must not be led into a protected folder, whose folders' names it would save.
#[test]
fn a_table_written_by_another_process_leads_nowhere_protected() {
    for path in [
        "Users/me/code/../Documents",
        "/Users/me/code",
        "Users/me//Documents",
        "Users/me/Documents/secret",
        "Users/me/Library/Photos/Libraries",
        "Users/me/Library/Caches/com.apple.Music/covers",
        "opt/Trip.photoslibrary/originals",
    ] {
        let text = format!("{VERSION}\t1\t1\t1\t1\t1\t1\n5\t1\t{path}\n");
        assert_eq!(Table::parse(&text), None, "{path}");
    }
    let root = temp_dir("linked");
    fill(&root.join("secret/inner/file"), 2);
    std::os::unix::fs::symlink(root.join("secret"), root.join("link")).unwrap();
    let mut scan = Scan::new(&root, 1 << 20, true);
    assert!(scan.measure("link/inner").is_err());
    assert!(scan.measure("secret/inner").is_ok());
    // The volume opens these too, but they are not how it spells the folder.
    assert!(scan.measure("SECRET/inner").is_err());
    assert!(scan.measure("\u{17f}ecret/inner").is_err());
}

#[test]
fn the_lock_does_not_empty_a_file_it_is_linked_to() {
    let dir = temp_dir("lock-link");
    fs::write(dir.join("precious"), "data").unwrap();
    std::os::unix::fs::symlink(dir.join("precious"), dir.join(LOCK_NAME)).unwrap();
    assert!(measure(&dir, false).is_err());
    assert_eq!(fs::read_to_string(dir.join("precious")).unwrap(), "data");
}

/// A refresh runs while the user waits for the list: a folder that filled with files since it was
/// last measured must not turn it into a walk.
#[test]
fn a_refresh_stops_at_its_budget_in_a_folder_that_filled_up() {
    let root = temp_dir("filled");
    fill(&root.join("x/file"), 2);
    let mut folders = walk_all(&root, 1 << 20);
    for folder in 0..50 {
        for file in 0..10 {
            let path = root.join(format!("x/{folder}/{file}"));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
    }
    let before = folders["x"];
    scan::refresh(&root, &mut folders, 1 << 20, 60, true);
    assert_eq!(folders["x"].bytes, before.bytes, "kept until the next walk");
    let looked = folders["x"].entries;
    assert!((60..80).contains(&looked), "looked at {looked} of 551");
}

/// Apps too small for the table are not macOS, and macOS is more than its files among the user's.
#[test]
fn small_apps_and_the_system_volumes_have_their_own_place() {
    let table = table(&[
        ("", 100),
        ("Applications", 60),
        ("Applications/Docker.app", 50),
    ]);
    let volume = Part {
        name: "The system itself".into(),
        path: "/".into(),
        bytes: 13,
    };
    let rows = rows_for(
        &table,
        "Users/me",
        &bundles(),
        std::slice::from_ref(&volume),
    );
    let row = |name: &str| rows.iter().find(|r| r.name == name).unwrap();
    assert_eq!(row("Small apps").bytes, 10);
    assert_eq!(row("macOS").bytes, 40 + 13);
    assert!(row("macOS").parts.contains(&volume));
    // Every Mac has the sealed system volume, of several gigabytes.
    let real = super::rows::system_volumes();
    assert!(real.iter().any(|p| p.path == "/" && p.bytes > 1_000 * MB));
}

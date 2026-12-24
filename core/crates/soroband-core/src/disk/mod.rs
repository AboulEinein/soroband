//! What takes up the start-up disk: the size of every folder of 50 MB or more, kept in a file
//! beside the usage database.
//!
//! [`measure`] runs in a process of its own, started when the disk list opens, so the menu bar
//! process never pays for it. The first time it walks the whole disk at background priority;
//! after that it measures again only the folders with the most space per file, within a budget of
//! files, and compares what it found with what the volume says it holds. When the two drift
//! apart it walks the whole disk again. [`rows()`] turns the folders into the list a person reads.
//!
//! Without Full Disk Access it leaves out the folders macOS would ask about. With it, the file
//! names nothing inside a folder macOS protects, and only the user can read it.

mod rows;
mod scan;

pub use rows::{Kind, Part, Row, rows};

use scan::Scan;
use std::collections::BTreeMap;
use std::ffi::{CString, c_int};
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// The volume user data is on; paths in a [`Table`] are under it.
pub const VOLUME: &str = "/System/Volumes/Data";

/// Files and folders one refresh looks at: 2 to 4 s of CPU, a little over half the space.
const BUDGET: u64 = 100_000;

/// Folders smaller than this are only part of the folder that holds them.
const SMALLEST: u64 = 50_000_000;

const FILE_NAME: &str = "disk.tsv";
const LOCK_NAME: &str = "disk.lock";
const VERSION: &str = "soroband-disk-1";

const DAY: i64 = 86_400;
/// Seconds after which a refresh is not enough: small folders have changed too.
const TOO_OLD: i64 = 30 * DAY;

/// A folder with everything under it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Folder {
    pub bytes: u64,
    /// The files and folders in it: what measuring it costs.
    pub entries: u64,
}

/// The big folders, by path under the volume's root; the root's own path is empty.
pub type Folders = BTreeMap<String, Folder>;

/// The disk as last measured.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Table {
    /// Unix time the last whole walk began, and of the last refresh (or that walk's end).
    pub walked: i64,
    pub refreshed: i64,
    /// What the volume held, by its own count, when the whole walk began, and what the walk found.
    pub used: u64,
    pub found: u64,
    /// Whether the walk finished; until then the folders are the ones measured so far.
    pub complete: bool,
    /// Whether it ran with Full Disk Access.
    pub full_access: bool,
    pub folders: Folders,
}

impl Table {
    /// The table in `dir`; `None` when there is none, or it is not one this version wrote.
    #[must_use]
    pub fn load(dir: &Path) -> Option<Self> {
        Self::parse(&std::fs::read_to_string(dir.join(FILE_NAME)).ok()?)
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let mut head = lines.next()?.split('\t');
        if head.next()? != VERSION {
            return None;
        }
        let mut number = || head.next()?.parse::<i64>().ok();
        let (walked, refreshed) = (number()?, number()?);
        let mut size = || u64::try_from(number()?).ok();
        let (used, found) = (size()?, size()?);
        let (complete, full_access) = (number()? == 1, number()? == 1);
        let folders = lines
            .map(|line| {
                let mut parts = line.splitn(3, '\t');
                let folder = Folder {
                    bytes: parts.next()?.parse().ok()?,
                    entries: parts.next()?.parse().ok()?,
                };
                let path = parts.next()?;
                is_plain(path).then(|| (path.to_owned(), folder))
            })
            .collect::<Option<Folders>>()?;
        Some(Self {
            walked,
            refreshed,
            used,
            found,
            complete,
            full_access,
            folders,
        })
    }

    /// Replaces the table in `dir`; a reader sees the old one or the new one, never a part.
    fn save(&self, dir: &Path) -> io::Result<()> {
        use std::fmt::Write as _;
        use std::io::Write as _;
        let mut text = format!(
            "{VERSION}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            self.walked,
            self.refreshed,
            self.used,
            self.found,
            u8::from(self.complete),
            u8::from(self.full_access)
        );
        for (path, f) in &self.folders {
            // A name with a line break is found under another name at the next refresh, which
            // then counts it as gone until the next whole walk.
            let path = path.replace('\n', " ");
            let _ = writeln!(text, "{}\t{}\t{path}", f.bytes, f.entries);
        }
        let new = dir.join(format!("{FILE_NAME}.new"));
        // A file left by a save that failed may have other permissions.
        match std::fs::remove_file(&new) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&new)?;
        file.write_all(text.as_bytes())?;
        std::fs::rename(new, dir.join(FILE_NAME))
    }

    /// The bytes found by now: the whole disk's once complete.
    fn total(&self) -> u64 {
        self.folders.get("").map_or(self.found, |f| f.bytes)
    }

    /// Whether the whole disk should be walked again rather than refreshed. `used` is what the
    /// volume holds now: what it moved by beyond what the refreshes found is in folders they did
    /// not look at.
    fn needs_walk(&self, now: i64, used: u64, full_access: bool) -> bool {
        if !self.complete || self.full_access != full_access {
            return true;
        }
        let age = now - self.walked;
        let moved = i128::from(used) - i128::from(self.used);
        let explained = i128::from(self.total()) - i128::from(self.found);
        let drift = (moved - explained).unsigned_abs();
        age > TOO_OLD || (age > DAY && drift > u128::from((used / 20).max(20_000_000_000)))
    }
}

/// Whether `path` is one a walk could have written: under the volume, step by step, and naming
/// nothing protected. A refresh reads the table's folders with Full Disk Access, and any of the
/// user's processes can write the table.
fn is_plain(path: &str) -> bool {
    path.is_empty()
        || !path.split('/').any(|step| matches!(step, "" | "." | ".."))
            && !scan::names_protected(path)
}

/// Measures the disk and saves the table in `dir`: a refresh when one is enough, else, when
/// `may_walk`, the whole disk. A first walk saves what it has every few seconds. Does nothing
/// while another process measures.
///
/// # Errors
/// When the volume or `dir` cannot be read or written.
pub fn measure(dir: &Path, may_walk: bool) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    // Held until this returns.
    // Never through a link, and never emptied: it may have been swapped for another file.
    let lock = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(dir.join(LOCK_NAME))?;
    if !take_lock(&lock) {
        return Ok(());
    }
    keep_cloud_files_away()?;
    let root = Path::new(VOLUME);
    let used = volume_used(root)?;
    let access = full_disk_access();
    let now = crate::day::now();
    let mut table = Table::load(dir).unwrap_or_default();
    if table.complete {
        scan::refresh(root, &mut table.folders, SMALLEST, BUDGET, access);
        table.refreshed = crate::day::now();
        table.save(dir)?;
    }
    if !may_walk || !table.needs_walk(now, used, access) {
        return Ok(());
    }
    background_priority();
    walk(root, dir, SMALLEST, used, access, table.complete)
}

/// Walks the whole volume at `root` and saves its table in `dir`, and unless `keeps_old`, what it
/// has so far every few seconds.
fn walk(
    root: &Path,
    dir: &Path,
    smallest: u64,
    used: u64,
    full_access: bool,
    keeps_old: bool,
) -> io::Result<()> {
    let mut table = Table {
        walked: crate::day::now(),
        refreshed: crate::day::now(),
        used,
        found: 0,
        complete: false,
        full_access,
        folders: Folders::new(),
    };
    let mut scan = Scan::new(root, smallest, full_access);
    if !keeps_old {
        // An unfinished table of an earlier walk goes at once.
        table.save(dir)?;
        let mut partial = table.clone();
        scan = scan.reporting(move |folders, seen| {
            partial.found = seen;
            partial.folders.clone_from(folders);
            if let Err(error) = partial.save(dir) {
                eprintln!("soroband: the disk measured so far was not saved: {error}");
            }
        });
    }
    table.found = scan.measure("")?.bytes;
    table.folders = std::mem::take(&mut scan.folders);
    table.complete = true;
    table.refreshed = crate::day::now();
    table.save(dir)
}

/// Whether a process measures the disk for `dir` now.
#[must_use]
pub fn is_measuring(dir: &Path) -> bool {
    let Ok(file) = File::open(dir.join(LOCK_NAME)) else {
        return false;
    };
    let mut lock = whole_file();
    // SAFETY: a valid descriptor and a lock description to fill in.
    let asked = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETLK, &raw mut lock) };
    #[allow(clippy::cast_possible_truncation)] // the constants fit the field
    let unlocked = libc::F_UNLCK as libc::c_short;
    asked == 0 && lock.l_type != unlocked
}

/// An exclusive lock on `file` that goes with this process; false while another holds it.
fn take_lock(file: &File) -> bool {
    let lock = whole_file();
    // SAFETY: a valid descriptor and lock description.
    unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETLK, &raw const lock) == 0 }
}

fn whole_file() -> libc::flock {
    #[allow(clippy::cast_possible_truncation)] // the constants fit the fields
    libc::flock {
        l_start: 0,
        l_len: 0,
        l_pid: 0,
        l_type: libc::F_WRLCK as libc::c_short,
        l_whence: libc::SEEK_SET as libc::c_short,
    }
}

/// Whether this process may read every file (Full Disk Access). It opens the Mac's privacy
/// database, which macOS refuses without it and never asks the user about.
#[must_use]
pub fn full_disk_access() -> bool {
    File::open("/Library/Application Support/com.apple.TCC/TCC.db").is_ok()
}

/// What the disk list shows from the table in `dir`, as JSON:
///
/// ```json
/// {"measured": true, "measuring": false, "full_access": true, "refreshed": 0, "found": 0,
///  "used": 0, "rows": [{"id": "/Applications/Docker.app", "name": "Docker", "kind": "app",
///  "bytes": 0, "parts": [{"name": "The app itself", "path": "/Applications/Docker.app", "bytes": 0}]}]}
/// ```
///
/// `measured` is false until a whole walk has finished; the rows are then what the walk under
/// way has found so far, `found` bytes of the disk's `used`. `full_access` is how the table was
/// made, `refreshed` the Unix time it was last brought up to date, or null. A row's kind is
/// `app`, `folder`, `system` or `unseen` ([`Kind`]).
#[must_use]
pub fn summary(dir: &Path) -> serde_json::Value {
    let table = Table::load(dir);
    let measuring = is_measuring(dir);
    // What a walk that ended early left says nothing.
    let table = table.filter(|t| t.complete || measuring);
    let rows = table.as_ref().map(rows).unwrap_or_default();
    let table = table.unwrap_or_default();
    // Volumes of macOS's own on the same disk, which are in the rows whole.
    let system: u64 = rows::system_volumes().iter().map(|part| part.bytes).sum();
    serde_json::json!({
        "measured": table.complete,
        "measuring": measuring,
        "full_access": table.full_access,
        "refreshed": table.complete.then_some(table.refreshed),
        "found": table.total() + system,
        "used": table.used + system,
        "rows": rows.iter().map(|row| serde_json::json!({
            "id": row.id,
            "name": row.name,
            "kind": row.kind.name(),
            "bytes": row.bytes,
            "parts": row.parts.iter().map(|part| serde_json::json!({
                "name": part.name, "path": part.path, "bytes": part.bytes,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

/// The bytes the volume at `root` says it holds.
fn volume_used(root: &Path) -> io::Result<u64> {
    /// `ATTR_VOL_SPACEUSED`.
    const SPACE_USED: u32 = 0x0080_0000;
    let mut want = libc::attrlist {
        bitmapcount: libc::ATTR_BIT_MAP_COUNT,
        reserved: 0,
        commonattr: 0,
        volattr: libc::ATTR_VOL_INFO | SPACE_USED,
        dirattr: 0,
        fileattr: 0,
        forkattr: 0,
    };
    let path = CString::new(root.as_os_str().as_bytes())?;
    // The answer's length, then the number, unaligned.
    let mut answer = [0u8; 12];
    // SAFETY: the buffer is writable for the length passed.
    let status = unsafe {
        libc::getattrlist(
            path.as_ptr(),
            (&raw mut want).cast(),
            answer.as_mut_ptr().cast(),
            answer.len(),
            0,
        )
    };
    if status != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(u64::from_ne_bytes(answer[4..].try_into().unwrap()))
}

/// Listing a folder kept in iCloud must not download it, in this process.
fn keep_cloud_files_away() -> io::Result<()> {
    /// `IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES`, `IOPOL_SCOPE_PROCESS` and
    /// `IOPOL_MATERIALIZE_DATALESS_FILES_OFF`.
    const MATERIALIZE_DATALESS: c_int = 3;
    const PROCESS: c_int = 0;
    const OFF: c_int = 1;
    unsafe extern "C" {
        fn setiopolicy_np(kind: c_int, scope: c_int, policy: c_int) -> c_int;
    }
    // SAFETY: a plain call on this process.
    if unsafe { setiopolicy_np(MATERIALIZE_DATALESS, PROCESS, OFF) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Runs this process from now on only when nothing else wants the CPU or the disk.
fn background_priority() {
    const PRIO_DARWIN_PROCESS: c_int = 4;
    const PRIO_DARWIN_BG: c_int = 0x1000;
    // SAFETY: a plain call on this process.
    unsafe { libc::setpriority(PRIO_DARWIN_PROCESS, 0, PRIO_DARWIN_BG) };
}

/// The folders holding `path`, up to the root (the empty path).
fn parents(path: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(path), |p| {
        (!p.is_empty()).then(|| p.rsplit_once('/').map_or("", |(parent, _)| parent))
    })
    .skip(1)
}

#[cfg(test)]
mod tests;

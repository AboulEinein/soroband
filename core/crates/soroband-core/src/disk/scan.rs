//! Measures folders with `getattrlistbulk`, which gives names, kinds and sizes many at a time
//! without opening a file.

use super::{Folder, Folders, parents};
use std::ffi::{CStr, CString, c_int, c_void};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const NAME: u32 = libc::ATTR_CMN_NAME;
const KIND: u32 = libc::ATTR_CMN_OBJTYPE;
const RETURNED: u32 = libc::ATTR_CMN_RETURNED_ATTRS;
/// `ATTR_DIR_MOUNTSTATUS`, `ATTR_FILE_LINKCOUNT` and `ATTR_FILE_ALLOCSIZE`.
const MOUNT_STATUS: u32 = 0x4;
const LINK_COUNT: u32 = 0x1;
const ALLOCATED: u32 = 0x4;
/// `ATTR_CMNEXT_PRIVATESIZE` and `ATTR_CMNEXT_CLONE_REFCNT`, asked for in the fork group with
/// `FSOPT_ATTR_CMN_EXTENDED`.
const PRIVATE: u32 = 0x8;
const CLONES: u32 = 0x1000;
const EXTENDED: u64 = 0x20;
/// `VDIR`, the object type of a folder.
const DIRECTORY: u32 = 2;

/// Time between two reports of a scan's progress.
const PROGRESS_INTERVAL: Duration = Duration::from_secs(3);

/// Folders in a home folder that macOS asks the user about, one dialog each, when an app without
/// Full Disk Access lists them. Without it a scan leaves them out rather than ask.
const ASKS: &[&str] = &[
    "Desktop",
    "Documents",
    "Downloads",
    "Movies",
    "Music",
    "Pictures",
    "Library/CloudStorage",
    "Library/Containers",
    "Library/Daemon Containers",
    "Library/Group Containers",
    "Library/Mobile Documents",
];

/// Folders in a home folder that macOS closes to an app without Full Disk Access, or asks about
/// as it does for the calendar and contacts. Without it a scan leaves them out too.
const CLOSED: &[&str] = &[
    ".Trash",
    "Library/Accounts",
    "Library/Application Support/AddressBook",
    "Library/Application Support/CallHistoryDB",
    "Library/Application Support/CallHistoryTransactions",
    "Library/Application Support/Knowledge",
    "Library/Application Support/MobileSync",
    "Library/Assistant",
    "Library/Biome",
    "Library/Calendars",
    "Library/Cookies",
    "Library/HomeKit",
    "Library/IdentityServices",
    "Library/Mail",
    "Library/Messages",
    "Library/Metadata/CoreSpotlight",
    "Library/PersonalizationPortrait",
    "Library/Reminders",
    "Library/Safari",
    "Library/Suggestions",
];

/// The folders in a home folder's Library that a scan enters without Full Disk Access, less what
/// macOS's own programs (`com.apple.…`) keep in them. macOS asks about others too, such as Photos,
/// and each version may ask about more.
const OPEN: &[&str] = &[
    "Android",
    "Application Support",
    "Caches",
    "Developer",
    "Fonts",
    "Google",
    "Java",
    "Logs",
    "Microsoft",
    "org.swift.swiftpm",
    "pnpm",
];

/// Ends of the names of the folders Photos, Music and TV keep their libraries in, which macOS asks
/// about wherever they are.
const LIBRARIES: &[&str] = &[".photoslibrary", ".musiclibrary", ".tvlibrary"];

/// Of [`ASKS`], the folders whose own folders are named for the apps that keep them, not by the
/// user.
const BY_APP: &[&str] = &[
    "Library/Containers",
    "Library/Daemon Containers",
    "Library/Group Containers",
];

struct Listing {
    bytes: u64,
    files: u64,
    subfolders: Vec<Vec<u8>>,
}

type Progress<'a> = Box<dyn FnMut(&Folders, u64) + 'a>;

/// One walk over folders of the volume at `root`.
pub(super) struct Scan<'a> {
    root: PathBuf,
    /// Folders smaller than this are only part of the folder that holds them.
    smallest: u64,
    full_access: bool,
    pub folders: Folders,
    /// Bytes measured so far.
    seen: u64,
    /// Files and folders it may still look at; at 0 the scan ends where it is.
    left: u64,
    progress: Option<(Progress<'a>, Instant)>,
    buffer: Vec<u64>,
}

impl<'a> Scan<'a> {
    pub fn new(root: &Path, smallest: u64, full_access: bool) -> Self {
        Self {
            root: root.to_owned(),
            smallest,
            full_access,
            folders: Folders::new(),
            seen: 0,
            left: u64::MAX,
            progress: None,
            buffer: vec![0; 8192],
        }
    }

    /// Ends the scan once it has looked at `entries` files and folders, a folder's worth late.
    fn at_most(mut self, entries: u64) -> Self {
        self.left = entries;
        self
    }

    /// Calls `report` every few seconds with the folders finished and the bytes seen so far.
    pub fn reporting(mut self, report: impl FnMut(&Folders, u64) + 'a) -> Self {
        self.progress = Some((Box::new(report), Instant::now()));
        self
    }

    /// Measures the folder at `path`, under the volume's root, and every big folder in it.
    pub fn measure(&mut self, path: &str) -> io::Result<Folder> {
        /// Refuses a symbolic link anywhere in the path, so a path from the table, which any of
        /// the user's processes can write, leads nowhere else.
        const NO_LINKS: c_int = 0x2000_0000; // O_NOFOLLOW_ANY
        let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC;
        let mut fd = open(libc::AT_FDCWD, self.root.as_os_str().as_bytes(), flags)?;
        if !path.is_empty() {
            let folder = open(fd, path.as_bytes(), flags | NO_LINKS);
            // SAFETY: the root's descriptor, not used after.
            unsafe { libc::close(fd) };
            fd = folder?;
            // The volume matches names in any case and form; the protected folders are told by the
            // names it stores.
            if !is_at(fd, path) {
                // SAFETY: the folder's descriptor, not used after.
                unsafe { libc::close(fd) };
                return Err(io::ErrorKind::InvalidInput.into());
            }
        }
        Ok(self.tree(fd, path))
    }

    /// Measures the open folder `fd` with everything under it, and closes it.
    fn tree(&mut self, fd: c_int, path: &str) -> Folder {
        let mut listing = self.list(fd);
        if path.is_empty() {
            // The first walk is watched as it goes: apps and home folders before macOS.
            let last = |name: &Vec<u8>| !matches!(&name[..], b"Applications" | b"Users");
            listing.subfolders.sort_by_key(last);
        }
        self.seen += listing.bytes;
        let mut folder = Folder {
            bytes: listing.bytes,
            entries: listing.files + 1,
        };
        self.left = self.left.saturating_sub(folder.entries);
        for name in listing.subfolders {
            if self.left == 0 {
                break;
            }
            let text = String::from_utf8_lossy(&name);
            let child = if path.is_empty() {
                text.into_owned()
            } else {
                format!("{path}/{text}")
            };
            if !self.full_access && is_protected(&child) {
                continue;
            }
            // A folder that cannot be read counts for nothing.
            if let Ok(fd) = open(fd, &name, FOLDER) {
                let child = self.tree(fd, &child);
                folder.bytes += child.bytes;
                folder.entries += child.entries;
            }
        }
        if (folder.bytes >= self.smallest && !names_protected(path)) || path.is_empty() {
            self.folders.insert(path.to_owned(), folder);
        }
        // SAFETY: this folder's descriptor, not used after.
        unsafe { libc::close(fd) };
        if let Some((report, last)) = &mut self.progress {
            if last.elapsed() >= PROGRESS_INTERVAL {
                report(&self.folders, self.seen);
                *last = Instant::now();
            }
        }
        folder
    }

    fn list(&mut self, fd: c_int) -> Listing {
        let mut want = libc::attrlist {
            bitmapcount: libc::ATTR_BIT_MAP_COUNT,
            reserved: 0,
            commonattr: RETURNED | NAME | KIND,
            volattr: 0,
            dirattr: MOUNT_STATUS,
            fileattr: LINK_COUNT | ALLOCATED,
            forkattr: PRIVATE | CLONES,
        };
        let mut listing = Listing {
            bytes: 0,
            files: 0,
            subfolders: Vec::new(),
        };
        loop {
            // SAFETY: the buffer is writable for the length passed.
            let count = unsafe {
                libc::getattrlistbulk(
                    fd,
                    (&raw mut want).cast::<c_void>(),
                    self.buffer.as_mut_ptr().cast(),
                    self.buffer.len() * 8,
                    EXTENDED,
                )
            };
            if count <= 0 {
                return listing;
            }
            // SAFETY: the same memory as bytes.
            let raw = unsafe {
                std::slice::from_raw_parts(self.buffer.as_ptr().cast::<u8>(), self.buffer.len() * 8)
            };
            let mut rest = raw;
            for _ in 0..count {
                let length = u32::from_ne_bytes(rest[..4].try_into().unwrap()) as usize;
                read_entry(&rest[..length], &mut listing);
                rest = &rest[length..];
            }
        }
    }
}

/// Adds one entry of `getattrlistbulk`'s answer to `listing`: its length, the attributes returned
/// (common, volume, folder, file, fork), then each attribute.
fn read_entry(entry: &[u8], listing: &mut Listing) {
    let word = |at: usize| u32::from_ne_bytes(entry[at..at + 4].try_into().unwrap());
    let long = |at: usize| u64::from_ne_bytes(entry[at..at + 8].try_into().unwrap());
    let (common, folder, file, extended) = (word(4), word(12), word(16), word(20));
    let mut at = 24;
    let mut name: &[u8] = b"";
    if common & NAME != 0 {
        let start = at + word(at) as usize;
        name = &entry[start..start + (word(at + 4) as usize).saturating_sub(1)];
        at += 8;
    }
    let mut kind = 0;
    if common & KIND != 0 {
        kind = word(at);
        at += 4;
    }
    if kind == DIRECTORY {
        // Another volume mounted here is not this one's space.
        if folder & MOUNT_STATUS == 0 || word(at) == 0 {
            listing.subfolders.push(name.to_vec());
        }
        return;
    }
    listing.files += 1;
    let mut links = 1;
    if file & LINK_COUNT != 0 {
        links = word(at).max(1);
        at += 4;
    }
    let mut allocated = 0;
    if file & ALLOCATED != 0 {
        allocated = long(at);
        at += 8;
    }
    let mut private = allocated;
    if extended & PRIVATE != 0 {
        private = long(at).min(allocated);
        at += 8;
    }
    let mut clones = 1;
    if extended & CLONES != 0 {
        clones = word(at).max(1);
    }
    // Clones share blocks until one is written: what they share is split between them, and so is
    // a file with several names, so each block counts once.
    listing.bytes += (private + (allocated - private) / u64::from(clones)) / u64::from(links);
}

/// Opens a folder to list it, and no link to one.
const FOLDER: c_int = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;

fn open(parent: c_int, name: &[u8], flags: c_int) -> io::Result<c_int> {
    let name = CString::new(name)?;
    // SAFETY: a valid path; the descriptor is closed by its user.
    let fd = unsafe { libc::openat(parent, name.as_ptr(), flags) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(fd)
}

/// Whether the open folder `fd` is stored at `path` under the volume's root, spelled just so.
fn is_at(fd: c_int, path: &str) -> bool {
    let mut stored = [0u8; libc::PATH_MAX as usize];
    // SAFETY: `F_GETPATH` writes at most `PATH_MAX` bytes, the terminator included.
    let asked = unsafe { libc::fcntl(fd, libc::F_GETPATH, stored.as_mut_ptr()) };
    let Ok(stored) = CStr::from_bytes_until_nul(&stored) else {
        return false;
    };
    let rest = stored.to_bytes().strip_suffix(path.as_bytes());
    asked == 0 && rest.is_some_and(|rest| rest.ends_with(b"/"))
}

/// Whether macOS closes `path` to an app without Full Disk Access, or asks the user first.
fn is_protected(path: &str) -> bool {
    if LIBRARIES.iter().any(|kind| path.ends_with(kind)) {
        return true;
    }
    in_home(path).is_some_and(|inside| {
        let Some(library) = inside.strip_prefix("Library/") else {
            return ASKS.contains(&inside) || CLOSED.contains(&inside);
        };
        match library.split_once('/') {
            None => !OPEN.contains(&library),
            Some((_, name)) => name.starts_with("com.apple.") || CLOSED.contains(&inside),
        }
    })
}

/// Whether the name of the folder at `path` is one an app needs Full Disk Access or the user's
/// permission to see. The table never holds one, because any of the user's processes can read
/// the table: such a folder is only part of the protected folder it is in.
pub(super) fn names_protected(path: &str) -> bool {
    in_home(path).is_some_and(|inside| {
        parents(inside).any(|holder| {
            if BY_APP.contains(&holder) {
                return inside[holder.len() + 1..].contains('/');
            }
            ASKS.contains(&holder) || CLOSED.contains(&holder)
        })
    })
}

/// `path` under the home folder it is in.
fn in_home(path: &str) -> Option<&str> {
    let (_, inside) = path.strip_prefix("Users/")?.split_once('/')?;
    Some(inside)
}

/// Measures again the folders that hold the most space per file, until `budget` files and folders
/// have been looked at. One that is gone counts for nothing from then on; one that cannot be read
/// keeps its size.
pub(super) fn refresh(
    root: &Path,
    folders: &mut Folders,
    smallest: u64,
    budget: u64,
    full_access: bool,
) {
    // The largest folders cheap enough to measure whole; what is under them comes with them.
    let cheap = |f: &Folder| f.entries <= budget / 20;
    let mut candidates: Vec<(String, Folder)> = folders
        .iter()
        .filter(|&(path, folder)| {
            !path.is_empty()
                && cheap(folder)
                // Reading one without Full Disk Access would ask the user.
                && (full_access || !std::iter::once(path.as_str()).chain(parents(path)).any(is_protected))
                && !parents(path).any(|p| !p.is_empty() && folders.get(p).is_some_and(cheap))
        })
        .map(|(path, &folder)| (path.clone(), folder))
        .collect();
    candidates.sort_by_key(|(_, f)| std::cmp::Reverse(f.bytes / f.entries.max(1)));
    let mut looked = 0;
    for (path, old) in candidates {
        if looked + old.entries > budget {
            continue;
        }
        let mut scan = Scan::new(root, smallest, full_access).at_most(budget - looked);
        let new = match scan.measure(&path) {
            Ok(new) => new,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Folder::default(),
            Err(_) => continue,
        };
        looked += new.entries;
        if scan.left == 0 {
            // It holds far more files than when it was last measured: its size waits for the next
            // whole walk, and its new count keeps it out of the next refreshes.
            if let Some(folder) = folders.get_mut(&path) {
                folder.entries = new.entries;
            }
            break;
        }
        let under = format!("{path}/");
        folders.retain(|p, _| *p != path && !p.starts_with(&under));
        folders.append(&mut scan.folders);
        for parent in parents(&path) {
            if let Some(f) = folders.get_mut(parent) {
                f.bytes = (f.bytes + new.bytes).saturating_sub(old.bytes);
                f.entries = (f.entries + new.entries).saturating_sub(old.entries);
            }
        }
    }
}

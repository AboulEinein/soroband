//! Lists folders with `getattrlistbulk`, which gives names, kinds and sizes many at a time without
//! opening a file.

use crate::{Folder, Folders, ROOT};
use std::ffi::{CString, c_int, c_void};

const NAME: u32 = 0x1;
const KIND: u32 = 0x8;
const RETURNED: u32 = 0x8000_0000;
const MOUNT_STATUS: u32 = 0x4;
const LINK_COUNT: u32 = 0x1;
const ALLOCATED: u32 = 0x4;
const PRIVATE: u32 = 0x8;
const CLONES: u32 = 0x1000;
const EXTENDED: u64 = 0x20;
const DIRECTORY: u32 = 2;

unsafe extern "C" {
    fn setiopolicy_np(kind: c_int, scope: c_int, policy: c_int) -> c_int;
}

/// Never downloads a file kept in iCloud to look at it; at background priority, macOS also slows
/// this process's reads whenever anything else wants the disk.
pub fn be_harmless(background: bool) {
    const MATERIALIZE_DATALESS: c_int = 3;
    const OFF: c_int = 1;
    const PRIO_DARWIN_PROCESS: c_int = 4;
    const PRIO_DARWIN_BG: c_int = 0x1000;
    // SAFETY: plain system calls on this process.
    unsafe {
        assert_eq!(setiopolicy_np(MATERIALIZE_DATALESS, 0, OFF), 0);
        if background {
            libc::setpriority(PRIO_DARWIN_PROCESS, 0, PRIO_DARWIN_BG);
        }
    }
}

/// Folders smaller than this are only part of the folder that holds them.
const SMALLEST: u64 = 50_000_000;

struct Listing {
    bytes: u64,
    files: u64,
    subfolders: Vec<Vec<u8>>,
}

#[derive(Default)]
pub struct Scan {
    pub folders: Folders,
    pub unreadable: u64,
    buffer: Vec<u64>,
}

impl Scan {
    /// Measures the folder at `path`, under the volume's root, and every big folder in it.
    pub fn measure(&mut self, path: &str) -> Folder {
        match self.open(libc::AT_FDCWD, format!("{ROOT}/{path}").as_bytes()) {
            Some(fd) => self.tree(fd, path),
            None => Folder::default(),
        }
    }

    fn open(&mut self, parent: c_int, name: &[u8]) -> Option<c_int> {
        let name = CString::new(name).ok()?;
        let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        // SAFETY: a valid path; the descriptor is closed by its user.
        let fd = unsafe { libc::openat(parent, name.as_ptr(), flags) };
        if fd < 0 {
            self.unreadable += 1;
            return None;
        }
        Some(fd)
    }

    /// Measures the open folder `fd` with everything under it, and closes it.
    fn tree(&mut self, fd: c_int, path: &str) -> Folder {
        let listing = self.list(fd);
        let mut folder = Folder {
            bytes: listing.bytes,
            entries: listing.files + 1,
        };
        for name in listing.subfolders {
            if let Some(child) = self.open(fd, &name) {
                let name = String::from_utf8_lossy(&name);
                let child = self.tree(
                    child,
                    &if path.is_empty() {
                        name.into_owned()
                    } else {
                        format!("{path}/{name}")
                    },
                );
                folder.bytes += child.bytes;
                folder.entries += child.entries;
            }
        }
        if folder.bytes >= SMALLEST || path.is_empty() {
            self.folders.insert(path.to_owned(), folder);
        }
        // SAFETY: this folder's descriptor, not used after.
        unsafe { libc::close(fd) };
        folder
    }

    fn list(&mut self, fd: c_int) -> Listing {
        self.buffer.resize(8192, 0);
        let mut want = libc::attrlist {
            bitmapcount: 5,
            reserved: 0,
            commonattr: RETURNED | NAME | KIND,
            volattr: 0,
            dirattr: MOUNT_STATUS,
            fileattr: LINK_COUNT | ALLOCATED,
            forkattr: PRIVATE | CLONES,
        };
        let (mut bytes, mut files) = (0u64, 0u64);
        let mut subfolders = Vec::new();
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
                break;
            }
            // SAFETY: the same memory as bytes.
            let raw = unsafe {
                std::slice::from_raw_parts(self.buffer.as_ptr().cast::<u8>(), self.buffer.len() * 8)
            };
            let word = |at: usize| u32::from_ne_bytes(raw[at..at + 4].try_into().unwrap());
            let long = |at: usize| u64::from_ne_bytes(raw[at..at + 8].try_into().unwrap());
            let mut entry = 0;
            for _ in 0..count {
                // Length, the returned attributes (common, volume, folder, file, fork), then each.
                let (common, dir, file, more) = (
                    word(entry + 4),
                    word(entry + 12),
                    word(entry + 16),
                    word(entry + 20),
                );
                let mut at = entry + 24;
                let mut name: &[u8] = b"";
                if common & NAME != 0 {
                    let start = at + word(at) as usize;
                    name = &raw[start..start + (word(at + 4) as usize).saturating_sub(1)];
                    at += 8;
                }
                let mut kind = 0;
                if common & KIND != 0 {
                    kind = word(at);
                    at += 4;
                }
                if kind == DIRECTORY {
                    // Another volume mounted here is not this one's space.
                    if dir & MOUNT_STATUS == 0 || word(at) == 0 {
                        subfolders.push(name.to_vec());
                    }
                } else {
                    files += 1;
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
                    let (mut private, mut clones) = (allocated, 1);
                    if more & PRIVATE != 0 {
                        private = long(at).min(allocated);
                        at += 8;
                    }
                    if more & CLONES != 0 {
                        clones = word(at).max(1);
                    }
                    // What clones share is split between them, and so is a file with several names.
                    bytes +=
                        (private + (allocated - private) / u64::from(clones)) / u64::from(links);
                }
                entry += word(entry) as usize;
            }
        }
        Listing {
            bytes,
            files,
            subfolders,
        }
    }
}

/// Measures again the folders that hold the most space per file, until `budget` files and folders
/// have been looked at. Returns how many bytes of the total are now fresh, and how many were looked at.
pub fn refresh(folders: &mut Folders, budget: u64) -> (u64, u64) {
    // The largest folders cheap enough to measure whole; what is under them comes with them.
    let cheap = |f: &Folder| f.entries <= budget / 20;
    let mut candidates: Vec<(String, Folder)> = Vec::new();
    for (path, &folder) in folders.iter() {
        let covered = parents(path).any(|p| folders.get(p).is_some_and(cheap));
        if cheap(&folder) && !covered {
            candidates.push((path.clone(), folder));
        }
    }
    candidates.sort_by_key(|(_, f)| std::cmp::Reverse(f.bytes / f.entries));
    let (mut fresh, mut looked) = (0, 0);
    for (path, old) in candidates {
        if looked + old.entries > budget {
            continue;
        }
        let under = format!("{path}/");
        folders.retain(|p, _| *p != path && !p.starts_with(&under));
        let mut scan = Scan::default();
        let new = scan.measure(&path);
        folders.append(&mut scan.folders);
        for parent in parents(&path) {
            if let Some(f) = folders.get_mut(parent) {
                f.bytes = (f.bytes + new.bytes).saturating_sub(old.bytes);
                f.entries = (f.entries + new.entries).saturating_sub(old.entries);
            }
        }
        fresh += new.bytes;
        looked += new.entries;
    }
    (fresh, looked)
}

/// The folders holding `path`, up to the root (the empty path).
fn parents(path: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(path), |p| {
        (!p.is_empty()).then(|| p.rsplit_once('/').map_or("", |(parent, _)| parent))
    })
    .skip(1)
}

//! Who takes up the space: each app with the folders it keeps its data in, macOS, and the other
//! big folders.

use super::{Folders, Table, VOLUME, parents};
use std::collections::BTreeMap;
use std::path::Path;

/// What a [`Row`] stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An app and its data; the id is its bundle's path.
    App,
    /// A folder; the id is its path.
    Folder,
    /// macOS and what it keeps outside the apps and home folders.
    System,
    /// In use by the volume's own count, but in no file the walk saw: snapshots, folders it could
    /// not read, the file system's own data.
    Unseen,
}

impl Kind {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Folder => "folder",
            Self::System => "system",
            Self::Unseen => "unseen",
        }
    }
}

/// One line of the disk list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub bytes: u64,
    /// The largest folders it is made of.
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub path: String,
    pub bytes: u64,
}

/// Parts a row carries at most.
const PARTS: usize = 6;

/// An installed app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Bundle {
    /// Its path under the volume's root: `Applications/Docker.app`.
    pub path: String,
    /// Its bundle identifier; empty while unknown.
    pub id: String,
}

impl Bundle {
    fn name(&self) -> &str {
        let file = self.path.rsplit('/').next().unwrap_or(&self.path);
        file.strip_suffix(".app").unwrap_or(file)
    }
}

/// The list for `table`, largest first.
#[must_use]
pub fn rows(table: &Table) -> Vec<Row> {
    let home = std::env::var("HOME").unwrap_or_default();
    let home = home.trim_start_matches('/');
    let mut bundles = Vec::new();
    for dir in ["Applications".to_owned(), format!("{home}/Applications")] {
        find_bundles(&dir, true, &mut bundles);
    }
    rows_for(table, home, &bundles, &system_volumes())
}

/// What macOS keeps on volumes of its own beside the one user data is on.
pub(super) fn system_volumes() -> Vec<Part> {
    [
        ("The system itself", "/"),
        ("Memory on disk (swap)", "/System/Volumes/VM"),
        ("Start-up and updates", "/System/Volumes/Preboot"),
    ]
    .into_iter()
    .filter_map(|(name, path)| {
        Some(Part {
            name: name.to_owned(),
            path: path.to_owned(),
            bytes: super::volume_used(Path::new(path)).ok()?,
        })
    })
    .collect()
}

/// The apps in `dir` and, when `deeper`, in the folders in it.
fn find_bundles(dir: &str, deeper: bool, bundles: &mut Vec<Bundle>) {
    let Ok(entries) = std::fs::read_dir(Path::new(VOLUME).join(dir)) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let path = format!("{dir}/{}", entry.file_name().to_string_lossy());
        if entry.path().extension().is_some_and(|e| e == "app") {
            let id = bundle_id(&entry.path()).unwrap_or_default();
            bundles.push(Bundle { path, id });
        } else if deeper {
            find_bundles(&path, false, bundles);
        }
    }
}

/// Folders whose own folders are listed one by one, `~` standing for a home folder.
const SHELVES: &[&str] = &[
    "",
    "Applications",
    "Library",
    "Library/Application Support",
    "Library/Caches",
    "Library/Developer",
    "System",
    "System/Library",
    "System/Library/AssetsV2",
    "Users",
    "private",
    "private/var",
    "~",
    "~/Applications",
    "~/Library",
    "~/Library/Application Support",
    "~/Library/Caches",
    "~/Library/Containers",
    "~/Library/Developer",
    "~/Library/Group Containers",
    "~/Library/HTTPStorages",
    "~/Library/Logs",
    "~/Library/WebKit",
];

const SIMULATOR: &str = "iOS Simulator";
const SYSTEM: &str = "macOS";
const TEMPORARY: &str = "private/var/folders";

/// Folders that belong to something other than their names say.
const KNOWN: &[(&str, &str)] = &[
    ("~/Library/Developer/CoreSimulator", SIMULATOR),
    ("Library/Developer/CoreSimulator", SIMULATOR),
    (
        "System/Library/AssetsV2/com_apple_MobileAsset_iOSSimulatorRuntime",
        SIMULATOR,
    ),
    ("~/Library/Developer/Xcode", "Xcode"),
];

/// The rows being summed, by id.
struct List<'a> {
    folders: &'a Folders,
    /// Each folder's own big folders.
    children: BTreeMap<&'a str, Vec<&'a str>>,
    home: &'a str,
    bundles: &'a [Bundle],
    rows: BTreeMap<String, Row>,
}

pub(super) fn rows_for(table: &Table, home: &str, bundles: &[Bundle], system: &[Part]) -> Vec<Row> {
    let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for path in table.folders.keys().filter(|p| !p.is_empty()) {
        // While the first walk runs, a finished folder's own parents are not in the table yet:
        // each is still a child of the one above it.
        let mut child = path.as_str();
        for parent in parents(path) {
            let siblings = children.entry(parent).or_default();
            if siblings.contains(&child) {
                break;
            }
            siblings.push(child);
            child = parent;
        }
    }
    let mut list = List {
        folders: &table.folders,
        children,
        home,
        bundles,
        rows: BTreeMap::new(),
    };
    list.shelf("");
    for part in system {
        list.add(SYSTEM, SYSTEM, Kind::System, &part.path[1..], part.bytes);
        let row = list.rows.get_mut(SYSTEM).expect("added above");
        row.parts.pop();
        row.parts.push(part.clone());
    }
    let mut rows: Vec<Row> = list.rows.into_values().collect();
    if table.complete && table.used > table.found {
        rows.push(Row {
            id: Kind::Unseen.name().to_owned(),
            name: if table.full_access {
                "Snapshots and unreadable"
            } else {
                "Snapshots and protected folders"
            }
            .to_owned(),
            kind: Kind::Unseen,
            bytes: table.used - table.found,
            parts: Vec::new(),
        });
    }
    for row in &mut rows {
        row.parts
            .sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
        row.parts.truncate(PARTS);
    }
    rows.retain(|row| row.bytes > 0);
    rows.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    rows
}

impl List<'_> {
    /// The bytes in the folder at `path`: while the first walk is still in it, what its finished
    /// folders hold.
    fn bytes(&self, path: &str) -> u64 {
        self.folders.get(path).map_or_else(
            || {
                let inside = self.children.get(path).map_or(&[][..], Vec::as_slice);
                inside.iter().map(|child| self.bytes(child)).sum()
            },
            |f| f.bytes,
        )
    }

    /// `path` with the home folder as `~`, for [`SHELVES`], [`KNOWN`] and a person.
    fn short(&self, path: &str) -> String {
        match path.strip_prefix(self.home) {
            Some("") if !self.home.is_empty() => "~".to_owned(),
            Some(rest) if rest.starts_with('/') => format!("~{rest}"),
            _ => path.to_owned(),
        }
    }

    /// Lists the folders of the shelf at `path`; what they leave goes to the shelf itself.
    fn shelf(&mut self, path: &str) {
        let mut listed = 0;
        for child in self.children.get(path).cloned().unwrap_or_default() {
            listed += self.bytes(child);
            if SHELVES.contains(&self.short(child).as_str()) {
                self.shelf(child);
            } else {
                self.folder(child);
            }
        }
        let rest = self.bytes(path).saturating_sub(listed);
        if rest > 0 {
            if self.is_home(path) {
                let name = self.short(path);
                self.add(path, &name, Kind::Folder, path, rest);
            } else if path == "Applications" {
                self.add(path, "Small apps", Kind::Folder, path, rest);
            } else {
                self.add(SYSTEM, SYSTEM, Kind::System, path, rest);
            }
        }
    }

    /// Whether `path` is the user's home folder or in it.
    fn is_home(&self, path: &str) -> bool {
        self.short(path).starts_with('~')
    }

    /// Gives the folder at `path` to the app it belongs to, to macOS, or to itself.
    fn folder(&mut self, path: &str) {
        let short = self.short(path);
        let bytes = self.bytes(path);
        if let Some((_, owner)) = KNOWN.iter().find(|(known, _)| *known == short) {
            let bundle = self.bundles.iter().find(|b| b.name() == *owner);
            match bundle {
                Some(bundle) => self.add_app(bundle, path, bytes),
                None => self.add(owner, owner, Kind::System, path, bytes),
            }
            return;
        }
        let holder = parents(&short).next().unwrap_or_default();
        if holder.ends_with("Applications") {
            self.apps_in(path);
            return;
        }
        // Every other folder in a Library is named for the app that keeps it, or for its maker.
        if holder.starts_with("~/Library/") || holder.starts_with("Library/") {
            let name = path.rsplit('/').next().unwrap_or(path);
            if let Some(owner) = owner(name, self.bundles) {
                self.add_app(owner, path, bytes);
                return;
            }
            let mut left = bytes;
            for child in self.children.get(path).cloned().unwrap_or_default() {
                let both = format!("{name}{}", child.rsplit('/').next().unwrap_or(child));
                if let Some(owner) = owner(&both, self.bundles) {
                    let bytes = self.bytes(child);
                    left = left.saturating_sub(bytes);
                    self.add_app(owner, child, bytes);
                }
            }
            if left > 0 {
                let kind = if self.is_home(path) {
                    Kind::Folder
                } else {
                    Kind::System
                };
                self.unowned(path, kind, left);
            }
            return;
        }
        let kind = if path == TEMPORARY
            || self.is_home(path)
            || holder.is_empty() && !matches!(path, "Library" | "System" | "private")
            || holder == "Users"
        {
            Kind::Folder
        } else {
            Kind::System
        };
        self.unowned(path, kind, bytes);
    }

    fn unowned(&mut self, path: &str, kind: Kind, bytes: u64) {
        if kind == Kind::System {
            self.add(SYSTEM, SYSTEM, kind, path, bytes);
            return;
        }
        let name = match path {
            TEMPORARY => "Temporary files".to_owned(),
            _ => self.shown(path),
        };
        self.add(path, &name, kind, path, 0);
        let row = self.rows.get_mut(path).expect("added above");
        row.bytes = bytes;
        row.parts.clear();
        // Past a folder that is nearly all of its parent there is nothing to tell apart.
        let mut inside = path;
        while let Some([only]) = self.children.get(inside).map(Vec::as_slice) {
            let ends = !self.children.contains_key(only);
            if ends || self.bytes(only) * 10 < self.bytes(inside) * 9 {
                break;
            }
            inside = only;
        }
        let parts = self.children.get(inside).cloned().unwrap_or_default();
        let parts: Vec<Part> = parts
            .into_iter()
            .map(|child| Part {
                name: child[path.len() + 1..].to_owned(),
                path: absolute(child),
                bytes: self.bytes(child),
            })
            .collect();
        self.rows.get_mut(path).expect("added above").parts = parts;
    }

    /// The apps at `path`, a bundle or a folder of bundles.
    fn apps_in(&mut self, path: &str) {
        if let Some(bundle) = self.bundles.iter().find(|b| b.path == path) {
            self.add_app(bundle, path, self.bytes(path));
            return;
        }
        let mut left = self.bytes(path);
        for child in self.children.get(path).cloned().unwrap_or_default() {
            if let Some(bundle) = self.bundles.iter().find(|b| b.path == child) {
                let bytes = self.bytes(child);
                left = left.saturating_sub(bytes);
                self.add_app(bundle, child, bytes);
            }
        }
        if left > 0 {
            self.unowned(path, Kind::Folder, left);
        }
    }

    fn add_app(&mut self, bundle: &Bundle, path: &str, bytes: u64) {
        let id = absolute(&bundle.path);
        self.add(&id, bundle.name(), Kind::App, path, bytes);
        if bundle.path == path {
            let row = self.rows.get_mut(&id).expect("added above");
            if let Some(part) = row.parts.last_mut() {
                "The app itself".clone_into(&mut part.name);
            }
        }
    }

    /// Adds the folder at `path` to the row `id`.
    fn add(&mut self, id: &str, name: &str, kind: Kind, path: &str, bytes: u64) {
        let part = Part {
            name: self.shown(path),
            path: absolute(path),
            bytes,
        };
        let row = self.rows.entry(id.to_owned()).or_insert_with(|| Row {
            id: if kind == Kind::Folder {
                absolute(path)
            } else {
                id.to_owned()
            },
            name: name.to_owned(),
            kind,
            bytes: 0,
            parts: Vec::new(),
        });
        row.bytes += bytes;
        row.parts.push(part);
    }

    /// `path` as a person reads it: `~/Library/Caches`, `/opt/homebrew`.
    fn shown(&self, path: &str) -> String {
        let short = self.short(path);
        if short.starts_with('~') {
            short
        } else {
            format!("/{short}")
        }
    }
}

fn absolute(path: &str) -> String {
    format!("/{path}")
}

/// The app the data folder `name` belongs to: the one whose bundle identifier it holds or begins,
/// the one with its name, or the only one by the maker it names.
fn owner<'a>(name: &str, bundles: &'a [Bundle]) -> Option<&'a Bundle> {
    let name = name.to_lowercase();
    // A group container is named "<team>.group.com.maker.app" or "group.com.maker.app".
    let bare = match name.split_once('.') {
        Some((team, rest)) if team.len() == 10 && !team.contains('-') => rest,
        _ => &name,
    };
    let bare = bare.strip_prefix("group.").unwrap_or(bare);
    let within = |whole: &str, part: &str| {
        whole
            .strip_prefix(part)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '-']))
    };
    let ids = || {
        bundles
            .iter()
            .map(|b| (b, b.id.to_lowercase()))
            .filter(|(_, id)| id.contains('.'))
    };
    ids()
        .filter(|(_, id)| within(bare, id))
        .max_by_key(|(_, id)| id.len())
        .or_else(|| ids().find(|(_, id)| bare.matches('.').count() >= 2 && within(id, bare)))
        .map(|(bundle, _)| bundle)
        .or_else(|| {
            let wanted = letters(&name);
            bundles
                .iter()
                .find(|b| !wanted.is_empty() && letters(b.name()) == wanted)
        })
        .or_else(|| {
            let mut makers = ids().filter(|(_, id)| id.split('.').nth(1) == Some(&name));
            match (makers.next(), makers.next()) {
                (Some((only, _)), None) => Some(only),
                _ => None,
            }
        })
}

fn letters(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

/// The bundle identifier in the `Info.plist` of the bundle at `path`.
fn bundle_id(path: &Path) -> Option<String> {
    use std::ffi::{CStr, c_char, c_void};
    use std::os::unix::ffi::OsStrExt;

    type Ref = *const c_void;
    const UTF8: u32 = 0x0800_0100;
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFURLCreateFromFileSystemRepresentation(
            allocator: Ref,
            path: *const u8,
            length: isize,
            is_directory: u8,
        ) -> Ref;
        fn CFBundleCopyInfoDictionaryInDirectory(url: Ref) -> Ref;
        fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
        fn CFStringCreateWithCString(allocator: Ref, text: *const c_char, encoding: u32) -> Ref;
        fn CFStringGetCString(string: Ref, out: *mut c_char, size: isize, encoding: u32) -> u8;
        fn CFGetTypeID(value: Ref) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFRelease(value: Ref);
    }
    let path = path.as_os_str().as_bytes();
    let mut text: [c_char; 256] = [0; 256];
    // SAFETY: every object is checked for null before use and released once; the dictionary's
    // value is borrowed while the dictionary lives; the buffer is writable for its length.
    unsafe {
        let url = CFURLCreateFromFileSystemRepresentation(
            std::ptr::null(),
            path.as_ptr(),
            isize::try_from(path.len()).ok()?,
            1,
        );
        if url.is_null() {
            return None;
        }
        let info = CFBundleCopyInfoDictionaryInDirectory(url);
        CFRelease(url);
        if info.is_null() {
            return None;
        }
        let key = CFStringCreateWithCString(std::ptr::null(), c"CFBundleIdentifier".as_ptr(), UTF8);
        let value = CFDictionaryGetValue(info, key);
        let read = !value.is_null()
            && CFGetTypeID(value) == CFStringGetTypeID()
            && CFStringGetCString(value, text.as_mut_ptr(), 256, UTF8) != 0;
        CFRelease(key);
        CFRelease(info);
        read.then(|| CStr::from_ptr(text.as_ptr()).to_string_lossy().into_owned())
    }
}

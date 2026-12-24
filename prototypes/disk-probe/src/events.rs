//! The changes macOS logs for every volume (`fseventsd`), read back from a point in the past.

use crate::ROOT;
use std::collections::HashSet;
use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

type Ref = *const c_void;

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    static kCFTypeArrayCallBacks: c_void;
    fn CFStringCreateWithCString(a: Ref, s: *const c_char, encoding: u32) -> Ref;
    fn CFArrayCreate(a: Ref, values: *const Ref, count: isize, callbacks: *const c_void) -> Ref;
    fn FSEventsGetLastEventIdForDeviceBeforeTime(device: libc::dev_t, time: f64) -> u64;
    fn FSEventStreamCreate(
        a: Ref,
        callback: Callback,
        context: *const Context,
        paths: Ref,
        since: u64,
        latency: f64,
        flags: u32,
    ) -> Ref;
    fn FSEventStreamSetDispatchQueue(stream: Ref, queue: Ref);
    fn FSEventStreamStart(stream: Ref) -> u8;
    fn FSEventStreamStop(stream: Ref);
    fn FSEventStreamInvalidate(stream: Ref);
    fn dispatch_queue_create(label: *const c_char, attributes: Ref) -> Ref;
}

type Callback =
    extern "C" fn(Ref, *mut c_void, usize, *const *const c_char, *const u32, *const u64);

#[repr(C)]
struct Context {
    version: isize,
    info: *mut c_void,
    retain: Ref,
    release: Ref,
    describe: Ref,
}

const MUST_SCAN_SUBFOLDERS: u32 = 0x1;
const HISTORY_DONE: u32 = 0x10;

pub struct Changes {
    /// Paths under the volume's root.
    pub folders: HashSet<String>,
    /// Folders to scan with everything under them, because macOS dropped the details.
    pub deep: HashSet<String>,
    pub complete: bool,
}

/// The last change logged `hours` ago.
pub fn hours_ago(hours: f64) -> u64 {
    let device = std::os::unix::fs::MetadataExt::dev(&std::fs::metadata(ROOT).unwrap());
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs_f64();
    // SAFETY: takes plain numbers; the time is in seconds since 1970.
    unsafe {
        FSEventsGetLastEventIdForDeviceBeforeTime(device as libc::dev_t, now - hours * 3600.0)
    }
}

extern "C" fn received(
    _: Ref,
    info: *mut c_void,
    count: usize,
    paths: *const *const c_char,
    flags: *const u32,
    _: *const u64,
) {
    // SAFETY: `info` is the sender `since` keeps alive; the arrays hold `count` items.
    unsafe {
        let sender = &*info.cast::<Sender<Option<(String, bool)>>>();
        for i in 0..count {
            let flags = *flags.add(i);
            if flags & HISTORY_DONE != 0 {
                let _ = sender.send(None);
                return;
            }
            let path = CStr::from_ptr(*paths.add(i)).to_string_lossy();
            let path = path
                .strip_prefix(ROOT)
                .unwrap_or(&path)
                .trim_matches('/')
                .to_owned();
            let _ = sender.send(Some((path, flags & MUST_SCAN_SUBFOLDERS != 0)));
        }
    }
}

pub fn since(event: u64) -> Changes {
    let (sender, receiver) = channel::<Option<(String, bool)>>();
    let sender = Box::into_raw(Box::new(sender));
    let context = Context {
        version: 0,
        info: sender.cast(),
        retain: std::ptr::null(),
        release: std::ptr::null(),
        describe: std::ptr::null(),
    };
    let root = CString::new(ROOT).unwrap();
    let mut changes = Changes {
        folders: HashSet::new(),
        deep: HashSet::new(),
        complete: false,
    };
    // SAFETY: valid arguments; the stream is stopped before this process ends.
    unsafe {
        let path = CFStringCreateWithCString(std::ptr::null(), root.as_ptr(), 0x0800_0100);
        let paths = CFArrayCreate(std::ptr::null(), &path, 1, &raw const kCFTypeArrayCallBacks);
        let stream =
            FSEventStreamCreate(std::ptr::null(), received, &context, paths, event, 1.0, 0);
        FSEventStreamSetDispatchQueue(
            stream,
            dispatch_queue_create(c"disk-probe".as_ptr(), std::ptr::null()),
        );
        assert!(FSEventStreamStart(stream) != 0);
        while let Ok(change) = receiver.recv_timeout(Duration::from_secs(120)) {
            let Some((path, deep)) = change else {
                changes.complete = true;
                break;
            };
            if deep {
                changes.deep.insert(path)
            } else {
                changes.folders.insert(path)
            };
        }
        FSEventStreamStop(stream);
        FSEventStreamInvalidate(stream);
    }
    changes
}

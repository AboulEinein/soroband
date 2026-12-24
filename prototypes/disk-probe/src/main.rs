//! Can Soroband say what takes up the disk without scanning it again and again?
//!
//!   disk-probe scan <file> [--fast]     measure the whole disk once, at background priority
//!   disk-probe refresh <file> <budget>  measure again what holds the most space per file, looking
//!                                       at no more than <budget> files and folders
//!   disk-probe measure <path>          measure one folder, its path under the volume's root
//!   disk-probe show <file>              what takes up the space, by app and folder
//!   disk-probe changes <hours>          what macOS's own log of changes says about the last hours
//!
//! The file keeps every folder of 50 MB or more: its path, its size and how many files it holds.
//! Blocks that cloned files share count once, split between the clones.

mod events;
mod scan;
mod show;

use std::collections::BTreeMap;
use std::fs;
use std::time::Instant;

/// The volume user data is on.
pub const ROOT: &str = "/System/Volumes/Data";

/// A folder with everything under it.
#[derive(Clone, Copy, Default)]
pub struct Folder {
    pub bytes: u64,
    /// The files and folders in it: what measuring it costs.
    pub entries: u64,
}

/// The big folders, by path under the volume's root; the root's own path is empty.
pub type Folders = BTreeMap<String, Folder>;

/// The first line is what the disk had in use and what was measured at the full scan.
fn save(file: &str, used: u64, measured: u64, folders: &Folders) {
    let mut text = format!("{used}\t{measured}\n");
    for (path, f) in folders {
        text += &format!("{}\t{}\t{}\n", f.bytes, f.entries, path.replace('\n', " "));
    }
    fs::write(file, text).expect("write the file");
}

fn load(file: &str) -> (u64, u64, Folders) {
    let text = fs::read_to_string(file).expect("read the file");
    let (first, rest) = text.split_once('\n').unwrap();
    let (used, measured) = first.split_once('\t').unwrap();
    let folders = rest.lines().map(|line| {
        let mut parts = line.splitn(3, '\t');
        let mut number = || parts.next().unwrap().parse().unwrap();
        let folder = Folder {
            bytes: number(),
            entries: number(),
        };
        (parts.next().unwrap().to_owned(), folder)
    });
    (
        used.parse().unwrap(),
        measured.parse().unwrap(),
        folders.collect(),
    )
}

/// What the volume itself says it holds.
fn used() -> u64 {
    const VOLUME: u32 = 0x8000_0000;
    const SPACE_USED: u32 = 0x0080_0000;
    let mut want = libc::attrlist {
        bitmapcount: 5,
        reserved: 0,
        commonattr: 0,
        volattr: VOLUME | SPACE_USED,
        dirattr: 0,
        fileattr: 0,
        forkattr: 0,
    };
    // The answer's length, then the number, unaligned.
    let mut answer = [0u8; 12];
    // SAFETY: the buffer is writable for the length passed.
    let result = unsafe {
        libc::getattrlist(
            c"/System/Volumes/Data".as_ptr(),
            (&raw mut want).cast(),
            answer.as_mut_ptr().cast(),
            answer.len(),
            0,
        )
    };
    assert_eq!(result, 0);
    u64::from_ne_bytes(answer[4..].try_into().unwrap())
}

pub fn gb(bytes: u64) -> f64 {
    bytes as f64 / 1e9
}

fn cost(started: Instant) -> String {
    // SAFETY: `usage` is a plain struct the call fills in.
    let usage = unsafe {
        let mut usage = std::mem::zeroed::<libc::rusage>();
        libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        usage
    };
    let seconds = |t: libc::timeval| t.tv_sec as f64 + f64::from(t.tv_usec) / 1e6;
    format!(
        "{:.1} s, CPU {:.2} s, peak memory {} MB",
        started.elapsed().as_secs_f64(),
        seconds(usage.ru_utime) + seconds(usage.ru_stime),
        usage.ru_maxrss >> 20
    )
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    scan::be_harmless(args[..1] == ["scan"] && !args.contains(&"--fast"));
    let started = Instant::now();
    match args[..] {
        ["scan", file, ..] => {
            let used = used();
            let mut scan = scan::Scan::default();
            let all = scan.measure("");
            println!(
                "{:.1} GB of {:.1} GB in use, in {} files and folders; {} folders kept, {} unreadable",
                gb(all.bytes),
                gb(used),
                all.entries,
                scan.folders.len(),
                scan.unreadable
            );
            save(file, used, all.bytes, &scan.folders);
        }
        ["refresh", file, budget] => {
            let (used_then, measured, mut folders) = load(file);
            let before = folders[""].bytes;
            let (fresh, looked) = scan::refresh(&mut folders, budget.parse().expect("a number"));
            let after = folders[""].bytes;
            println!(
                "measured {:.1} GB again ({:.0}%) in {looked} files and folders; total moved by {:+.2} GB",
                gb(fresh),
                100.0 * fresh as f64 / after as f64,
                gb(after) - gb(before)
            );
            let (disk, found) = (gb(used()) - gb(used_then), gb(after) - gb(measured));
            println!(
                "since the full scan the disk moved by {disk:+.2} GB and this found {found:+.2} GB: {:+.2} GB unexplained",
                disk - found
            );
            save(file, used_then, measured, &folders);
        }
        ["measure", path] => {
            let f = scan::Scan::default().measure(path);
            println!("{:.2} GB in {} files and folders", gb(f.bytes), f.entries);
        }
        ["show", file] => {
            let (used, _, folders) = load(file);
            show::show(&folders, used);
        }
        ["changes", hours] => {
            let changes = events::since(events::hours_ago(hours.parse().expect("hours")));
            println!(
                "{} folders changed{}",
                changes.folders.len(),
                if changes.complete {
                    ""
                } else {
                    ", NOT complete"
                }
            );
            println!(
                "details dropped, scan everything under: {:?}",
                changes
                    .deep
                    .iter()
                    .map(|p| format!("/{p}"))
                    .collect::<Vec<_>>()
            );
        }
        _ => {
            eprintln!(
                "usage: disk-probe scan <file> [--fast] | refresh <file> <budget> | measure <path> | show <file> | changes <hours>"
            );
            return;
        }
    }
    println!("{}: {}", args[0], cost(started));
}

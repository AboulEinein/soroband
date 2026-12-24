//! Who takes up the space: an app with its data, or a folder.

use crate::{Folders, ROOT, gb};
use std::collections::HashMap;
use std::fs;
use std::process::Command;

struct App {
    name: String,
    id: String,
}

fn children(path: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(format!("{ROOT}/{path}")) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

fn letters(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

/// The app a data folder belongs to: the one whose bundle id the folder's name holds, else the one
/// with the folder's name.
fn owner<'a>(folder: &str, apps: &'a [App]) -> Option<&'a App> {
    let lower = folder.to_lowercase();
    apps.iter()
        .filter(|a| !a.id.is_empty() && lower.contains(&a.id))
        .max_by_key(|a| a.id.len())
        .or_else(|| apps.iter().find(|a| letters(&a.name) == letters(folder)))
}

pub fn show(folders: &Folders, used: u64) {
    let size = |path: &str| folders.get(path).map_or(0, |f| f.bytes);
    let home = std::env::var("HOME").unwrap().trim_matches('/').to_owned();
    let mut apps = Vec::new();
    let mut sums: HashMap<String, (u64, u64)> = HashMap::new();
    let mut add = |name: &str, own: u64, data: u64| {
        let sum = sums.entry(name.to_owned()).or_default();
        sum.0 += own;
        sum.1 += data;
    };
    for dir in ["Applications".to_owned(), format!("{home}/Applications")] {
        for bundle in children(&dir).iter().filter(|n| n.ends_with(".app")) {
            let name = bundle.trim_end_matches(".app").to_owned();
            let plist = format!("/{dir}/{bundle}/Contents/Info.plist");
            let id = Command::new("plutil")
                .args(["-extract", "CFBundleIdentifier", "raw", "-o", "-", &plist])
                .output();
            let id = id
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_lowercase());
            add(&name, size(&format!("{dir}/{bundle}")), 0);
            apps.push(App {
                name,
                id: id.unwrap_or_default(),
            });
        }
    }
    let library = format!("{home}/Library");
    let mut attributed = 0;
    for shelf in [
        "Containers",
        "Group Containers",
        "Application Support",
        "Caches",
        "Logs",
        "HTTPStorages",
        "WebKit",
    ] {
        let shelf = format!("{library}/{shelf}");
        for folder in children(&shelf) {
            let bytes = size(&format!("{shelf}/{folder}"));
            attributed += bytes;
            match owner(&folder, &apps) {
                Some(app) => add(&app.name, 0, bytes),
                None => add(
                    &format!(
                        "~/{}/{folder}",
                        shelf.trim_start_matches(&format!("{home}/"))
                    ),
                    0,
                    bytes,
                ),
            }
        }
    }
    add(
        "~/Library, the rest",
        0,
        size(&library).saturating_sub(attributed),
    );
    for folder in children(&home)
        .iter()
        .filter(|f| *f != "Library" && *f != "Applications")
    {
        add(&format!("~/{folder}"), 0, size(&format!("{home}/{folder}")));
    }
    for folder in children("") {
        if folder != "Applications" && folder != "Users" {
            add(&format!("/{folder}"), 0, size(&folder));
        }
    }
    let tied: u64 = apps
        .iter()
        .filter_map(|a| sums.get(&a.name))
        .map(|(own, data)| own + data)
        .sum();
    let mut rows: Vec<_> = sums.into_iter().collect();
    rows.sort_by_key(|(_, (own, data))| std::cmp::Reverse(own + data));
    for (name, (own, data)) in rows.iter().take(25) {
        println!(
            "{:8.1} GB  {name}{}",
            gb(own + data),
            if *own > 0 && *data > 0 {
                format!("  (app {:.1}, data {:.1})", gb(*own), gb(*data))
            } else {
                String::new()
            }
        );
    }
    println!("{:8.1} GB  in all", gb(size("")));
    println!("{:8.1} GB  tied to an app", gb(tied));
    println!(
        "{:8.1} GB  in use but in no file seen: snapshots, unreadable folders, the file system",
        gb(used.saturating_sub(size("")))
    );
}

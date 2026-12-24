//! `soroband disk`: what takes up the start-up disk, as the app last measured it.

use crate::data;
use crate::text::{printable, size};
use serde_json::Value;
use soroband_core::disk;
use std::fmt::Write as _;
use std::process::ExitCode;

pub const USAGE: &str = "\
Usage: soroband disk [--measure] [--json]

What takes up the start-up disk, by app (with its data) and folder, as last measured. --measure
brings it up to date first: a few seconds, or about 10 minutes at low priority the first time and
when too much has changed. Without Full Disk Access for the terminal it leaves out Documents,
Downloads, other apps' containers and the like.";

/// Rows the text lists.
const ROWS: usize = 25;

pub fn run(args: &[&str]) -> ExitCode {
    let (mut measure, mut json) = (false, false);
    for arg in args {
        match *arg {
            "--measure" => measure = true,
            "--json" => json = true,
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let dir = match data::directory() {
        Ok(dir) => dir,
        Err(error) => {
            eprintln!("soroband: {error}");
            return ExitCode::FAILURE;
        }
    };
    if measure {
        if let Err(error) = disk::measure(&dir, true) {
            eprintln!("soroband: cannot measure the disk: {error}");
            return ExitCode::FAILURE;
        }
    }
    let summary = disk::summary(&dir);
    if json {
        println!("{summary}");
    } else {
        println!("{}", text(&summary));
    }
    ExitCode::SUCCESS
}

fn text(summary: &Value) -> String {
    let bytes = |value: &Value| size(value.as_u64().unwrap_or(0));
    let rows = summary["rows"].as_array().map_or(&[][..], Vec::as_slice);
    let mut text = String::new();
    if summary["measured"] != true {
        if summary["measuring"] != true {
            return "Not measured yet: run soroband disk --measure, or open Disk in the menu bar."
                .to_owned();
        }
        let _ = writeln!(
            text,
            "Measuring: {} of {} so far",
            bytes(&summary["found"]),
            bytes(&summary["used"])
        );
    }
    for row in rows.iter().take(ROWS) {
        let name = printable(row["name"].as_str().unwrap_or_default());
        let _ = writeln!(text, "{:>10}  {name}", bytes(&row["bytes"]));
    }
    if rows.len() > ROWS {
        let _ = writeln!(text, "{:>10}  {} more", "", rows.len() - ROWS);
    }
    if summary["full_access"] != true {
        let _ = writeln!(
            text,
            "Measured without Full Disk Access: folders macOS protects are left out."
        );
    }
    text.trim_end().to_owned()
}

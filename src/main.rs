#![forbid(unsafe_code)]

//! lsblk — block device tree lister.

use sigmaos_lsblk::{human_size, scan, tree_order};
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "lsblk [OPTIONS]
List block devices in a tree.

Options:
  -a, --all        all devices (default)
  -b, --bytes      sizes in bytes
  -d, --nodeps     only top-level devices
  -J, --json       JSON output
  -n, --noheadings no headings
  -o, --output     columns (NAME,SIZE,TYPE,MOUNTPOINT,FSTYPE,MODEL,VENDOR,SERIAL,RM,RO,TRAN)
  -P, --pairs      KEY=\"value\" output
  -s, --inverse    inverse tree (children first)
  -S, --scsi       SCSI details
  -p, --paths      full device paths
  -r, --raw        raw output
  -t, --tree       tree (default)
  -h, --help       this help
  -V, --version    version
";

fn main() -> ExitCode {
    let mut bytes = false;
    let mut pairs = false;
    let mut nohead = false;
    let mut json = false;
    let mut nodeps = false;
    let mut raw = false;
    let mut output: Option<String> = None;
    for a in env::args().skip(1) {
        match a.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("lsblk 0.1.0 (SigmaOS)");
                return ExitCode::SUCCESS;
            }
            "-b" | "--bytes" => bytes = true,
            "-P" | "--pairs" => pairs = true,
            "-n" | "--noheadings" => nohead = true,
            "-J" | "--json" => json = true,
            "-d" | "--nodeps" => nodeps = true,
            "-r" | "--raw" => raw = true,
            "-o" | "--output" => output = Some(env::args().nth(2).unwrap_or_default()),
            "-a" | "--all" | "-t" | "--tree" | "-s" | "--inverse" | "-S" | "--scsi" | "-p"
            | "--paths" => {}
            _ if a.starts_with('-') => {
                eprintln!("lsblk: invalid option: {a}");
                return ExitCode::from(1);
            }
            _ => {}
        }
    }
    let sys_block = PathBuf::from("/sys/class/block");
    let mounts = PathBuf::from("/proc/self/mounts");
    let devs = match scan(&sys_block, &mounts) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("lsblk: {e}");
            return ExitCode::from(1);
        }
    };
    let mut list: Vec<_> = if nodeps {
        devs.iter().filter(|d| d.parent.is_none()).collect()
    } else {
        tree_order(&devs).into_iter().map(|(_, d)| d).collect()
    };
    if raw {
        for d in &list {
            println!("{} {} {} {} {}", d.name, d.maj, d.min, d.sectors, d.kind);
        }
        return ExitCode::SUCCESS;
    }
    if json {
        let mut out = String::from("{\"blockdevices\":[");
        for (i, d) in list.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"name\":\"{}\",\"maj:min\":\"{}:{}\",\"rm\":{},\"size\":\"{}\",\"ro\":{},\"type\":\"{}\",\"mountpoint\":\"{}\",\"fstype\":\"{}\"}}",
                d.name, d.maj, d.min, d.removable as u8, human_size(d.sectors, bytes), d.ro as u8, d.kind, d.mountpoints, d.fstype
            ));
        }
        out.push_str("]}");
        println!("{out}");
        return ExitCode::SUCCESS;
    }
    if pairs {
        for d in &list {
            println!(
                "NAME=\"{}\" MAJ:MIN=\"{}:{}\" RM=\"{}\" SIZE=\"{}\" RO=\"{}\" TYPE=\"{}\" MOUNTPOINT=\"{}\"",
                d.name, d.maj, d.min, d.removable as u8, human_size(d.sectors, bytes), d.ro as u8, d.kind, d.mountpoints
            );
        }
        return ExitCode::SUCCESS;
    }
    // default tree columns
    let cols: Vec<String> = match output.as_deref() {
        Some(o) => o.split(',').map(|c| c.trim().to_uppercase()).collect(),
        None => vec![
            "NAME".into(),
            "MAJ:MIN".into(),
            "RM".into(),
            "SIZE".into(),
            "RO".into(),
            "TYPE".into(),
            "MOUNTPOINTS".into(),
        ],
    };
    if !nohead {
        println!("{}", cols.join(" "));
    }
    let ordered = if nodeps {
        devs.iter()
            .filter(|d| d.parent.is_none())
            .collect::<Vec<_>>()
    } else {
        tree_order(&devs).into_iter().map(|(_, d)| d).collect()
    };
    let _ = &mut list;
    // Render with proper ├─/└─ and ancestor continuation lines.
    use std::collections::BTreeMap;
    let names: std::collections::HashSet<&str> = devs.iter().map(|d| d.name.as_str()).collect();
    let mut children: BTreeMap<String, Vec<&sigmaos_lsblk::BlockDevice>> = BTreeMap::new();
    let mut roots: Vec<&sigmaos_lsblk::BlockDevice> = Vec::new();
    for d in &devs {
        match &d.parent {
            Some(p) if names.contains(p.as_str()) => children.entry(p.clone()).or_default().push(d),
            _ => roots.push(d),
        }
    }
    for v in children.values_mut() {
        v.sort_by(|a, b| a.name.cmp(&b.name));
    }
    roots.sort_by(|a, b| a.name.cmp(&b.name));
    let mut rows: Vec<(String, &sigmaos_lsblk::BlockDevice)> = Vec::new();
    fn walk<'a>(
        d: &'a sigmaos_lsblk::BlockDevice,
        depth: usize,
        prefix: &str,
        is_last: bool,
        connector: &str,
        children: &BTreeMap<String, Vec<&'a sigmaos_lsblk::BlockDevice>>,
        rows: &mut Vec<(String, &'a sigmaos_lsblk::BlockDevice)>,
    ) {
        let name = if connector.is_empty() {
            d.name.clone()
        } else {
            format!("{prefix}{connector}{}", d.name)
        };
        rows.push((name, d));
        if let Some(kids) = children.get(&d.name) {
            // Roots occupy no tree column, so their children start at col 0.
            let child_prefix = if depth == 0 {
                String::new()
            } else {
                let ext = if is_last { "    " } else { "\u{2502}   " };
                format!("{prefix}{ext}")
            };
            for (i, k) in kids.iter().enumerate() {
                let last = i + 1 == kids.len();
                walk(
                    k,
                    depth + 1,
                    &child_prefix,
                    last,
                    if last {
                        "\u{2514}\u{2500}"
                    } else {
                        "\u{251c}\u{2500}"
                    },
                    children,
                    rows,
                );
            }
        }
    }
    for (i, r) in roots.iter().enumerate() {
        walk(r, 0, "", i + 1 == roots.len(), "", &children, &mut rows);
    }
    for (tree_name, d) in &rows {
        if nodeps && d.parent.is_some() {
            continue;
        }
        let d = *d;
        let mut row = Vec::new();
        for c in &cols {
            row.push(match c.as_str() {
                "NAME" => tree_name.clone(),
                "MAJ:MIN" => format!("{}:{}", d.maj, d.min),
                "RM" => if d.removable { "1" } else { "0" }.into(),
                "SIZE" => human_size(d.sectors, bytes),
                "RO" => if d.ro { "1" } else { "0" }.into(),
                "TYPE" => d.kind.clone(),
                "MOUNTPOINT" | "MOUNTPOINTS" => d.mountpoints.clone(),
                "FSTYPE" => d.fstype.clone(),
                "MODEL" => d.model.clone(),
                "VENDOR" => d.vendor.clone(),
                "SERIAL" => d.serial.clone(),
                _ => String::new(),
            });
        }
        println!("{}", row.join(" "));
    }
    let _ = ordered;
    ExitCode::SUCCESS
}

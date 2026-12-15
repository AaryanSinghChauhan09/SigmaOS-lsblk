//! SigmaOS-lsblk — lsblk(8)-compatible block device tree lister.
//!
//! Reads `/sys/block` (parameterizable for tests) to enumerate block
//! devices, their sizes, types, rotational flag, device nodes, and
//! mountpoints from `/proc/self/mounts`, then renders the classic
//! `NAME MAJ:MIN RM SIZE RO TYPE MOUNTPOINTS` tree.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

/// Errors raised by this component.
#[derive(Debug, thiserror::Error)]
pub enum ComponentError {
    /// I/O failure.
    #[error("{0}")]
    Io(#[from] io::Error),
}

/// Result alias.
pub type ComponentResult<T> = Result<T, ComponentError>;

/// One block device.
#[derive(Debug, Clone, Default)]
pub struct BlockDevice {
    /// Kernel name (e.g. `sda`, `sda1`, `loop0`).
    pub name: String,
    /// Major number.
    pub maj: u32,
    /// Minor number.
    pub min: u32,
    /// Size in 512-byte sectors (raw).
    pub sectors: u64,
    /// Device type: `disk`, `part`, `rom`, `lvm`, `crypt`, etc.
    pub kind: String,
    /// Whether the media is removable.
    pub removable: bool,
    /// Whether the device is read-only.
    pub ro: bool,
    /// Whether the device is rotational (spinning).
    pub rotational: Option<bool>,
    /// Model string.
    pub model: String,
    /// Serial number.
    pub serial: String,
    /// Vendor.
    pub vendor: String,
    /// Parent device name for partitions (e.g. `sda` for `sda1`).
    pub parent: Option<String>,
    /// Filesystem type (from mounts).
    pub fstype: String,
    /// Mountpoint(s), comma-separated.
    pub mountpoints: String,
}

fn read_trim(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn read_bool(path: &Path) -> Option<bool> {
    read_trim(path).map(|s| s == "1")
}

fn read_u64(path: &Path) -> Option<u64> {
    read_trim(path)?.parse().ok()
}

/// Load mount info: device path → (fstype, mountpoint).
fn load_mounts(mounts_path: &Path) -> BTreeMap<String, (String, String)> {
    let mut map = BTreeMap::new();
    if let Ok(text) = fs::read_to_string(mounts_path) {
        for line in text.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() >= 3 {
                let dev = f[0].trim_start_matches("/dev/").to_string();
                map.insert(dev, (f[1].to_string(), f[2].to_string())); // /proc/mounts: src mnt fstype opts
            }
        }
    }
    map
}

/// Enumerate block devices under `sys_block` (e.g. `/sys/block`).
pub fn scan(sys_block: &Path, mounts_path: &Path) -> ComponentResult<Vec<BlockDevice>> {
    let mounts = load_mounts(mounts_path);
    let mut devs = Vec::new();
    let entries = match fs::read_dir(sys_block) {
        Ok(e) => e,
        Err(_) => return Ok(devs),
    };
    for ent in entries.flatten() {
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with("loop") || name.starts_with("ram") {
            // include loops too (lsblk shows them); keep all
        }
        let dir = ent.path();
        if !dir.is_dir() {
            continue;
        }
        let mut d = BlockDevice {
            name: name.clone(),
            ..Default::default()
        };
        // device numbers
        if let Some(dev) = read_trim(&dir.join("dev")) {
            if let Some((maj, min)) = dev.split_once(':') {
                d.maj = maj.parse().unwrap_or(0);
                d.min = min.parse().unwrap_or(0);
            }
        }
        d.sectors = read_u64(&dir.join("size")).unwrap_or(0);
        d.removable = read_trim(&dir.join("removable")).as_deref() == Some("1");
        d.ro = read_trim(&dir.join("ro")).as_deref() == Some("1");
        d.rotational = read_bool(&dir.join("queue/rotational"));
        d.model = read_trim(&dir.join("device/model")).unwrap_or_default();
        d.serial = read_trim(&dir.join("device/serial")).unwrap_or_default();
        d.vendor = read_trim(&dir.join("device/vendor")).unwrap_or_default();
        d.kind = if dir.join("partition").exists() {
            "part".into()
        } else if dir.join("device/type").exists() {
            read_trim(&dir.join("device/type")).unwrap_or_else(|| "disk".into())
        } else {
            "disk".into()
        };
        // dm devices have dm/name; detect via symlinkless dir under /sys/block with 'dm' prefix
        if name.starts_with("dm-") {
            d.kind = "lvm".into();
        }
        // mounts
        if let Some((mnt, fs)) = mounts.get(&name) {
            d.mountpoints = mnt.clone();
            d.fstype = fs.clone();
        }
        devs.push(d);
    }
    // Parent resolution: a partition's parent is the longest device name
    // that is a proper prefix of its own (sda1→sda, nvme0n1p1→nvme0n1,
    // mmcblk0p2→mmcblk0).
    let names: Vec<String> = devs.iter().map(|d| d.name.clone()).collect();
    for d in devs.iter_mut() {
        if d.kind == "part" {
            let mut best: Option<String> = None;
            for n in &names {
                if n.len() < d.name.len()
                    && d.name.starts_with(n.as_str())
                    && best.as_ref().map_or(true, |b| n.len() > b.len())
                {
                    best = Some(n.clone());
                }
            }
            d.parent = best;
        }
    }
    // Fix kinds for obvious non-disk devices
    for d in devs.iter_mut() {
        if d.name.starts_with("loop") {
            d.kind = "loop".into();
        } else if d.name.starts_with("ram") {
            d.kind = "ram".into();
        } else if d.name.starts_with("sr") || d.name.starts_with("scd") {
            d.kind = "rom".into();
        }
    }
    Ok(devs)
}

/// Full ordered device list with depth (for tree rendering).
pub fn tree_order(devs: &[BlockDevice]) -> Vec<(usize, &BlockDevice)> {
    let names: std::collections::HashSet<&str> = devs.iter().map(|d| d.name.as_str()).collect();
    let mut children: BTreeMap<String, Vec<&BlockDevice>> = BTreeMap::new();
    let mut roots = Vec::new();
    for d in devs {
        match &d.parent {
            Some(p) if names.contains(p.as_str()) => children.entry(p.clone()).or_default().push(d),
            _ => roots.push(d),
        }
    }
    for v in children.values_mut() {
        v.sort_by(|a, b| a.name.cmp(&b.name));
    }
    roots.sort_by(|a, b| a.name.cmp(&b.name));
    let mut out = Vec::new();
    fn walk<'a>(
        d: &'a BlockDevice,
        depth: usize,
        children: &BTreeMap<String, Vec<&'a BlockDevice>>,
        out: &mut Vec<(usize, &'a BlockDevice)>,
    ) {
        out.push((depth, d));
        if let Some(kids) = children.get(&d.name) {
            for k in kids {
                walk(k, depth + 1, children, out);
            }
        }
    }
    for r in roots {
        walk(r, 0, &children, &mut out);
    }
    out
}

/// Human-readable size (lsblk style: K/M/G/T with 1024 base).
pub fn human_size(sectors: u64, bytes: bool) -> String {
    let b = sectors.saturating_mul(512);
    if bytes {
        return format!("{}B", b);
    }
    const UNITS: [&str; 5] = ["", "K", "M", "G", "T"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{}", b)
    } else if v.fract() == 0.0 {
        format!("{:.0}{}", v, UNITS[i])
    } else {
        format!("{:.1}{}", v, UNITS[i])
    }
}

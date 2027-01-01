use sigmaos_lsblk::{human_size, scan, tree_order};
use std::fs;
use std::path::PathBuf;

fn fixture() -> (PathBuf, PathBuf) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let base = std::env::temp_dir().join(format!(
        "lsblk-test-{}-{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&base);
    let sys = base.join("sys/class/block");
    let mounts = base.join("mounts");
    fs::create_dir_all(&sys).unwrap();
    // sda disk + sda1/sda2 partitions
    for (name, size, part, dev, rot) in [
        ("sda", "976773168", false, "8:0", "1"),
        ("sda1", "1048576", true, "8:1", "1"),
        ("sda2", "975714560", true, "8:2", "1"),
        ("loop0", "0", false, "7:0", "0"),
    ] {
        let d = sys.join(name);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("size"), format!("{size}\n")).unwrap();
        fs::write(d.join("dev"), format!("{dev}\n")).unwrap();
        fs::write(d.join("ro"), "0\n").unwrap();
        fs::write(d.join("removable"), "0\n").unwrap();
        if let Some(q) = d.parent().and_then(|p| p.parent()) {
            let _ = q;
        }
        let _ = rot;
        if part {
            fs::write(d.join("partition"), "1\n").unwrap();
        }
    }
    // rotational lives under queue/ on real sysfs; emulate for sda
    fs::create_dir_all(sys.join("sda/queue")).unwrap();
    fs::write(sys.join("sda/queue/rotational"), "1\n").unwrap();
    fs::write(
        &mounts,
        "/dev/sda2 / ext4 rw,relatime 0 0\n/dev/sda1 /boot vfat rw 0 0\n",
    )
    .unwrap();
    (sys, mounts)
}

#[test]
fn scans_devices_and_partitions() {
    let (sys, mounts) = fixture();
    let devs = scan(&sys, &mounts).unwrap();
    assert_eq!(devs.len(), 4);
    let sda = devs.iter().find(|d| d.name == "sda").unwrap();
    assert_eq!(sda.sectors, 976773168);
    assert_eq!(sda.kind, "disk");
    assert_eq!(sda.rotational, Some(true));
    let p1 = devs.iter().find(|d| d.name == "sda1").unwrap();
    assert_eq!(p1.kind, "part");
    assert_eq!(p1.parent.as_deref(), Some("sda"));
    assert_eq!(p1.fstype, "vfat");
    assert_eq!(p1.mountpoints, "/boot");
}

#[test]
fn tree_order_nests_partitions() {
    let (sys, mounts) = fixture();
    let devs = scan(&sys, &mounts).unwrap();
    let order = tree_order(&devs);
    let names: Vec<&str> = order.iter().map(|(_, d)| d.name.as_str()).collect();
    // partitions must follow their parent
    let sda_pos = names.iter().position(|n| *n == "sda").unwrap();
    let p1_pos = names.iter().position(|n| *n == "sda1").unwrap();
    assert!(p1_pos > sda_pos);
    assert_eq!(order[p1_pos].0, 1);
}

#[test]
fn human_size_formats() {
    assert_eq!(human_size(0, false), "0");
    assert_eq!(human_size(2048, false), "1M"); // 1 MiB
    assert_eq!(human_size(976773168, false), "465.8G");
    assert_eq!(human_size(2, true), "1024B");
}

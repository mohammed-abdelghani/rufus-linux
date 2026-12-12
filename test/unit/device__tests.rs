use super::*;

#[test]
fn partition_node_naming() {
    assert_eq!(partition_node("/dev/sdb", 1), "/dev/sdb1");
    assert_eq!(partition_node("/dev/sdb", 2), "/dev/sdb2");
    assert_eq!(partition_node("/dev/nvme0n1", 1), "/dev/nvme0n1p1");
    assert_eq!(partition_node("/dev/nvme0n1", 3), "/dev/nvme0n1p3");
    assert_eq!(partition_node("/dev/mmcblk0", 2), "/dev/mmcblk0p2");
}

#[test]
fn dev_or_partition_matching() {
    assert!(is_dev_or_partition_of("/dev/sda", "/dev/sda"));
    assert!(is_dev_or_partition_of("/dev/sda1", "/dev/sda"));
    assert!(is_dev_or_partition_of("/dev/nvme0n1p2", "/dev/nvme0n1"));
    assert!(is_dev_or_partition_of("/dev/mmcblk0p1", "/dev/mmcblk0"));
    // look-alikes must NOT match
    assert!(!is_dev_or_partition_of("/dev/sdaa", "/dev/sda"));
    assert!(!is_dev_or_partition_of("/dev/sdb1", "/dev/sda"));
    assert!(!is_dev_or_partition_of("/dev/mapper/root", "/dev/sda"));
    // "/dev/sda1p2" can never exist in the kernel, but matching it errs on
    // the safe side of the system-disk refusal
    assert!(is_dev_or_partition_of("/dev/sda1p2", "/dev/sda1"));
}

#[test]
fn detect_bus_finds_usb_through_scsi_layers() {
    // fake sysfs tree shaped like a real USB stick:
    // 6:0:0:0 -> target -> host -> usb interface -> usb device -> usb bus
    let base = std::env::temp_dir().join(format!("rufus-bustest-{}", std::process::id()));
    let dev_dir = base.join("devices/pci0/usb1/1-2/1-2:1.0/host6/target6:0:0/6:0:0:0");
    let class = base.join("class");
    let _ = std::fs::create_dir_all(&dev_dir);
    let _ = std::fs::create_dir_all(class.join("usb"));
    let _ = std::fs::create_dir_all(class.join("scsi_device"));
    // subsystem symlinks (real sysfs uses relative ../../class/X links)
    std::os::unix::fs::symlink("../../class/scsi_device", dev_dir.join("subsystem")).unwrap();
    let iface = dev_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    std::os::unix::fs::symlink("../../class/usb", iface.join("subsystem")).unwrap();

    let (usb, bus) = detect_bus(&dev_dir);
    assert!(usb, "USB stick must be detected through scsi layers");
    assert_eq!(bus, "usb");

    // a SATA disk: scsi_device -> target -> host -> ata link
    let sata = base.join("devices/pci0/ata1/link1/dev1.0/host0/target0:0:0/0:0:0:0");
    let _ = std::fs::create_dir_all(&sata);
    std::os::unix::fs::symlink("../../class/scsi_device", sata.join("subsystem")).unwrap();
    let ata_dev = sata.parent().unwrap().parent().unwrap().parent().unwrap();
    let _ = std::fs::create_dir_all(class.join("ata"));
    std::os::unix::fs::symlink("../../class/ata", ata_dev.join("subsystem")).unwrap();
    let (usb, bus) = detect_bus(&sata);
    assert!(!usb);
    assert_eq!(bus, "ata");

    // plain scsi without a known transport
    let plain = base.join("devices/pci0/host9/target9:0:0/9:0:0:0");
    let _ = std::fs::create_dir_all(&plain);
    std::os::unix::fs::symlink("../../class/scsi_device", plain.join("subsystem")).unwrap();
    let (usb, bus) = detect_bus(&plain);
    assert!(!usb);
    assert_eq!(bus, "scsi_device");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn system_root_detection() {
    let mounts = "\
/dev/sda2 / ext4 rw 0 0
/dev/sda1 /boot/efi vfat rw 0 0
/dev/sdb1 /media/usb vfat rw 0 0
tmpfs /tmp tmpfs rw 0 0
";
    assert_eq!(
        system_root_mount_in(mounts, "/dev/sda").as_deref(),
        Some("/")
    );
    assert_eq!(
        system_root_mount_in(mounts, "/dev/sda1").as_deref(),
        Some("/boot/efi")
    );
    // USB stick with no root/boot mount -> None
    assert_eq!(system_root_mount_in(mounts, "/dev/sdb"), None);
    // look-alike /dev/sdaX device must not be treated as system disk
    assert_eq!(system_root_mount_in(mounts, "/dev/sdaa"), None);
}

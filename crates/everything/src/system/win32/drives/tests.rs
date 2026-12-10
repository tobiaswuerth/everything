use std::env;
use std::path::PathBuf;

use windows_sys::Win32::System::WindowsProgramming::{
    DRIVE_CDROM, DRIVE_FIXED, DRIVE_NO_ROOT_DIR, DRIVE_RAMDISK, DRIVE_REMOTE, DRIVE_REMOVABLE,
};

use super::{device_of, fixed_drives, is_local_disk};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn only_fixed_disks_that_are_no_folder_of_another_drive_count() {
    let volume = wide(r"\Device\HarddiskVolume3");
    assert!(is_local_disk(DRIVE_FIXED, &volume));
    assert!(is_local_disk(DRIVE_FIXED, &[]), "a drive whose device is unknown stays");
    assert!(!is_local_disk(DRIVE_FIXED, &wide(r"\??\C:\Projects")), "subst");
    for other in [DRIVE_NO_ROOT_DIR, DRIVE_REMOVABLE, DRIVE_REMOTE, DRIVE_CDROM, DRIVE_RAMDISK] {
        assert!(!is_local_disk(other, &volume), "{other}");
    }
}

#[test]
fn the_system_drive_is_a_fixed_drive() {
    let system_drive = env::var("SystemDrive").expect("Windows sets SystemDrive");
    assert!(fixed_drives().contains(&PathBuf::from(format!(r"{system_drive}\"))));
}

#[test]
fn a_disk_drive_names_its_device() {
    let system_drive = env::var("SystemDrive").expect("Windows sets SystemDrive");
    let letter = system_drive.chars().next().expect("a letter");
    let device = String::from_utf16_lossy(&device_of(letter));
    assert!(device.starts_with(r"\Device\"), "{device}");
}

//! What is different about HID on Linux.

use std::ffi::CStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// The vendors whose devices we open. `packaging/linux/70-hidra.rules` lets the
/// user at the screen do that; a test keeps the two the same.
pub const VENDORS: &[u16] = &[0x03F0, 0x046D, 0x03EB, 0x093A, 0x0951, 0x0B05, 0x1038, 0x1532, 0x1B1C, 0x258A, 0x31E3, 0x3794];

/// The kernel shows what is behind a Logitech receiver as devices of their own,
/// next to the receiver. We ask the receiver itself, so those would come twice.
pub(crate) fn behind_receiver(path: &CStr) -> bool {
    let node = Path::new(std::ffi::OsStr::from_bytes(path.to_bytes()));
    let Some(name) = node.file_name() else { return false };
    let device = Path::new("/sys/class/hidraw").join(name).join("device");
    device.canonicalize().is_ok_and(|d| inside_hid(&d))
}

/// Whether the parent of a HID device is one too, by its name in /sys, such as
/// `0003:046D:C52B.0003`.
fn inside_hid(device: &Path) -> bool {
    let parent = device.parent().and_then(Path::file_name).and_then(|n| n.to_str()).unwrap_or_default();
    let parts: Vec<&str> = parent.split([':', '.']).collect();
    parts.len() == 4 && parts.iter().all(|p| p.len() == 4 && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Connected devices of our vendors that this user may not open.
pub fn denied(api: &crate::HidApi) -> Vec<String> {
    let mut names: Vec<String> = api
        .device_list()
        .filter(|d| VENDORS.contains(&d.vendor_id()))
        // SAFETY: a NUL-terminated path.
        .filter(|d| unsafe { libc::access(d.path().as_ptr(), libc::R_OK | libc::W_OK) } != 0)
        .map(|d| d.product_string().unwrap_or("a device").trim().to_string())
        .collect();
    names.sort();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_of_a_receiver() {
        const USB: &str = "/sys/devices/pci0000:00/0000:00:14.0/usb1/1-4/1-4:1.2/0003:046D:C52B.0003";
        assert!(!inside_hid(Path::new(USB)));
        assert!(inside_hid(&Path::new(USB).join("0003:046D:4079.0004")));
    }

    #[test]
    fn rules_name_our_vendors() {
        let rules = include_str!("../../../packaging/linux/70-hidra.rules");
        let found: Vec<&str> = rules.lines().filter(|l| l.starts_with("KERNEL==\"hidraw*\"")).collect();
        for v in VENDORS {
            let rule = format!("KERNELS==\"*:{v:04X}:");
            assert!(found.iter().any(|l| l.contains(&rule)), "{v:04X}");
        }
        assert_eq!(found.len(), VENDORS.len());
    }
}

//! Crashes a copy of this test program and looks at the report.
#![cfg(windows)]

use std::process::Command;

use hidra_config::crash;

const HOW: &str = "HIDRA_TEST_CRASH";

/// Not a test by itself: does nothing unless the one below starts it.
#[test]
fn crashes_if_asked_to() {
    let Ok(how) = std::env::var(HOW) else { return };
    crash::install("test.exe", "1.2.3", || std::fs::write(crash::dir().join("after"), "").unwrap());
    if how == "panic" {
        panic!("went wrong in {}", std::env::var("USERPROFILE").unwrap());
    }
    // SAFETY: it isn't; the crash is the point.
    unsafe { std::ptr::null_mut::<u32>().wrapping_add(4).write_volatile(1) };
}

#[test]
fn a_crash_leaves_a_report() {
    for (how, text) in [("panic", "went wrong in %USERPROFILE%"), ("write", "exception 0xc0000005 at crash-")] {
        let base = std::env::temp_dir().join(format!("hidra-crashing-{}-{how}", std::process::id()));
        std::fs::create_dir_all(base.join("Hidra")).unwrap();
        std::fs::write(base.join("Hidra/hidra.log"), "the last thing it did\n").unwrap();
        let out = Command::new(std::env::current_exe().unwrap()).args(["--exact", "crashes_if_asked_to"]).env(HOW, how).env("LOCALAPPDATA", &base).output().unwrap();
        assert!(!out.status.success());
        let dir = base.join("Hidra/crashes");
        let report = std::fs::read_to_string(crash::unseen(&dir).unwrap()).unwrap();
        println!("{report}");
        for part in ["Hidra 1.2.3 (test.exe)", "Windows 10.", text, "Thread: crashes_if_asked_to", ".exe+0x", "the last thing it did"] {
            assert!(report.contains(part), "{part:?} is missing in {report}");
        }
        assert!(dir.join("after").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
}

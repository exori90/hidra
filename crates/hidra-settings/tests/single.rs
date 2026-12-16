//! Starts the real program. Ignored because it opens windows; tools/Test-Window.ps1
//! runs it on a desktop of its own, out of sight.
#![cfg(windows)]

use std::process::{Child, Command};
use std::time::{Duration, Instant};

use hidra_config::window;

fn start() -> Child {
    Command::new(env!("CARGO_BIN_EXE_hidra-settings")).spawn().unwrap()
}

fn exits(c: &mut Child, within: Duration) -> bool {
    let end = Instant::now() + within;
    while Instant::now() < end {
        if c.try_wait().unwrap().is_some() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
#[ignore = "opens windows; run tools/Test-Window.ps1"]
fn one_window_that_quit_closes() {
    // A double click: two programs at once. One stays.
    let (mut a, mut b) = (start(), start());
    let end = Instant::now() + Duration::from_secs(15);
    let (a_gone, b_gone) = loop {
        let gone = (a.try_wait().unwrap().is_some(), b.try_wait().unwrap().is_some());
        if gone.0 || gone.1 || Instant::now() > end {
            break gone;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(a_gone != b_gone, "exactly one must exit: {a_gone} {b_gone}");
    assert!(window::find().is_some());
    let mut left = if a_gone { b } else { a };
    assert!(!exits(&mut left, Duration::from_secs(1)));
    assert!(window::close());
    assert!(exits(&mut left, Duration::from_secs(2)));

    // Quit while the window is still opening.
    for ms in [20, 100, 300] {
        let mut c = start();
        std::thread::sleep(Duration::from_millis(ms));
        let closed = window::close();
        // With 20 ms the program may not have said yet that it is there.
        if !exits(&mut c, Duration::from_secs(2)) {
            assert_eq!(ms, 20, "left open ({closed})");
            assert!(window::close() && exits(&mut c, Duration::from_secs(2)));
        }
    }
}

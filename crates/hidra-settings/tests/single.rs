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

/// Stands in for the tray app, which the widget looks for.
fn pretend_tray() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DefWindowProcW, RegisterClassW, WNDCLASSW};
    unsafe extern "system" fn proc(h: windows_sys::Win32::Foundation::HWND, m: u32, w: usize, l: isize) -> isize {
        // SAFETY: forwarding the arguments we were given.
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    let class: Vec<u16> = "hidra-session\0".encode_utf16().collect();
    let null = std::ptr::null_mut();
    // SAFETY: the name outlives the calls.
    let h = unsafe {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: class.as_ptr(), ..std::mem::zeroed() });
        CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, null, null, null, std::ptr::null())
    };
    assert!(!h.is_null());
}

fn wait_for<T>(what: &str, seconds: u64, look: impl Fn() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(t) = look() {
            return t;
        }
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
#[ignore = "opens windows; run tools/Test-Window.ps1"]
fn the_widget_shows_and_goes() {
    use hidra_config::status::{self, Battery, Status};
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, GetWindowRect, IsWindowVisible, PostMessageW, GWL_EXSTYLE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT};

    pretend_tray();
    let home = std::env::temp_dir().join(format!("hidra-widget-{}", std::process::id()));
    let dir = home.join("Hidra");
    std::fs::create_dir_all(&dir).unwrap();
    let config = |text: &str| std::fs::write(dir.join("config.toml"), format!("[widget]\non = true\n{text}")).unwrap();
    let level = |percent| {
        let b = Battery { name: "Mouse".into(), percent, step: 1, ..Battery::default() };
        status::save(&dir.join("status.toml"), &Status { batteries: vec![b], profile: Some("Game".into()), ..Status::default() }).unwrap();
    };
    let widget = || Command::new(env!("CARGO_BIN_EXE_hidra-settings")).arg("--widget").env("APPDATA", &home).env("LOCALAPPDATA", &home).spawn().unwrap();
    let seen = || {
        let h = window::find_title(window::WIDGET_TITLE)?;
        // SAFETY: a stale handle is refused.
        let mut r: RECT = unsafe { std::mem::zeroed() };
        let (visible, style) = unsafe { GetWindowRect(h, &mut r); (IsWindowVisible(h) != 0, GetWindowLongPtrW(h, GWL_EXSTYLE) as u32) };
        visible.then_some((r.left, r.top, r.right - r.left, r.bottom - r.top, style))
    };

    // Where someone has put it, on top, and not in Alt+Tab.
    std::fs::write(dir.join("widget-place.toml"), "x = 300.0\ny = 200.0\nright = false\nbottom = false\n").unwrap();
    config("always = false\nbelow = 20\n");
    level(15);
    let mut w = widget();
    let want = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let at = wait_for("it shows in its place", 15, || seen().filter(|s| (s.0, s.1) == (300, 200) && s.4 & want == want));
    println!("widget at {at:?}");
    assert!(at.2 > 60 && at.2 < 800 && at.3 > 30 && at.3 < 400, "{at:?}");
    // A second one leaves it alone.
    assert!(exits(&mut widget(), Duration::from_secs(5)));
    // Drag it. There is no real pointer on this desktop, so it goes by the messages.
    let h = window::find_title(window::WIDGET_TITLE).unwrap();
    let mouse = |message, held, x: isize, y: isize| {
        // SAFETY: no pointers in these messages.
        unsafe { PostMessageW(h, message, held, (y << 16) | x) };
    };
    // Windows says right after each move that the pointer has left, and then the button
    // counts for nothing, so the two go together.
    let pause = || std::thread::sleep(Duration::from_millis(150));
    mouse(WM_MOUSEMOVE, 0, 20, 20);
    mouse(WM_LBUTTONDOWN, 1, 20, 20);
    pause();
    for (x, y) in [(35, 30), (60, 50)] {
        mouse(WM_MOUSEMOVE, 1, x, y);
        pause();
    }
    mouse(WM_MOUSEMOVE, 1, 35, 30);
    mouse(WM_LBUTTONUP, 0, 35, 30);
    let moved = wait_for("it can be dragged", 5, || seen().filter(|s| s.0 > 310 && s.1 > 205));
    println!("dragged to {moved:?}");
    let place = wait_for("its place is kept", 5, || hidra_config::widget::load_place(&dir.join("widget-place.toml")).filter(|p| (p.x, p.y) != (300.0, 200.0)));
    assert_eq!((place.x as i32, place.y as i32), (moved.0, moved.1));
    // Locked: clicks go through it. And larger.
    config("always = false\nbelow = 20\nlocked = true\nsize = \"large\"\n");
    wait_for("it is locked", 5, || seen().filter(|s| s.4 & WS_EX_TRANSPARENT != 0 && s.4 & want == want && s.2 > at.2));
    // Back in the corner, and nothing of it outside the screen.
    std::fs::remove_file(dir.join("widget-place.toml")).unwrap();
    let corner = wait_for("it goes to the corner", 5, || seen().filter(|s| s.0 > moved.0 + 100 && s.1 > moved.1 + 100));
    println!("widget in the corner at {corner:?}");
    // The battery is charged.
    level(80);
    assert!(exits(&mut w, Duration::from_secs(5)), "it goes by itself");
    // Quit closes it.
    level(10);
    let mut w = widget();
    wait_for("it is back", 15, seen);
    assert!(window::close_widget() && exits(&mut w, Duration::from_secs(2)));
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
#[ignore = "opens windows; run tools/Test-Window.ps1"]
fn one_quick_panel_at_a_time() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    let panel = || Command::new(env!("CARGO_BIN_EXE_hidra-settings")).args(["--panel", "400", "400"]).spawn().unwrap();
    // A new click closes the panel that is there, even one that never got the keyboard.
    let mut a = panel();
    wait_for("the panel opens", 15, || window::find_title(window::PANEL_TITLE));
    let mut b = panel();
    assert!(exits(&mut a, Duration::from_secs(6)), "the older panel goes");
    assert!(!exits(&mut b, Duration::from_secs(1)), "the newer one stays");
    // Clicks in quick succession: one stays.
    let (mut c, mut d) = (panel(), panel());
    let end = Instant::now() + Duration::from_secs(15);
    let mut left = loop {
        let gone = [b.try_wait().unwrap().is_some(), c.try_wait().unwrap().is_some(), d.try_wait().unwrap().is_some()];
        if gone.iter().filter(|g| **g).count() == 2 {
            break [b, c, d].into_iter().zip(gone).find(|(_, g)| !g).unwrap().0;
        }
        assert!(Instant::now() < end, "left open: {gone:?}");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(!exits(&mut left, Duration::from_secs(1)));
    let h = wait_for("it is there", 5, || window::find_title(window::PANEL_TITLE));
    // SAFETY: a plain message; a stale handle is refused.
    unsafe { PostMessageW(h, WM_CLOSE, 0, 0) };
    assert!(exits(&mut left, Duration::from_secs(5)));
}

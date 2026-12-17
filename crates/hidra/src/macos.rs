//! macOS glue: the main loop and what wakes it, hot-plug, notices. The same
//! functions as in `win.rs`.

use std::ffi::{c_char, c_void};
use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

use block2::RcBlock;
use hidra_config::macos;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSWorkspace, NSWorkspaceDidActivateApplicationNotification};
use objc2_foundation::{NSActivityOptions, NSBundle, NSDate, NSDefaultRunLoopMode, NSNotification, NSPoint, NSProcessInfo, NSString};
use objc2_user_notifications::{UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest, UNUserNotificationCenter};

pub use crate::unix::*;
use crate::worker::Cmd;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFRunLoopDefaultMode: *const c_void;
    fn CFRunLoopGetCurrent() -> *mut c_void;
    fn CFRunLoopAddSource(run_loop: *mut c_void, source: *mut c_void, mode: *const c_void);
    fn CFRunLoopRun();
}

extern "C" {
    /// libdispatch; `dispatch_get_main_queue()` is the address of the first.
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IONotificationPortCreate(main_port: u32) -> *mut c_void;
    fn IONotificationPortGetRunLoopSource(port: *mut c_void) -> *mut c_void;
    fn IOServiceAddMatchingNotification(port: *mut c_void, kind: *const c_char, matching: *mut c_void, call: extern "C" fn(*mut c_void, u32), context: *mut c_void, iterator: *mut u32) -> i32;
    fn IOIteratorNext(iterator: u32) -> u32;
    fn IOObjectRelease(object: u32) -> i32;
}

/// Wakes the main thread.
#[derive(Clone)]
pub struct Waker(());

impl Waker {
    pub fn wake(&self) {
        // SAFETY: the main queue always exists, and the function takes no context.
        unsafe { dispatch_async_f(&raw const _dispatch_main_q, std::ptr::null_mut(), post) };
    }
}

/// On the main thread: end its wait for an event.
extern "C" fn post(_: *mut c_void) {
    let Some(main) = MainThreadMarker::new() else { return };
    let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::ApplicationDefined,
        NSPoint::new(0.0, 0.0),
        NSEventModifierFlags::empty(),
        0.0,
        0,
        None,
        WAKE,
        0,
        0,
    );
    if let Some(e) = event {
        NSApplication::sharedApplication(main).postEvent_atStart(&e, false);
    }
}

/// The number of our event.
const WAKE: i16 = 0x4864;

/// The main thread's event loop.
pub struct MainLoop {
    main: MainThreadMarker,
    ending: Arc<AtomicBool>,
}

/// Call this before anything starts a thread.
pub fn main_loop() -> (Waker, MainLoop) {
    let ending = Arc::new(AtomicBool::new(false));
    let end = Arc::clone(&ending);
    macos::on_signals(&[libc::SIGTERM, libc::SIGINT, libc::SIGHUP], move |_| {
        end.store(true, Ordering::SeqCst);
        Waker(()).wake();
    });
    let main = MainThreadMarker::new().expect("main calls this");
    let app = NSApplication::sharedApplication(main);
    // An icon in the menu bar, none in the Dock.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    // macOS slows down programs without a window, and macros and lights with them. The
    // computer may still go to sleep.
    let options = NSActivityOptions::UserInitiatedAllowingIdleSystemSleep | NSActivityOptions::LatencyCritical;
    let activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(options, &NSString::from_str("Plays macros and lighting effects"));
    // For as long as we run.
    std::mem::forget(activity);
    (Waker(()), MainLoop { main, ending })
}

impl MainLoop {
    /// Calls `on_wake` for each wake-up, until it returns false or the app has to end.
    pub fn run(&self, mut on_wake: impl FnMut() -> bool) {
        let app = NSApplication::sharedApplication(self.main);
        app.finishLaunching();
        loop {
            // SAFETY: a constant of the system.
            let mode = unsafe { NSDefaultRunLoopMode };
            let event = app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&NSDate::distantFuture()), mode, true);
            let Some(event) = event else { continue };
            if event.r#type() != NSEventType::ApplicationDefined || event.subtype().0 != WAKE {
                app.sendEvent(&event);
                continue;
            }
            crate::input::look_at_layout();
            if self.ending.load(Ordering::SeqCst) || !on_wake() {
                return;
            }
        }
    }
}

/// For the log.
pub fn about() -> String {
    let bundle = NSBundle::mainBundle().bundleIdentifier().map_or("no app bundle".into(), |b| b.to_string());
    format!("{} in {bundle}", std::env::consts::ARCH)
}

extern "C" fn devices_changed(context: *mut c_void, iterator: u32) {
    // SAFETY: the context is the channel that `register_hotplug` leaks. The watch is
    // armed again by reading the list to its end.
    unsafe {
        loop {
            match IOIteratorNext(iterator) {
                0 => break,
                service => IOObjectRelease(service),
            };
        }
        let _ = (*context.cast::<Sender<Cmd>>()).send(Cmd::Rediscover);
    }
}

/// Tell the worker when a HID device comes or goes.
pub fn register_hotplug(tx: Sender<Cmd>) {
    std::thread::spawn(move || {
        let context = Box::into_raw(Box::new(tx));
        // SAFETY: the names end with a zero, `matching` is used up by each call, and
        // everything else lives as long as this thread, which never ends.
        unsafe {
            let port = IONotificationPortCreate(0);
            if port.is_null() {
                return tracing::warn!("hot-plug events unavailable");
            }
            CFRunLoopAddSource(CFRunLoopGetCurrent(), IONotificationPortGetRunLoopSource(port), kCFRunLoopDefaultMode);
            for kind in [c"IOServiceFirstMatch", c"IOServiceTerminate"] {
                let mut iterator = 0;
                let r = IOServiceAddMatchingNotification(port, kind.as_ptr(), IOServiceMatching(c"IOHIDDevice".as_ptr()), devices_changed, context.cast(), &mut iterator);
                if r != 0 {
                    tracing::warn!("hot-plug events unavailable ({r:#x})");
                    continue;
                }
                devices_changed(context.cast(), iterator);
            }
            CFRunLoopRun();
        }
    });
}

/// From the main thread, whose loop the news comes through.
pub fn track_foreground(tx: Sender<Cmd>) {
    let tell = move || {
        let _ = tx.send(Cmd::Foreground(macos::desktop::in_front().unwrap_or_default()));
    };
    tell();
    let block = RcBlock::new(move |_: NonNull<NSNotification>| tell());
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: the block is called on the thread that sends this one, the main thread.
    let observer = unsafe { center.addObserverForName_object_queue_usingBlock(Some(NSWorkspaceDidActivateApplicationNotification), None, None, &block) };
    // For as long as we run.
    std::mem::forget(observer);
}

/// Call `changed` whenever a file in `dir` is created, renamed or written.
pub fn watch_dir(dir: PathBuf, changed: impl Fn() + Send + 'static) {
    macos::watch_dir(dir, changed);
}

pub fn toast(title: &str, text: &str) {
    notify(title, title, text);
}

/// Also a notice; a new one replaces it.
pub fn popup(title: &str, text: &str) {
    notify("popup", title, text);
}

fn notify(id: &str, title: &str, text: &str) {
    // macOS ends a program that asks for this without being an app.
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        return tracing::warn!("no notice outside of the app bundle: {title}");
    }
    let (id, title, text) = (id.to_string(), title.to_string(), text.to_string());
    // Asks the user once; after that the answer comes at once.
    let allowed = RcBlock::new(move |yes: objc2::runtime::Bool, _: *mut objc2_foundation::NSError| {
        if !yes.as_bool() {
            return tracing::warn!("notices are not allowed");
        }
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&title));
        content.setBody(&NSString::from_str(&text));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(&id), &content, None);
        UNUserNotificationCenter::currentNotificationCenter().addNotificationRequest_withCompletionHandler(&request, None);
    });
    UNUserNotificationCenter::currentNotificationCenter().requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &allowed);
}

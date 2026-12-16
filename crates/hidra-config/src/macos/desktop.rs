//! Which programs have a window, and which is in front.

use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};

/// What people call a program: the name of its app, or of its file if it isn't one.
fn name(app: &NSRunningApplication) -> Option<String> {
    let file = app.bundleURL().or_else(|| app.executableURL())?.lastPathComponent()?.to_string();
    Some(file.strip_suffix(".app").map(str::to_string).unwrap_or(file))
}

/// Only right on a thread with a run loop, such as the main thread.
pub fn in_front() -> Option<String> {
    name(&*NSWorkspace::sharedWorkspace().frontmostApplication()?)
}

/// Names of the programs in the Dock, sorted.
pub fn open_programs() -> Vec<String> {
    let us = std::process::id() as i32;
    let apps = NSWorkspace::sharedWorkspace().runningApplications();
    let in_dock = apps.iter().filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular && a.processIdentifier() != us);
    let mut names: Vec<String> = in_dock.filter_map(|a| name(&a)).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}

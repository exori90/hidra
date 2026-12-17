//! What Linux and macOS have in common: one instance, and starting programs.

use std::path::Path;

use hidra_config::window;

/// False if there is another instance. `wait` for one that is ending.
pub fn single_instance(wait: bool) -> bool {
    let tries = if wait { 100 } else { 1 };
    (0..tries).any(|i| {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        window::claim_name(window::APP)
    })
}

/// Ask the running instance to quit the normal way and wait until it has.
pub fn quit_running_instance() -> bool {
    window::end(window::APP)
}

/// The quick panel comes to the front by itself here.
pub fn pass_the_front() {}

pub fn start_program(program: &Path, arg: Option<&str>) -> std::io::Result<()> {
    window::open(&program.to_string_lossy(), arg.unwrap_or_default()).map_err(std::io::Error::other)
}

pub fn open_config(file: &Path) -> std::io::Result<()> {
    start_program(file, None)
}

pub fn open_folder(folder: &Path) -> std::io::Result<()> {
    start_program(folder, None)
}

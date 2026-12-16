//! Start at login: a file in the user's LaunchAgents folder, which launchd reads
//! when the user logs in.

use std::path::{Path, PathBuf};

fn file() -> PathBuf {
    crate::base("HIDRA_LAUNCH_AGENTS", "Library/LaunchAgents").join("com.github.exori90.hidra.plist")
}

pub fn enabled() -> bool {
    file().exists()
}

fn plist(exe: &str) -> String {
    let exe = exe.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>com.github.exori90.hidra</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe}</string>
        <string>--background</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>ProcessType</key>
    <string>Interactive</string>
</dict>
</plist>
"#
    )
}

/// Start `exe` (the tray app) at login, or stop doing so.
pub fn set(exe: &Path, on: bool) -> Result<(), String> {
    let path = file();
    let done = if on {
        path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, plist(&exe.to_string_lossy())))
    } else {
        std::fs::remove_file(&path).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
    };
    done.map_err(|e| format!("cannot change {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_system_can_read_it() {
        let path = std::env::temp_dir().join(format!("hidra-{}.plist", std::process::id()));
        std::fs::write(&path, super::plist("/Applications/A & B.app/Contents/MacOS/hidra")).unwrap();
        let out = std::process::Command::new("/usr/bin/plutil").args(["-extract", "ProgramArguments.0", "raw"]).arg(&path).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "/Applications/A & B.app/Contents/MacOS/hidra");
        std::fs::remove_file(&path).unwrap();
    }
}

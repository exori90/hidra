//! Start at login: a file in the user's autostart folder, as every desktop knows
//! it. <https://specifications.freedesktop.org/autostart-spec/latest/>

use std::path::{Path, PathBuf};

fn file() -> PathBuf {
    crate::base("XDG_CONFIG_HOME", ".config").join("autostart/hidra.desktop")
}

pub fn enabled() -> bool {
    // Some desktops switch it off with a line instead of removing the file.
    std::fs::read_to_string(file()).is_ok_and(|t| !t.lines().any(|l| matches!(l.trim(), "Hidden=true" | "X-GNOME-Autostart-enabled=false")))
}

/// An argument of an `Exec` line.
fn quoted(arg: &str) -> String {
    let mut out = String::from("\"");
    for c in arg.chars() {
        match c {
            // Once for the argument and once for the file.
            '\\' => out.push_str("\\\\\\\\"),
            '"' | '`' | '$' => out.extend(["\\\\", c.encode_utf8(&mut [0; 4])]),
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out + "\""
}

/// Start `exe` (the tray app) at login, or stop doing so.
pub fn set(exe: &Path, on: bool) -> Result<(), String> {
    let path = file();
    let done = if on {
        let exec = quoted(&exe.to_string_lossy());
        let text = format!("[Desktop Entry]\nType=Application\nName=Hidra\nIcon=hidra\nExec={exec} --background\nTerminal=false\n");
        path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, text))
    } else {
        std::fs::remove_file(&path).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
    };
    done.map_err(|e| format!("cannot change {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn exec_lines() {
        assert_eq!(super::quoted("/usr/bin/hidra"), "\"/usr/bin/hidra\"");
        assert_eq!(super::quoted("/a b/100%$x"), r#""/a b/100%%\\$x""#);
    }
}

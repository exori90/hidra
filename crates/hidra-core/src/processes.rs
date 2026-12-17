//! Running programs: from a process snapshot (ToolHelp) on Windows, not WMI or
//! performance counters, from /proc on Linux, and from libproc on macOS.

/// Id and file name of every running process. Unlike opening a process, this
/// also works for programs that run as administrator.
#[cfg(windows)]
pub fn processes() -> Vec<(u32, String)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };

    let mut found = Vec::new();
    // SAFETY: plain Win32 calls with a correctly sized, zeroed PROCESSENTRY32W;
    // the snapshot handle is closed before returning.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            found.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..len])));
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    found
}

/// Id and name of every running program.
#[cfg(target_os = "linux")]
pub fn processes() -> Vec<(u32, String)> {
    let pids = std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok());
    pids.filter_map(|pid: u32| {
        let dir = format!("/proc/{pid}");
        let line = std::fs::read(format!("{dir}/cmdline")).ok()?;
        let args: Vec<_> = line.split(|b| *b == 0).filter(|a| !a.is_empty()).map(String::from_utf8_lossy).collect();
        // Other users' programs don't say where their file is.
        let exe = std::fs::read_link(format!("{dir}/exe")).ok().map(|p| p.to_string_lossy().into_owned());
        Some((pid, name(exe.as_deref(), &args)?))
    })
    .collect()
}

/// What people call a program: the name of its file, or of the script or
/// Windows program that the file runs.
#[cfg(any(target_os = "linux", test))]
fn name<S: AsRef<str>>(exe: Option<&str>, args: &[S]) -> Option<String> {
    let file = |path: &str| path.rsplit(['/', '\\']).next().unwrap_or_default().to_string();
    let first = args.first()?.as_ref();
    // Wine puts the path of the Windows program first.
    if first.contains('\\') || first.to_ascii_lowercase().ends_with(".exe") {
        return Some(file(first));
    }
    let program = file(exe.map_or(first, |e| e.trim_end_matches(" (deleted)")));
    let runs_others = ["python", "perl", "ruby", "bash", "dash", "sh", "node", "wine"].iter().any(|i| {
        program.strip_prefix(i).is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-') || rest == "64-preloader" || rest == "-preloader")
    });
    let script = args[1..].iter().map(AsRef::as_ref).find(|a| !a.starts_with('-')).filter(|_| runs_others);
    Some(script.map_or(program, file))
}

/// Id and file name of every running process.
#[cfg(target_os = "macos")]
pub fn processes() -> Vec<(u32, String)> {
    // SAFETY: the sizes are those of the buffers, and what is read back is only as
    // much as was written.
    unsafe {
        let mut pids = vec![0i32; libc::proc_listallpids(std::ptr::null_mut(), 0).max(0) as usize + 64];
        let n = libc::proc_listallpids(pids.as_mut_ptr().cast(), std::mem::size_of_val(&pids[..]) as i32);
        pids.truncate(n.max(0) as usize);
        pids.into_iter()
            .filter_map(|pid| {
                let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
                let len = libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32);
                let path = std::str::from_utf8(&path[..len.max(0) as usize]).ok().filter(|p| !p.is_empty())?;
                Some((pid as u32, path.rsplit('/').next()?.to_string()))
            })
            .collect()
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn processes() -> Vec<(u32, String)> {
    Vec::new()
}

/// Which of these programs are running, by file name without ".exe", sorted. macOS and
/// Linux have no such ending.
pub fn running(programs: &[&str]) -> Vec<String> {
    let mut found: Vec<String> = processes().into_iter().map(|(_, name)| name).filter(|n| is_one_of(n, programs)).collect();
    found.sort();
    found.dedup();
    found
}

fn is_one_of(file: &str, programs: &[&str]) -> bool {
    let file = file.to_ascii_lowercase();
    programs.contains(&file.strip_suffix(".exe").unwrap_or(&file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_program_on_each_system() {
        let programs = ["lghub_agent"];
        assert_eq!(["LGHUB_Agent.exe", "lghub_agent", "lghub_agent_2"].map(|f| is_one_of(f, &programs)), [true, true, false]);
    }

    #[test]
    fn finds_this_program() {
        let us = processes().into_iter().find(|(pid, _)| *pid == std::process::id()).unwrap().1;
        assert!(us.starts_with("hidra_core-"), "{us}");
    }

    #[test]
    fn names() {
        let name = |exe, args: &[&str]| name(exe, args).unwrap();
        assert_eq!(name(Some("/usr/lib/firefox/firefox (deleted)"), &["firefox"]), "firefox");
        assert_eq!(name(Some("/usr/bin/python3.12"), &["/usr/bin/python3", "-u", "/usr/bin/openrazer-daemon", "-F"]), "openrazer-daemon");
        assert_eq!(name(Some("/usr/bin/python3.12"), &["python3"]), "python3.12");
        assert_eq!(name(Some("/opt/wine64-preloader"), &["Z:\\Games\\My Game.exe", "-windowed"]), "My Game.exe");
        assert_eq!(name(None, &["/usr/sbin/cupsd", "-l"]), "cupsd");
        assert_eq!(name(Some("/usr/bin/shotwell"), &["shotwell", "a.png"]), "shotwell");
    }
}

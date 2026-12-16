//! Detect running iCUE processes. Uses a process snapshot (ToolHelp), not WMI
//! or performance counters.

/// Names of running processes that belong to iCUE / Corsair's services.
pub fn running() -> Vec<String> {
    let me = std::process::id();
    let mut found: Vec<String> = processes().into_iter().filter(|(pid, name)| *pid != me && is_icue(name)).map(|(_, name)| name).collect();
    found.sort();
    found.dedup();
    found
}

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

#[cfg(not(windows))]
pub fn processes() -> Vec<(u32, String)> {
    Vec::new()
}

/// iCUE's UI (`iCUE.exe`), its plugin hosts, and Corsair's services
/// (`Corsair.Service.exe`, `CorsairCpuIdService.exe`, ...). Our own tools are
/// named `corsair-*` (test programs `corsair_*`) and are excluded.
pub fn is_icue(exe: &str) -> bool {
    let n = exe.to_ascii_lowercase();
    if n.starts_with("corsair-") || n.starts_with("corsair_") {
        return false;
    }
    n.starts_with("icue") || n.starts_with("corsair") || n.starts_with("cuell")
}

#[cfg(test)]
mod tests {
    use super::is_icue;

    #[test]
    fn names() {
        assert!(is_icue("iCUE.exe"));
        assert!(is_icue("Corsair.Service.exe"));
        assert!(is_icue("CorsairCpuIdService.exe"));
        assert!(!is_icue("corsair-probe.exe"));
        assert!(!is_icue("corsair_tray-8f0b30ddac475427.exe"));
        assert!(!is_icue("explorer.exe"));
    }
}

//! Detect running iCUE processes.

/// Names of running processes that belong to iCUE / Corsair's services.
pub fn running() -> Vec<String> {
    let mut found: Vec<String> = hidra_core::processes::processes().into_iter().map(|(_, name)| name).filter(|n| is_icue(n)).collect();
    found.sort();
    found.dedup();
    found
}

/// iCUE's UI (`iCUE.exe`), its plugin hosts, and Corsair's services
/// (`Corsair.Service.exe`, `CorsairCpuIdService.exe`, ...). Our own tools are
/// named `corsair-*` (test programs `corsair_*`) and are excluded. On Linux:
/// ckb-next and OpenLinkHub.
pub fn is_icue(exe: &str) -> bool {
    let n = exe.to_ascii_lowercase();
    if n.starts_with("corsair-") || n.starts_with("corsair_") {
        return false;
    }
    n.starts_with("icue") || n.starts_with("corsair") || n.starts_with("cuell") || n == "ckb-next-daemon" || n == "openlinkhub"
}

#[cfg(test)]
mod tests {
    use super::is_icue;

    #[test]
    fn names() {
        assert!(is_icue("iCUE.exe"));
        assert!(is_icue("iCUE"));
        assert!(is_icue("Corsair.Service.exe"));
        assert!(is_icue("CorsairCpuIdService.exe"));
        assert!(!is_icue("corsair-probe.exe"));
        assert!(!is_icue("corsair_proto-8f0b30ddac475427.exe"));
        assert!(!is_icue("explorer.exe"));
    }
}

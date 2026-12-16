//! Is this file our installer? Asks Windows about the signature and reads who
//! signed it and the version inside the signed file.

use std::fs::File;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use corsair_config::updates::Version;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Security::Cryptography::{CertGetNameStringW, CERT_NAME_ATTR_TYPE, szOID_COMMON_NAME};
use windows_sys::Win32::Security::WinTrust::{
    WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO, WTD_CHOICE_FILE, WTD_REVOKE_NONE,
    WTD_REVOKE_WHOLECHAIN, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, FILE_SHARE_READ, VS_FIXEDFILEINFO,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// The name in the certificate. It stays the same when the certificate is
/// renewed, unlike the thumbprint.
const PUBLISHER: &str = "Gustav Sivander";
/// Tells our installer from other programs by the same publisher.
const PRODUCT: &str = "Corsair Tray";

/// A checked installer. While this exists nobody can change or replace the
/// file, so what was checked is what gets started.
pub struct Installer {
    path: PathBuf,
    pub version: Version,
    _file: File,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

impl Installer {
    pub fn open(path: &Path, online: bool) -> Result<Self, String> {
        let file = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(path).map_err(|e| e.to_string())?;
        let signer = signer(path, &file, online)?;
        if signer != PUBLISHER {
            return Err(format!("signed by {signer:?}, not by us"));
        }
        let (product, version) = version_info(path).ok_or("no version in the file")?;
        // Inno Setup pads the name with spaces.
        if product.trim() != PRODUCT {
            return Err(format!("this is {product:?}, not {PRODUCT}"));
        }
        Ok(Self { path: path.into(), version, _file: file })
    }

    pub fn start(self) -> Result<(), String> {
        let (file, args) = (wide(&self.path.to_string_lossy()), wide("/SILENT /NORESTART"));
        let null = std::ptr::null();
        // SAFETY: valid NUL-terminated strings. Returns once the user has
        // answered Windows' question and the installer runs.
        let r = unsafe { ShellExecuteW(std::ptr::null_mut(), null, file.as_ptr(), args.as_ptr(), null, SW_SHOWNORMAL) } as usize;
        match r {
            5 => Err("the installer wasn't allowed to start".into()),
            0..=32 => Err(format!("the installer didn't start ({r})")),
            _ => Ok(()),
        }
    }
}

/// The name of the signer, if Windows trusts the signature.
fn signer(path: &Path, file: &File, online: bool) -> Result<String, String> {
    const NO_WINDOW: HWND = -1isize as HWND;
    let path = wide(&path.to_string_lossy());
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: path.as_ptr(),
        hFile: file.as_raw_handle(),
        pgKnownSubject: std::ptr::null_mut(),
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: all pointers are to locals that outlive both calls; the state is
    // read only between VERIFY and CLOSE, and only if VERIFY succeeded.
    unsafe {
        let mut data: WINTRUST_DATA = std::mem::zeroed();
        data.cbStruct = std::mem::size_of::<WINTRUST_DATA>() as u32;
        data.dwUIChoice = WTD_UI_NONE;
        data.fdwRevocationChecks = if online { WTD_REVOKE_WHOLECHAIN } else { WTD_REVOKE_NONE };
        data.dwUnionChoice = WTD_CHOICE_FILE;
        data.Anonymous = WINTRUST_DATA_0 { pFile: &mut info };
        data.dwStateAction = WTD_STATEACTION_VERIFY;
        let status = WinVerifyTrust(NO_WINDOW, &mut action, (&raw mut data).cast());
        let name = if status == 0 { signer_name(data.hWVTStateData) } else { None };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(NO_WINDOW, &mut action, (&raw mut data).cast());
        if status != 0 {
            return Err(format!("Windows doesn't trust the signature ({status:#010x})"));
        }
        name.ok_or_else(|| "cannot read who signed the file".into())
    }
}

/// # Safety
/// `state` must come from a successful, still open WinVerifyTrust call.
unsafe fn signer_name(state: windows_sys::Win32::Foundation::HANDLE) -> Option<String> {
    // SAFETY: see above; every pointer is checked before use.
    unsafe {
        let data = WTHelperProvDataFromStateData(state);
        if data.is_null() {
            return None;
        }
        let signer = WTHelperGetProvSignerFromChain(data, 0, 0, 0);
        if signer.is_null() {
            return None;
        }
        let cert = WTHelperGetProvCertFromChain(signer, 0);
        if cert.is_null() || (*cert).pCert.is_null() {
            return None;
        }
        let mut buf = [0u16; 256];
        let n = CertGetNameStringW((*cert).pCert, CERT_NAME_ATTR_TYPE, 0, szOID_COMMON_NAME.cast(), buf.as_mut_ptr(), buf.len() as u32);
        Some(String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)]))
    }
}

/// Product name and version from the file's version resource.
fn version_info(path: &Path) -> Option<(String, Version)> {
    let path = wide(&path.to_string_lossy());
    // SAFETY: the buffer has the size Windows asked for; the pointers
    // VerQueryValueW returns point into it and are used while it lives.
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut());
        let mut buf = vec![0u8; size as usize];
        if size == 0 || GetFileVersionInfoW(path.as_ptr(), 0, size, buf.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let query = |what: &str| {
            let mut at = std::ptr::null_mut();
            let mut len = 0;
            (VerQueryValueW(buf.as_ptr().cast(), wide(what).as_ptr(), &mut at, &mut len) != 0 && len > 0).then_some((at, len as usize))
        };
        let (fixed, _) = query("\\")?;
        let f = fixed.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        let version = (f.dwFileVersionMS >> 16, f.dwFileVersionMS & 0xFFFF, f.dwFileVersionLS >> 16);
        let (langs, _) = query("\\VarFileInfo\\Translation")?;
        let [lang, codepage] = langs.cast::<[u16; 2]>().read_unaligned();
        let (name, len) = query(&format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\ProductName"))?;
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(name.cast::<u16>(), len));
        Some((name.trim_end_matches('\0').into(), (version.0.into(), version.1.into(), version.2.into())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(path: &Path) -> String {
        Installer::open(path, false).err().expect("must be refused")
    }

    #[test]
    fn refuses_files_that_are_not_ours() {
        assert!(error(&std::env::current_exe().unwrap()).contains("doesn't trust")); // unsigned
        let windows = std::env::var("SystemRoot").unwrap();
        assert!(error(&Path::new(&windows).join("explorer.exe")).contains("not by us"));
        assert!(Installer::open(Path::new("no-such-file.exe"), false).is_err());
    }

    /// Needs the result of tools/Publish.ps1.
    #[test]
    #[ignore = "needs a published installer in target/dist"]
    fn accepts_the_installer_and_refuses_a_changed_one() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let version = corsair_config::updates::current();
        let setup = root.join("dist").join(corsair_config::updates::file_name(version));
        assert_eq!(Installer::open(&setup, true).map(|i| i.version), Ok(version));
        // Signed by us, but not the installer.
        assert!(error(&root.join("publish/release/corsair-settings.exe")).contains("not Corsair Tray"));

        let mut bytes = std::fs::read(&setup).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 1;
        let changed = std::env::temp_dir().join(format!("corsair-changed-{}.exe", std::process::id()));
        std::fs::write(&changed, bytes).unwrap();
        let e = error(&changed);
        std::fs::remove_file(&changed).unwrap();
        assert!(e.contains("doesn't trust"), "{e}");
    }
}

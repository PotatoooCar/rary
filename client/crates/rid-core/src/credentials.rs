//! The AI key kept in Windows Credential Manager instead of the plain preferences file.

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Security::Credentials::{
    CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
};

/// The credential's name in the store.
const TARGET: &str = "Rary AI key";

/// The stored key, or an empty string when none is stored.
pub fn read_ai_key() -> String {
    let target: Vec<u16> = TARGET.encode_utf16().chain(std::iter::once(0)).collect();
    let mut credential: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        if CredReadW(PCWSTR::from_raw(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut credential).is_err() {
            return String::new();
        }
        let blob = std::slice::from_raw_parts(
            (*credential).CredentialBlob,
            (*credential).CredentialBlobSize as usize,
        );
        let key = String::from_utf8_lossy(blob).into_owned();
        CredFree(credential as *const core::ffi::c_void);
        key
    }
}

/// Stores the key. An empty (or blank) key removes the stored credential.
pub fn write_ai_key(key: &str) {
    let mut target: Vec<u16> = TARGET.encode_utf16().chain(std::iter::once(0)).collect();
    if key.trim().is_empty() {
        unsafe {
            let _ = CredDeleteW(PCWSTR::from_raw(target.as_ptr()), CRED_TYPE_GENERIC, None);
        }
        return;
    }
    let mut username: Vec<u16> = "Rary".encode_utf16().chain(std::iter::once(0)).collect();
    let blob = key.as_bytes();
    let credential = CREDENTIALW {
        TargetName: PWSTR(target.as_mut_ptr()),
        UserName: PWSTR(username.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_ptr() as *mut u8,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        Type: CRED_TYPE_GENERIC,
        ..Default::default()
    };
    unsafe {
        let _ = CredWriteW(&credential, 0);
    }
}

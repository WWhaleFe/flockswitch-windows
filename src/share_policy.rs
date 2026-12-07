//! Local Windows Security approval and read-only administrator policy.
use anyhow::{ensure, Context, Result};
use flock_net::SharePolicy;
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::Registry::{
    RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_SUBKEY_WOW6464KEY,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn merge(existing: SharePolicy, enabled: SharePolicy) -> SharePolicy {
    SharePolicy {
        text: existing.text || enabled.text,
        images: existing.images || enabled.images,
        files: existing.files || enabled.files,
    }
}

fn decode_approval(json: Option<&[u8]>) -> SharePolicy {
    json.and_then(|bytes| serde_json::from_slice(bytes).ok()).unwrap_or_default()
}

fn approval_path() -> std::path::PathBuf {
    crate::config::Config::path().with_file_name("share-approval.json")
}

fn read_approval() -> SharePolicy {
    decode_approval(std::fs::read(approval_path()).ok().as_deref())
}

pub fn read() -> SharePolicy {
    let key = wide("SOFTWARE\\Policies\\flockswitch");
    let allowed = |name: &str| {
        let name = wide(name);
        let mut value = 0u32;
        let mut size = std::mem::size_of_val(&value) as u32;
        let status = unsafe {
            RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(),
                RRF_RT_REG_DWORD | RRF_SUBKEY_WOW6464KEY, null_mut(),
                (&mut value as *mut u32).cast(), &mut size)
        };
        status == 0 && size == 4 && value == 1
    };
    merge(SharePolicy { text: allowed("AllowText"), files: allowed("AllowFiles"), images: allowed("AllowImages") }, read_approval())
}

/// Blocking: call from a background thread with the owner captured on the UI thread.
pub fn request(enabled: SharePolicy, owner_hwnd: isize, message: String) -> Result<()> {
    ensure!(u8::from(enabled.files) + u8::from(enabled.images) + u8::from(enabled.text) == 1, "exactly one sharing item must be enabled");
    verify_user(owner_hwnd, &message)?;
    // Serialize read/merge/write so another successful request cannot lose an item.
    static SAVE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = SAVE.lock().map_err(|_| anyhow::anyhow!("approval lock poisoned"))?;
    let path = approval_path();
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
    let temporary = path.with_extension("json.tmp");
    let result = (|| -> Result<()> {
        use std::io::Write;
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(&serde_json::to_vec(&merge(read_approval(), enabled))?)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, &path)?;
        Ok(())
    })();
    if result.is_err() { let _ = std::fs::remove_file(temporary); }
    result.context("cannot save sharing approval")
}

#[derive(Debug, PartialEq, Eq)]
enum Verification { Verified, Failed, Password }

/// Values from the UserConsentVerificationResult ABI; unavailable interop uses None.
fn classify_hello(result: Option<i32>) -> Verification {
    match result {
        Some(0) => Verification::Verified,
        Some(5 | 6) => Verification::Failed,
        _ => Verification::Password,
    }
}

#[cfg(windows)]
fn hello(owner_hwnd: isize, message: &str) -> Option<i32> {
    use windows::{
        core::{factory, Interface, HSTRING},
        Security::Credentials::UI::{UserConsentVerificationResult, UserConsentVerifier},
        Win32::{Foundation::HWND, System::WinRT::{IActivationFactory, IUserConsentVerifierInterop, RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED}},
    };
    // Balance successful initialization, including early errors and cancellation.
    struct Apartment(bool);
    impl Drop for Apartment {
        fn drop(&mut self) { if self.0 { unsafe { RoUninitialize(); } } }
    }
    let _apartment = Apartment(unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok());
    let result = (|| -> windows::core::Result<i32> {
        let factory = factory::<UserConsentVerifier, IActivationFactory>()?;
        let interop = factory.cast::<IUserConsentVerifierInterop>()?;
        let operation = unsafe {
            interop.RequestVerificationForWindowAsync::<windows_future::IAsyncOperation<UserConsentVerificationResult>>(
                HWND(owner_hwnd as *mut _), &HSTRING::from(message))?
        };
        Ok(operation.join()?.0)
    })();
    result.ok()
}

// WinRT is unavailable in host tests; the classification and file logic still run.
#[cfg(not(windows))]
fn hello(_owner_hwnd: isize, _message: &str) -> Option<i32> { None }

fn verify_user(owner_hwnd: isize, message: &str) -> Result<()> {
    match classify_hello(hello(owner_hwnd, message)) {
        Verification::Verified => Ok(()),
        Verification::Failed => anyhow::bail!("Windows Security verification cancelled or retries exhausted"),
        Verification::Password => verify_password(owner_hwnd, message),
    }
}

/// Volatile writes keep credential clearing from being optimized away.
fn clear<T: Copy + Default>(buffer: &mut [T]) {
    for value in buffer { unsafe { std::ptr::write_volatile(value, T::default()); } }
}

struct Password(Vec<u16>);
impl Drop for Password {
    fn drop(&mut self) { clear(&mut self.0); }
}

fn verify_password(owner_hwnd: isize, message: &str) -> Result<()> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER},
        Security::{Credentials::{
            CredUIPromptForWindowsCredentialsW, CredUnPackAuthenticationBufferW, CredUIParseUserNameW,
            CREDUI_INFOW, CREDUIWIN_ENUMERATE_CURRENT_USER,
        }, LogonUserW, LOGON32_LOGON_INTERACTIVE, LOGON32_PROVIDER_DEFAULT},
        System::Com::CoTaskMemFree,
    };
    struct AuthBuffer { data: *mut std::ffi::c_void, size: u32 }
    impl Drop for AuthBuffer {
        fn drop(&mut self) {
            if !self.data.is_null() {
                unsafe {
                    clear(std::slice::from_raw_parts_mut(self.data.cast::<u8>(), self.size as usize));
                    CoTaskMemFree(self.data);
                }
            }
        }
    }
    let caption = wide("flockswitch");
    let message = wide(message);
    let info = CREDUI_INFOW {
        cbSize: std::mem::size_of::<CREDUI_INFOW>() as u32,
        hwndParent: owner_hwnd as *mut _,
        pszCaptionText: caption.as_ptr(), pszMessageText: message.as_ptr(),
        ..Default::default()
    };
    let mut auth_error = 0;
    for _ in 0..3 {
        let mut package = 0;
        let mut save = 0;
        let mut buffer = AuthBuffer { data: null_mut(), size: 0 };
        let status = unsafe {
            CredUIPromptForWindowsCredentialsW(&info, auth_error, &mut package, null(), 0,
                &mut buffer.data, &mut buffer.size, &mut save, CREDUIWIN_ENUMERATE_CURRENT_USER)
        };
        if status != 0 { return Err(std::io::Error::from_raw_os_error(status as i32)).context("Windows Security verification failed"); }
        ensure!(!buffer.data.is_null() && buffer.size > 0, "empty credentials buffer");
        let (mut user_len, mut domain_len, mut password_len) = (0, 0, 0);
        let unpacked = unsafe {
            CredUnPackAuthenticationBufferW(0, buffer.data, buffer.size, null_mut(), &mut user_len,
                null_mut(), &mut domain_len, null_mut(), &mut password_len)
        };
        ensure!(unpacked == 0 && std::io::Error::last_os_error().raw_os_error() == Some(ERROR_INSUFFICIENT_BUFFER as i32), "cannot size credentials");
        let mut user = vec![0u16; user_len.max(1) as usize];
        let mut domain = vec![0u16; domain_len.max(1) as usize];
        let mut password = Password(vec![0u16; password_len.max(1) as usize]);
        let unpacked = unsafe {
            CredUnPackAuthenticationBufferW(0, buffer.data, buffer.size, user.as_mut_ptr(), &mut user_len,
                domain.as_mut_ptr(), &mut domain_len, password.0.as_mut_ptr(), &mut password_len)
        };
        if unpacked == 0 { return Err(std::io::Error::last_os_error()).context("cannot unpack credentials"); }
        drop(buffer);
        // Providers may return a separate domain or a qualified user name.
        let mut name = Vec::new();
        if domain[0] != 0 {
            name.extend(domain.iter().copied().take_while(|&c| c != 0));
            name.push(b'\\' as u16);
        }
        name.extend(user.iter().copied().take_while(|&c| c != 0));
        name.push(0);
        let mut parsed_user = vec![0u16; name.len()];
        let mut parsed_domain = vec![0u16; name.len()];
        let parsed = unsafe {
            CredUIParseUserNameW(name.as_ptr(), parsed_user.as_mut_ptr(), parsed_user.len() as u32,
                parsed_domain.as_mut_ptr(), parsed_domain.len() as u32)
        } == 0;
        // Microsoft accounts come as "MicrosoftAccount\name@example.com"; try the parsed
        // name, the provider's own user/domain, then the whole name without a domain.
        let mut candidates = Vec::new();
        if parsed {
            candidates.push((parsed_user.as_ptr(), if parsed_domain[0] == 0 { null() } else { parsed_domain.as_ptr() }));
        }
        candidates.push((user.as_ptr(), if domain[0] == 0 { null() } else { domain.as_ptr() }));
        candidates.push((name.as_ptr(), null()));
        let mut error = None;
        for (user_ptr, domain_ptr) in candidates {
            let mut token = null_mut();
            let success = unsafe {
                LogonUserW(user_ptr, domain_ptr, password.0.as_ptr(), LOGON32_LOGON_INTERACTIVE,
                    LOGON32_PROVIDER_DEFAULT, &mut token)
            };
            let last = std::io::Error::last_os_error();
            if !token.is_null() { unsafe { CloseHandle(token); } }
            if success != 0 { return Ok(()); }
            error.get_or_insert(last);
        }
        drop(password);
        auth_error = error.and_then(|e| e.raw_os_error()).unwrap_or(1326) as u32;
    }
    Err(std::io::Error::from_raw_os_error(auth_error as i32)).context("Windows Security verification failed after three attempts")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_adds_only_enabled_item_and_preserves_existing_records() {
        for existing in 0..8 {
            let policy = SharePolicy { text: existing & 1 != 0, images: existing & 2 != 0, files: existing & 4 != 0 };
            for enabled in [SharePolicy { text: true, ..Default::default() },
                SharePolicy { images: true, ..Default::default() }, SharePolicy { files: true, ..Default::default() }] {
                let result = merge(policy, enabled);
                assert_eq!(result.text, policy.text || enabled.text);
                assert_eq!(result.images, policy.images || enabled.images);
                assert_eq!(result.files, policy.files || enabled.files);
                assert_eq!(decode_approval(Some(&serde_json::to_vec(&result).unwrap())), result);
            }
        }
    }

    #[test]
    fn registry_and_file_approvals_are_combined_per_item() {
        let registry = SharePolicy { text: true, images: false, files: true };
        let file = SharePolicy { text: false, images: true, files: false };
        assert_eq!(merge(registry, file), SharePolicy { text: true, images: true, files: true });
        assert_eq!(merge(registry, SharePolicy::default()), registry);
        assert_eq!(merge(SharePolicy::default(), file), file);
    }

    #[test]
    fn missing_or_invalid_json_denies_all_items() {
        for json in [None, Some(b"".as_slice()), Some(b"{".as_slice()), Some(b"null".as_slice()),
            Some(br#"{"text":true,"images":"yes","files":true}"#.as_slice())] {
            assert_eq!(decode_approval(json), SharePolicy::default());
        }
    }

    #[test]
    fn hello_results_do_not_fall_back_after_cancellation_or_exhaustion() {
        assert_eq!(classify_hello(Some(0)), Verification::Verified);
        for value in [5, 6] { assert_eq!(classify_hello(Some(value)), Verification::Failed); }
        for value in [None, Some(1), Some(2), Some(3), Some(4), Some(7), Some(-1)] {
            assert_eq!(classify_hello(value), Verification::Password);
        }
    }
}

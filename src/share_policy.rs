//! Local administrator permission, kept outside user settings and master snapshots.
use anyhow::{ensure, Context, Result};
use flock_net::SharePolicy;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{CloseHandle, WAIT_OBJECT_0},
    System::{
        Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_SUBKEY_WOW6464KEY},
        SystemInformation::GetSystemDirectoryW,
        Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE},
    },
    UI::{
        Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW},
        WindowsAndMessaging::SW_HIDE,
    },
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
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
    SharePolicy { files: allowed("AllowFiles"), images: allowed("AllowImages") }
}

fn registry_arguments(policy: SharePolicy) -> [String; 2] {
    [("AllowFiles", policy.files), ("AllowImages", policy.images)].map(|(name, allowed)| {
        format!("add HKLM\\SOFTWARE\\Policies\\flockswitch /v {name} /t REG_DWORD /d {} /f /reg:64", u8::from(allowed))
    })
}
/// Only the values that change, so one click asks for administrator rights once.
fn changed_arguments(current: SharePolicy, wanted: SharePolicy) -> Vec<String> {
    let [files, images] = registry_arguments(wanted);
    let mut out = Vec::new();
    if current.files != wanted.files { out.push(files); }
    if current.images != wanted.images { out.push(images); }
    out
}

/// Blocking: call from a background thread and re-read the policy afterwards.
pub fn request(policy: SharePolicy) -> Result<()> {
    // Get the system path from Windows, rather than a user-controlled search path.
    let mut directory = vec![0u16; 32768];
    let len = unsafe { GetSystemDirectoryW(directory.as_mut_ptr(), directory.len() as u32) } as usize;
    ensure!(len > 0 && len < directory.len(), "cannot locate the Windows system directory");
    directory.truncate(len);
    directory.extend("\\reg.exe".encode_utf16().chain(Some(0)));
    let verb = wide("runas");
    for arguments in changed_arguments(read(), policy) {
        let arguments = wide(&arguments);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: verb.as_ptr(),
            lpFile: directory.as_ptr(),
            lpParameters: arguments.as_ptr(),
            lpDirectory: null(),
            nShow: SW_HIDE,
            ..Default::default()
        };
        // A cancelled UAC prompt is an error too (ERROR_CANCELLED).
        if unsafe { ShellExecuteExW(&mut info) } == 0 {
            return Err(std::io::Error::last_os_error()).context("cannot request administrator permission");
        }
        ensure!(!info.hProcess.is_null(), "administrator process handle is missing");
        let waited = unsafe { WaitForSingleObject(info.hProcess, INFINITE) };
        let mut code = 1;
        let queried = unsafe { GetExitCodeProcess(info.hProcess, &mut code) };
        unsafe { CloseHandle(info.hProcess); }
        ensure!(waited == WAIT_OBJECT_0 && queried != 0 && code == 0,
            "administrator policy update failed (exit code {code})");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_changed_values_are_written() {
        let none = SharePolicy::default();
        let files = SharePolicy { files: true, images: false };
        assert!(changed_arguments(files, files).is_empty());
        assert_eq!(changed_arguments(none, files), vec![registry_arguments(files)[0].clone()]);
        let both = SharePolicy { files: true, images: true };
        assert_eq!(changed_arguments(files, both), vec![registry_arguments(both)[1].clone()]);
    }

    #[test]
    fn arguments_only_write_fixed_policy_values_to_the_64_bit_view() {
        for files in [false, true] {
            for images in [false, true] {
                let args = registry_arguments(SharePolicy { files, images });
                let file_value = if files { "1" } else { "0" };
                let image_value = if images { "1" } else { "0" };
                assert_eq!(args, [
                    format!("add HKLM\\SOFTWARE\\Policies\\flockswitch /v AllowFiles /t REG_DWORD /d {file_value} /f /reg:64"),
                    format!("add HKLM\\SOFTWARE\\Policies\\flockswitch /v AllowImages /t REG_DWORD /d {image_value} /f /reg:64"),
                ]);
            }
        }
    }
}

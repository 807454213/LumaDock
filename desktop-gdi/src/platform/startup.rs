//! Only claim our own Run value. A disabled entry in StartupApproved
//! overrides a saved preference or an older, generic Electron value.
use super::{text, wide};
use std::{path::Path, ptr::null_mut};
use windows_sys::Win32::System::Registry::*;
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "LumaDock.Desktop";
const LEGACY: &str = "electron.app.Electron";

fn string(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut buf = vec![0u16; 32768];
    let mut size = buf.len() as u32 * 2;
    let code = unsafe {
        RegGetValueW(
            root,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (code == 0).then(|| text(&buf))
}
pub fn win11() -> bool {
    string(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
    )
    .and_then(|s| s.parse::<u32>().ok())
    .is_some_and(|v| v >= 22000)
}
fn approved(name: &str) -> bool {
    let mut bytes = [0u8; 64];
    let mut n = bytes.len() as u32;
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(APPROVED).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_BINARY,
            null_mut(),
            bytes.as_mut_ptr().cast(),
            &mut n,
        )
    };
    code == 2 || (code == 0 && n >= 4 && matches!(bytes[0], 2 | 6))
}
fn executable(cmd: &str) -> Option<String> {
    let s = cmd.trim();
    let s = s
        .strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .unwrap_or(s);
    let path = Path::new(s);
    if !s.contains('"')
        && path.is_absolute()
        && path.file_name()?.eq_ignore_ascii_case("lumadock.exe")
    {
        Some(s.to_lowercase())
    } else {
        None
    }
}
fn item(name: &str) -> Option<(String, bool)> {
    let file = executable(&string(HKEY_CURRENT_USER, RUN, name)?)?;
    Some((file, approved(name)))
}
fn remove(name: &str) {
    unsafe {
        for key in [RUN, APPROVED] {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr());
        }
    }
}
pub fn enabled(path: &Path) -> bool {
    item(NAME).is_some_and(|(s, on)| on && s == path.to_string_lossy().to_lowercase())
}
pub fn set(path: &Path, on: bool) -> bool {
    let cur = string(HKEY_CURRENT_USER, RUN, NAME);
    if cur.as_deref().is_some_and(|s| executable(s).is_none()) {
        return false;
    }
    if on {
        if executable(&path.to_string_lossy()).is_none() {
            return false;
        }
        let command = wide(&format!("\"{}\"", path.display()));
        unsafe {
            let code = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(RUN).as_ptr(),
                wide(NAME).as_ptr(),
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * 2) as u32,
            );
            if code != 0 {
                return false;
            }
            if !approved(NAME) {
                RegDeleteKeyValueW(
                    HKEY_CURRENT_USER,
                    wide(APPROVED).as_ptr(),
                    wide(NAME).as_ptr(),
                );
            }
        }
    } else if item(NAME).is_some_and(|(s, _)| s == path.to_string_lossy().to_lowercase()) {
        remove(NAME);
    }
    enabled(path) == on
}
pub fn migrate(exe: &Path) {
    let current = item(NAME);
    let legacy = item(LEGACY);
    if !current
        .as_ref()
        .or(legacy.as_ref())
        .is_some_and(|(_, enabled)| *enabled)
    {
        return;
    }
    if !enabled(exe) && !set(exe, true) {
        return;
    }
    if legacy.as_ref().is_some_and(|(_, on)| *on) && legacy == item(LEGACY) && enabled(exe) {
        remove(LEGACY);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn leaves_foreign_and_argument_bearing_entries_untouched() {
        assert!(executable(r#""D:\My Apps\LumaDock.exe""#).is_some());
        for s in [
            r"bad.exe",
            r"C:\App\Electron.exe",
            r#""D:\LumaDock.exe" /bad"#,
            r"lumadock.exe",
            r"C:\LumaDock.exe.bat",
        ] {
            assert!(executable(s).is_none());
        }
    }
}

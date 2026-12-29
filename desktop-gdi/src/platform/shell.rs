//! Windows shell operations. All PIDLs, dialogs, drag objects and menus are
//! owned by the apartment that created them.
use super::{last_error, text, wide, Apartment, Result, HWND};
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    ptr::{null, null_mut},
};
use windows::{
    core::{w, Interface, PCWSTR},
    Win32::{
        Foundation::HWND as Handle,
        System::{Com::*, Ole::DROPEFFECT_COPY},
        UI::Shell::{
            Common::{COMDLG_FILTERSPEC, ITEMIDLIST},
            *,
        },
    },
};
use windows_sys::Win32::{
    Foundation::POINT,
    System::Threading::{CREATE_NO_WINDOW, DETACHED_PROCESS},
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
};

/// WinMM keeps the memory pointer until asynchronous playback finishes.
/// The embedded PCM stays valid even when the timer panel is closed.
pub fn timer_chime() -> bool {
    use windows::Win32::Media::Audio::{PlaySoundA, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    static CHIME: &[u8] = include_bytes!("timer-done.wav");
    unsafe {
        PlaySoundA(
            windows_core::PCSTR(CHIME.as_ptr()),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        )
        .as_bool()
    }
}

#[cfg(test)]
#[test]
#[ignore = "plays one short chime through the current Windows output"]
fn timer_chime_plays_on_windows() {
    assert!(timer_chime());
    std::thread::sleep(std::time::Duration::from_millis(950));
}

pub fn system32(file: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
        .join("System32")
        .join(file)
}
pub fn run(exe: &Path, args: &[&str]) -> bool {
    Command::new(exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}
pub fn launch(target: &str, args: &[String]) -> bool {
    if target.is_empty() || target.contains('\0') {
        return false;
    }
    if !args.is_empty() && target.to_lowercase().ends_with(".exe") {
        return Command::new(target)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(DETACHED_PROCESS)
            .spawn()
            .is_ok();
    }
    let _sta = Apartment::worker().ok();
    unsafe {
        ShellExecuteW(
            null_mut(),
            null(),
            wide(target).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        ) as isize
            > 32
    }
}

pub enum Pick {
    Programs,
    Folders,
    Files,
}
pub fn pick(parent: HWND, title: &str, kind: Pick) -> Result<Vec<String>> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetTitle(PCWSTR(wide(title).as_ptr()))?;
        let mut flags = d.GetOptions()?
            | FOS_FORCEFILESYSTEM
            | FOS_ALLOWMULTISELECT
            | FOS_PATHMUSTEXIST
            | FOS_NOCHANGEDIR
            | FOS_NODEREFERENCELINKS;
        if matches!(kind, Pick::Folders) {
            flags |= FOS_PICKFOLDERS;
        }
        if matches!(kind, Pick::Programs) {
            d.SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: w!("应用与快捷方式"),
                pszSpec: w!("*.exe;*.lnk;*.url;*.appref-ms"),
            }])?;
        }
        d.SetOptions(flags)?;
        if let Err(err) = d.Show(Some(Handle(parent))) {
            if err.code().0 as u32 == 0x800704c7 {
                return Ok(Vec::new());
            }
            return Err(err.into());
        }
        let items = d.GetResults()?;
        let mut files = vec![];
        for i in 0..items.GetCount()? {
            let s = items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let value = s.to_string();
            CoTaskMemFree(Some(s.0.cast()));
            if let Ok(file) = value {
                files.push(file);
            }
        }
        Ok(files)
    }
}
pub fn target(path: &str) -> Option<String> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(PCWSTR(wide(path).as_ptr()), STGM_READ).ok()?;
        let mut buf = vec![0; 32768];
        link.GetPath(&mut buf, null_mut(), 0).ok()?;
        Some(text(&buf))
    }
}
struct Pidls(Vec<*const ITEMIDLIST>);
impl Pidls {
    fn from_paths(paths: &[String]) -> Result<Self> {
        let mut ids = Self(Vec::new());
        for p in paths {
            let mut pidl = null_mut();
            unsafe {
                SHParseDisplayName(PCWSTR(wide(p).as_ptr()), None, &mut pidl, 0, None)?;
            }
            if pidl.is_null() {
                return Err("无法读取文件项目。".into());
            }
            ids.0.push(pidl);
        }
        Ok(ids)
    }
}
impl Drop for Pidls {
    fn drop(&mut self) {
        for p in self.0.drain(..) {
            unsafe {
                CoTaskMemFree(Some(p.cast()));
            }
        }
    }
}
pub fn locate(file: String) -> Result<()> {
    let _sta = Apartment::worker()?;
    let ids = Pidls::from_paths(&[file])?;
    unsafe {
        SHOpenFolderAndSelectItems(ids.0[0], None, 0)?;
    }
    Ok(())
}
pub(crate) unsafe fn data(paths: &[String]) -> Result<IDataObject> {
    let ids = Pidls::from_paths(paths)?;
    let array = SHCreateShellItemArrayFromIDLists(&ids.0)?;
    Ok(array.BindToHandler(None, &BHID_DataObject)?)
}
pub fn drag(paths: &[String]) -> Result<()> {
    let _sta = Apartment::worker()?;
    unsafe {
        let files = data(paths)?;
        // Let the shell provide multi-file artwork. The shelf never grants
        // drop targets permission to move/delete the original files.
        SHDoDragDrop(None, &files, None, DROPEFFECT_COPY)?;
    }
    Ok(())
}
fn empty_ok(hr: i32) -> bool {
    hr >= 0 || hr == 0x8000ffffu32 as i32 // E_UNEXPECTED when another client emptied it
}
pub(super) fn clear_bin(query: Option<i64>, perform: impl FnOnce() -> i32) -> bool {
    query == Some(0) || empty_ok(perform())
}
pub fn empty_trash() -> bool {
    use windows_sys::Win32::UI::Shell::{SHEmptyRecycleBinW, SHQueryRecycleBinW, SHQUERYRBINFO};
    let Ok(_sta) = Apartment::worker() else {
        return false;
    };
    let mut info = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    let count = (unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) } >= 0)
        .then_some(info.i64NumItems);
    clear_bin(count, || unsafe {
        SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), 1 | 2 | 4)
    })
}
#[test]
fn empty_trash_race_is_benign() {
    assert!(clear_bin(Some(0), || panic!("must not execute")));
    assert!(clear_bin(Some(1), || 0x8000ffffu32 as i32));
    assert!(!clear_bin(None, || 0x80070005u32 as i32));
}
pub fn copy_here(paths: &[String], target: &str) -> Result<()> {
    let _sta = Apartment::worker()?;
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
        op.SetOperationFlags(FOFX_ADDUNDORECORD | FOF_ALLOWUNDO | FOF_RENAMEONCOLLISION)?;
        let dst: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide(target).as_ptr()), None)?;
        for path in paths {
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None)?;
            op.CopyItem(&item, &dst, PCWSTR::null(), None)?;
        }
        op.PerformOperations()?;
        if op.GetAnyOperationsAborted()?.as_bool() {
            return Err("复制已取消或未全部完成".into());
        }
    }
    Ok(())
}
pub fn recycle(files: &[String]) -> Result<()> {
    let _sta = Apartment::worker()?;
    unsafe {
        let batch: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
        batch.SetOperationFlags(
            FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD | FOF_ALLOWUNDO | FOF_WANTNUKEWARNING,
        )?;
        for p in files {
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide(p).as_ptr()), None)?;
            batch.DeleteItem(&item, None)?;
        }
        batch.PerformOperations()?;
        if batch.GetAnyOperationsAborted()?.as_bool() {
            return Err("部分项目未移入回收站。".into());
        }
    }
    Ok(())
}
pub fn info(parent: HWND, title: &str, detail: &str) {
    unsafe {
        MessageBoxW(
            parent,
            wide(detail).as_ptr(),
            wide(title).as_ptr(),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
        );
    }
}
pub fn confirm(parent: HWND, title: &str, detail: &str) -> bool {
    unsafe {
        MessageBoxW(
            parent,
            wide(detail).as_ptr(),
            wide(title).as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_SETFOREGROUND,
        ) == IDYES
    }
}
pub enum Row {
    Entry(u32, String, bool, bool),
    Sep,
    Sub(String, Vec<Row>),
}
impl Row {
    pub fn item(id: u32, title: impl Into<String>) -> Self {
        Self::Entry(id, title.into(), false, true)
    }
}
struct Menu(HMENU);
impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.0);
        }
    }
}
impl Menu {
    unsafe fn new(rows: &[Row]) -> Result<Self> {
        let handle = CreatePopupMenu();
        if handle.is_null() {
            return Err(last_error());
        }
        let menu = Self(handle);
        for row in rows {
            let ok = match row {
                Row::Entry(id, title, checked, enabled) => {
                    let flags = MF_STRING
                        | if *checked { MF_CHECKED } else { 0 }
                        | if *enabled { 0 } else { MF_GRAYED };
                    AppendMenuW(
                        handle,
                        flags,
                        *id as usize,
                        wide(&title.replace('&', "&&")).as_ptr(),
                    )
                }
                Row::Sep => AppendMenuW(handle, MF_SEPARATOR, 0, null()),
                Row::Sub(name, children) => {
                    let child = Self::new(children)?;
                    let ok = AppendMenuW(handle, MF_POPUP, child.0 as usize, wide(name).as_ptr());
                    if ok != 0 {
                        std::mem::forget(child);
                    }
                    ok
                }
            };
            if ok == 0 {
                return Err(last_error());
            }
        }
        Ok(menu)
    }
}
pub fn popup(parent: HWND, rows: &[Row]) -> Result<u32> {
    unsafe {
        let menu = Menu::new(rows)?;
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        SetForegroundWindow(parent);
        let picked = TrackPopupMenu(
            menu.0,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            parent,
            null(),
        );
        PostMessageW(parent, WM_NULL, 0, 0);
        Ok(picked as u32)
    }
}
pub fn update_prompt(
    hwnd: HWND,
    title: &str,
    body: &str,
    install: Option<&str>,
    link: &str,
) -> i32 {
    use windows_sys::Win32::UI::Controls::*;
    let win = wide("Luma Dock · 软件更新");
    let title = wide(title);
    let body = wide(body);
    let labels = [
        wide(install.unwrap_or_default()),
        wide(link),
        wide(if install.is_some() {
            "稍后"
        } else {
            "关闭"
        }),
    ];
    let mut buttons = Vec::new();
    for (i, s) in labels.iter().enumerate() {
        if i != 0 || install.is_some() {
            buttons.push(TASKDIALOG_BUTTON {
                nButtonID: 100 + i as i32,
                pszButtonText: s.as_ptr(),
            });
        }
    }
    let cfg = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: hwnd,
        pszWindowTitle: win.as_ptr(),
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION
            | TDF_USE_COMMAND_LINKS
            | TDF_POSITION_RELATIVE_TO_WINDOW,
        pszMainInstruction: title.as_ptr(),
        pszContent: body.as_ptr(),
        pButtons: buttons.as_ptr(),
        cButtons: buttons.len() as u32,
        nDefaultButton: 102,
        ..Default::default()
    };
    let mut response = 0;
    unsafe {
        if TaskDialogIndirect(&cfg, &mut response, null_mut(), null_mut()) < 0 {
            MessageBoxW(
                hwnd,
                body.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }
    response
}
pub fn progress(hwnd: HWND, percent: Option<u64>) {
    unsafe {
        if let Ok(taskbar) =
            CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
        {
            if taskbar.HrInit().is_err() {
                return;
            }
            let _ = taskbar.SetProgressState(
                Handle(hwnd),
                if percent.is_some() {
                    TBPF_NORMAL
                } else {
                    TBPF_NOPROGRESS
                },
            );
            if let Some(n) = percent {
                let _ = taskbar.SetProgressValue(Handle(hwnd), n, 100);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_drag_accepts_files_from_different_folders() {
        let _sta = Apartment::worker().unwrap();
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let paths = [a.path().join("测试.txt"), b.path().join("hello.txt")];
        for p in &paths {
            std::fs::write(p, "file").unwrap();
        }
        let paths = paths.map(|p| p.to_string_lossy().to_string());
        unsafe {
            let object = data(&paths).unwrap();
            let files =
                SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(&object).unwrap();
            assert_eq!(files.GetCount().unwrap(), 2);
        }
    }
}

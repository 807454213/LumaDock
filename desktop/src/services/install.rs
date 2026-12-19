//! Stage on the target volume. The existing rollback-capable updater owns
//! the directory only after the UI thread writes the commit marker.
use super::{
    download::{self, Job},
    releases::{self, Package},
};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::{self, Write},
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use windows_sys::Win32::{
    Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
    System::Threading::{CREATE_NO_WINDOW, DETACHED_PROCESS},
};

fn file(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| {
        m.is_file() && m.len() > 0 && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
    })
}
pub fn inspect(stage: &Path, ver: &str) -> io::Result<PathBuf> {
    let app = stage.join("resources/app");
    let meta: Value = serde_json::from_slice(&fs::read(app.join("package.json"))?)?;
    if meta["name"] != "luma-dock" || meta["version"] != ver || meta["main"] != "main.cjs" {
        return Err(io::Error::other("发行包与目标版本不符"));
    }
    for path in [
        "LumaDock.exe",
        "locales/en-US.pak",
        "resources/app/main.cjs",
        "resources/app/dist/index.html",
    ] {
        if !file(&stage.join(path)) {
            return Err(io::Error::other(format!("发行包缺少必要文件 {path}")));
        }
    }
    for h in [
        "Audio",
        "Bluetooth",
        "Controls",
        "Displays",
        "Hotspot",
        "Media",
        "PowerMode",
        "Updater",
        "Wifi",
        "WindowHost",
    ] {
        if !file(&app.join(format!("native/{h}.exe"))) {
            return Err(io::Error::other(format!("发行包缺少 {h}.exe")));
        }
    }
    if meta["runtime"] != "native-win32" {
        return Err(io::Error::other(
            "更新包不是 Windows 原生版，已保留当前安装",
        ));
    }
    Ok(app)
}
fn keep_personal(old: &Path, app: &Path) -> io::Result<()> {
    let f = old.join("personal.json");
    if file(&f) {
        fs::copy(f, app.join("personal.json"))?;
    }
    let dir = old.join("personal-icons");
    if dir
        .symlink_metadata()
        .is_ok_and(|m| m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
    {
        fs::create_dir_all(app.join("personal-icons"))?;
        for item in fs::read_dir(&dir)? {
            let entry = item?;
            if file(&entry.path()) {
                fs::copy(
                    entry.path(),
                    app.join("personal-icons").join(entry.file_name()),
                )?;
            }
        }
    }
    Ok(())
}
fn command(work: &Path) -> Command {
    let mut cmd = Command::new(work.join("Updater.exe"));
    cmd.current_dir(work)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    cmd
}
pub fn prepare(root: &Path, next: &Package, job: &Job) -> io::Result<TempDir> {
    if !releases::newer(&next.version) {
        return Err(io::Error::other("需要更高的版本"));
    }
    let work = tempfile::Builder::new()
        .prefix(".luma-update-")
        .rand_bytes(6)
        .tempdir_in(root)?;
    let path = work.path();
    let zip = path.join("release.zip");
    download::download(root, &zip, next, job)?;
    unpack(root, &next.version, work, job)
}
fn unpack(root: &Path, version: &str, work: TempDir, job: &Job) -> io::Result<TempDir> {
    let path = work.path();
    job.check()?;
    fs::copy(
        root.join("resources/app/native/Updater.exe"),
        path.join("Updater.exe"),
    )?;
    job.stage("正在解压", true);
    let mut child = command(path).arg("extract").spawn()?;
    let start = Instant::now();
    loop {
        if let Some(code) = child.try_wait()? {
            if !code.success() {
                return Err(io::Error::other("解压更新包失败"));
            }
            break;
        }
        if job.cancelled() || start.elapsed().as_secs() > 180 {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("解压超时或已取消"));
        }
        thread::sleep(Duration::from_millis(100));
    }
    let app = inspect(&path.join("new"), version)?;
    fs::remove_file(path.join("release.zip"))?;
    keep_personal(&root.join("resources/app"), &app)?;
    job.check()?;
    Ok(work)
}

#[cfg(feature = "verification")]
pub fn rehearse(paths: &crate::Paths) -> crate::Result<()> {
    // Only the isolated driver can opt in. Never switch the directory of
    // an installed program, even if an environment variable is inherited.
    let sandbox = paths.profile.parent().ok_or("缺少临时配置目录")?;
    if !paths.test
        || !paths.packaged
        || paths.profile != sandbox.join("profile")
        || paths.root.canonicalize()? != sandbox.join("copy").canonicalize()?
        || !sandbox
            .file_name()
            .is_some_and(|s| s.to_string_lossy().starts_with("handoff-"))
        || !paths.resources.join("before-test").is_file()
    {
        return Err("需要独立的更新演练目录".into());
    }
    let work = tempfile::Builder::new()
        .prefix(".luma-update-")
        .rand_bytes(6)
        .tempdir_in(&paths.root)?;
    let size = fs::copy(sandbox.join("fixture.zip"), work.path().join("release.zip"))?;
    let work = unpack(
        &paths.root,
        env!("CARGO_PKG_VERSION"),
        work,
        &Job::new(size, size),
    )?;
    // All resources, the installer, launch handshake and UI are real. Use
    // the opt-in test build for the second process as well, to isolate it.
    let exe = work.path().join("new/LumaDock.exe");
    match std::env::var("LUMA_SWITCH_TEST")?.as_str() {
        "success" => {
            fs::copy(std::env::current_exe()?, exe)?;
        }
        "rollback" => fs::write(exe, b"deliberately invalid test executable")?,
        "no-ack" => {
            // Our helper is a valid PE but exits on an unknown argument.
            // Exercise successful CreateProcess followed by no ready marker.
            fs::copy(work.path().join("Updater.exe"), exe)?;
        }
        _ => return Err("未知的更新演练类型".into()),
    }
    let work = waiting(work)?;
    fs::write(
        paths.profile.join("work.txt"),
        work.path().file_name().unwrap().as_encoded_bytes(),
    )?;
    commit(work)?;
    Ok(())
}
pub fn waiting(work: TempDir) -> io::Result<TempDir> {
    let mut child = command(work.path())
        .arg("install")
        .arg(std::process::id().to_string())
        .creation_flags(DETACHED_PROCESS)
        .spawn()?;
    for _ in 0..100 {
        if child.try_wait()?.is_some() {
            break;
        }
        if file(&work.path().join("waiting")) {
            return Ok(work);
        }
        thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    Err(io::Error::other("无法启动更新助手"))
}
pub fn commit(work: TempDir) -> io::Result<()> {
    File::create_new(work.path().join("commit"))?.write_all(b"install")?;
    let _ = work.keep();
    Ok(())
}
fn id(arg: &str) -> Option<&str> {
    let name = arg.strip_prefix("--luma-update=")?;
    let token = name.strip_prefix(".luma-update-")?;
    (token.len() == 6 && token.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(name)
}
pub fn started(root: &Path) -> io::Result<()> {
    let Some(work) = std::env::args_os()
        .filter_map(|s| s.to_str().and_then(id).map(|s| root.join(s)))
        .next()
    else {
        return Ok(());
    };
    if !work
        .symlink_metadata()
        .is_ok_and(|m| m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
    {
        return Ok(());
    }
    if file(&work.join("commit")) {
        File::create_new(work.join("started"))?
            .write_all(std::process::id().to_string().as_bytes())?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handoff_ids_are_bounded_and_compatible() {
        let dir = tempfile::Builder::new()
            .prefix(".luma-update-")
            .rand_bytes(6)
            .tempdir()
            .unwrap();
        let arg = format!(
            "--luma-update={}",
            dir.path().file_name().unwrap().to_string_lossy()
        );
        assert!(id(&arg).is_some());
        assert!(id("--luma-update=.luma-update-../../").is_none());
        assert!(id("--luma-update=.luma-update-654321A").is_none());
    }
}

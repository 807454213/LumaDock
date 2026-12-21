#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod model;
mod platform;
mod services;
mod ui;
#[cfg(feature = "verification")]
mod verify;

use fs2::FileExt;
use std::{
    fs,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

// These small JSON resource packs are loaded by the bootstrapper, including
// before graphics initialization.
fn message(key: &str) -> String {
    static LANGUAGE: std::sync::LazyLock<serde_json::Value> = std::sync::LazyLock::new(|| {
        let chinese =
            unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff == 4;
        let name = if chinese { "zh-CN.pak" } else { "en-US.pak" };
        let fallback = if chinese {
            include_str!("../locales/zh-CN.json")
        } else {
            include_str!("../locales/en-US.json")
        };
        std::env::current_exe()
            .ok()
            .and_then(|p| fs::read(p.parent()?.join("locales").join(name)).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_else(|| serde_json::from_str(fallback).unwrap())
    });
    LANGUAGE[key].as_str().unwrap_or("Luma Dock").to_string()
}

pub struct Paths {
    pub root: PathBuf,
    pub resources: PathBuf,
    pub profile: PathBuf,
    pub packaged: bool,
    pub test: bool,
    pub bench: bool,
}
impl Paths {
    fn new(exe: &Path) -> Result<Self> {
        let root = exe.parent().ok_or("无法确定程序目录")?.to_owned();
        let resources = root.join("resources/app");
        let packaged = resources.join("package.json").is_file();
        let resources = if packaged {
            resources
        } else {
            #[cfg(any(debug_assertions, feature = "verification"))]
            {
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .parent()
                    .unwrap()
                    .to_owned()
            }
            #[cfg(not(any(debug_assertions, feature = "verification")))]
            return Err(message("missing").into());
        };
        let test = test_launch();
        let profile = if test {
            if !cfg!(feature = "verification") {
                return Err("此版本未启用验证入口。".into());
            }
            std::env::var_os("LUMA_BENCH_DIR")
                .map(PathBuf::from)
                .filter(|dir| dir.is_absolute() && dir.is_dir())
                .ok_or("请从隔离测试脚本启动。")?
        } else {
            let parent = std::env::var_os("APPDATA").ok_or("无法确定用户配置目录。")?;
            PathBuf::from(parent).join("Luma Dock")
        };
        fs::create_dir_all(&profile)?;
        Ok(Self {
            root,
            resources,
            profile,
            packaged,
            test,
            bench: switch("--benchmark"),
        })
    }
    pub fn native(&self) -> PathBuf {
        self.resources.join("native")
    }
}
fn switch(name: &str) -> bool {
    std::env::args_os().any(|s| s == name)
}
fn test_launch() -> bool {
    #[cfg(feature = "verification")]
    if std::env::var_os("LUMA_SWITCH_TEST").is_some() {
        return true;
    }
    switch("--smoke-test") || switch("--benchmark")
}
fn launch() -> Result<()> {
    let exe = std::env::current_exe()?;
    if switch("--check-install") {
        let root = exe.parent().ok_or("缺少程序目录")?;
        services::install::inspect(root, env!("CARGO_PKG_VERSION"))?;
        let _apartment = platform::Apartment::start()?;
        return ui::Runtime::start().map(drop);
    }
    let paths = Paths::new(&exe)?;
    #[cfg(feature = "verification")]
    if paths.test && switch("--rehearse-handoff") {
        return services::install::rehearse(&paths);
    }
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(paths.profile.join("native.lock"))?;
    if let Err(e) = lock.try_lock_exclusive() {
        if !paths.test && platform::activate_previous() {
            return Ok(());
        }
        return Err(e.into());
    }
    if !paths.test && platform::older_instance() {
        return Err(message("other").into());
    }
    let _apartment = platform::Apartment::start()?;
    let _graphics = ui::Runtime::start()?;
    app::App::create(paths)?.run()
}
fn main() {
    if let Err(error) = launch() {
        if switch("--check-install") {
            eprintln!("{error}");
            std::process::exit(1);
        }
        if test_launch() {
            #[cfg(feature = "verification")]
            if let Some(root) = std::env::var_os("LUMA_BENCH_DIR") {
                let _ = fs::write(
                    PathBuf::from(root).join("timing.json"),
                    serde_json::json!({"error":error.to_string()}).to_string(),
                );
            }
            std::process::exit(1)
        }
        platform::show_error(&message("title"), &error.to_string());
        std::process::exit(1);
    }
}

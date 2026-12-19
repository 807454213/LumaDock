//! 4 MiB resumable ranges, compatible with v0.17.5's portable .part cache.
//! Never append a full response to an existing range. Only the verified
//! archive in a fresh, private staging directory may reach the extractor.
use super::{
    http::{self, Fetch},
    releases::{self, Package},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashSet, VecDeque},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Networking::WinHttp::WINHTTP_QUERY_CONTENT_RANGE, Storage::FileSystem::*,
};
const PART: u64 = 4 * 1024 * 1024;
const CHUNK: usize = 65536;

struct Meter {
    stage: String,
    bytes: u64,
    whole: bool,
    complete: bool,
    samples: VecDeque<(Instant, u64)>,
    last: Instant,
}
pub struct Job {
    size: u64,
    cancelled: AtomicBool,
    failed: AtomicBool,
    meter: Mutex<Meter>,
}
impl Job {
    pub fn new(size: u64, saved: u64) -> Self {
        let now = Instant::now();
        Self {
            size,
            cancelled: false.into(),
            failed: false.into(),
            meter: Mutex::new(Meter {
                stage: "正在连接 GitHub".into(),
                bytes: saved.min(size),
                whole: false,
                complete: false,
                samples: VecDeque::from([(now, saved.min(size))]),
                last: now,
            }),
        }
    }
    pub fn progress(&self) -> Value {
        let mut m = self.meter.lock().unwrap();
        let now = Instant::now();
        let count = m.bytes;
        let mut speed = None;
        if now.duration_since(m.last).as_secs() >= 3 {
            speed = Some(0);
            m.samples.clear();
        }
        while m.samples.len() > 1 && m.samples[1].0.elapsed().as_secs() >= 5 {
            m.samples.pop_front();
        }
        if let Some(&(at, was)) = m.samples.front() {
            let t = now.duration_since(at).as_secs_f64();
            if count > was && t > 0.08 {
                speed = Some((((count - was) as f64 / t).round() as u64).max(1));
            }
        }
        m.samples.push_back((now, count));
        let remain = speed
            .filter(|n| *n > 0)
            .map(|n| (self.size - count).div_ceil(n));
        let stats=(count<self.size&&!m.complete).then(||json!({"receivedBytes":count,"totalBytes":self.size,"bytesPerSecond":speed,"remainingSeconds":remain}));
        json!({"label":m.stage,"percent":if m.complete{100}else{count*100/self.size},"stats":stats,"resumable":!m.whole&&!m.complete})
    }
    pub fn stage(&self, label: &str, complete: bool) {
        let mut m = self.meter.lock().unwrap();
        m.stage = label.into();
        m.complete = complete;
    }
    fn begin(&self, count: u64, whole: bool) {
        let mut m = self.meter.lock().unwrap();
        m.whole = whole;
        m.bytes = count;
        m.last = Instant::now();
        m.samples = VecDeque::from([(m.last, count)]);
        m.stage = if whole {
            "正在整包下载"
        } else if count > 0 {
            "正在续传"
        } else {
            "正在分段下载"
        }
        .into();
    }
    fn count(&self, n: u64) {
        let mut m = self.meter.lock().unwrap();
        m.bytes = (m.bytes + n).min(self.size);
        m.last = Instant::now();
        if m.stage.starts_with("网络波动") {
            m.stage = if m.whole {
                "正在整包下载"
            } else {
                "正在分段下载"
            }
            .into();
        }
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
    pub fn check(&self) -> io::Result<()> {
        if self.cancelled() || self.failed.load(Ordering::Acquire) {
            Err(io::Error::other("已取消下载"))
        } else {
            Ok(())
        }
    }
}
#[derive(Clone)]
struct Piece {
    start: u64,
    end: u64,
    path: PathBuf,
    bytes: u64,
}
fn open_cache(path: &Path, write: bool) -> io::Result<File> {
    let file = OpenOptions::new()
        .create(write)
        .read(true)
        .append(write)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .share_mode(FILE_SHARE_READ)
        .open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY) != 0
        || info.nNumberOfLinks != 1
    {
        return Err(io::Error::other("更新缓存文件异常"));
    }
    Ok(file)
}
fn is_part(file: &str) -> bool {
    let Some(s) = file.strip_suffix(".part") else {
        return false;
    };
    let v = s.split('-').collect::<Vec<_>>();
    v.len() == 4
        && releases::version(v[0]).is_some()
        && v[1].parse::<u64>().is_ok()
        && releases::digest(&format!("sha256:{}", v[2])).is_some()
        && v[3].parse::<u64>().is_ok()
}
fn plan(root: &Path, next: &Package, prepare: bool) -> io::Result<Vec<Piece>> {
    let cache = root.join(".luma-downloads");
    if prepare {
        fs::create_dir_all(&cache)?;
    }
    match cache.symlink_metadata() {
        Ok(m) if m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound && !prepare => return Ok(vec![]),
        _ => return Err(io::Error::other("更新缓存目录异常")),
    }
    let mut out = vec![];
    let mut valid = HashSet::new();
    for start in (0..next.size).step_by(PART as usize) {
        let end = (start + PART).min(next.size) - 1;
        let name = format!("{}-{}-{}-{start}.part", next.version, next.size, next.sha);
        let path = cache.join(&name);
        valid.insert(name);
        let mut bytes = match open_cache(&path, false) {
            Ok(f) => f.metadata()?.len(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
            Err(e) => return Err(e),
        };
        if bytes > end - start + 1 {
            if prepare {
                fs::remove_file(&path)?;
            }
            bytes = 0;
        }
        out.push(Piece {
            start,
            end,
            path,
            bytes,
        });
    }
    if prepare {
        for entry in fs::read_dir(&cache)?.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !valid.contains(&name) && is_part(&name) && open_cache(&entry.path(), false).is_ok()
            {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    Ok(out)
}
pub fn saved(root: &Path, next: &Package) -> io::Result<u64> {
    Ok(plan(root, next, false)?.iter().map(|p| p.bytes).sum())
}

struct Body {
    code: u32,
    range: Option<String>,
    input: Box<dyn Read>,
}
trait Fetcher: Sync {
    fn fetch(&self, next: &Package, start: u64, end: u64) -> io::Result<Body>;
}
struct Remote;
impl Fetcher for Remote {
    fn fetch(&self, next: &Package, start: u64, end: u64) -> io::Result<Body> {
        let r = http::get(
            "github.com",
            &releases::path(&next.version),
            Fetch::Download(Some((start, end))),
        )?;
        Ok(Body {
            code: r.status,
            range: r.header(WINHTTP_QUERY_CONTENT_RANGE),
            input: Box::new(r),
        })
    }
}
fn stream(mut body: impl Read, mut file: impl Write, remaining: u64, job: &Job) -> io::Result<()> {
    let mut buf = [0u8; CHUNK];
    let mut bytes = 0;
    loop {
        job.check()?;
        let n = body.read(&mut buf)?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > remaining {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "下载分段长度异常",
            ));
        }
        job.check()?;
        file.write_all(&buf[..n])?;
        job.count(n as u64);
    }
    if bytes != remaining {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "下载分段不完整",
        ));
    }
    file.flush()
}
fn attempt<T>(job: &Job, mut get: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for trial in 0..=4 {
        job.check()?;
        match get() {
            Ok(v) => return Ok(v),
            Err(err)
                if trial == 4
                    || matches!(
                        err.kind(),
                        io::ErrorKind::InvalidData
                            | io::ErrorKind::PermissionDenied
                            | io::ErrorKind::StorageFull
                            | io::ErrorKind::AlreadyExists
                    ) =>
            {
                return Err(err)
            }
            Err(_) => {
                job.check()?;
                job.stage(&format!("网络波动，正在重试 {}/4", trial + 1), false);
                for _ in 0..(10 << trial) {
                    job.check()?;
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }
    unreachable!()
}
fn validate_range(r: &Body, next: &Package, start: u64, end: u64) -> io::Result<()> {
    if r.code == 206 && r.range.as_deref() == Some(&format!("bytes {start}-{end}/{}", next.size)) {
        return Ok(());
    }
    if matches!(r.code, 408 | 429 | 500..=599) {
        return Err(io::Error::other("服务器暂时无法下载"));
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "下载分段响应异常，请重新检查更新。",
    ))
}
fn fill(
    piece: &Piece,
    next: &Package,
    job: &Job,
    source: &impl Fetcher,
    mut preloaded: Option<Body>,
) -> io::Result<()> {
    attempt(job, || {
        let f = open_cache(&piece.path, true)?;
        let start = piece.start + f.metadata()?.len();
        if start == piece.end + 1 {
            return Ok(());
        }
        if start > piece.end {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "下载缓存超长"));
        }
        let r = match preloaded.take() {
            Some(r) => r,
            None => source.fetch(next, start, piece.end)?,
        };
        validate_range(&r, next, start, piece.end)?;
        stream(r.input, f, piece.end - start + 1, job)
    })
}
fn verify(parts: &[Piece], zip: &Path, next: &Package, job: &Job) -> io::Result<()> {
    job.stage("正在校验", true);
    job.check()?;
    let mut sha = Sha256::new();
    let mut received = 0u64;
    let mut buf = [0u8; CHUNK];
    let mut out = if parts.is_empty() {
        None
    } else {
        Some(File::create_new(zip)?)
    };
    for i in 0..parts.len().max(1) {
        let mut f = match parts.get(i) {
            Some(p) => open_cache(&p.path, false)?,
            None => File::open(zip)?,
        };
        loop {
            job.check()?;
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            received += n as u64;
            if received > next.size {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "发行包大小异常"));
            }
            sha.update(&buf[..n]);
            if let Some(file) = &mut out {
                file.write_all(&buf[..n])?;
            }
        }
    }
    if received != next.size || format!("{:x}", sha.finalize()) != next.sha {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "发行包校验失败，已取消更新",
        ));
    }
    if let Some(f) = out {
        f.sync_all()?;
    }
    Ok(())
}

fn fetch_all(
    parts: &[Piece],
    zip: &Path,
    next: &Package,
    job: &Job,
    source: &impl Fetcher,
) -> io::Result<bool> {
    let mut pending = parts.iter().filter(|p| p.start + p.bytes <= p.end);
    let Some(first) = pending.next() else {
        return Ok(false);
    };
    let saved = parts.iter().map(|p| p.bytes).sum();
    job.begin(saved, false);
    let start = first.start + first.bytes;
    let initial = attempt(job, || {
        let response = source.fetch(next, start, first.end)?;
        if response.code != 200 {
            validate_range(&response, next, start, first.end)?;
        }
        Ok(response)
    })?;
    if initial.code == 200 {
        let mut response = Some(initial);
        let mut out = File::create_new(zip)?;
        attempt(job, || {
            job.begin(0, true);
            let body = match response.take() {
                Some(r) => r,
                None => source.fetch(next, 0, next.size - 1)?,
            };
            if body.code != 200 {
                validate_range(&body, next, 0, next.size - 1)?;
            }
            out.set_len(0)?;
            io::Seek::rewind(&mut out)?;
            stream(body.input, &out, next.size, job)
        })?;
        out.sync_all()?;
        return Ok(true);
    }
    let queue = Mutex::new(pending.collect::<VecDeque<_>>());
    let error = Mutex::new(None);
    let worker = |mut initial: Option<Body>| {
        while job.check().is_ok() {
            let part = if initial.is_some() {
                first
            } else {
                let Some(p) = queue.lock().unwrap().pop_front() else {
                    break;
                };
                p
            };
            if let Err(e) = fill(part, next, job, source, initial.take()) {
                let mut err = error.lock().unwrap();
                if err.is_none() {
                    *err = Some(e);
                }
                job.failed.store(true, Ordering::Release);
                break;
            }
        }
    };
    thread::scope(|s| {
        let count = queue.lock().unwrap().len().min(2);
        for _ in 0..count {
            s.spawn(|| worker(None));
        }
        worker(Some(initial));
    });
    if let Some(e) = error.into_inner().unwrap() {
        return Err(e);
    }
    job.check()?;
    Ok(false)
}
fn transfer(
    root: &Path,
    zip: &Path,
    next: &Package,
    job: &Job,
    source: &impl Fetcher,
) -> io::Result<()> {
    job.check()?;
    let parts = plan(root, next, true)?;
    let whole = fetch_all(&parts, zip, next, job, source)?;
    let result = verify(if whole { &[] } else { &parts }, zip, next, job);
    if result.is_ok()
        || result
            .as_ref()
            .is_err_and(|e| e.kind() == io::ErrorKind::InvalidData)
    {
        for part in parts {
            let _ = fs::remove_file(part.path);
        }
    }
    if result.is_err() {
        let _ = fs::remove_file(zip);
    }
    result
}
pub fn download(root: &Path, zip: &Path, next: &Package, job: &Job) -> io::Result<()> {
    transfer(root, zip, next, job, &Remote)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture {
        data: Vec<u8>,
        code: u32,
        requests: Mutex<Vec<(u64, u64)>>,
    }
    impl Fetcher for Fixture {
        fn fetch(&self, next: &Package, start: u64, end: u64) -> io::Result<Body> {
            self.requests.lock().unwrap().push((start, end));
            let data = if self.code == 200 {
                &self.data[..]
            } else {
                &self.data[start as usize..=end as usize]
            };
            Ok(Body {
                code: self.code,
                range: Some(format!("bytes {start}-{end}/{}", next.size)),
                input: Box::new(io::Cursor::new(data.to_vec())),
            })
        }
    }
    fn fixture(size: usize, code: u32) -> (Fixture, Package) {
        let data = (0..size).map(|n| (n % 251) as u8).collect::<Vec<_>>();
        let sha = format!("{:x}", Sha256::digest(&data));
        (
            Fixture {
                data,
                code,
                requests: Mutex::default(),
            },
            Package {
                version: "1.2.3".into(),
                size: size as u64,
                sha,
            },
        )
    }
    #[test]
    fn resumes_at_exact_offsets_and_falls_back_without_concatenation() {
        for mode in [200, 206] {
            let root = tempfile::tempdir().unwrap();
            let r = root.path();
            let file = r.join("release.zip");
            let (source, package) = fixture(PART as usize * 2 + 1234, mode);
            let parts = plan(r, &package, true).unwrap();
            fs::write(&parts[0].path, &source.data[..333]).unwrap();
            assert_eq!(saved(r, &package).unwrap(), 333);
            let job = Job::new(package.size, 333);
            transfer(r, &file, &package, &job, &source).unwrap();
            assert_eq!(fs::read(&file).unwrap(), source.data);
            assert_eq!(source.requests.lock().unwrap()[0].0, 333);
            assert_eq!(
                source.requests.lock().unwrap().len(),
                if mode == 200 { 1 } else { 3 }
            );
            assert_eq!(saved(r, &package).unwrap(), 0);
            assert_eq!(job.progress()["percent"], 100);
        }
    }
    #[test]
    fn invalid_content_never_reaches_extraction_and_cancel_preserves_parts() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let zip = root.join("release.zip");
        let (source, mut next) = fixture(64, 206);
        next.sha = "0".repeat(64);
        let job = Job::new(next.size, 0);
        assert!(transfer(root, &zip, &next, &job, &source).is_err());
        assert!(!zip.exists());
        assert_eq!(saved(root, &next).unwrap(), 0);
        let file = plan(root, &next, true).unwrap()[0].path.clone();
        fs::write(&file, [1, 2]).unwrap();
        job.cancel();
        assert!(transfer(root, &zip, &next, &job, &source).is_err());
        assert_eq!(saved(root, &next).unwrap(), 2);
        fs::hard_link(file, root.join("important")).unwrap();
        assert!(plan(root, &next, true).is_err());
    }
}

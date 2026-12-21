//! Stable GitHub releases only. URLs are constructed locally, never taken
//! from arbitrary release metadata, HTML, or untrusted navigation requests.
use super::http::{self, Fetch};
use serde_json::{json, Value};
use std::io;
use windows_sys::Win32::Networking::WinHttp::{
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_LOCATION,
};

pub const ROOT: &str = "/807454213/LumaDock/releases";
pub const PAGE: &str = "https://github.com/807454213/LumaDock/releases";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_SIZE: u64 = 512 * 1024 * 1024;

pub fn version(s: &str) -> Option<[u32; 3]> {
    let mut parts = s.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let field = parts
            .next()
            .filter(|s| s.len() <= 8 && s.bytes().all(|b| b.is_ascii_digit()))?;
        *number = field.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}
pub fn newer(v: &str) -> bool {
    version(v) > version(VERSION)
}
pub fn file(v: &str) -> String {
    format!("LumaDock-{v}-win-x64.zip")
}
pub fn path(v: &str) -> String {
    format!("{ROOT}/download/v{v}/{}", file(v))
}
pub fn digest(s: &str) -> Option<&str> {
    s.strip_prefix("sha256:").filter(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

#[derive(Debug, Clone)]
pub struct Package {
    pub version: String,
    pub sha: String,
    pub size: u64,
}
impl Package {
    pub fn parse(v: &Value) -> Option<Self> {
        let ver = v["version"].as_str().filter(|s| version(s).is_some())?;
        if v["download"] != format!("https://github.com{}", path(ver)) {
            return None;
        }
        let sha = digest(v["digest"].as_str()?)?;
        let size = v["size"].as_u64().filter(|n| (1..=MAX_SIZE).contains(n))?;
        Some(Self {
            version: ver.into(),
            sha: sha.into(),
            size,
        })
    }
}
fn info(tag: &str) -> Option<Value> {
    let v = tag.strip_prefix('v').filter(|s| version(s).is_some())?;
    Some(json!({"version":v,"page":format!("{PAGE}/tag/{tag}"),"download":null,"savedBytes":0}))
}
fn api(response: &Value) -> Option<Value> {
    if response["draft"] != false || response["prerelease"] != false {
        return None;
    }
    let mut v = info(response["tag_name"].as_str()?)?;
    let ver = v["version"].as_str()?.to_owned();
    let name = file(&ver);
    if let Some(item) = response["assets"].as_array().and_then(|a| {
        a.iter().find(|a| {
            a["name"] == name
                && a["state"] == "uploaded"
                && a["size"]
                    .as_u64()
                    .is_some_and(|n| (1..=MAX_SIZE).contains(&n))
        })
    }) {
        v["download"] = json!(format!("https://github.com{}", path(&ver)));
        v["size"] = item["size"].clone();
        v["digest"] = item["digest"].clone();
    }
    Some(v)
}
fn checksum(ver: &str) -> io::Result<String> {
    let raw = http::get(
        "github.com",
        &format!("{}.sha256", path(ver)),
        Fetch::Download(None),
    )?
    .text(512)?;
    let parts: Vec<_> = raw.split_whitespace().collect();
    if parts.len() == 2 && parts[1] == file(ver) {
        let d = format!("sha256:{}", parts[0].to_ascii_lowercase());
        if digest(&d).is_some() {
            return Ok(d);
        }
    }
    Err(io::Error::other("发布校验值无效"))
}
fn redirect() -> io::Result<Value> {
    let r = http::get("github.com", &format!("{ROOT}/latest"), Fetch::Redirect)?;
    if !(300..400).contains(&r.status) {
        return Err(io::Error::other("未获得正式版地址"));
    }
    let location = r.header(WINHTTP_QUERY_LOCATION).unwrap_or_default();
    let relative = location
        .strip_prefix("https://github.com")
        .unwrap_or(&location);
    let mut v = relative
        .strip_prefix(&format!("{ROOT}/tag/"))
        .and_then(info)
        .ok_or_else(|| io::Error::other("正式版地址无效"))?;
    let ver = v["version"].as_str().unwrap().to_owned();
    if let Ok(asset) = http::get("github.com", &path(&ver), Fetch::Head) {
        if let Some(size) = asset
            .header(WINHTTP_QUERY_CONTENT_LENGTH)
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|n| asset.status == 200 && (1..=MAX_SIZE).contains(n))
        {
            v["size"] = json!(size);
            v["download"] = json!(format!("https://github.com{}", path(&ver)));
        }
    }
    Ok(v)
}
pub fn latest() -> io::Result<Value> {
    let r = http::json(
        "api.github.com",
        "/repos/807454213/LumaDock/releases/latest",
    );
    let mut release = match r {
        Ok(v) => api(&v).ok_or_else(|| io::Error::other("无效的正式版本信息"))?,
        Err(_) => redirect()?,
    };
    if release["download"].is_string() && Package::parse(&release).is_none() {
        if let Ok(d) = checksum(release["version"].as_str().unwrap()) {
            release["digest"] = json!(d);
        }
    }
    Ok(release)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requires_exact_asset_and_stable_tag() {
        let mut v = json!({"tag_name":"v1.2.3","draft":false,"prerelease":false,"assets":[{
            "name":"LumaDock-1.2.3-win-x64.zip","state":"uploaded","size":99,"digest":format!("sha256:{}","e".repeat(64)),
            "browser_download_url":"https://example.invalid/a"
        }]});
        let mut r = api(&v).unwrap();
        assert!(Package::parse(&r).is_some());
        r["download"] = v["assets"][0]["browser_download_url"].clone();
        assert!(Package::parse(&r).is_none());
        for tag in ["v1.2.3-rc1", "1.2.3", "v1.2.3/../", "v1.2", "v+1.2.3"] {
            v["tag_name"] = json!(tag);
            assert!(api(&v).is_none());
        }
        assert!(version("1.10.1") > version("1.9.90"));
    }
    #[test]
    #[ignore = "live public GitHub endpoint"]
    fn github_smoke() {
        let result = latest().unwrap();
        assert!(result["version"].is_string());
        println!("Public GitHub release {:?}", result["version"]);
        let package = Package::parse(&result).expect("expected verifiable portable asset");
        let mut response = http::get(
            "github.com",
            &path(&package.version),
            Fetch::Download(Some((0, 4095))),
        )
        .unwrap();
        assert!(matches!(response.status, 200 | 206));
        let mut first = [0u8; 4];
        std::io::Read::read_exact(&mut response, &mut first).unwrap();
        assert_eq!(first, *b"PK\x03\x04");
    }
}

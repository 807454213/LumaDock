//! Encode Win32 resources for both MSVC and MinGW without requiring a
//! separate versioning tool, resource compiler or C preprocessor.
use std::{env, fs, path::Path, process::Command};
fn word(b: &mut Vec<u8>, v: u16) {
    b.extend(v.to_le_bytes());
}
fn dword(b: &mut Vec<u8>, v: u32) {
    b.extend(v.to_le_bytes());
}
fn pad(b: &mut Vec<u8>) {
    while !b.len().is_multiple_of(4) {
        b.push(0);
    }
}
fn string(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain(Some(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}
fn node(key: &str, text: bool, value: &[u8], children: Vec<Vec<u8>>) -> Vec<u8> {
    let mut b = vec![];
    word(&mut b, 0);
    word(&mut b, (value.len() / if text { 2 } else { 1 }) as u16);
    word(&mut b, u16::from(text));
    b.extend(string(key));
    pad(&mut b);
    b.extend(value);
    for child in children {
        pad(&mut b);
        b.extend(child);
    }
    let n = b.len() as u16;
    b[..2].copy_from_slice(&n.to_le_bytes());
    b
}
fn version() -> Vec<u8> {
    let version = env!("CARGO_PKG_VERSION");
    let parts: Vec<_> = version
        .split('.')
        .map(|n| n.parse::<u32>().unwrap())
        .collect();
    let hi = parts[0] << 16 | parts[1];
    let lo = parts[2] << 16;
    let fields = [
        0xfeef04bdu32,
        0x10000,
        hi,
        lo,
        hi,
        lo,
        0x3f,
        0,
        0x40004,
        1,
        0,
        0,
        0,
    ];
    let bytes: Vec<_> = fields.into_iter().flat_map(u32::to_le_bytes).collect();
    let strings = [
        ("CompanyName", "Luma Dock contributors"),
        ("ProductName", "Luma Dock"),
        ("FileDescription", "Luma Dock"),
        ("OriginalFilename", "LumaDock.exe"),
        ("FileVersion", version),
        ("ProductVersion", version),
    ]
    .map(|(n, v)| node(n, true, &string(v), vec![]));
    let si = node(
        "StringFileInfo",
        true,
        &[],
        vec![node("040904B0", true, &[], strings.into())],
    );
    let vi = node(
        "VarFileInfo",
        true,
        &[],
        vec![node("Translation", false, &[9, 4, 176, 4], vec![])],
    );
    node("VS_VERSION_INFO", false, &bytes, vec![si, vi])
}
fn add(data: &mut Vec<u8>, kind: u16, id: u16, bytes: &[u8]) {
    dword(data, bytes.len() as u32);
    dword(data, 32);
    for v in [0xffff, kind, 0xffff, id] {
        word(data, v);
    }
    dword(data, 0);
    word(data, if kind == 0 { 0 } else { 0x1030 });
    word(data, if kind == 0 { 0 } else { 0x409 });
    dword(data, 0);
    dword(data, 0);
    data.extend(bytes);
    pad(data);
}
pub fn embed(out: &Path) {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=../luma.png");
    println!("cargo:rerun-if-changed=resources.rs");
    let mut data = Vec::new();
    add(&mut data, 0, 0, &[]);
    let png = fs::read("../luma.png").unwrap();
    let size = |pos: usize| u32::from_be_bytes(png[pos..pos + 4].try_into().unwrap()) as u8;
    let mut icon = vec![0, 0, 1, 0, 1, 0, size(16), size(20), 0, 0, 1, 0, 32, 0];
    dword(&mut icon, png.len() as u32);
    word(&mut icon, 1);
    add(&mut data, 3, 1, &png);
    add(&mut data, 14, 1, &icon);
    add(&mut data, 16, 1, &version());
    add(&mut data, 24, 1, &fs::read("app.manifest").unwrap());
    let binary = out.join("desktop.res");
    fs::write(&binary, data).unwrap();
    let link = if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu" {
        let obj = out.join("desktop.o");
        assert!(Command::new("windres")
            .args(["-J", "res", "-O", "coff", "-i"])
            .arg(binary)
            .arg("-o")
            .arg(&obj)
            .status()
            .expect("MinGW windres is required for GNU builds")
            .success());
        obj
    } else {
        binary
    };
    println!("cargo:rustc-link-arg-bin=LumaDock={}", link.display());
}

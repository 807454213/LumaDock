// The caller owns the worker thread's COM apartment.
// Shell image acquisition and WIC scaling adapted from ZhangStudyLife/LumaDock
// app/src/win_icon.rs @ 6b2e9566, MIT. See LICENSE.
use crate::platform::{wide, Apartment};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use std::{io::Read, path::Path, ptr::null};
use windows::Win32::Graphics::Gdi::DeleteObject;
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::SIZE as ShellSize,
        Graphics::{
            Gdi::HPALETTE,
            Imaging::{
                CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource,
                IWICImagingFactory, WICBitmapInterpolationModeFant,
                WICBitmapInterpolationModeHighQualityCubic, WICBitmapUsePremultipliedAlpha,
                WICConvertBitmapSource,
            },
        },
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        UI::Shell::{
            IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF, SIIGBF_BIGGERSIZEOK,
            SIIGBF_ICONONLY,
        },
    },
};

pub fn rgba_uri(size: u32, pixels: &[u8]) -> Option<String> {
    image_uri(size, size, pixels)
}
pub(super) fn image_uri(width: u32, height: u32, pixels: &[u8]) -> Option<String> {
    let mut out = vec![];
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(pixels).ok()?;
    }
    Some(format!("data:image/png;base64,{}", BASE64.encode(out)))
}
fn custom(base: &Path, name: &str) -> Option<String> {
    let path = base
        .join("personal-icons")
        .join(Path::new(name).file_name()?);
    const LIMIT: u64 = 4 * 1024 * 1024;
    let file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > LIMIT {
        return None;
    }
    // Bound the read as well. A synchronized icon may grow after metadata().
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    let fmt = if bytes.starts_with(b"\x89PNG\r\n\x1A\n") {
        "png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "jpeg"
    } else if bytes.starts_with(&[0, 0, 1, 0]) {
        "x-icon"
    } else {
        return None;
    };
    Some(format!("data:image/{fmt};base64,{}", BASE64.encode(bytes)))
}
pub fn preview(path: &str) -> Option<String> {
    let _apt = Apartment::worker().ok()?;
    image_for(path, 256)
}
fn icon(path: &str) -> Option<String> {
    image_for(path, 128)
}
fn image_for(path: &str, size: u32) -> Option<String> {
    let name = Path::new(path).file_name()?.to_str()?.to_ascii_lowercase();
    let package = match name.as_str() {
        // Calculator's Windows 10 AppsFolder tile is often a small glyph on
        // a full-size colored square. Prefer the application icon in calc.exe.
        "notepad.exe" => Some(r"shell:AppsFolder\Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"),
        _ => None,
    };
    let system = std::env::var_os("SystemRoot")
        .is_some_and(|root| Path::new(path).starts_with(Path::new(&root).join("System32")));
    let mut pixels = unsafe {
        package
            .filter(|_| system)
            .and_then(|id| shell_icon(id, size))
            .or_else(|| shell_icon(path, size))?
    };
    let straight = pixels
        .chunks_exact(4)
        .any(|p| p[3] > 0 && p[..3].iter().any(|&v| v.saturating_sub(p[3]) > 8));
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        let alpha = pixel[3] as u32;
        if alpha > 0 && !straight {
            for c in &mut pixel[..3] {
                *c = ((u32::from(*c) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    rgba_uri(size, &pixels)
}
pub fn resolve(base: &Path, todo: Vec<(String, Option<String>)>) -> Vec<(String, String)> {
    let _com = Apartment::worker().ok();
    todo.into_iter()
        .map(|(path, art)| {
            let uri = art
                .and_then(|name| custom(base, &name))
                .or_else(|| icon(&path))
                .unwrap_or_default();
            (path, uri)
        })
        .collect()
}
unsafe fn shell_icon(path: &str, size: u32) -> Option<Vec<u8>> {
    let item: IShellItemImageFactory =
        SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None).ok()?;
    let factory: IWICImagingFactory =
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    // Ask for the jumbo artwork even when the idle Dock is small. Do not let
    // the Shell scale a 32px icon up or substitute a file-content thumbnail.
    let edge = size.max(256) as i32;
    let bitmap = item
        .GetImage(
            ShellSize { cx: edge, cy: edge },
            if size == 256 {
                SIIGBF(0)
            } else {
                SIIGBF(SIIGBF_ICONONLY.0 | SIIGBF_BIGGERSIZEOK.0)
            },
        )
        .ok()?;
    let copy = factory.CreateBitmapFromHBITMAP(
        bitmap,
        HPALETTE::default(),
        WICBitmapUsePremultipliedAlpha,
    );
    let _ = DeleteObject(bitmap.into());
    let source = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &copy.ok()?).ok()?;
    render(&factory, &source, size)
}

unsafe fn render(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    size: u32,
) -> Option<Vec<u8>> {
    let (mut width, mut height) = (0, 0);
    source.GetSize(&mut width, &mut height).ok()?;
    if width == 0 || height == 0 {
        return None;
    }
    let edge = width.max(height);
    let fit = |n: u32| ((n as f64 * size as f64 / edge as f64).round() as u32).max(1);
    let (w, h) = (fit(width), fit(height));
    let mut pixels = vec![0; (w * h * 4) as usize];
    if edge == size {
        source.CopyPixels(null(), w * 4, &mut pixels).ok()?;
    } else {
        let mode = if edge > size {
            WICBitmapInterpolationModeFant
        } else {
            WICBitmapInterpolationModeHighQualityCubic
        };
        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler.Initialize(source, w, h, mode).ok()?;
        scaler.CopyPixels(null(), w * 4, &mut pixels).ok()?;
    }
    if !pixels.chunks_exact(4).any(|pixel| pixel[3] != 0) {
        return None;
    }
    if w == size && h == size {
        return Some(pixels);
    }
    let mut canvas = vec![0; (size * size * 4) as usize];
    let x = (size - w) / 2;
    let y = (size - h) / 2;
    for (i, row) in pixels.chunks_exact(w as usize * 4).enumerate() {
        let start = (((y as usize + i) * size as usize) + x as usize) * 4;
        canvas[start..start + row.len()].copy_from_slice(row);
    }
    Some(canvas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    #[test]
    fn custom_art_is_local_bounded_and_keeps_original_png() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("personal-icons");
        std::fs::create_dir(&dir).unwrap();
        let raw = include_bytes!("../../../luma.png");
        let file = dir.join("icon.png");
        std::fs::write(&file, raw).unwrap();
        let uri = custom(temp.path(), r"old-folder\icon.png").unwrap();
        let encoded = uri.strip_prefix("data:image/png;base64,").unwrap();
        assert_eq!(BASE64.decode(encoded).unwrap().as_slice(), raw.as_slice());
        std::fs::write(temp.path().join("outside.png"), raw).unwrap();
        assert!(custom(temp.path(), r"..\outside.png").is_none());
        std::fs::OpenOptions::new()
            .write(true)
            .open(&file)
            .unwrap()
            .set_len(4 * 1024 * 1024 + 1)
            .unwrap();
        assert!(custom(temp.path(), "icon.png").is_none());
        std::fs::write(&file, b"not an image").unwrap();
        assert!(custom(temp.path(), "icon.png").is_none());

        // Optional read-only migration check. Pass the old resources/app
        // directory; no personal filenames or image data enter test output.
        if let (Some(f), Some(root)) = (
            std::env::var_os("LUMA_CHECK_CONFIG"),
            std::env::var_os("LUMA_REFERENCE_ART"),
        ) {
            let cfg = crate::model::Config::parse(&std::fs::read(f).unwrap()).unwrap();
            for name in cfg
                .pins
                .iter()
                .filter_map(|pin| pin.extra.get("icon")?.as_str())
                .filter(|name| !name.is_empty())
            {
                assert!(
                    custom(Path::new(&root), name).is_some(),
                    "unable to load a saved icon"
                );
            }
        }
    }

    #[test]
    fn scale_preserves_premultiplied_channels_and_aspect() {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            {
                let factory: IWICImagingFactory =
                    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
                let pixel = [4u8, 32, 96, 128];
                let data = pixel.repeat(256 * 128);
                let source = factory
                    .CreateBitmapFromMemory(
                        256,
                        128,
                        &GUID_WICPixelFormat32bppPBGRA,
                        256 * 4,
                        &data,
                    )
                    .unwrap();
                for size in [64, 128, 192, 256, 512] {
                    let out = render(&factory, &source, size).unwrap();
                    assert_eq!(out.len(), (size * size * 4) as usize);
                    assert_eq!(&out[..4], &[0; 4]);
                    let middle = (size * size * 2 + size * 2) as usize;
                    for (actual, expected) in out[middle..middle + 4].iter().zip(pixel) {
                        assert!(actual.abs_diff(expected) <= 1);
                    }
                }
            }
            CoUninitialize();
        }
    }
}

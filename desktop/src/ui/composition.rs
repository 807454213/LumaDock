//! Single UI-thread device shared by Finder, Dock, Settings and transient panels.
//! Each HWND owns one premultiplied DComp surface. No presentation queue and no
//! desktop capture. The verification build can read back only our submitted tile.
use crate::Result;
use std::{cell::RefCell, rc::Rc};
use windows::{
    core::Interface,
    Win32::{
        Foundation::{HMODULE, HWND, POINT},
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectComposition::*,
            DirectWrite::*,
            Dxgi::{Common::*, IDXGIDevice, IDXGISurface},
            Imaging::{CLSID_WICImagingFactory, IWICImagingFactory},
        },
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
    },
};
use windows_numerics::Matrix3x2;

thread_local! { static SHARED: RefCell<Option<Rc<Graphics>>> = const { RefCell::new(None) }; }

pub struct Runtime;
pub(crate) struct Pending(Rc<Graphics>);
impl Pending {
    pub fn install(self) {
        SHARED.with(|s| s.replace(Some(self.0)));
    }
}
impl Runtime {
    pub fn start(software: bool) -> Result<Self> {
        Self::reset(software)?;
        Ok(Self)
    }
    pub fn reset(software: bool) -> Result<()> {
        Self::prepare(software)?.install();
        Ok(())
    }
    pub fn prepare(software: bool) -> Result<Pending> {
        let gpu = if software {
            Graphics::new(D3D_DRIVER_TYPE_WARP)?
        } else {
            Graphics::new(D3D_DRIVER_TYPE_HARDWARE)
                .or_else(|_| Graphics::new(D3D_DRIVER_TYPE_WARP))?
        };
        Ok(Pending(Rc::new(gpu)))
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        SHARED.with(|s| s.borrow_mut().take());
    }
}

struct Graphics {
    compositor: IDCompositionDevice,
    d2d: ID2D1Device,
    write: IDWriteFactory,
    wic: IWICImagingFactory,
    #[cfg(feature = "verification")]
    dev: ID3D11Device,
    #[cfg(feature = "verification")]
    driver: D3D_DRIVER_TYPE,
}
impl Graphics {
    fn new(driver: D3D_DRIVER_TYPE) -> Result<Self> {
        unsafe {
            let mut dev = None;
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                None,
            )?;
            let dev = dev.ok_or("无法初始化 Direct3D")?;
            let dxgi: IDXGIDevice = dev.cast()?;
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = factory.CreateDevice(&dxgi)?;
            d2d.SetMaximumTextureMemory(8 * 1024 * 1024);
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let wic = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let compositor: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            Ok(Self {
                compositor,
                d2d,
                write,
                wic,
                #[cfg(feature = "verification")]
                dev,
                #[cfg(feature = "verification")]
                driver,
            })
        }
    }
}

pub(super) fn props(options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.,
        dpiY: 96.,
        bitmapOptions: options,
        ..Default::default()
    }
}

pub(crate) struct Target {
    pub dc: ID2D1DeviceContext,
    pub ink: ID2D1SolidColorBrush,
    pub stroke: ID2D1StrokeStyle,
    pub size: (i32, i32),
    pub scale: f32,
    surface: IDCompositionSurface,
    visual: IDCompositionVisual,
    _target: IDCompositionTarget,
    gpu: Rc<Graphics>,
    drawing: bool,
    #[cfg(feature = "verification")]
    readback: Option<(IDXGISurface, POINT)>,
}
impl Target {
    pub fn new(
        hwnd: windows_sys::Win32::Foundation::HWND,
        w: i32,
        h: i32,
        scale: f32,
    ) -> Result<Self> {
        #[cfg(feature = "verification")]
        let _time = crate::verify::stage("new target");
        let gpu = SHARED
            .with(|s| s.borrow().clone())
            .ok_or("绘图设备尚未初始化")?;
        unsafe {
            let dc = gpu
                .d2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let brush = dc.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            let stroke = dc.GetFactory()?.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 2.,
                    ..Default::default()
                },
                None,
            )?;
            let target = gpu.compositor.CreateTargetForHwnd(HWND(hwnd), true)?;
            let visual = gpu.compositor.CreateVisual()?;
            target.SetRoot(&visual)?;
            let surface = gpu.compositor.CreateSurface(
                w as u32,
                h as u32,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                DXGI_ALPHA_MODE_PREMULTIPLIED,
            )?;
            visual.SetContent(&surface)?;
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            // Transparent surfaces need grayscale coverage rather than RGB subpixels.
            if let Ok(dw) = gpu.write.cast::<IDWriteFactory2>() {
                if let Ok(params) = dw.CreateCustomRenderingParams(
                    1.96,
                    0.,
                    0.24,
                    0.,
                    DWRITE_PIXEL_GEOMETRY_FLAT,
                    DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
                    DWRITE_GRID_FIT_MODE_DISABLED,
                ) {
                    dc.SetTextRenderingParams(&params)
                }
            }
            Ok(Self {
                dc,
                ink: brush,
                stroke,
                size: (w, h),
                scale,
                surface,
                visual,
                _target: target,
                gpu,
                drawing: false,
                #[cfg(feature = "verification")]
                readback: None,
            })
        }
    }
    // Sample when drawing resumes. No polling thread, wait or additional wake-up.
    pub fn batch_age(&self) -> Option<std::time::Duration> {
        let t = unsafe { self.gpu.compositor.GetFrameStatistics() }.ok()?;
        let age = t.currentTime.checked_sub(t.lastFrameTime)?;
        if age < 0 || t.timeFrequency <= 0 || age >= t.timeFrequency {
            return None;
        }
        Some(std::time::Duration::from_secs_f64(
            age as f64 / t.timeFrequency as f64,
        ))
    }
    pub fn write(&self) -> &IDWriteFactory {
        &self.gpu.write
    }
    pub fn wic(&self) -> &IWICImagingFactory {
        &self.gpu.wic
    }
    pub fn resize(&mut self, w: i32, h: i32, scale: f32) -> Result<()> {
        #[cfg(feature = "verification")]
        let _time = crate::verify::stage("surface resize");
        if self.size != (w, h) {
            unsafe {
                let surface = self.gpu.compositor.CreateSurface(
                    w as u32,
                    h as u32,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_ALPHA_MODE_PREMULTIPLIED,
                )?;
                self.visual.SetContent(&surface)?;
                self.surface = surface;
            }
            self.size = (w, h)
        }
        self.scale = scale;
        Ok(())
    }
    pub fn begin(&mut self, _capture: bool) -> Result<()> {
        unsafe {
            #[cfg(feature = "verification")]
            let _time = crate::verify::stage("begin");
            let mut offset = POINT::default();
            let back: IDXGISurface = self.surface.BeginDraw(None, &mut offset)?;
            let bitmap = self.dc.CreateBitmapFromDxgiSurface(
                &back,
                Some(&props(
                    D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                )),
            );
            let bitmap = match bitmap {
                Ok(b) => b,
                Err(e) => {
                    let _ = self.surface.EndDraw();
                    return Err(e.into());
                }
            };
            #[cfg(feature = "verification")]
            if _capture {
                self.readback = Some((back, offset));
            }
            let dc = &self.dc;
            dc.SetTarget(&bitmap);
            dc.SetDpi(96. * self.scale, 96. * self.scale);
            dc.BeginDraw();
            self.drawing = true;
            dc.SetTransform(&Matrix3x2 {
                M11: 1.,
                M22: 1.,
                M31: offset.x as f32 / self.scale,
                M32: offset.y as f32 / self.scale,
                ..Default::default()
            });
            // The returned DXGI surface may be an atlas. Never clear its other tiles.
            dc.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: 0.,
                    top: 0.,
                    right: self.size.0 as f32 / self.scale,
                    bottom: self.size.1 as f32 / self.scale,
                },
                D2D1_ANTIALIAS_MODE_ALIASED,
            );
            dc.Clear(None);
            Ok(())
        }
    }
    pub fn present(&mut self, _path: Option<&std::path::Path>) -> Result<()> {
        unsafe {
            #[cfg(feature = "verification")]
            let _time = crate::verify::stage("submit");
            self.dc.PopAxisAlignedClip();
            let paint = self.dc.EndDraw(None, None);
            self.dc.SetTarget(None);
            #[cfg(feature = "verification")]
            let shot = if let (Some((back, pt)), Some(p)) = (self.readback.take(), _path) {
                self.capture(&back, pt, p)
            } else {
                Ok(())
            };
            let end = self.surface.EndDraw();
            self.drawing = false;
            paint?;
            end?;
            self.gpu.compositor.Commit()?;
            #[cfg(feature = "verification")]
            shot?;
            Ok(())
        }
    }
}
impl Drop for Target {
    fn drop(&mut self) {
        unsafe {
            if self.drawing {
                let _ = self.dc.EndDraw(None, None);
                self.dc.SetTarget(None);
                let _ = self.surface.EndDraw();
            }
            // Detach before disposing a HWND or rebuilding a removed device.
            let _ = self._target.SetRoot(None);
            let _ = self.gpu.compositor.Commit();
        }
    }
}
#[cfg(feature = "verification")]
impl Target {
    pub fn frame_stats(&self) -> Option<(i64, f64)> {
        let t = unsafe { self.gpu.compositor.GetFrameStatistics() }.ok()?;
        let d = t.currentCompositionRate;
        (d.Denominator != 0 && d.Numerator != 0)
            .then(|| (t.lastFrameTime, d.Numerator as f64 / d.Denominator as f64))
    }
    pub fn backend(&self) -> &'static str {
        if self.gpu.driver == D3D_DRIVER_TYPE_WARP {
            "warp"
        } else {
            "hardware"
        }
    }
    unsafe fn capture(&self, back: &IDXGISurface, pt: POINT, path: &std::path::Path) -> Result<()> {
        let src: ID3D11Texture2D = back.cast()?;
        let (w, h) = (self.size.0 as u32, self.size.1 as u32);
        let dev = &self.gpu.dev;
        let ctx = dev.GetImmediateContext()?;
        let mut dst = None;
        dev.CreateTexture2D(
            &D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as _,
                ..Default::default()
            },
            None,
            Some(&mut dst),
        )?;
        let dst = dst.ok_or("无法读回测试帧")?;
        let (x, y) = (pt.x as u32, pt.y as u32);
        ctx.CopySubresourceRegion(
            &dst,
            0,
            0,
            0,
            0,
            &src,
            0,
            Some(&D3D11_BOX {
                left: x,
                right: x + w,
                top: y,
                bottom: y + h,
                front: 0,
                back: 1,
            }),
        );
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        ctx.Map(&dst, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for line in 0..h {
            out.extend_from_slice(std::slice::from_raw_parts(
                map.pData.cast::<u8>().add((line * map.RowPitch) as usize),
                w as usize * 4,
            ));
        }
        ctx.Unmap(&dst, 0);
        let mut painted = false;
        for p in out.chunks_exact_mut(4) {
            p.swap(0, 2);
            let a = p[3] as u32;
            if a > 0 {
                painted = true;
                for c in &mut p[..3] {
                    *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8
                }
            }
        }
        if !painted {
            return Err(format!("empty composed tile: {path:?}").into());
        }
        let mut encoder = png::Encoder::new(std::fs::File::create(path)?, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&out)?;
        Ok(())
    }
}

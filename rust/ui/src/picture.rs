//! A canvas in memory instead of on the screen.

use std::path::Path;

use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::{HSTRING, Interface, Result};

use crate::canvas::Canvas;

pub struct Picture {
    imaging: IWICImagingFactory,
    bitmap: IWICBitmap,
    pub canvas: Canvas,
}

impl Picture {
    /// COM has to be started on this thread.
    pub fn new(width: u32, height: u32) -> Result<Self> {
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        // SAFETY: every description passed lives for the length of the call.
        unsafe {
            let imaging: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let bitmap = imaging.CreateBitmap(width, height, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnDemand)?;
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateWicBitmapRenderTarget(&bitmap, &properties)?;
            Ok(Self { imaging, bitmap, canvas: Canvas::new(&factory, target.cast()?)? })
        }
    }

    /// Four bytes for each pixel, from the top left: blue, green, red and alpha, with the colors
    /// multiplied by alpha.
    pub fn pixels(&self) -> Result<Vec<u8>> {
        let (mut width, mut height) = (0, 0);
        // SAFETY: the buffer has the size that the stride and the length say.
        unsafe {
            self.bitmap.GetSize(&mut width, &mut height)?;
            let mut pixels = vec![0; (width * height * 4) as usize];
            self.bitmap.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
            Ok(pixels)
        }
    }

    pub fn save_png(&self, file: &Path) -> Result<()> {
        // SAFETY: the encoder's objects are committed in the order WIC wants.
        unsafe {
            let stream = self.imaging.CreateStream()?;
            stream.InitializeFromFilename(&HSTRING::from(file), GENERIC_WRITE.0)?;
            let encoder = self.imaging.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
            let frame = frame.expect("CreateNewFrame succeeded");
            frame.Initialize(None)?;
            frame.WriteSource(&self.bitmap, std::ptr::null())?;
            frame.Commit()?;
            encoder.Commit()
        }
    }
}

/// Opens a picture that is part of the program.
pub(crate) fn open(imaging: &IWICImagingFactory, file: &'static [u8]) -> Result<IWICBitmapSource> {
    // SAFETY: the file outlives the stream.
    unsafe {
        let stream = imaging.CreateStream()?;
        stream.InitializeFromMemory(file)?;
        let decoder = imaging.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &decoder.GetFrame(0)?)
    }
}

/// The pixels as [`Picture::pixels`] gives them.
pub(crate) fn read_png(file: &'static [u8]) -> Result<Vec<u8>> {
    let (mut width, mut height) = (0, 0);
    // SAFETY: the buffer has the size that the stride and the length say.
    unsafe {
        let imaging: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let source = open(&imaging, file)?;
        source.GetSize(&mut width, &mut height)?;
        let mut pixels = vec![0; (width * height * 4) as usize];
        source.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
        Ok(pixels)
    }
}

//! Draws on windows and menus. One is enough for the whole program: everything is drawn on the main
//! thread.

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::{Interface, Result};

use crate::canvas::Canvas;

#[derive(Default)]
pub struct Painter(RefCell<Option<Tools>>);

struct Tools {
    target: ID2D1DCRenderTarget,
    canvas: Canvas,
}

impl Tools {
    fn new() -> Result<Self> {
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            // The processor draws small pictures quickly, and HotCPU stays out of the way of games
            // and of drivers that are updated.
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        // SAFETY: the description lives for the length of the call.
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&properties)?;
            Ok(Self { canvas: Canvas::new(&factory, target.cast()?)?, target })
        }
    }
}

impl Painter {
    /// For measuring texts and for drawing. After a failure everything starts anew the next time:
    /// Windows can take the tools away.
    fn with<T>(&self, work: impl FnOnce(&Tools) -> Result<T>) -> Result<T> {
        let mut tools = self.0.borrow_mut();
        let ready = match &*tools {
            Some(ready) => ready,
            None => tools.insert(Tools::new()?),
        };
        let result = work(ready);
        if result.is_err() {
            *tools = None;
        }
        result
    }

    pub fn measure<T>(&self, work: impl FnOnce(&Canvas) -> T) -> Result<T> {
        self.with(|tools| Ok(work(&tools.canvas)))
    }

    /// Draws on this part, which appears at once when it is finished.
    pub fn draw(&self, dc: HDC, area: RECT, draw: impl FnOnce(&Canvas)) -> Result<()> {
        self.with(|tools| {
            // SAFETY: the caller's device context is valid.
            unsafe { tools.target.BindDC(dc, &area)? };
            tools.canvas.paint(draw)
        })
    }

    /// The answer to WM_PAINT.
    pub fn paint(&self, window: HWND, draw: impl FnOnce(&Canvas)) -> Result<()> {
        let mut paint = PAINTSTRUCT::default();
        let mut area = RECT::default();
        // SAFETY: BeginPaint and EndPaint are paired.
        unsafe {
            let dc = BeginPaint(window, &mut paint);
            // Windows for languages that start on the right are mirrored, but not their pictures.
            SetLayout(dc, DC_LAYOUT(0));
            let result = GetClientRect(window, &mut area).and_then(|()| self.draw(dc, area, draw));
            let _ = EndPaint(window, &paint);
            result
        }
    }
}

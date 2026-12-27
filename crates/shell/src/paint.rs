//! Drawing with Direct2D into see-through windows.
//!
//! Everything is drawn by the processor into a small bitmap that Windows then puts on the
//! screen. Our windows are a thin bar and small panels, so this is quick, and it saves the
//! memory a graphics card connection would cost (often more than the whole app).

use sotaui_core::glass::Image;
use sotaui_core::layout::Rect;
use sotaui_core::svg::{self, Step};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::{Matrix3x2, Vector2};

pub type Picture = ID2D1Bitmap;

/// Red, green, blue, alpha from 0 to 1.
pub type Color = [f32; 4];

pub const fn rgb(hex: u32, alpha: f32) -> Color {
    [(hex >> 16 & 255) as f32 / 255.0, (hex >> 8 & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0, alpha]
}
pub const fn white(alpha: f32) -> Color {
    [1.0, 1.0, 1.0, alpha]
}
pub const TEXT: Color = rgb(0xf1f4fa, 1.0);
pub const TEXT_SOFT: Color = rgb(0xcdd5e3, 1.0);
pub const ACCENT: Color = rgb(0x7cc0ff, 1.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub struct Font {
    pub size: f32,
    pub weight: i32,
    pub align: Align,
    pub face: Face,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Text,
    /// Every letter is equally wide, for code.
    Mono,
    /// The icons of Windows.
    Icons,
}

pub const fn font(size: f32, weight: i32, align: Align) -> Font {
    Font { size, weight, align, face: Face::Text }
}

fn color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c[0], g: c[1], b: c[2], a: c[3] }
}
fn rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() }
}
fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT { rect: rect(r), radiusX: radius, radiusY: radius }
}

/// The tools shared by all windows.
pub struct Painter {
    factory: ID2D1Factory,
    write: IDWriteFactory,
    target: ID2D1DCRenderTarget,
    round_line: ID2D1StrokeStyle,
    shapes: RefCell<HashMap<usize, ID2D1PathGeometry>>,
    fonts: RefCell<HashMap<(u32, i32, Align, Face), IDWriteTextFormat>>,
}

impl Painter {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: pixel_format(),
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            })?;
            let round_line = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    ..Default::default()
                },
                None,
            )?;
            Ok(Self { factory, write, target, round_line, shapes: Default::default(), fonts: Default::default() })
        }
    }

    /// Hands a picture to Direct2D. The result can be drawn into every window.
    pub fn picture(&self, image: &Image) -> Option<Picture> {
        if image.is_empty() {
            return None;
        }
        let size = D2D_SIZE_U { width: image.width as u32, height: image.height as u32 };
        let format = D2D1_BITMAP_PROPERTIES { pixelFormat: pixel_format(), dpiX: 96.0, dpiY: 96.0 };
        unsafe { self.target.CreateBitmap(size, Some(image.pixels.as_ptr() as _), image.width as u32 * 4, &format).ok() }
    }

    /// Draws a new picture for the window. `scale` turns design pixels into real ones.
    pub fn draw(&self, surface: &Surface, scale: f32, paint: impl FnOnce(&Canvas)) -> Result<()> {
        let area = RECT { left: 0, top: 0, right: surface.width, bottom: surface.height };
        unsafe {
            self.target.BindDC(surface.dc, &area)?;
            self.target.BeginDraw();
            self.target.SetTransform(&Matrix3x2::scale(scale, scale));
            self.target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.target.Clear(Some(&color([0.0; 4])));
            paint(&Canvas { painter: self, base: Matrix3x2::scale(scale, scale) });
            self.target.EndDraw(None, None)
        }
    }

    fn shape(&self, path: &'static str) -> Option<ID2D1PathGeometry> {
        // The address identifies a constant text; comparing whole paths every frame is wasteful.
        let key = path.as_ptr() as usize;
        if let Some(shape) = self.shapes.borrow().get(&key) {
            return Some(shape.clone());
        }
        let shape = unsafe {
            let shape = self.factory.CreatePathGeometry().ok()?;
            let sink = shape.Open().ok()?;
            sink.SetFillMode(D2D1_FILL_MODE_WINDING); // how SVG files count overlaps
            let mut open = false;
            let finish = |open: &mut bool, how| {
                if std::mem::take(open) {
                    sink.EndFigure(how);
                }
            };
            let (mut start, mut here) = (Vector2::default(), Vector2::default());
            for step in svg::parse(path)? {
                if let Step::Move(x, y) = step {
                    finish(&mut open, D2D1_FIGURE_END_OPEN);
                    here = Vector2 { x, y };
                    continue;
                }
                if !open {
                    sink.BeginFigure(here, D2D1_FIGURE_BEGIN_FILLED);
                    start = here;
                    open = true;
                }
                match step {
                    Step::Line(x, y) => {
                        here = Vector2 { x, y };
                        sink.AddLine(here);
                    }
                    Step::Curve([a, b, c, d, x, y]) => {
                        here = Vector2 { x, y };
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: Vector2 { x: a, y: b },
                            point2: Vector2 { x: c, y: d },
                            point3: here,
                        });
                    }
                    Step::Close => {
                        finish(&mut open, D2D1_FIGURE_END_CLOSED);
                        here = start;
                    }
                    Step::Move(..) => {}
                }
            }
            finish(&mut open, D2D1_FIGURE_END_OPEN);
            sink.Close().ok()?;
            shape
        };
        self.shapes.borrow_mut().insert(key, shape.clone());
        Some(shape)
    }

    fn format(&self, f: Font) -> Option<IDWriteTextFormat> {
        let key = ((f.size * 10.0) as u32, f.weight, f.align, f.face);
        if let Some(format) = self.fonts.borrow().get(&key) {
            return Some(format.clone());
        }
        let format = unsafe {
            // The Windows 11 system font. Windows 10 falls back to a similar one by itself.
            let name = match f.face {
                Face::Text => w!("Segoe UI Variable Text"),
                Face::Mono => w!("Consolas"),
                Face::Icons => w!("Segoe Fluent Icons"),
            };
            let format = self
                .write
                .CreateTextFormat(
                    name,
                    None,
                    DWRITE_FONT_WEIGHT(f.weight),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    f.size,
                    w!(""),
                )
                .ok()?;
            let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = format.SetTextAlignment(match f.align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            // Long names end in "..." instead of running over the edge.
            if let Ok(dots) = self.write.CreateEllipsisTrimmingSign(&format) {
                let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                let _ = format.SetTrimming(&trimming, &dots);
            }
            format
        };
        self.fonts.borrow_mut().insert(key, format.clone());
        Some(format)
    }

    pub fn text_width(&self, text: &str, f: Font) -> f32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if let Some(format) = self.format(f) {
            unsafe {
                if let Ok(layout) = self.write.CreateTextLayout(&text, &format, 10000.0, 100.0) {
                    let _ = layout.GetMetrics(&mut metrics);
                }
            }
        }
        metrics.widthIncludingTrailingWhitespace
    }
}

fn pixel_format() -> D2D1_PIXEL_FORMAT {
    D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }
}

/// What a window draws with, in design pixels.
pub struct Canvas<'a> {
    painter: &'a Painter,
    base: Matrix3x2,
}

impl Canvas<'_> {
    fn brush(&self, c: Color) -> Option<ID2D1SolidColorBrush> {
        unsafe { self.painter.target.CreateSolidColorBrush(&color(c), None).ok() }
    }

    fn gradient(&self, r: Rect, stops: &[(f32, Color)]) -> Option<ID2D1LinearGradientBrush> {
        let mut stops: Vec<_> = stops.iter().map(|(at, c)| D2D1_GRADIENT_STOP { position: *at, color: color(*c) }).collect();
        // Wine, used for trying things out, forgets to multiply gradient colours by their alpha.
        if cfg!(debug_assertions) && crate::win::is_wine() {
            for D2D1_GRADIENT_STOP { color: c, .. } in &mut stops {
                (c.r, c.g, c.b) = (c.r * c.a, c.g * c.a, c.b * c.a);
            }
        }
        let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: Vector2 { x: r.x, y: r.y },
            endPoint: Vector2 { x: r.x, y: r.bottom() },
        };
        unsafe {
            let stops = self.painter.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
            self.painter.target.CreateLinearGradientBrush(&line, None, &stops).ok()
        }
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Color) {
        if let Some(brush) = self.brush(c) {
            unsafe { self.painter.target.FillRoundedRectangle(&rounded(r, radius), &brush) }
        }
    }

    pub fn fill_gradient(&self, r: Rect, radius: f32, top: Color, bottom: Color) {
        if let Some(brush) = self.gradient(r, &[(0.0, top), (1.0, bottom)]) {
            unsafe { self.painter.target.FillRoundedRectangle(&rounded(r, radius), &brush) }
        }
    }

    /// A line just inside the edge.
    pub fn outline(&self, r: Rect, radius: f32, c: Color, width: f32) {
        if let Some(brush) = self.brush(c) {
            let r = r.inset(width / 2.0);
            unsafe { self.painter.target.DrawRoundedRectangle(&rounded(r, radius - width / 2.0), &brush, width, None) }
        }
    }

    /// The light that catches the upper edge of glass and of icon tiles.
    pub fn edge_light(&self, r: Rect, radius: f32, top: f32, rest: f32) {
        let r = r.inset(0.5);
        let fade = (radius / r.h).min(0.5);
        if let Some(brush) = self.gradient(r, &[(0.0, white(top)), (fade, white(rest)), (1.0, white(rest))]) {
            unsafe { self.painter.target.DrawRoundedRectangle(&rounded(r, radius - 0.5), &brush, 1.0, None) }
        }
    }

    /// Dark glass: the blurred background and a dark tint, without any line around it. `from` is the part
    /// of the blurred picture that is behind the panel, from 0 to 1 in both directions.
    pub fn glass(&self, r: Rect, radius: f32, behind: Option<(&Picture, Rect)>, tint: (Color, Color)) {
        if let Some((picture, from)) = behind {
            self.textured(picture, r, radius, from, 1.0);
        } else {
            self.fill(r, radius, rgb(0x0a1222, 1.0));
        }
        self.fill_gradient(r, radius, tint.0, tint.1);
    }

    fn textured(&self, picture: &Picture, r: Rect, radius: f32, from: Rect, opacity: f32) {
        unsafe {
            let size = picture.GetSize();
            let (sx, sy) = (r.w / (from.w * size.width).max(0.001), r.h / (from.h * size.height).max(0.001));
            let place = Matrix3x2 {
                m11: sx,
                m22: sy,
                m31: r.x - from.x * size.width * sx,
                m32: r.y - from.y * size.height * sy,
                ..Default::default()
            };
            let how = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            };
            let more = D2D1_BRUSH_PROPERTIES { opacity, transform: place };
            if let Ok(brush) = self.painter.target.CreateBitmapBrush(picture, Some(&how), Some(&more)) {
                self.painter.target.FillRoundedRectangle(&rounded(r, radius), &brush);
            }
        }
    }

    pub fn picture(&self, picture: &Picture, r: Rect, radius: f32, opacity: f32) {
        self.textured(picture, r, radius, Rect::new(0.0, 0.0, 1.0, 1.0), opacity);
    }

    /// Draws a symbol from `symbols.rs`. `grid` is the size of the grid it was designed on.
    /// With `line` 0 the shape is filled.
    pub fn symbol(&self, path: &'static str, r: Rect, grid: f32, c: Color, line: f32) {
        let (Some(shape), Some(brush)) = (self.painter.shape(path), self.brush(c)) else { return };
        let k = r.w / grid;
        let place = Matrix3x2 { m11: k, m22: k, m31: r.x, m32: r.y, ..Default::default() };
        unsafe {
            let mut before = Matrix3x2::default();
            self.painter.target.GetTransform(&mut before);
            self.painter.target.SetTransform(&(place * before));
            if line > 0.0 {
                self.painter.target.DrawGeometry(&shape, &brush, line, &self.painter.round_line);
            } else {
                self.painter.target.FillGeometry(&shape, &brush, None);
            }
            self.painter.target.SetTransform(&before);
        }
    }

    pub fn text(&self, text: &str, r: Rect, f: Font, c: Color) {
        let (Some(format), Some(brush)) = (self.painter.format(f), self.brush(c)) else { return };
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.painter.target.DrawText(
                &text,
                &format,
                &rect(r),
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            )
        }
    }

    /// Everything drawn inside `paint` stays inside `r`.
    pub fn clip(&self, r: Rect, paint: impl FnOnce()) {
        unsafe { self.painter.target.PushAxisAlignedClip(&rect(r), D2D1_ANTIALIAS_MODE_ALIASED) };
        paint();
        unsafe { self.painter.target.PopAxisAlignedClip() };
    }

    /// Draws a picture as large as possible inside `r`, without stretching it.
    pub fn picture_inside(&self, picture: &Picture, r: Rect, radius: f32) {
        let size = unsafe { picture.GetSize() };
        let k = (r.w / size.width.max(1.0)).min(r.h / size.height.max(1.0));
        let (w, h) = (size.width * k, size.height * k);
        self.picture(picture, Rect::new(r.center_x() - w / 2.0, r.center_y() - h / 2.0, w, h), radius, 1.0);
    }

    /// Everything drawn inside `paint` is scaled around the middle of `around` and moved up.
    pub fn lifted(&self, around: Rect, scale: f32, up: f32, paint: impl FnOnce()) {
        let (cx, cy) = (around.center_x(), around.center_y());
        let place = Matrix3x2 { m11: scale, m22: scale, m31: cx - cx * scale, m32: cy - cy * scale - up, ..Default::default() };
        unsafe { self.painter.target.SetTransform(&(place * self.base)) };
        paint();
        unsafe { self.painter.target.SetTransform(&self.base) };
    }
}

/// The bitmap behind one see-through window.
pub struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    pixels: *mut u8,
    pub width: i32,
    pub height: i32,
}

impl Surface {
    pub fn new(width: i32, height: i32) -> Result<Self> {
        let (width, height) = (width.max(1), height.max(1));
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut pixels: *mut c_void = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &bitmap_info(width, height), DIB_RGB_COLORS, &mut pixels, None, 0) {
                Ok(bitmap) => bitmap,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e);
                }
            };
            let before = SelectObject(dc, bitmap.into());
            Ok(Self { dc, bitmap, before, pixels: pixels as _, width, height })
        }
    }

    pub fn dc(&self) -> HDC {
        self.dc
    }

    /// A smaller copy of the part `from`. The result has no see-through places.
    pub fn shrink(&mut self, from: RECT, by: f32) -> Option<Image> {
        let (w, h) = (from.right - from.left, from.bottom - from.top);
        let mut small = Self::new((w as f32 * by) as i32, (h as f32 * by) as i32).ok()?;
        unsafe {
            SetStretchBltMode(small.dc, HALFTONE);
            let (sw, sh) = (small.width, small.height);
            StretchBlt(small.dc, 0, 0, sw, sh, Some(self.dc), from.left, from.top, w, h, SRCCOPY).ok().ok()?;
        }
        let mut pixels = small.pixels().to_vec();
        pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
        Image::from_pixels(small.width as usize, small.height as usize, pixels)
    }

    /// A copy of the picture as it is.
    pub fn image(&mut self) -> Option<Image> {
        Image::from_pixels(self.width as usize, self.height as usize, self.pixels().to_vec())
    }

    fn pixels(&mut self) -> &mut [u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.pixels, self.width as usize * self.height as usize * 4)
        }
    }

    pub fn set(&mut self, image: &Image) {
        if (image.width, image.height) == (self.width as usize, self.height as usize) {
            self.pixels().copy_from_slice(&image.pixels);
        }
    }

    /// Takes a picture of a part of the screen.
    pub fn screenshot(x: i32, y: i32, width: i32, height: i32) -> Option<Image> {
        let mut surface = Self::new(width, height).ok()?;
        unsafe {
            let screen = GetDC(None);
            let ok = BitBlt(surface.dc, 0, 0, surface.width, surface.height, Some(screen), x, y, SRCCOPY);
            ReleaseDC(None, screen);
            ok.ok()?;
        }
        surface.image()
    }

    /// Puts the picture on the screen, together with the window's place and size, in one step.
    pub fn show(&self, hwnd: HWND, x: i32, y: i32, opacity: f32) {
        let size = SIZE { cx: self.width, cy: self.height };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        unsafe {
            let _ = UpdateLayeredWindow(
                hwnd,
                None,
                Some(&POINT { x, y }),
                Some(&size),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// 32 bits per pixel, first row on top.
pub fn bitmap_info(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

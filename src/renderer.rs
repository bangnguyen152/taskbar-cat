use crate::seasons::{Holiday, Season, ToyKind};
use crate::sim::{CatMood, CatState, Particle, ParticleKind, Popup, Toy, WeatherKind, WeatherParticle, CANVAS_H, FOOT_Y};
use crate::styles::{get_cat_rig, CatRig, Rgba, STYLES};
use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::PI;
use windows::core::{w, Interface, Result};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1PathGeometry, ID2D1RenderTarget,
    ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_CAP_STYLE_ROUND, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_LINE_JOIN_ROUND,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFactory5, IDWriteFontCollection1,
    IDWriteInMemoryFontFileLoader, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Gdi::{AddFontMemResourceEx, RemoveFontMemResourceEx, HDC};

static FONT_UI_REGULAR: &[u8] = include_bytes!("../assets/fonts/GoogleSans-Regular.ttf");
static FONT_UI_BOLD: &[u8] = include_bytes!("../assets/fonts/GoogleSans-Bold.ttf");
static FONT_MONO_REGULAR: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
static FONT_MONO_BOLD: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf");

pub const UI_FONT_FAMILY: &str = "Google Sans";

pub struct D2DRenderer {
    pub factory: ID2D1Factory,
    pub dwrite: IDWriteFactory,
    pub font_collection: Option<IDWriteFontCollection1>,
    pub ui_font_family: String,
    pub mono_font_family: String,
    pub stroke_round: ID2D1StrokeStyle,
    gdi_font_handles: Vec<HANDLE>,
    fmt_cache: RefCell<HashMap<(u32, bool, u8, bool), IDWriteTextFormat>>,
}

impl Drop for D2DRenderer {
    fn drop(&mut self) {
        unsafe {
            for h in self.gdi_font_handles.drain(..) {
                if !h.0.is_null() {
                    let _ = RemoveFontMemResourceEx(h);
                }
            }
        }
    }
}

impl D2DRenderer {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let mut font_collection = None;
            let mut ui_font_family = "Segoe UI".to_string();
            let mut mono_font_family = "Consolas".to_string();
            let mut gdi_font_handles = Vec::new();
            if let Ok(dw5) = dwrite.cast::<IDWriteFactory5>() {
                if let (Ok(loader), Ok(builder)) = (
                    dw5.CreateInMemoryFontFileLoader(),
                    dw5.CreateFontSetBuilder(),
                ) {
                    let _ = dw5.RegisterFontFileLoader(&loader);
                    let add_font = |loader: &IDWriteInMemoryFontFileLoader, bytes: &[u8]| {
                        if let Ok(file) = loader.CreateInMemoryFontFileReference(
                            &dwrite,
                            bytes.as_ptr() as *const _,
                            bytes.len() as u32,
                            None,
                        ) {
                            let _ = builder.AddFontFile(&file);
                        }
                    };
                    add_font(&loader, FONT_UI_REGULAR);
                    add_font(&loader, FONT_UI_BOLD);
                    add_font(&loader, FONT_MONO_REGULAR);
                    add_font(&loader, FONT_MONO_BOLD);
                    if let Ok(set) = builder.CreateFontSet() {
                        if let Ok(col) = dw5.CreateFontCollectionFromFontSet(&set) {
                            font_collection = Some(col);
                            ui_font_family = UI_FONT_FAMILY.to_string();
                            mono_font_family = "JetBrains Mono".to_string();
                        }
                    }
                }
            }
            // Register Google Sans in GDI too so native Win32 EDIT controls can render it.
            for bytes in [FONT_UI_REGULAR, FONT_UI_BOLD] {
                let num_fonts = 0u32;
                let h = AddFontMemResourceEx(
                    bytes.as_ptr() as *const _,
                    bytes.len() as u32,
                    None,
                    &num_fonts,
                );
                if !h.0.is_null() {
                    gdi_font_handles.push(h);
                }
            }

            let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                ..Default::default()
            };
            let stroke_round = factory.CreateStrokeStyle(&stroke_props, None)?;

            Ok(Self {
                factory,
                dwrite,
                font_collection,
                ui_font_family,
                mono_font_family,
                stroke_round,
                gdi_font_handles,
                fmt_cache: RefCell::new(HashMap::new()),
            })
        }
    }

    pub fn create_dc_target(&self) -> Result<ID2D1DCRenderTarget> {
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        unsafe { self.factory.CreateDCRenderTarget(&props) }
    }

    pub fn text_format(&self, size: f32, bold: bool, align: TextAlign) -> Result<IDWriteTextFormat> {
        self.text_format_ex(size, bold, align, false)
    }

    pub fn text_format_mono(&self, size: f32, bold: bool, align: TextAlign) -> Result<IDWriteTextFormat> {
        self.text_format_ex(size, bold, align, true)
    }

    pub fn text_format_ex(&self, size: f32, bold: bool, align: TextAlign, mono: bool) -> Result<IDWriteTextFormat> {
        let key = ((size * 10.0).round() as u32, bold, align as u8, mono);
        if let Some(cached) = self.fmt_cache.borrow().get(&key) {
            return Ok(cached.clone());
        }
        let locale_w = w!("vi-VN");
        let weight = if bold {
            DWRITE_FONT_WEIGHT_BOLD
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        };
        unsafe {
            let target_family = if mono {
                &self.mono_font_family
            } else {
                &self.ui_font_family
            };
            let family_w: Vec<u16> = target_family.encode_utf16().chain(Some(0)).collect();
            let fmt = if let Some(ref col) = self.font_collection {
                match self.dwrite.CreateTextFormat(
                    windows::core::PCWSTR(family_w.as_ptr()),
                    col,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    locale_w,
                ) {
                    Ok(f) => f,
                    Err(_) => self.dwrite.CreateTextFormat(
                        w!("Segoe UI"),
                        None,
                        weight,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        size,
                        locale_w,
                    )?,
                }
            } else {
                self.dwrite.CreateTextFormat(
                    windows::core::PCWSTR(family_w.as_ptr()),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    locale_w,
                )?
            };
            let talign = match align {
                TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            };
            let _ = fmt.SetTextAlignment(talign);
            let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            self.fmt_cache.borrow_mut().insert(key, fmt.clone());
            Ok(fmt)
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[inline]
pub fn cf(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a }
}

#[inline]
pub fn hex_cf(v: u32, a: f32) -> D2D1_COLOR_F {
    cf(Rgba::hex(v, a))
}

#[inline]
pub fn pt(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}

#[inline]
pub fn rf(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }
}

#[inline]
pub fn rrf(x: f32, y: f32, w: f32, h: f32, r: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT { rect: rf(x, y, w, h), radiusX: r, radiusY: r }
}

#[inline]
pub fn el(cx: f32, cy: f32, rx: f32, ry: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE { point: pt(cx, cy), radiusX: rx, radiusY: ry }
}

pub fn make_brush(rt: &ID2D1RenderTarget, col: D2D1_COLOR_F) -> Result<ID2D1SolidColorBrush> {
    unsafe { rt.CreateSolidColorBrush(&col, None) }
}

pub fn mat_mul(a: windows::Foundation::Numerics::Matrix3x2, b: windows::Foundation::Numerics::Matrix3x2) -> windows::Foundation::Numerics::Matrix3x2 {
    windows::Foundation::Numerics::Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}

pub fn mat_translate(tx: f32, ty: f32) -> windows::Foundation::Numerics::Matrix3x2 {
    windows::Foundation::Numerics::Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: tx, M32: ty }
}

pub fn mat_scale(sx: f32, sy: f32) -> windows::Foundation::Numerics::Matrix3x2 {
    windows::Foundation::Numerics::Matrix3x2 { M11: sx, M12: 0.0, M21: 0.0, M22: sy, M31: 0.0, M32: 0.0 }
}

pub fn mat_rotate(rad: f32) -> windows::Foundation::Numerics::Matrix3x2 {
    let (s, c) = rad.sin_cos();
    windows::Foundation::Numerics::Matrix3x2 { M11: c, M12: s, M21: -s, M22: c, M31: 0.0, M32: 0.0 }
}

pub fn fill_poly(factory: &ID2D1Factory, rt: &ID2D1RenderTarget, brush: &ID2D1SolidColorBrush, pts: &[(f32, f32)], stroke: Option<(&ID2D1SolidColorBrush, f32)>) {
    if pts.len() < 3 {
        return;
    }
    unsafe {
        if let Ok(geom) = factory.CreatePathGeometry() {
            if let Ok(sink) = geom.Open() {
                sink.BeginFigure(pt(pts[0].0, pts[0].1), D2D1_FIGURE_BEGIN_FILLED);
                for &(x, y) in &pts[1..] {
                    sink.AddLine(pt(x, y));
                }
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                if sink.Close().is_ok() {
                    rt.FillGeometry(&geom, brush, None);
                    if let Some((sb, sw)) = stroke {
                        rt.DrawGeometry(&geom, sb, sw, None);
                    }
                }
            }
        }
    }
}

fn draw_quad_curve(factory: &ID2D1Factory, rt: &ID2D1RenderTarget, brush: &ID2D1SolidColorBrush, stroke_style: &ID2D1StrokeStyle, p0: (f32, f32), c: (f32, f32), p2: (f32, f32), width: f32) {
    let c1 = (p0.0 + (2.0 / 3.0) * (c.0 - p0.0), p0.1 + (2.0 / 3.0) * (c.1 - p0.1));
    let c2 = (p2.0 + (2.0 / 3.0) * (c.0 - p2.0), p2.1 + (2.0 / 3.0) * (c.1 - p2.1));
    draw_cubic_curve(factory, rt, brush, stroke_style, p0, c1, c2, p2, width);
}

pub fn draw_cubic_curve(factory: &ID2D1Factory, rt: &ID2D1RenderTarget, brush: &ID2D1SolidColorBrush, stroke_style: &ID2D1StrokeStyle, p0: (f32, f32), c1: (f32, f32), c2: (f32, f32), p3: (f32, f32), width: f32) {
    unsafe {
        if let Ok(geom) = factory.CreatePathGeometry() {
            if let Ok(sink) = geom.Open() {
                sink.BeginFigure(pt(p0.0, p0.1), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: pt(c1.0, c1.1),
                    point2: pt(c2.0, c2.1),
                    point3: pt(p3.0, p3.1),
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                if sink.Close().is_ok() {
                    rt.DrawGeometry(&geom, brush, width, stroke_style);
                }
            }
        }
    }
}

pub struct GroundGeometryCache {
    pub key: (i32, Season, Option<Holiday>),
    pub wave_geom: Option<ID2D1PathGeometry>,
    pub detail_geom: Option<ID2D1PathGeometry>,
}

fn build_wave_geom(factory: &ID2D1Factory, w: f32, gy: f32, wave_amp: f32, step: f32) -> Option<ID2D1PathGeometry> {
    unsafe {
        let geom = factory.CreatePathGeometry().ok()?;
        let sink = geom.Open().ok()?;
        sink.BeginFigure(pt(0.0, CANVAS_H), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLine(pt(0.0, gy));
        let mut x = 0.0;
        while x <= w + step {
            let y = gy - wave_amp + (x * 0.06).sin() * 1.3;
            sink.AddLine(pt(x, y));
            x += step;
        }
        sink.AddLine(pt(w, CANVAS_H));
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        if sink.Close().is_ok() {
            Some(geom)
        } else {
            None
        }
    }
}

fn build_xmas_pines_geom(factory: &ID2D1Factory, w: f32) -> Option<ID2D1PathGeometry> {
    unsafe {
        let geom = factory.CreatePathGeometry().ok()?;
        let sink = geom.Open().ok()?;
        let mut x = 22.0;
        while x < w {
            sink.BeginFigure(pt(x - 4.0, 73.0), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(pt(x, 65.5));
            sink.AddLine(pt(x + 4.0, 73.0));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            x += 78.0;
        }
        if sink.Close().is_ok() {
            Some(geom)
        } else {
            None
        }
    }
}

fn build_vn_stars_geom(factory: &ID2D1Factory, w: f32) -> Option<ID2D1PathGeometry> {
    unsafe {
        let geom = factory.CreatePathGeometry().ok()?;
        let sink = geom.Open().ok()?;
        let mut x = 26.0;
        while x < w {
            let cy = 72.8;
            let r_out = 2.6;
            let r_in = 1.1;
            for i in 0..10 {
                let ang = -PI / 2.0 + (i as f32) * PI / 5.0;
                let rad = if i % 2 == 0 { r_out } else { r_in };
                let p = pt(x + ang.cos() * rad, cy + ang.sin() * rad);
                if i == 0 {
                    sink.BeginFigure(p, D2D1_FIGURE_BEGIN_FILLED);
                } else {
                    sink.AddLine(p);
                }
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            x += 58.0;
        }
        if sink.Close().is_ok() {
            Some(geom)
        } else {
            None
        }
    }
}

pub fn draw_season_weather(
    rt: &ID2D1RenderTarget,
    d: &D2DRenderer,
    _w: f32,
    _season: Season,
    holiday: Option<Holiday>,
    weather: &[WeatherParticle],
    dark: bool,
) {
    if weather.is_empty() {
        return;
    }
    unsafe {
        let Ok(b) = make_brush(rt, hex_cf(0xffffff, 1.0)) else { return };
        let sb = if !dark { make_brush(rt, hex_cf(0x94a3b8, 0.35)).ok() } else { None };
        let mut prev = windows::Foundation::Numerics::Matrix3x2::default();
        rt.GetTransform(&mut prev);
        for p in weather {
            b.SetColor(&hex_cf(p.color, p.alpha));
            match p.kind {
                WeatherKind::Snow | WeatherKind::Mote => {
                    rt.FillEllipse(&el(p.x, p.y, p.r, p.r), &b);
                    if p.kind == WeatherKind::Snow && !dark {
                        if let Some(ref sbrush) = sb {
                            sbrush.SetColor(&hex_cf(0x94a3b8, 0.35 * p.alpha));
                            rt.DrawEllipse(&el(p.x, p.y, p.r, p.r), sbrush, 0.6, None);
                        }
                    }
                }
                WeatherKind::Heart => {
                    rt.FillEllipse(&el(p.x - 1.3, p.y - 1.0, 1.6, 1.6), &b);
                    rt.FillEllipse(&el(p.x + 1.3, p.y - 1.0, 1.6, 1.6), &b);
                    fill_poly(&d.factory, rt, &b, &[(p.x - 2.8, p.y - 0.5), (p.x + 2.8, p.y - 0.5), (p.x, p.y + 3.0)], None);
                }
                WeatherKind::Petal | WeatherKind::Leaf => {
                    let m = mat_mul(mat_rotate(p.rot), mat_translate(p.x, p.y));
                    rt.SetTransform(&mat_mul(m, prev));
                    rt.FillEllipse(&el(0.0, 0.0, p.r * 1.45, p.r * 0.72), &b);
                    rt.SetTransform(&prev);
                }
            }
        }
        let _ = holiday;
    }
}

pub fn draw_season_ground(
    rt: &ID2D1RenderTarget,
    factory: &ID2D1Factory,
    cache: &mut Option<GroundGeometryCache>,
    w: f32,
    season: Season,
    holiday: Option<Holiday>,
    t: f32,
    dark: bool,
) {
    let gy = 69.0f32;
    let key = (w.round() as i32, season, holiday);
    if cache.as_ref().map(|c| c.key) != Some(key) {
        let wave_geom = match holiday {
            Some(Holiday::Xmas) => build_wave_geom(factory, w, gy, 1.8, 18.0),
            Some(Holiday::Valentine) => build_wave_geom(factory, w, gy, 1.5, 20.0),
            Some(Holiday::Halloween) => build_wave_geom(factory, w, gy, 1.6, 17.0),
            Some(Holiday::Tet) | Some(Holiday::MidAutumn) | Some(Holiday::VnHoliday) => None,
            None => match season {
                Season::Spring => build_wave_geom(factory, w, gy, 1.9, 18.0),
                Season::Summer => build_wave_geom(factory, w, gy, 1.2, 21.0),
                Season::Autumn => build_wave_geom(factory, w, gy, 1.4, 19.0),
                Season::Winter => build_wave_geom(factory, w, gy, 2.1, 17.0),
            },
        };
        let detail_geom = match holiday {
            Some(Holiday::Xmas) => build_xmas_pines_geom(factory, w),
            Some(Holiday::VnHoliday) => build_vn_stars_geom(factory, w),
            _ => None,
        };
        *cache = Some(GroundGeometryCache { key, wave_geom, detail_geom });
    }

    let Some(c) = cache.as_ref() else { return };

    unsafe {
        let fill_cached_wave = |base: u32, ba: f32, outline: Option<(u32, f32)>| {
            let Some(ref geom) = c.wave_geom else { return };
            if let Ok(b) = make_brush(rt, hex_cf(base, ba)) {
                rt.FillGeometry(geom, &b, None);
            }
            if let Some((oc, oa)) = outline {
                if let Ok(sb) = make_brush(rt, hex_cf(oc, oa)) {
                    rt.DrawGeometry(geom, &sb, 0.8, None);
                }
            }
        };

        match holiday {
            Some(Holiday::Xmas) => {
                fill_cached_wave(if dark { 0xe2e8f0 } else { 0xf8fafc }, if dark { 0.62 } else { 0.94 }, Some((if dark { 0xffffff } else { 0x94a3b8 }, 0.35)));
                if let (Ok(pine), Ok(red)) = (make_brush(rt, hex_cf(0x16a34a, 0.95)), make_brush(rt, hex_cf(0xdc2626, 0.95))) {
                    if let Some(ref pg) = c.detail_geom {
                        rt.FillGeometry(pg, &pine, None);
                    }
                    let mut x = 22.0;
                    while x < w {
                        rt.FillEllipse(&el(x + 6.5, 72.5, 1.3, 1.3), &red);
                        x += 78.0;
                    }
                }
            }
            Some(Holiday::Tet) => {
                if let (Ok(bg), Ok(gold), Ok(pink)) = (make_brush(rt, hex_cf(0xdc2626, if dark { 0.78 } else { 0.86 })), make_brush(rt, hex_cf(0xfacc15, 0.98)), make_brush(rt, hex_cf(0xfda4af, 0.95))) {
                    rt.FillRectangle(&rf(0.0, gy + 1.0, w, CANVAS_H - gy - 1.0), &bg);
                    rt.FillRectangle(&rf(0.0, gy, w, 1.6), &gold);
                    let mut x = 18.0;
                    let mut idx = 0;
                    while x < w {
                        rt.FillEllipse(&el(x, 73.0, 1.8, 1.8), if idx % 2 == 0 { &gold } else { &pink });
                        idx += 1;
                        x += 48.0;
                    }
                }
            }
            Some(Holiday::Valentine) => {
                fill_cached_wave(if dark { 0xdb2777 } else { 0xfbcfe8 }, if dark { 0.48 } else { 0.92 }, Some((0xec4899, 0.45)));
                if let Ok(hb) = make_brush(rt, hex_cf(0xec4899, 0.9)) {
                    let mut x = 20.0;
                    while x < w {
                        rt.FillEllipse(&el(x - 1.1, 72.4, 1.3, 1.3), &hb);
                        rt.FillEllipse(&el(x + 1.1, 72.4, 1.3, 1.3), &hb);
                        x += 56.0;
                    }
                }
            }
            Some(Holiday::MidAutumn) => {
                if let (Ok(bg), Ok(amber), Ok(dot)) = (make_brush(rt, hex_cf(if dark { 0x451a03 } else { 0x92400e }, 0.78)), make_brush(rt, hex_cf(0xf59e0b, 0.95)), make_brush(rt, hex_cf(0xfde68a, 0.55 + 0.3 * (t * 2.2).sin()))) {
                    rt.FillRectangle(&rf(0.0, gy, w, CANVAS_H - gy), &bg);
                    rt.FillRectangle(&rf(0.0, gy, w, 1.3), &amber);
                    let mut x = 24.0;
                    while x < w {
                        rt.FillEllipse(&el(x, 72.8, 2.2, 2.2), &dot);
                        x += 52.0;
                    }
                }
            }
            Some(Holiday::Halloween) => {
                fill_cached_wave(0x581c87, if dark { 0.85 } else { 0.75 }, Some((0xa855f7, 0.35)));
                if let (Ok(org), Ok(grn)) = (make_brush(rt, hex_cf(0xf97316, 0.95)), make_brush(rt, hex_cf(0x15803d, 0.95))) {
                    let mut x = 28.0;
                    while x < w {
                        rt.FillEllipse(&el(x, 72.2, 3.2, 2.4), &org);
                        rt.FillRectangle(&rf(x - 0.6, 68.8, 1.2, 1.5), &grn);
                        x += 68.0;
                    }
                }
            }
            Some(Holiday::VnHoliday) => {
                if let (Ok(bg), Ok(gold)) = (make_brush(rt, hex_cf(0xdc2626, 0.84)), make_brush(rt, hex_cf(0xfacc15, 0.98))) {
                    rt.FillRectangle(&rf(0.0, gy + 0.8, w, CANVAS_H - gy - 0.8), &bg);
                    rt.FillRectangle(&rf(0.0, gy, w, 1.5), &gold);
                    if let Some(ref sg) = c.detail_geom {
                        rt.FillGeometry(sg, &gold, None);
                    }
                }
            }
            None => match season {
                Season::Spring => {
                    fill_cached_wave(if dark { 0x16a34a } else { 0x86efac }, if dark { 0.65 } else { 0.92 }, None);
                    if let (Ok(pink), Ok(yel)) = (make_brush(rt, hex_cf(0xf9a8d4, 0.95)), make_brush(rt, hex_cf(0xfde047, 0.95))) {
                        let mut x = 16.0;
                        let mut idx = 0;
                        while x < w {
                            rt.FillEllipse(&el(x, 71.8 + x.sin() * 1.1, 1.5, 1.5), if idx % 2 == 0 { &pink } else { &yel });
                            idx += 1;
                            x += 42.0;
                        }
                    }
                }
                Season::Summer => {
                    fill_cached_wave(if dark { 0xd97706 } else { 0xfde68a }, if dark { 0.58 } else { 0.95 }, Some((0xffffff, if dark { 0.3 } else { 0.55 })));
                    if let Ok(peb) = make_brush(rt, hex_cf(0xb45309, 0.55)) {
                        let mut x = 20.0;
                        while x < w {
                            rt.FillEllipse(&el(x, 73.0, 2.0, 1.1), &peb);
                            x += 54.0;
                        }
                    }
                }
                Season::Autumn => {
                    fill_cached_wave(if dark { 0xb45309 } else { 0xd97706 }, if dark { 0.65 } else { 0.78 }, None);
                    let cols = [0xf59e0b, 0xea580c, 0xdc2626, 0xfacc15];
                    if let Ok(lb) = make_brush(rt, hex_cf(cols[0], 0.92)) {
                        let mut x = 14.0;
                        let mut idx = 0;
                        while x < w {
                            lb.SetColor(&hex_cf(cols[idx % cols.len()], 0.92));
                            rt.FillEllipse(&el(x, 71.8 + x.cos() * 1.1, 2.4, 1.2), &lb);
                            idx += 1;
                            x += 34.0;
                        }
                    }
                }
                Season::Winter => {
                    fill_cached_wave(if dark { 0xdbeafe } else { 0xf8fafc }, if dark { 0.54 } else { 0.94 }, Some((if dark { 0xffffff } else { 0x94a3b8 }, 0.42)));
                }
            },
        }
    }
}

fn draw_star(factory: &ID2D1Factory, rt: &ID2D1RenderTarget, cx: f32, cy: f32, r_out: f32, r_in: f32, fill: &ID2D1SolidColorBrush, stroke: Option<(&ID2D1SolidColorBrush, f32)>) {
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let ang = -PI / 2.0 + (i as f32) * PI / 5.0;
        let rad = if i % 2 == 0 { r_out } else { r_in };
        pts.push((cx + ang.cos() * rad, cy + ang.sin() * rad));
    }
    fill_poly(factory, rt, fill, &pts, stroke);
}

pub fn draw_style_cat(
    rt: &ID2D1RenderTarget,
    d: &D2DRenderer,
    style_idx: usize,
    pal_idx: usize,
    x: f32,
    foot_y: f32,
    scale: f32,
    dir: f32,
    t: f32,
    mood: CatMood,
    jump_y: f32,
    look_x: f32,
    dark: bool,
    hide_default_hat: bool,
) {
    let st = &STYLES[style_idx % STYLES.len()];
    let p = st.pals[pal_idx % st.pals.len()];
    let id = st.id;
    let tw = (t * if mood == CatMood::Run { 12.0 } else { 4.0 }).sin() * 4.5;
    let stride = if matches!(mood, CatMood::Sit | CatMood::Happy | CatMood::Sleep | CatMood::Greet) {
        0.0
    } else {
        (t * if mood == CatMood::Run { 17.0 } else { 9.0 }).sin() * 3.5
    };
    let closed_eyes = matches!(mood, CatMood::Happy | CatMood::Greet | CatMood::Sleep);

    unsafe {
        let mut prev = windows::Foundation::Numerics::Matrix3x2::default();
        rt.GetTransform(&mut prev);
        let mut m = mat_mul(mat_scale(dir * scale, scale), mat_translate(x, foot_y - jump_y));
        if id == "pixel" && mood == CatMood::Run && (t * 16.0).sin() > 0.0 {
            m = mat_mul(mat_translate(0.0, -2.0), m);
        } else if id == "chibi" {
            let b = (t * 7.0).sin() * 0.04;
            m = mat_mul(mat_scale(1.0 + b, 1.0 - b), m);
        }
        rt.SetTransform(&mat_mul(m, prev));

        let pose = crate::breeds::Pose { t, tail: tw, stride, closed_eyes, look_x };
        if crate::breeds::draw_breed(rt, d, id, &p, &pose) {
            rt.SetTransform(&prev);
            return;
        }
        let Ok(ba) = make_brush(rt, cf(p.a)) else { rt.SetTransform(&prev); return };
        let Ok(bb) = make_brush(rt, cf(p.b)) else { rt.SetTransform(&prev); return };
        let Ok(bc) = make_brush(rt, cf(p.c)) else { rt.SetTransform(&prev); return };
        let Ok(bo) = make_brush(rt, cf(p.o)) else { rt.SetTransform(&prev); return };
        let Ok(bw) = make_brush(rt, hex_cf(0xffffff, 1.0)) else { rt.SetTransform(&prev); return };
        let Ok(bd) = make_brush(rt, hex_cf(0x111827, 1.0)) else { rt.SetTransform(&prev); return };

        match id {
            "pixel" => {
                rt.FillRectangle(&rf(-14.0, -14.0 + tw * 0.4, 6.0, 4.0), &bo);
                rt.FillRectangle(&rf(-13.0, -13.0 + tw * 0.4, 4.0, 2.0), &ba);
                rt.FillRectangle(&rf(-17.0, -20.0 + tw * 0.4, 4.0, 8.0), &bo);
                rt.FillRectangle(&rf(-16.0, -19.0 + tw * 0.4, 2.0, 6.0), &bb);
                rt.FillRectangle(&rf(-11.0, -16.0, 21.0, 12.0), &bo);
                rt.FillRectangle(&rf(-9.0, -14.0, 17.0, 8.0), &ba);
                rt.FillRectangle(&rf(-5.0, -10.0, 9.0, 4.0), &bc);
                rt.FillRectangle(&rf(-7.0, -14.0, 3.0, 4.0), &bb);
                rt.FillRectangle(&rf(-7.0 + stride * 0.8, -4.0, 5.0, 4.0), &bo);
                rt.FillRectangle(&rf(-6.0 + stride * 0.8, -4.0, 3.0, 3.0), &bb);
                rt.FillRectangle(&rf(5.0 - stride * 0.8, -4.0, 5.0, 4.0), &bo);
                rt.FillRectangle(&rf(6.0 - stride * 0.8, -4.0, 3.0, 3.0), &bc);
                rt.FillRectangle(&rf(2.0, -22.0, 15.0, 12.0), &bo);
                rt.FillRectangle(&rf(3.0, -21.0, 13.0, 10.0), &ba);
                rt.FillRectangle(&rf(2.0, -27.0, 5.0, 5.0), &bo);
                rt.FillRectangle(&rf(3.0, -26.0, 3.0, 4.0), &ba);
                rt.FillRectangle(&rf(12.0, -27.0, 5.0, 5.0), &bo);
                rt.FillRectangle(&rf(13.0, -26.0, 3.0, 4.0), &ba);
                if closed_eyes {
                    rt.FillRectangle(&rf(6.0, -18.0, 3.0, 1.0), &bo);
                    rt.FillRectangle(&rf(11.0, -18.0, 3.0, 1.0), &bo);
                } else {
                    rt.FillRectangle(&rf(6.0 + look_x, -18.0, 2.0, 3.0), &bd);
                    rt.FillRectangle(&rf(11.0 + look_x, -18.0, 2.0, 3.0), &bd);
                    rt.FillRectangle(&rf(6.0 + look_x, -18.0, 1.0, 1.0), &bw);
                    rt.FillRectangle(&rf(11.0 + look_x, -18.0, 1.0, 1.0), &bw);
                }
            }
            "origami" => {
                fill_poly(&d.factory, rt, &bb, &[(-10.0, -8.0), (-22.0, -22.0 + tw), (-14.0, -26.0 + tw)], None);
                fill_poly(&d.factory, rt, &ba, &[(-12.0, -2.0), (-8.0, -18.0), (8.0, -16.0), (10.0, -2.0)], None);
                fill_poly(&d.factory, rt, &bb, &[(-12.0, -2.0), (8.0, -16.0), (10.0, -2.0)], None);
                fill_poly(&d.factory, rt, &bc, &[(2.0, -16.0), (10.0, -2.0), (13.0, -14.0)], None);
                fill_poly(&d.factory, rt, &ba, &[(2.0, -16.0), (4.0, -30.0), (10.0, -24.0), (16.0, -30.0), (18.0, -18.0), (10.0, -12.0)], None);
                rt.FillEllipse(&el(8.0 + look_x, -20.0, 1.4, 1.4), &bd);
                rt.FillEllipse(&el(14.0 + look_x, -20.0, 1.4, 1.4), &bd);
            }
            "crt" => {
                let col = if dark { &ba } else { &bb };
                rt.DrawRectangle(&rf(-11.0, -16.0, 20.0, 10.0), col, 2.0, None);
                rt.FillRectangle(&rf(4.0, -24.0, 14.0, 10.0), col);
                rt.DrawLine(pt(4.0, -24.0), pt(6.0, -29.0), col, 2.0, &d.stroke_round);
                rt.DrawLine(pt(6.0, -29.0), pt(9.0, -24.0), col, 2.0, &d.stroke_round);
                rt.DrawLine(pt(13.0, -24.0), pt(15.0, -29.0), col, 2.0, &d.stroke_round);
                rt.DrawLine(pt(15.0, -29.0), pt(18.0, -24.0), col, 2.0, &d.stroke_round);
                rt.FillRectangle(&rf(-9.0 + stride, -6.0, 3.0, 5.0), col);
                rt.FillRectangle(&rf(4.0 - stride, -6.0, 3.0, 5.0), col);
                rt.DrawLine(pt(-11.0, -12.0), pt(-19.0, -20.0 + tw * 0.6), col, 2.0, &d.stroke_round);
                let eye = if dark { &bc } else { &bw };
                rt.FillRectangle(&rf(7.0 + look_x, -21.0, 2.0, 3.0), eye);
                rt.FillRectangle(&rf(13.0 + look_x, -21.0, 2.0, 3.0), eye);
            }
            "cad" => {
                let col = if dark { &ba } else { &bb };
                draw_cubic_curve(&d.factory, rt, col, &d.stroke_round, (-11.0, -10.0), (-22.0, -16.0), (-22.0, -26.0 + tw), (-14.0, -27.0 + tw), 1.6);
                rt.DrawRectangle(&rf(-11.0, -17.0, 21.0, 11.0), col, 1.6, None);
                rt.DrawEllipse(&el(9.0, -20.0, 8.0, 8.0), col, 1.6, None);
                rt.DrawLine(pt(3.0, -25.0), pt(5.0, -31.0), col, 1.6, &d.stroke_round);
                rt.DrawLine(pt(5.0, -31.0), pt(9.0, -26.0), col, 1.6, &d.stroke_round);
                rt.DrawLine(pt(10.0, -26.0), pt(14.0, -31.0), col, 1.6, &d.stroke_round);
                rt.DrawLine(pt(14.0, -31.0), pt(16.0, -24.0), col, 1.6, &d.stroke_round);
                rt.DrawLine(pt(-7.0 + stride, -6.0), pt(-7.0 + stride, -1.0), col, 1.6, &d.stroke_round);
                rt.DrawLine(pt(6.0 - stride, -6.0), pt(6.0 - stride, -1.0), col, 1.6, &d.stroke_round);
                rt.FillEllipse(&el(7.0 + look_x, -20.0, 1.4, 1.4), col);
                rt.FillEllipse(&el(12.0 + look_x, -20.0, 1.4, 1.4), col);
            }
            "chibi" => {
                draw_quad_curve(&d.factory, rt, &bb, &d.stroke_round, (-10.0, -10.0), (-20.0, -14.0 + tw), (-16.0, -22.0 + tw), 5.8);
                draw_quad_curve(&d.factory, rt, &ba, &d.stroke_round, (-10.0, -10.0), (-20.0, -14.0 + tw), (-16.0, -22.0 + tw), 3.0);
                fill_poly(&d.factory, rt, &ba, &[(-9.0, -20.0), (-10.0, -30.0), (-1.0, -24.0)], Some((&bb, 1.9)));
                fill_poly(&d.factory, rt, &ba, &[(1.0, -24.0), (10.0, -30.0), (10.0, -20.0)], Some((&bb, 1.9)));
                rt.FillEllipse(&el(0.0, -13.0, 14.0, 12.5), &ba);
                rt.DrawEllipse(&el(0.0, -13.0, 14.0, 12.5), &bb, 1.9, None);
                rt.FillEllipse(&el(-4.0, -12.0, 3.0, 1.7), &bc);
                rt.FillEllipse(&el(9.5, -12.0, 3.0, 1.7), &bc);
                rt.FillEllipse(&el(-1.0 + look_x, -15.5, 2.4, 2.4), &bb);
                rt.FillEllipse(&el(8.0 + look_x, -15.5, 2.4, 2.4), &bb);
                rt.FillEllipse(&el(-0.2 + look_x, -16.5, 0.9, 0.9), &bw);
                rt.FillEllipse(&el(8.8 + look_x, -16.5, 0.9, 0.9), &bw);
            }
            "clay" => {
                draw_quad_curve(&d.factory, rt, &bb, &d.stroke_round, (-10.0, -10.0), (-20.0, -15.0 + tw), (-16.0, -23.0 + tw), 5.0);
                rt.FillEllipse(&el(-1.0, -12.0, 13.5, 11.0), &bb);
                rt.FillEllipse(&el(-2.5, -14.0, 10.5, 8.5), &ba);
                rt.FillEllipse(&el(8.0, -21.0, 9.2, 9.2), &bb);
                rt.FillEllipse(&el(6.8, -22.2, 7.6, 7.6), &ba);
                rt.FillEllipse(&el(2.5, -28.0, 4.0, 4.0), &ba);
                rt.FillEllipse(&el(13.5, -28.0, 4.0, 4.0), &ba);
                if let Ok(hi) = make_brush(rt, hex_cf(0xffffff, 0.65)) {
                    rt.FillEllipse(&el(5.0, -25.0, 3.0, 1.5), &hi);
                }
                rt.FillEllipse(&el(5.5 + look_x, -21.0, 2.0, 2.0), &bo);
                rt.FillEllipse(&el(11.5 + look_x, -21.0, 2.0, 2.0), &bo);
            }
            "ink" => {
                let fill = if dark { &bb } else { &ba };
                draw_cubic_curve(&d.factory, rt, fill, &d.stroke_round, (-10.0, -10.0), (-22.0, -16.0), (-23.0, -29.0 + tw), (-14.0, -30.0 + tw), 2.6);
                fill_poly(
                    &d.factory,
                    rt,
                    fill,
                    &[
                        (-11.0, -5.0), (-10.0, -15.0), (-2.0, -18.0), (6.0, -18.0),
                        (9.0, -24.0), (9.0, -30.0), (13.0, -24.0), (16.0, -30.0),
                        (17.0, -22.0), (16.0, -14.0), (12.0, -11.0), (12.0, -5.0),
                    ],
                    None,
                );
                rt.DrawLine(pt(6.0, -14.0), pt(14.0, -13.0), &bc, 2.0, &d.stroke_round);
                if let Ok(eb) = make_brush(rt, hex_cf(if dark { 0x171614 } else { 0xfaf7f0 }, 1.0)) {
                    rt.FillEllipse(&el(12.5 + look_x, -21.0, 1.5, 1.5), &eb);
                }
            }
            _ => {
                // fluent, glow, water, nordic, plush, story, crystal, comic
                let stroke_col = match id {
                    "glow" => &bb,
                    "comic" => &bd,
                    "crystal" => &bc,
                    "plush" => &bb,
                    _ => &ba,
                };
                let tw_w = match id { "comic" => 2.6, "glow" | "plush" => 2.0, _ => 4.2 };
                draw_cubic_curve(&d.factory, rt, stroke_col, &d.stroke_round, (-10.0, -10.0), (-21.0, -14.0), (-22.0, -25.0 + tw), (-14.0, -26.0 + tw), tw_w);
                if id == "comic" {
                    fill_poly(&d.factory, rt, &bb, &[(2.0, -16.0), (-15.0, -12.0), (-13.0, -5.0), (4.0, -9.0)], Some((&bd, 2.0)));
                }
                if id == "water" {
                    rt.FillEllipse(&el(-2.0, -13.0, 15.0, 11.0), &bb);
                }
                rt.FillRoundedRectangle(&rrf(-12.0, -17.0, 22.0, 11.5, 5.5), &ba);
                if matches!(id, "glow" | "comic" | "crystal" | "plush") {
                    rt.DrawRoundedRectangle(&rrf(-12.0, -17.0, 22.0, 11.5, 5.5), stroke_col, if id == "comic" { 2.4 } else { 1.5 }, None);
                }
                rt.FillEllipse(&el(9.0, -20.0, 8.2, 8.2), &ba);
                if matches!(id, "glow" | "comic" | "crystal" | "plush") {
                    rt.DrawEllipse(&el(9.0, -20.0, 8.2, 8.2), stroke_col, if id == "comic" { 2.4 } else { 1.5 }, None);
                }
                if id == "story" && !hide_default_hat {
                    fill_poly(&d.factory, rt, &bb, &[(-1.0, -24.0), (18.0, -24.0), (16.0, -22.0), (1.0, -22.0)], None);
                    fill_poly(&d.factory, rt, &bb, &[(2.0, -24.0), (8.0, -36.0), (14.0, -24.0)], None);
                } else {
                    fill_poly(&d.factory, rt, &ba, &[(3.0, -24.0), (5.0, -31.0), (9.5, -26.0)], None);
                    fill_poly(&d.factory, rt, &ba, &[(10.0, -26.0), (14.0, -31.0), (16.0, -23.0)], None);
                }
                let leg_b = if matches!(id, "fluent" | "nordic") { &bb } else { &ba };
                rt.FillRoundedRectangle(&rrf(-7.0 + stride, -6.0, 4.2, 6.0, 2.0), leg_b);
                rt.FillRoundedRectangle(&rrf(5.0 - stride, -6.0, 4.2, 6.0, 2.0), leg_b);
                if matches!(id, "fluent" | "nordic") {
                    rt.DrawLine(pt(3.0, -14.0), pt(14.0, -14.0), &bc, 2.6, &d.stroke_round);
                }
                if id == "fluent" {
                    if let Ok(bell) = make_brush(rt, hex_cf(0xfbbf24, 1.0)) {
                        rt.FillEllipse(&el(11.0 + (t * 7.0).sin() * 1.2, -11.5, 2.0, 2.0), &bell);
                    }
                }
                if id == "glow" {
                    rt.DrawLine(pt(4.0, -14.0), pt(13.0, -14.0), &bb, 2.0, &d.stroke_round);
                }
                let eye_b = if matches!(id, "glow" | "story" | "crystal" | "water") { &bc } else { &bd };
                if closed_eyes {
                    rt.DrawLine(pt(5.2, -20.0), pt(8.8, -20.0), eye_b, 1.6, &d.stroke_round);
                    rt.DrawLine(pt(10.8, -20.0), pt(14.2, -20.0), eye_b, 1.6, &d.stroke_round);
                } else {
                    rt.FillEllipse(&el(7.0 + look_x, -20.0, 1.6, 1.6), eye_b);
                    rt.FillEllipse(&el(12.5 + look_x, -20.0, 1.6, 1.6), eye_b);
                }
            }
        }
        rt.SetTransform(&prev);
    }
}

fn draw_charm(rt: &ID2D1RenderTarget, d: &D2DRenderer, charm: u8, rig: &CatRig, base: &windows::Foundation::Numerics::Matrix3x2) {
    let sc = rig.hw / 14.0;
    let at = |x: f32, y: f32| mat_mul(mat_mul(mat_scale(sc, sc), mat_translate(x, y)), *base);
    unsafe {
        let (Ok(main), Ok(edge), Ok(gem)) = (
            make_brush(rt, hex_cf(match charm { 1 => 0xe0443e, 2 => 0xf4a3b8, _ => 0xf2c037 }, 1.0)),
            make_brush(rt, hex_cf(match charm { 1 => 0x8e1f1c, 2 => 0x4f8a4b, _ => 0x8a6312 }, 1.0)),
            make_brush(rt, hex_cf(match charm { 1 => 0xf7f3ea, 2 => 0xf7d154, _ => 0xd8322a }, 1.0)),
        ) else { return };
        match charm {
            1 => {
                rt.SetTransform(&at(rig.nx + 1.0, rig.ny));
                fill_poly(&d.factory, rt, &main, &[(0.0, 0.0), (-5.4, -3.2), (-5.4, 3.2)], Some((&edge, 0.8)));
                fill_poly(&d.factory, rt, &main, &[(0.0, 0.0), (5.4, -3.2), (5.4, 3.2)], Some((&edge, 0.8)));
                rt.FillEllipse(&el(0.0, 0.0, 1.7, 1.7), &gem);
            }
            2 => {
                rt.SetTransform(&at(rig.hx, rig.hy + 1.4));
                rt.DrawLine(pt(-7.0, 0.8), pt(7.0, 0.8), &edge, 2.0, &d.stroke_round);
                for i in 0..5 {
                    let x = -6.4 + i as f32 * 3.2;
                    let y = (x / 6.4).powi(2) * 1.4 - 0.9;
                    rt.FillEllipse(&el(x, y, 2.0, 2.0), if i % 2 == 0 { &main } else { &gem });
                    rt.FillEllipse(&el(x, y, 0.7, 0.7), if i % 2 == 0 { &gem } else { &main });
                }
            }
            _ => {
                rt.SetTransform(&at(rig.hx, rig.hy + 1.2));
                fill_poly(
                    &d.factory,
                    rt,
                    &main,
                    &[(-5.6, 1.0), (-6.6, -6.4), (-2.8, -2.8), (0.0, -7.8), (2.8, -2.8), (6.6, -6.4), (5.6, 1.0)],
                    Some((&edge, 0.8)),
                );
                rt.FillEllipse(&el(0.0, -1.2, 1.2, 1.2), &gem);
            }
        }
    }
}

pub fn draw_seasonal_accessory(
    rt: &ID2D1RenderTarget,
    d: &D2DRenderer,
    c: &CatState,
    season_fx: bool,
    season: Season,
    holiday: Option<Holiday>,
    t: f32,
) {
    let style_id = STYLES[c.style_idx % STYLES.len()].id;
    let rig = get_cat_rig(style_id);
    let hs = rig.hw / 14.0;
    let tail_len = if style_id == "chibi" { 3.2 } else { 4.5 };

    unsafe {
        let mut prev = windows::Foundation::Numerics::Matrix3x2::default();
        rt.GetTransform(&mut prev);
        let mut m = mat_mul(mat_scale(c.dir, 1.0), mat_translate(c.x, FOOT_Y - c.jump_y));
        if style_id == "pixel" && c.mood == CatMood::Run && (t * 16.0).sin() > 0.0 {
            m = mat_mul(mat_translate(0.0, -2.0), m);
        } else if style_id == "chibi" {
            let b = (t * 7.0).sin() * 0.04;
            m = mat_mul(mat_scale(1.0 + b, 1.0 - b), m);
        }
        let base_m = mat_mul(m, prev);
        rt.SetTransform(&base_m);

        // A friendship accessory picked by the user replaces the seasonal outfit.
        if c.charm > 0 {
            draw_charm(rt, d, c.charm, &rig, &base_m);
            rt.SetTransform(&prev);
            return;
        }
        if !season_fx {
            rt.SetTransform(&prev);
            return;
        }

        let draw_scarf = |main_col: u32, stripe_col: u32| {
            let sx = rig.nx - rig.nw * 0.5;
            let sy = rig.ny - 1.7;
            if let (Ok(bm), Ok(bs), Ok(bo)) = (
                make_brush(rt, hex_cf(main_col, 1.0)),
                make_brush(rt, hex_cf(stripe_col, 1.0)),
                make_brush(rt, hex_cf(0x0f172a, 0.28)),
            ) {
                rt.FillRoundedRectangle(&rrf(sx, sy, rig.nw, 3.4, 1.6), &bm);
                rt.DrawRoundedRectangle(&rrf(sx, sy, rig.nw, 3.4, 1.6), &bo, 0.6, None);
                rt.FillRectangle(&rf(sx + rig.nw * 0.22, sy + 0.35, 1.9, 2.7), &bs);
                rt.FillRectangle(&rf(sx + rig.nw * 0.62, sy + 0.35, 1.9, 2.7), &bs);
                rt.FillRoundedRectangle(&rrf(sx + 0.4, sy + 2.6, 3.2, tail_len, 1.2), &bm);
                rt.DrawRoundedRectangle(&rrf(sx + 0.4, sy + 2.6, 3.2, tail_len, 1.2), &bo, 0.6, None);
            }
        };

        let set_head = |dy: f32, sc: f32| {
            let hm = mat_mul(mat_scale(sc, sc), mat_translate(rig.hx, rig.hy + dy));
            rt.SetTransform(&mat_mul(hm, base_m));
        };

        match holiday {
            Some(Holiday::Xmas) => {
                draw_scarf(0xdc2626, 0x16a34a);
                set_head(0.0, hs);
                if let (Ok(red), Ok(wht), Ok(rim)) = (make_brush(rt, hex_cf(0xdc2626, 1.0)), make_brush(rt, hex_cf(0xffffff, 1.0)), make_brush(rt, hex_cf(0xcbd5e1, 1.0))) {
                    fill_poly(&d.factory, rt, &red, &[(-6.8, 0.2), (-4.0, -11.5), (6.8, 0.2)], None);
                    rt.FillRoundedRectangle(&rrf(-7.6, -1.8, 15.2, 3.4, 1.7), &wht);
                    rt.DrawRoundedRectangle(&rrf(-7.6, -1.8, 15.2, 3.4, 1.7), &rim, 0.6, None);
                    let ps = (t * 5.0).sin() * 0.4;
                    rt.FillEllipse(&el(-4.2 + ps, -11.3, 2.2, 2.2), &wht);
                    rt.DrawEllipse(&el(-4.2 + ps, -11.3, 2.2, 2.2), &rim, 0.6, None);
                }
            }
            Some(Holiday::Tet) => {
                set_head(0.0, hs);
                if let (Ok(red), Ok(dr), Ok(gold)) = (make_brush(rt, hex_cf(0xdc2626, 1.0)), make_brush(rt, hex_cf(0x991b1b, 1.0)), make_brush(rt, hex_cf(0xfacc15, 1.0))) {
                    rt.FillRoundedRectangle(&rrf(-7.2, -2.1, 14.4, 4.0, 1.9), &red);
                    rt.DrawRoundedRectangle(&rrf(-7.2, -2.1, 14.4, 4.0, 1.9), &dr, 0.6, None);
                    rt.FillEllipse(&el(0.0, -0.1, 2.0, 2.0), &gold);
                    rt.DrawEllipse(&el(0.0, -0.1, 2.0, 2.0), &red, 0.6, None);
                }
                let fs = (hs * 0.92).max(0.85);
                let em = mat_mul(mat_scale(fs, fs), mat_translate(rig.ear_x, rig.ear_y));
                rt.SetTransform(&mat_mul(em, base_m));
                if let (Ok(gold), Ok(red)) = (make_brush(rt, hex_cf(0xfacc15, 1.0)), make_brush(rt, hex_cf(0xdc2626, 1.0))) {
                    for i in 0..5 {
                        let a = (i as f32) * (2.0 * PI / 5.0);
                        rt.FillEllipse(&el(a.cos() * 1.9, a.sin() * 1.9, 1.25, 1.25), &gold);
                    }
                    rt.FillEllipse(&el(0.0, 0.0, 0.9, 0.9), &red);
                }
            }
            Some(Holiday::Valentine) => {
                let pulse = 1.0 + (t * 5.0).sin() * 0.08;
                set_head(-0.5, hs * pulse);
                if let (Ok(pk), Ok(dpk), Ok(lp)) = (make_brush(rt, hex_cf(0xec4899, 1.0)), make_brush(rt, hex_cf(0x9d174d, 1.0)), make_brush(rt, hex_cf(0xfbcfe8, 1.0))) {
                    rt.FillEllipse(&el(-3.2, 0.0, 3.2, 2.1), &pk);
                    rt.DrawEllipse(&el(-3.2, 0.0, 3.2, 2.1), &dpk, 0.5, None);
                    rt.FillEllipse(&el(3.2, 0.0, 3.2, 2.1), &pk);
                    rt.DrawEllipse(&el(3.2, 0.0, 3.2, 2.1), &dpk, 0.5, None);
                    rt.FillEllipse(&el(0.0, 0.0, 1.4, 1.4), &lp);
                }
            }
            Some(Holiday::MidAutumn) => {
                set_head(0.5, hs);
                if let (Ok(amb), Ok(yel)) = (make_brush(rt, hex_cf(0xf59e0b, 1.0)), make_brush(rt, hex_cf(0xfef08a, 1.0))) {
                    rt.FillRoundedRectangle(&rrf(-6.8, -1.2, 13.6, 2.4, 1.2), &amb);
                    rt.FillEllipse(&el(0.0, 0.0, 1.7, 1.7), &yel);
                }
                rt.SetTransform(&base_m);
                let sway = (t * 3.4).sin() * 2.1;
                let (lx, ly) = (rig.lantern_x, rig.lantern_y);
                if let (Ok(amb), Ok(red), Ok(gold)) = (make_brush(rt, hex_cf(0xf59e0b, 1.0)), make_brush(rt, hex_cf(0xdc2626, 1.0)), make_brush(rt, hex_cf(0xfacc15, 1.0))) {
                    rt.DrawLine(pt(lx + 1.0, ly), pt(lx - 2.5 + sway * 0.4, ly - 13.0), &amb, 1.0, &d.stroke_round);
                    rt.FillEllipse(&el(lx - 2.5 + sway * 0.4, ly - 15.5, 4.4, 4.9), &red);
                    rt.DrawLine(pt(lx - 6.3 + sway * 0.4, ly - 15.5), pt(lx + 1.3 + sway * 0.4, ly - 15.5), &gold, 0.85, &d.stroke_round);
                    rt.FillRectangle(&rf(lx - 4.5 + sway * 0.4, ly - 20.8, 4.0, 1.4), &gold);
                    rt.FillRectangle(&rf(lx - 4.5 + sway * 0.4, ly - 11.2, 4.0, 1.4), &gold);
                }
            }
            Some(Holiday::Halloween) => {
                if let (Ok(cp), Ok(org)) = (make_brush(rt, hex_cf(0x6b21a8, 1.0)), make_brush(rt, hex_cf(0xf97316, 1.0))) {
                    let (cx, cy, cw) = (rig.nx, rig.ny - 1.2, rig.nw);
                    fill_poly(&d.factory, rt, &cp, &[(cx - cw * 0.48, cy), (cx + cw * 0.48, cy), (cx + cw * 0.25, cy + 4.4), (cx - cw * 0.9, cy + 3.6)], None);
                    rt.FillRectangle(&rf(cx - cw * 0.42, cy - 0.2, cw * 0.84, 1.5), &org);
                }
                set_head(0.0, hs);
                if let (Ok(hat), Ok(band)) = (make_brush(rt, hex_cf(0x581c87, 1.0)), make_brush(rt, hex_cf(0xf59e0b, 1.0))) {
                    rt.FillEllipse(&el(0.0, 0.3, 9.2, 2.2), &hat);
                    fill_poly(&d.factory, rt, &hat, &[(-5.8, 0.0), (5.6, 0.0), (-1.8, -12.4)], None);
                    rt.FillRectangle(&rf(-4.1, -2.5, 8.0, 1.8), &band);
                }
            }
            Some(Holiday::VnHoliday) => {
                set_head(0.5, hs);
                if let (Ok(red), Ok(gold)) = (make_brush(rt, hex_cf(0xdc2626, 1.0)), make_brush(rt, hex_cf(0xfacc15, 1.0))) {
                    rt.FillRoundedRectangle(&rrf(-6.8, -1.3, 13.6, 2.6, 1.3), &red);
                    rt.FillRectangle(&rf(-2.4, -0.8, 4.8, 1.5), &gold);
                }
                let bob = (t * 4.0).sin() * 1.1;
                rt.SetTransform(&mat_mul(mat_translate(rig.hx, rig.hy - 7.5 + bob), base_m));
                if let (Ok(gold), Ok(red)) = (make_brush(rt, hex_cf(0xfacc15, 1.0)), make_brush(rt, hex_cf(0xdc2626, 1.0))) {
                    draw_star(&d.factory, rt, 0.0, 0.0, 4.8, 2.0, &gold, Some((&red, 0.8)));
                }
            }
            None => match season {
                Season::Spring => {
                    let fs = hs.max(0.85);
                    rt.SetTransform(&mat_mul(mat_mul(mat_scale(fs, fs), mat_translate(rig.ear_x, rig.ear_y)), base_m));
                    if let (Ok(pk), Ok(yel)) = (make_brush(rt, hex_cf(0xf9a8d4, 1.0)), make_brush(rt, hex_cf(0xfacc15, 1.0))) {
                        for i in 0..5 {
                            let a = (i as f32) * (2.0 * PI / 5.0) + (t * 2.0).sin() * 0.05;
                            rt.FillEllipse(&el(a.cos() * 2.2, a.sin() * 2.2, 1.6, 1.6), &pk);
                        }
                        rt.FillEllipse(&el(0.0, 0.0, 1.1, 1.1), &yel);
                    }
                }
                Season::Summer => {
                    if let (Ok(dk), Ok(gl)) = (make_brush(rt, hex_cf(0x0f172a, 1.0)), make_brush(rt, hex_cf(0xffffff, 0.45))) {
                        if rig.profile {
                            rt.FillRoundedRectangle(&rrf(rig.ex - 1.9, rig.ey - 1.5, 3.8, 3.0, 0.8), &dk);
                            rt.DrawLine(pt(rig.ex - 1.9, rig.ey - 0.3), pt(rig.ex - 5.0, rig.ey - 0.6), &dk, 1.05, &d.stroke_round);
                            rt.FillRectangle(&rf(rig.ex - 1.1, rig.ey - 0.9, 1.2, 0.8), &gl);
                        } else {
                            let lw = (rig.es * 0.78).clamp(3.4, 4.6);
                            let lx1 = rig.ex - rig.es * 0.5 - lw * 0.5;
                            let lx2 = rig.ex + rig.es * 0.5 - lw * 0.5;
                            let ly = rig.ey - 1.5;
                            rt.FillRoundedRectangle(&rrf(lx1, ly, lw, 3.0, 0.8), &dk);
                            rt.FillRoundedRectangle(&rrf(lx2, ly, lw, 3.0, 0.8), &dk);
                            rt.DrawLine(pt(lx1 + lw - 0.2, rig.ey - 0.3), pt(lx2 + 0.2, rig.ey - 0.3), &dk, 1.05, &d.stroke_round);
                            rt.DrawLine(pt(lx1 - 2.2, rig.ey - 0.5), pt(lx1 + 0.2, rig.ey - 0.3), &dk, 1.05, &d.stroke_round);
                            rt.FillRectangle(&rf(lx1 + 0.7, ly + 0.5, 1.1, 0.8), &gl);
                            rt.FillRectangle(&rf(lx2 + 0.7, ly + 0.5, 1.1, 0.8), &gl);
                        }
                    }
                    set_head(0.0, hs);
                    if let (Ok(straw), Ok(br), Ok(red)) = (make_brush(rt, hex_cf(0xfde68a, 1.0)), make_brush(rt, hex_cf(0xb45309, 1.0)), make_brush(rt, hex_cf(0xef4444, 1.0))) {
                        rt.FillEllipse(&el(0.0, 0.2, 10.2, 2.2), &straw);
                        rt.DrawEllipse(&el(0.0, 0.2, 10.2, 2.2), &br, 0.7, None);
                        rt.FillEllipse(&el(0.0, -0.8, 5.6, 4.8), &straw);
                        rt.DrawEllipse(&el(0.0, -0.8, 5.6, 4.8), &br, 0.7, None);
                        rt.FillRectangle(&rf(-5.4, -1.6, 10.8, 1.5), &red);
                    }
                }
                Season::Autumn => {
                    draw_scarf(0xc2410c, 0xfdba74);
                    let lm = mat_mul(mat_scale(hs.max(0.8), hs.max(0.8)), mat_mul(mat_rotate(-0.32 + (t * 2.6).sin() * 0.08), mat_translate(rig.hx + 1.5 * hs, rig.hy - 2.2)));
                    rt.SetTransform(&mat_mul(lm, base_m));
                    if let (Ok(org), Ok(br)) = (make_brush(rt, hex_cf(0xf59e0b, 1.0)), make_brush(rt, hex_cf(0x9a3412, 1.0))) {
                        rt.FillEllipse(&el(0.0, 0.0, 3.8, 2.1), &org);
                        rt.DrawEllipse(&el(0.0, 0.0, 3.8, 2.1), &br, 0.6, None);
                    }
                }
                Season::Winter => {
                    draw_scarf(0x0284c7, 0xe0f2fe);
                    set_head(0.0, hs);
                    if let (Ok(rose), Ok(wht), Ok(rim)) = (make_brush(rt, hex_cf(0xe11d48, 1.0)), make_brush(rt, hex_cf(0xf8fafc, 1.0)), make_brush(rt, hex_cf(0xcbd5e1, 1.0))) {
                        rt.FillEllipse(&el(0.0, -1.2, 6.6, 5.8), &rose);
                        rt.FillRoundedRectangle(&rrf(-7.2, -1.6, 14.4, 3.0, 1.5), &wht);
                        rt.DrawRoundedRectangle(&rrf(-7.2, -1.6, 14.4, 3.0, 1.5), &rim, 0.6, None);
                        rt.FillEllipse(&el(0.0, -7.2, 2.2, 2.2), &wht);
                        rt.DrawEllipse(&el(0.0, -7.2, 2.2, 2.2), &rim, 0.6, None);
                    }
                }
            },
        }
        rt.SetTransform(&prev);
    }
}

pub fn draw_toy(rt: &ID2D1RenderTarget, d: &D2DRenderer, toy: &Toy) {
    unsafe {
        let mut prev = windows::Foundation::Numerics::Matrix3x2::default();
        rt.GetTransform(&mut prev);
        rt.SetTransform(&mat_mul(mat_translate(toy.x, toy.y), prev));
        match toy.kind {
            ToyKind::Fish => {
                if let (Ok(blue), Ok(eye)) = (make_brush(rt, hex_cf(0x38bdf8, 1.0)), make_brush(rt, hex_cf(0x0f172a, 1.0))) {
                    rt.FillEllipse(&el(0.0, 0.0, 8.0, 4.5), &blue);
                    fill_poly(&d.factory, rt, &blue, &[(-7.0, 0.0), (-12.0, -4.0), (-12.0, 4.0)], None);
                    rt.FillEllipse(&el(4.0, -1.0, 1.1, 1.1), &eye);
                }
            }
            ToyKind::Yarn => {
                if let (Ok(rose), Ok(wht)) = (make_brush(rt, hex_cf(0xf43f5e, 1.0)), make_brush(rt, hex_cf(0xffffff, 0.7))) {
                    rt.FillEllipse(&el(0.0, 0.0, 6.2, 6.2), &rose);
                    let a0 = toy.rot;
                    let a1 = toy.rot + 2.6;
                    rt.DrawLine(pt(a0.cos() * 4.2, a0.sin() * 4.2), pt(a1.cos() * 4.2, a1.sin() * 4.2), &wht, 1.2, &d.stroke_round);
                }
            }
            ToyKind::Gift => {
                if let (Ok(red), Ok(gold)) = (make_brush(rt, hex_cf(0xdc2626, 1.0)), make_brush(rt, hex_cf(0xfacc15, 1.0))) {
                    rt.FillRoundedRectangle(&rrf(-6.5, -6.0, 13.0, 12.0, 2.0), &red);
                    rt.FillRectangle(&rf(-1.4, -6.0, 2.8, 12.0), &gold);
                    rt.FillRectangle(&rf(-6.5, -1.4, 13.0, 2.8), &gold);
                    rt.FillEllipse(&el(-2.5, -7.2, 2.8, 1.5), &gold);
                    rt.FillEllipse(&el(2.5, -7.2, 2.8, 1.5), &gold);
                }
            }
            ToyKind::Lixi => {
                if let (Ok(red), Ok(gold)) = (make_brush(rt, hex_cf(0xdc2626, 1.0)), make_brush(rt, hex_cf(0xfacc15, 1.0))) {
                    rt.FillRoundedRectangle(&rrf(-5.2, -7.0, 10.4, 14.0, 1.6), &red);
                    rt.DrawRectangle(&rf(-4.2, -6.0, 8.4, 12.0), &gold, 1.0, None);
                    rt.FillEllipse(&el(0.0, -1.0, 2.2, 2.2), &gold);
                }
            }
            ToyKind::Candy => {
                if let Ok(pk) = make_brush(rt, hex_cf(0xec4899, 1.0)) {
                    rt.FillEllipse(&el(-3.0, -1.5, 3.6, 3.6), &pk);
                    rt.FillEllipse(&el(3.0, -1.5, 3.6, 3.6), &pk);
                    fill_poly(&d.factory, rt, &pk, &[(-6.4, -0.5), (6.4, -0.5), (0.0, 6.2)], None);
                }
            }
            ToyKind::Mooncake => {
                if let (Ok(amb), Ok(cr)) = (make_brush(rt, hex_cf(0xd97706, 1.0)), make_brush(rt, hex_cf(0xfef3c7, 1.0))) {
                    rt.FillEllipse(&el(0.0, 0.0, 6.8, 6.8), &amb);
                    rt.DrawEllipse(&el(0.0, 0.0, 4.3, 4.3), &cr, 1.1, None);
                    rt.DrawLine(pt(-2.5, 0.0), pt(2.5, 0.0), &cr, 1.0, &d.stroke_round);
                    rt.DrawLine(pt(0.0, -2.5), pt(0.0, 2.5), &cr, 1.0, &d.stroke_round);
                }
            }
            ToyKind::Pumpkin => {
                if let (Ok(org), Ok(grn), Ok(dr)) = (make_brush(rt, hex_cf(0xf97316, 1.0)), make_brush(rt, hex_cf(0x15803d, 1.0)), make_brush(rt, hex_cf(0x431407, 1.0))) {
                    rt.FillEllipse(&el(0.0, 0.5, 7.2, 5.8), &org);
                    rt.FillRectangle(&rf(-1.2, -7.2, 2.4, 3.0), &grn);
                    rt.FillRectangle(&rf(-3.4, -1.5, 2.0, 2.0), &dr);
                    rt.FillRectangle(&rf(1.4, -1.5, 2.0, 2.0), &dr);
                    rt.FillRectangle(&rf(-3.0, 2.0, 6.0, 1.3), &dr);
                }
            }
            ToyKind::Firework => {
                if let (Ok(gold), Ok(red)) = (make_brush(rt, hex_cf(0xfacc15, 1.0)), make_brush(rt, hex_cf(0xef4444, 1.0))) {
                    for i in 0..8 {
                        let a = (i as f32) * PI / 4.0 + toy.life * 2.0;
                        rt.DrawLine(pt(a.cos() * 2.0, a.sin() * 2.0), pt(a.cos() * 7.5, a.sin() * 7.5), &gold, 1.6, &d.stroke_round);
                    }
                    rt.FillEllipse(&el(0.0, 0.0, 2.6, 2.6), &red);
                }
            }
        }
        rt.SetTransform(&prev);
    }
}

pub fn draw_cat_house(
    rt: &ID2D1RenderTarget,
    d: &D2DRenderer,
    hx: f32,
    season_fx: bool,
    season: Season,
    holiday: Option<Holiday>,
    dark: bool,
    accent: u32,
    night: bool,
    panel_open: bool,
    hovered: bool,
    t: f32,
) {
    let base_y = FOOT_Y - 1.0;
    let wall_w = 24.0;
    let wall_h = 15.0;
    let wall_top = base_y - wall_h;
    let roof_peak = wall_top - 11.5;
    let roof_col = match holiday {
        Some(Holiday::Tet) | Some(Holiday::VnHoliday) => 0xdc2626,
        Some(Holiday::Halloween) => 0x6b21a8,
        Some(Holiday::Valentine) => 0xec4899,
        Some(Holiday::Xmas) => 0xb91c1c,
        _ => accent,
    };
    let wall_col = if dark { 0x2b3040 } else { 0xfff8ee };
    let border_col = if dark { 0xffffff } else { 0x0f172a };
    let border_a = if dark { 0.22 } else { 0.16 };
    let lit = panel_open || hovered || night;

    unsafe {
        // Subtle glow aura behind house on hover / open panel.
        if panel_open || hovered {
            let pulse = (t * 3.0).sin() * 1.4;
            let alpha = if panel_open { 0.30 } else { 0.20 };
            if let Ok(aura) = make_brush(rt, hex_cf(accent, alpha)) {
                rt.FillEllipse(&el(hx, wall_top + 4.0, 19.0 + pulse, 15.0 + pulse * 0.6), &aura);
            }
        }

        // Tiny chimney + rising smoke puff at night or when panel is open.
        if let (Ok(bw), Ok(bb), Ok(br)) = (
            make_brush(rt, hex_cf(wall_col, 0.98)),
            make_brush(rt, hex_cf(border_col, border_a)),
            make_brush(rt, hex_cf(roof_col, 1.0)),
        ) {
            rt.FillRoundedRectangle(&rrf(hx + 5.5, roof_peak + 2.5, 4.2, 8.5, 1.0), &br);
            if lit {
                if let Ok(smk) = make_brush(rt, hex_cf(if dark { 0xe2e8f0 } else { 0x94a3b8 }, 0.38)) {
                    let u = (t * 0.7) % 1.0;
                    smk.SetColor(&hex_cf(if dark { 0xe2e8f0 } else { 0x94a3b8 }, (1.0 - u) * 0.42));
                    rt.FillEllipse(&el(hx + 7.6 + (t * 2.0).sin() * 1.6, roof_peak + 1.0 - u * 9.0, 1.8 + u * 1.6, 1.5 + u * 1.2), &smk);
                }
            }

            // Walls
            rt.FillRoundedRectangle(&rrf(hx - wall_w * 0.5, wall_top, wall_w, wall_h, 2.5), &bw);
            rt.DrawRoundedRectangle(&rrf(hx - wall_w * 0.5, wall_top, wall_w, wall_h, 2.5), &bb, 0.9, None);

            // Cute cat-ear roof
            fill_poly(&d.factory, rt, &br, &[(hx - 10.2, roof_peak + 6.5), (hx - 8.2, roof_peak - 2.6), (hx - 3.6, roof_peak + 4.0)], None);
            fill_poly(&d.factory, rt, &br, &[(hx + 10.2, roof_peak + 6.5), (hx + 8.2, roof_peak - 2.6), (hx + 3.6, roof_peak + 4.0)], None);
            fill_poly(
                &d.factory,
                rt,
                &br,
                &[(hx - 15.2, wall_top + 1.2), (hx, roof_peak), (hx + 15.2, wall_top + 1.2)],
                Some((&bb, 0.8)),
            );

            // Inner ear blush
            if let Ok(ear_in) = make_brush(rt, hex_cf(0xfda4af, 0.85)) {
                fill_poly(&d.factory, rt, &ear_in, &[(hx - 8.6, roof_peak + 4.2), (hx - 7.8, roof_peak - 0.6), (hx - 5.2, roof_peak + 3.2)], None);
                fill_poly(&d.factory, rt, &ear_in, &[(hx + 8.6, roof_peak + 4.2), (hx + 7.8, roof_peak - 0.6), (hx + 5.2, roof_peak + 3.2)], None);
            }

            // Winter / Xmas snow cap on roof eaves
            if season_fx && (season == Season::Winter || holiday == Some(Holiday::Xmas)) {
                if let Ok(snow) = make_brush(rt, hex_cf(0xffffff, 0.95)) {
                    rt.DrawLine(pt(hx - 14.5, wall_top + 0.8), pt(hx, roof_peak + 0.8), &snow, 2.2, &d.stroke_round);
                    rt.DrawLine(pt(hx + 14.5, wall_top + 0.8), pt(hx, roof_peak + 0.8), &snow, 2.2, &d.stroke_round);
                }
            }

            // Seasonal mini ornament on house
            if season_fx {
                match holiday {
                    Some(Holiday::Xmas) => {
                        if let (Ok(grn), Ok(red)) = (make_brush(rt, hex_cf(0x16a34a, 1.0)), make_brush(rt, hex_cf(0xef4444, 1.0))) {
                            rt.FillEllipse(&el(hx, wall_top + 1.8, 2.6, 2.6), &grn);
                            rt.FillEllipse(&el(hx, wall_top + 1.8, 1.1, 1.1), &red);
                        }
                    }
                    Some(Holiday::Tet) => {
                        if let (Ok(red), Ok(gold)) = (make_brush(rt, hex_cf(0xdc2626, 1.0)), make_brush(rt, hex_cf(0xfacc15, 1.0))) {
                            let sway = (t * 3.0).sin() * 1.1;
                            rt.DrawLine(pt(hx - 11.5, wall_top + 1.2), pt(hx - 11.5 + sway, wall_top + 5.0), &gold, 0.8, &d.stroke_round);
                            rt.FillEllipse(&el(hx - 11.5 + sway, wall_top + 6.6, 2.2, 2.4), &red);
                        }
                    }
                    Some(Holiday::Valentine) | None if season == Season::Spring => {
                        if let (Ok(pk), Ok(yl)) = (make_brush(rt, hex_cf(0xf9a8d4, 1.0)), make_brush(rt, hex_cf(0xfacc15, 1.0))) {
                            rt.FillEllipse(&el(hx, wall_top + 1.6, 2.2, 2.2), &pk);
                            rt.FillEllipse(&el(hx, wall_top + 1.6, 0.9, 0.9), &yl);
                        }
                    }
                    _ => {}
                }
            }

            // Arched doorway + tiny attic window
            let door_col = if lit { 0xfbbf24 } else if dark { 0x161922 } else { 0x475569 };
            if let Ok(db) = make_brush(rt, hex_cf(door_col, 1.0)) {
                rt.FillRoundedRectangle(&rrf(hx - 4.4, base_y - 10.5, 8.8, 10.5, 4.2), &db);
                rt.FillRectangle(&rf(hx - 4.4, base_y - 5.0, 8.8, 5.0), &db);
                if lit {
                    rt.FillEllipse(&el(hx, roof_peak + 6.2, 2.1, 2.1), &db);
                } else if let Ok(win_b) = make_brush(rt, hex_cf(0x94a3b8, 0.5)) {
                    rt.FillEllipse(&el(hx, roof_peak + 6.2, 2.1, 2.1), &win_b);
                }
            }
            if hovered || panel_open {
                if let Ok(rim) = make_brush(rt, hex_cf(accent, 0.85)) {
                    rt.DrawRoundedRectangle(&rrf(hx - wall_w * 0.5, wall_top, wall_w, wall_h, 2.5), &rim, 1.2, None);
                }
            }
        }
    }
}

pub fn draw_sleep_zzz(rt: &ID2D1RenderTarget, d: &D2DRenderer, c: &CatState, dark: bool) {
    let rig = get_cat_rig(STYLES[c.style_idx % STYLES.len()].id);
    let base_x = c.x + c.dir * (rig.hx + 4.0);
    let base_y = FOOT_Y - c.jump_y + rig.hy - 8.0;
    let col = if dark { 0x93c5fd } else { 0x2563eb };
    unsafe {
        if let Ok(b) = make_brush(rt, hex_cf(col, 0.85)) {
            let phase = (c.t * 0.65) % 1.0;
            for (k, ch, sz) in [(0.0f32, "z", 9.0f32), (0.45, "Z", 11.5)] {
                let u = (phase + k) % 1.0;
                let a = (u * PI).sin().clamp(0.0, 1.0) * 0.9;
                let zx = base_x + u * 9.0 + (c.t * 2.0 + k * 4.0).sin() * 1.6;
                let zy = base_y - u * 13.0;
                b.SetColor(&hex_cf(col, a));
                if let Ok(fmt) = d.text_format(sz, true, TextAlign::Center) {
                    let wt: Vec<u16> = ch.encode_utf16().collect();
                    rt.DrawText(&wt, &fmt, &rf(zx - 8.0, zy - 8.0, 16.0, 16.0), &b, Default::default(), Default::default());
                }
            }
        }
    }
}

pub fn draw_particles_and_popups(
    rt: &ID2D1RenderTarget,
    d: &D2DRenderer,
    particles: &[Particle],
    popups: &[Popup],
) {
    unsafe {
        if !particles.is_empty() {
            if let Ok(b) = make_brush(rt, hex_cf(0xffffff, 1.0)) {
                for p in particles {
                    b.SetColor(&hex_cf(p.color, p.life.clamp(0.0, 1.0)));
                    match p.kind {
                        ParticleKind::Heart => {
                            rt.FillEllipse(&el(p.x - 1.5, p.y - 1.5, 1.8, 1.8), &b);
                            rt.FillEllipse(&el(p.x + 1.5, p.y - 1.5, 1.8, 1.8), &b);
                            fill_poly(&d.factory, rt, &b, &[(p.x - 3.2, p.y - 0.8), (p.x + 3.2, p.y - 0.8), (p.x, p.y + 3.2)], None);
                        }
                        ParticleKind::Spark => {
                            rt.FillEllipse(&el(p.x, p.y, 2.0, 2.0), &b);
                        }
                    }
                }
            }
        }
        if !popups.is_empty() {
            if let (Ok(fmt), Ok(b)) = (
                d.text_format(12.0, true, TextAlign::Center),
                make_brush(rt, hex_cf(0xffffff, 1.0)),
            ) {
                for pp in popups {
                    b.SetColor(&hex_cf(pp.color, pp.life.clamp(0.0, 1.0)));
                    let wtext: Vec<u16> = pp.text.encode_utf16().collect();
                    rt.DrawText(&wtext, &fmt, &rf(pp.x - 68.0, pp.y - 12.0, 136.0, 24.0), &b, Default::default(), Default::default());
                }
            }
        }
    }
}

#[allow(dead_code)]
pub fn bind_dc(dc_rt: &ID2D1DCRenderTarget, hdc: HDC, w: i32, h: i32) -> Result<()> {
    let rc = windows::Win32::Foundation::RECT { left: 0, top: 0, right: w, bottom: h };
    unsafe { dc_rt.BindDC(hdc, &rc) }
}

// Keep unused type warning away on helper alias
#[allow(dead_code)]
type _Geom = ID2D1PathGeometry;

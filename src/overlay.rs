use crate::renderer::{
    bind_dc, draw_cat_house, draw_particles_and_popups, draw_season_ground, draw_season_weather,
    draw_seasonal_accessory, draw_sleep_zzz, draw_style_cat, draw_toy, el, hex_cf, make_brush,
    mat_translate, D2DRenderer, GroundGeometryCache,
};
use crate::seasons::{has_headwear, Holiday, Season};
use crate::sim::{CatMood, Simulation, CANVAS_H, FOOT_Y};
use crate::styles::{get_cat_rig, STYLES};
use std::cell::RefCell;
use std::mem::size_of;
use windows::core::{w, Interface, Result};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::{ID2D1DCRenderTarget, ID2D1RenderTarget};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetWindow, IsWindow, SetWindowPos, ShowWindow, UpdateLayeredWindow,
    GW_HWNDPREV, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE,
    SW_SHOWNA, ULW_ALPHA, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP, WS_VISIBLE,
};
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};

pub struct LayeredSurface {
    pub hdc_mem: HDC,
    pub hbmp: HBITMAP,
    pub old_obj: HGDIOBJ,
    pub width: i32,
    pub height: i32,
    pub dc_rt: ID2D1DCRenderTarget,
}

impl LayeredSurface {
    pub fn new(renderer: &D2DRenderer, width: i32, height: i32) -> Result<Self> {
        let w = width.max(1);
        let h = height.max(1);
        let dc_rt = renderer.create_dc_target()?;
        unsafe {
            let screen = GetDC(HWND::default());
            let hdc_mem = CreateCompatibleDC(screen);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(hdc_mem, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old_obj = SelectObject(hdc_mem, hbmp);
            ReleaseDC(HWND::default(), screen);
            bind_dc(&dc_rt, hdc_mem, w, h)?;
            Ok(Self {
                hdc_mem,
                hbmp,
                old_obj,
                width: w,
                height: h,
                dc_rt,
            })
        }
    }

    pub fn resize_if_needed(&mut self, renderer: &D2DRenderer, width: i32, height: i32) -> Result<()> {
        let w = width.max(1);
        let h = height.max(1);
        if self.width == w && self.height == h {
            return Ok(());
        }
        *self = Self::new(renderer, w, h)?;
        Ok(())
    }

    pub fn present(&self, hwnd: HWND, x: i32, y: i32) {
        unsafe {
            let dst_pt = POINT { x, y };
            let size = SIZE { cx: self.width, cy: self.height };
            let src_pt = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                hwnd,
                None,
                Some(&dst_pt),
                Some(&size),
                self.hdc_mem,
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.hdc_mem, self.old_obj);
            let _ = DeleteObject(self.hbmp);
            let _ = DeleteDC(self.hdc_mem);
        }
    }
}

pub struct TaskbarOverlay {
    pub hwnd: HWND,
    pub owner_hwnd: HWND,
    pub surface: LayeredSurface,
    pub x: i32,
    pub y: i32,
    pub width_px: i32,
    pub height_px: i32,
    pub scale: f32,
    pub visible: bool,
    ground_cache: RefCell<Option<GroundGeometryCache>>,
}

impl TaskbarOverlay {
    pub fn new(renderer: &D2DRenderer, bar_rect: RECT, dpi: u32, owner_hwnd: HWND) -> Result<Self> {
        let scale = (dpi.max(96) as f32) / 96.0;
        let width_px = (bar_rect.right - bar_rect.left).max(1);
        let height_px = (CANVAS_H * scale).round() as i32;
        let x = bar_rect.left;
        let y = bar_rect.bottom - height_px;
        let hinst = unsafe { GetModuleHandleW(None)? };
        // Use taskbar as Win32 owner so clicking taskbar/apps keeps overlay smoothly on top with zero blink.
        let owned_res = if !owner_hwnd.0.is_null() {
            unsafe {
                CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                    w!("TaskbarCatOverlay"),
                    w!("Con Mèo Taskbar"),
                    WS_POPUP | WS_VISIBLE,
                    x,
                    y,
                    width_px,
                    height_px,
                    owner_hwnd,
                    None,
                    hinst,
                    None,
                )
            }
        } else {
            Err(windows::core::Error::empty())
        };
        let hwnd = match owned_res {
            Ok(h) => h,
            Err(_) => unsafe {
                CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                    w!("TaskbarCatOverlay"),
                    w!("Con Mèo Taskbar"),
                    WS_POPUP | WS_VISIBLE,
                    x,
                    y,
                    width_px,
                    height_px,
                    None,
                    None,
                    hinst,
                    None,
                )?
            },
        };
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNA);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                x,
                y,
                width_px,
                height_px,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        let surface = LayeredSurface::new(renderer, width_px, height_px)?;
        Ok(Self {
            hwnd,
            owner_hwnd,
            surface,
            x,
            y,
            width_px,
            height_px,
            scale,
            visible: true,
            ground_cache: RefCell::new(None),
        })
    }

    pub fn is_alive(&self) -> bool {
        unsafe { IsWindow(self.hwnd).as_bool() }
    }

    pub fn is_buried_under_owner(&self) -> bool {
        if !self.visible || self.owner_hwnd.0.is_null() {
            return false;
        }
        unsafe {
            let mut cur = self.hwnd;
            for _ in 0..12 {
                match GetWindow(cur, GW_HWNDPREV) {
                    Ok(prev) if !prev.0.is_null() => {
                        if prev == self.owner_hwnd {
                            return true;
                        }
                        cur = prev;
                    }
                    _ => break,
                }
            }
        }
        false
    }

    pub fn ensure_topmost(&self) {
        if self.visible {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                );
            }
        }
    }

    pub fn sync_rect(&mut self, renderer: &D2DRenderer, bar_rect: RECT, dpi: u32, should_show: bool) {
        let scale = (dpi.max(96) as f32) / 96.0;
        let width_px = (bar_rect.right - bar_rect.left).max(1);
        let height_px = (CANVAS_H * scale).round() as i32;
        let x = bar_rect.left;
        let y = bar_rect.bottom - height_px;
        let changed = self.x != x || self.y != y || self.width_px != width_px || self.height_px != height_px;
        self.x = x;
        self.y = y;
        self.width_px = width_px;
        self.height_px = height_px;
        self.scale = scale;

        if changed {
            let _ = self.surface.resize_if_needed(renderer, width_px, height_px);
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    x,
                    y,
                    width_px,
                    height_px,
                    SWP_NOACTIVATE | if should_show { SWP_SHOWWINDOW } else { Default::default() },
                );
            }
        }
        let was_visible = self.visible;
        if should_show != self.visible {
            self.visible = should_show;
            unsafe {
                let _ = ShowWindow(self.hwnd, if should_show { SW_SHOWNA } else { SW_HIDE });
            }
        }
        if should_show && (changed || !was_visible || self.is_buried_under_owner()) {
            self.ensure_topmost();
        }
    }

    pub fn render(
        &self,
        renderer: &D2DRenderer,
        sim: &Simulation,
        cat_count: usize,
        season_fx: bool,
        season: Season,
        holiday: Option<Holiday>,
        dark: bool,
        panel_open: bool,
        accent: u32,
        house_x_custom: Option<f32>,
        house_dragging: bool,
    ) {
        if !self.visible {
            return;
        }
        let logical_w = (self.width_px as f32) / self.scale;
        let hide_hat = has_headwear(season_fx, season, holiday);
        let hx = sim.house_x(logical_w, house_x_custom);
        let house_hovered = house_dragging
            || (sim.mouse_in && sim.is_house_hit(logical_w, house_x_custom, sim.mouse_x, sim.mouse_y));
        let Ok(rt) = self.surface.dc_rt.cast::<ID2D1RenderTarget>() else { return };

        unsafe {
            rt.BeginDraw();
            rt.SetDpi(96.0, 96.0);
            rt.SetTransform(&windows::Foundation::Numerics::Matrix3x2 {
                M11: self.scale,
                M12: 0.0,
                M21: 0.0,
                M22: self.scale,
                M31: 0.0,
                M32: 0.0,
            });
            rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

            if season_fx {
                draw_season_weather(&rt, renderer, logical_w, season, holiday, &sim.weather, dark);
                let mut cache = self.ground_cache.borrow_mut();
                draw_season_ground(&rt, &renderer.factory, &mut cache, logical_w, season, holiday, sim.time_sec, dark);
            }

            draw_cat_house(
                &rt,
                renderer,
                hx,
                season_fx,
                season,
                holiday,
                dark,
                accent,
                sim.night,
                panel_open,
                house_hovered,
                sim.time_sec,
            );

            if let Some(ref toy) = sim.toy {
                draw_toy(&rt, renderer, toy);
            }

            let count = cat_count.clamp(1, 3);
            for i in 0..count {
                let c = &sim.cats[i];
                let look_x = if sim.mouse_in && (sim.mouse_x - c.x).abs() < 95.0 && c.mood != CatMood::Happy {
                    if sim.mouse_x > c.x { c.dir } else { -c.dir }
                } else {
                    0.0
                };
                // Apply slight alpha fade only when crossing behind center app icons.
                let layer_ok = if c.opacity < 0.98 { rt.CreateLayer(None).ok() } else { None };
                if let Some(ref layer) = layer_ok {
                    let params = windows::Win32::Graphics::Direct2D::D2D1_LAYER_PARAMETERS {
                        contentBounds: windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                            left: c.x - 40.0,
                            top: 0.0,
                            right: c.x + 40.0,
                            bottom: CANVAS_H,
                        },
                        opacity: c.opacity.clamp(0.0, 1.0),
                        geometricMask: std::mem::ManuallyDrop::new(None),
                        maskAntialiasMode: Default::default(),
                        maskTransform: windows::Foundation::Numerics::Matrix3x2 { M11: 1.0, M22: 1.0, ..Default::default() },
                        opacityBrush: std::mem::ManuallyDrop::new(None),
                        layerOptions: Default::default(),
                    };
                    rt.PushLayer(&params, layer);
                }
                draw_style_cat(
                    &rt,
                    renderer,
                    c.style_idx,
                    c.pal_idx,
                    c.x,
                    FOOT_Y,
                    1.0,
                    c.dir,
                    c.t,
                    c.mood,
                    c.jump_y,
                    look_x,
                    dark,
                    hide_hat || c.charm > 0,
                );
                draw_seasonal_accessory(&rt, renderer, c, season_fx, season, holiday, c.t);
                if season_fx
                    && season == Season::Summer && c.mood == CatMood::Run && (c.t * 6.0).sin() > 0.25 {
                        let rig = get_cat_rig(STYLES[c.style_idx].id);
                        let sx = c.x + c.dir * (rig.hx - rig.hw * 0.52);
                        let sy = FOOT_Y - c.jump_y + rig.hy + 2.0 + ((c.t * 14.0) % 6.0);
                        if let Ok(sb) = make_brush(&rt, hex_cf(0x38bdf8, 1.0)) {
                            rt.FillEllipse(&el(sx, sy, 2.0, 2.8), &sb);
                        }
                    }
                if layer_ok.is_some() {
                    rt.PopLayer();
                }
                if c.mood == CatMood::Sleep {
                    draw_sleep_zzz(&rt, renderer, c, dark);
                }
            }

            let _ = mat_translate(0.0, 0.0);
            draw_particles_and_popups(&rt, renderer, &sim.particles, &sim.popups);
            if rt.EndDraw(None, None).is_err() {
                let _ = bind_dc(&self.surface.dc_rt, self.surface.hdc_mem, self.width_px, self.height_px);
            }
        }
        self.surface.present(self.hwnd, self.x, self.y);
    }
}

impl Drop for TaskbarOverlay {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

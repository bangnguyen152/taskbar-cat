use crate::overlay::LayeredSurface;
use crate::renderer::{bind_dc, hex_cf, make_brush, rf, rrf, D2DRenderer, TextAlign};
use crate::sim::ActiveReminder;
use windows::core::{w, Interface, Result};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub const BUBBLE_W: f32 = 304.0;
pub const BUBBLE_H: f32 = 114.0;
pub const QUOTE_W: f32 = 276.0;
pub const QUOTE_H: f32 = 58.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BubbleAction {
    None,
    Done,
    Snooze,
}

pub struct ReminderBubble {
    pub hwnd: HWND,
    pub surface: LayeredSurface,
    pub x: i32,
    pub y: i32,
    pub scale: f32,
    pub visible: bool,
    pub quote_mode: bool,
    last_render_key: Option<(bool, String, String, String, bool, u32, u32)>,
}

impl ReminderBubble {
    pub fn new(renderer: &D2DRenderer, dpi: u32) -> Result<Self> {
        let scale = (dpi.max(96) as f32) / 96.0;
        let wp = (BUBBLE_W * scale).round() as i32;
        let hp = (BUBBLE_H * scale).round() as i32;
        let hinst = unsafe { GetModuleHandleW(None)? };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                w!("TaskbarCatBubble"),
                w!("Nhắc việc"),
                WS_POPUP,
                0,
                0,
                wp,
                hp,
                None,
                None,
                hinst,
                None,
            )?
        };
        let surface = LayeredSurface::new(renderer, wp, hp)?;
        Ok(Self { hwnd, surface, x: 0, y: 0, scale, visible: false, quote_mode: false, last_render_key: None })
    }

    pub fn hit_test(&self, lx: f32, ly: f32) -> BubbleAction {
        if self.quote_mode {
            return BubbleAction::Done;
        }
        if ly >= 74.0 && ly <= 102.0 {
            if lx >= 14.0 && lx <= 148.0 {
                return BubbleAction::Done;
            }
            if lx >= 156.0 && lx <= 290.0 {
                return BubbleAction::Snooze;
            }
        }
        BubbleAction::None
    }

    pub fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            self.quote_mode = false;
            self.last_render_key = None;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show_quote_and_render(
        &mut self,
        renderer: &D2DRenderer,
        bar_rect: RECT,
        cat_x_logical: f32,
        dpi: u32,
        speaker: &str,
        quote_text: &str,
        dark: bool,
        accent: u32,
    ) {
        self.quote_mode = true;
        let scale = (dpi.max(96) as f32) / 96.0;
        let wp = (QUOTE_W * scale).round() as i32;
        let hp = (QUOTE_H * scale).round() as i32;
        let resized = self.surface.width != wp || self.surface.height != hp;
        if resized {
            let _ = self.surface.resize_if_needed(renderer, wp, hp);
        }
        self.scale = scale;

        let anchor_px = bar_rect.left + (cat_x_logical * scale).round() as i32;
        let x = (anchor_px - wp / 2).clamp(bar_rect.left + 8, bar_rect.right - wp - 8);
        let y = bar_rect.top - hp - (8.0 * scale).round() as i32;
        let moved = self.x != x || self.y != y;
        self.x = x;
        self.y = y;

        let key = (true, speaker.to_string(), String::new(), quote_text.to_string(), dark, accent, dpi);
        let needs_draw = !self.visible || resized || self.last_render_key.as_ref() != Some(&key);

        if needs_draw {
            let Ok(rt) = self.surface.dc_rt.cast::<ID2D1RenderTarget>() else { return };
            let bg = if dark { hex_cf(0x1c1e26, 0.94) } else { hex_cf(0xfafbfe, 0.96) };
            let bd = if dark { hex_cf(0xffffff, 0.14) } else { hex_cf(0x0f172a, 0.12) };
            let ink = if dark { hex_cf(0xf1f5f9, 1.0) } else { hex_cf(0x0f172a, 1.0) };
            let acc_cf = hex_cf(accent, 1.0);

            unsafe {
                rt.BeginDraw();
                rt.SetDpi(96.0, 96.0);
                rt.SetTransform(&windows::Foundation::Numerics::Matrix3x2 { M11: scale, M22: scale, ..Default::default() });
                rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

                if let (Ok(bbg), Ok(bbd), Ok(bink), Ok(bacc)) = (
                    make_brush(&rt, bg),
                    make_brush(&rt, bd),
                    make_brush(&rt, ink),
                    make_brush(&rt, acc_cf),
                ) {
                    rt.FillRoundedRectangle(&rrf(1.0, 1.0, QUOTE_W - 2.0, QUOTE_H - 2.0, 16.0), &bbg);
                    rt.DrawRoundedRectangle(&rrf(1.0, 1.0, QUOTE_W - 2.0, QUOTE_H - 2.0, 16.0), &bbd, 1.0, None);
                    rt.FillRoundedRectangle(&rrf(1.0, 10.0, 3.5, QUOTE_H - 20.0, 1.75), &bacc);

                    let draw_t = |txt: &str, x: f32, y: f32, w: f32, h: f32, sz: f32, bold: bool, align: TextAlign, b: &_| {
                        if let Ok(fmt) = renderer.text_format(sz, bold, align) {
                            let wt: Vec<u16> = txt.encode_utf16().collect();
                            rt.DrawText(&wt, &fmt, &rf(x, y, w, h), b, Default::default(), Default::default());
                        }
                    };
                    draw_t(speaker, 14.0, 6.0, QUOTE_W - 26.0, 16.0, 10.5, true, TextAlign::Left, &bacc);
                    draw_t(quote_text, 14.0, 22.0, QUOTE_W - 26.0, 30.0, 12.0, true, TextAlign::Left, &bink);
                }
                if rt.EndDraw(None, None).is_err() {
                    let _ = bind_dc(&self.surface.dc_rt, self.surface.hdc_mem, wp, hp);
                }
            }
            self.surface.present(self.hwnd, x, y);
            self.last_render_key = Some(key);
        }

        if !self.visible {
            self.visible = true;
            unsafe {
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, wp, hp, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        } else if moved && !needs_draw {
            unsafe {
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show_and_render(
        &mut self,
        renderer: &D2DRenderer,
        bar_rect: RECT,
        cat_x_logical: f32,
        dpi: u32,
        rem: &ActiveReminder,
        cat_name: &str,
        dark: bool,
        accent: u32,
    ) {
        self.quote_mode = false;
        let scale = (dpi.max(96) as f32) / 96.0;
        let wp = (BUBBLE_W * scale).round() as i32;
        let hp = (BUBBLE_H * scale).round() as i32;
        let resized = self.surface.width != wp || self.surface.height != hp;
        if resized {
            let _ = self.surface.resize_if_needed(renderer, wp, hp);
        }
        self.scale = scale;

        let anchor_px = bar_rect.left + (cat_x_logical * scale).round() as i32;
        let x = (anchor_px - wp / 2).clamp(bar_rect.left + 8, bar_rect.right - wp - 8);
        let y = bar_rect.top - hp - (8.0 * scale).round() as i32;
        let moved = self.x != x || self.y != y;
        self.x = x;
        self.y = y;

        let header = format!("{cat_name} · {}", rem.title);
        let key = (false, header.clone(), rem.rep.clone(), rem.msg.clone(), dark, accent, dpi);
        let needs_draw = !self.visible || resized || self.last_render_key.as_ref() != Some(&key);

        if needs_draw {
            let Ok(rt) = self.surface.dc_rt.cast::<ID2D1RenderTarget>() else { return };

            let bg = if dark { hex_cf(0x1c1e26, 0.94) } else { hex_cf(0xfafbfe, 0.96) };
            let bd = if dark { hex_cf(0xffffff, 0.14) } else { hex_cf(0x0f172a, 0.12) };
            let ink = if dark { hex_cf(0xf1f5f9, 1.0) } else { hex_cf(0x0f172a, 1.0) };
            let muted = if dark { hex_cf(0x9aa8bc, 1.0) } else { hex_cf(0x516075, 1.0) };
            let btn_bg = if dark { hex_cf(0xffffff, 0.10) } else { hex_cf(0x0f172a, 0.06) };
            let acc_cf = hex_cf(accent, 1.0);
            let acc_fg = if dark { hex_cf(0x0b1220, 1.0) } else { hex_cf(0xffffff, 1.0) };

            unsafe {
                rt.BeginDraw();
                rt.SetDpi(96.0, 96.0);
                rt.SetTransform(&windows::Foundation::Numerics::Matrix3x2 { M11: scale, M22: scale, ..Default::default() });
                rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

                if let (Ok(bbg), Ok(bbd), Ok(bink), Ok(bmut), Ok(bacc), Ok(bafg), Ok(bbtn)) = (
                    make_brush(&rt, bg),
                    make_brush(&rt, bd),
                    make_brush(&rt, ink),
                    make_brush(&rt, muted),
                    make_brush(&rt, acc_cf),
                    make_brush(&rt, acc_fg),
                    make_brush(&rt, btn_bg),
                ) {
                    rt.FillRoundedRectangle(&rrf(1.0, 1.0, BUBBLE_W - 2.0, BUBBLE_H - 2.0, 18.0), &bbg);
                    rt.DrawRoundedRectangle(&rrf(1.0, 1.0, BUBBLE_W - 2.0, BUBBLE_H - 2.0, 18.0), &bbd, 1.0, None);

                    let draw_t = |txt: &str, x: f32, y: f32, w: f32, h: f32, sz: f32, bold: bool, align: TextAlign, b: &_| {
                        if let Ok(fmt) = renderer.text_format(sz, bold, align) {
                            let wt: Vec<u16> = txt.encode_utf16().collect();
                            rt.DrawText(&wt, &fmt, &rf(x, y, w, h), b, Default::default(), Default::default());
                        }
                    };
                    draw_t(&header, 14.0, 10.0, 196.0, 20.0, 11.5, true, TextAlign::Left, &bacc);
                    draw_t(&rem.rep, 212.0, 10.0, 78.0, 20.0, 10.8, false, TextAlign::Right, &bmut);
                    draw_t(&rem.msg, 14.0, 32.0, BUBBLE_W - 28.0, 34.0, 12.8, true, TextAlign::Left, &bink);

                    rt.FillRoundedRectangle(&rrf(14.0, 74.0, 134.0, 28.0, 14.0), &bacc);
                    draw_t("Đã xong", 14.0, 74.0, 134.0, 28.0, 11.8, true, TextAlign::Center, &bafg);

                    rt.FillRoundedRectangle(&rrf(156.0, 74.0, 134.0, 28.0, 14.0), &bbtn);
                    rt.DrawRoundedRectangle(&rrf(156.0, 74.0, 134.0, 28.0, 14.0), &bbd, 0.8, None);
                    draw_t("+5 phút", 156.0, 74.0, 134.0, 28.0, 11.8, true, TextAlign::Center, &bink);
                }
                if rt.EndDraw(None, None).is_err() {
                    let _ = bind_dc(&self.surface.dc_rt, self.surface.hdc_mem, wp, hp);
                }
            }

            self.surface.present(self.hwnd, x, y);
            self.last_render_key = Some(key);
        }

        if !self.visible {
            self.visible = true;
            unsafe {
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, wp, hp, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        } else if moved && !needs_draw {
            unsafe {
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER);
            }
        }
    }
}

impl Drop for ReminderBubble {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

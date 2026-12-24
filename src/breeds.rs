//! Drawing code for the ten cats added in v1.1. Each breed has its own silhouette.
//! Coordinates: origin between the feet, facing right, negative y is up.

use crate::renderer::{
    cf, draw_cubic_curve, el, fill_poly, hex_cf, make_brush, pt, rf, rrf, D2DRenderer,
};
use crate::styles::CatPalette;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::{ID2D1RenderTarget, ID2D1SolidColorBrush};

type Brush = ID2D1SolidColorBrush;
type P2 = (f32, f32);

pub struct Pose {
    pub t: f32,
    pub tail: f32,
    pub stride: f32,
    pub closed_eyes: bool,
    pub look_x: f32,
}

struct Pen<'a> {
    rt: &'a ID2D1RenderTarget,
    d: &'a D2DRenderer,
    a: Brush,
    b: Brush,
    c: Brush,
    o: Brush,
    dark: Brush,
    white: Brush,
}

impl Pen<'_> {
    fn ell(&self, x: f32, y: f32, rx: f32, ry: f32, fill: &Brush) {
        unsafe { self.rt.FillEllipse(&el(x, y, rx, ry), fill) }
    }

    fn ell_o(&self, x: f32, y: f32, rx: f32, ry: f32, fill: &Brush) {
        self.ell(x, y, rx, ry, fill);
        unsafe { self.rt.DrawEllipse(&el(x, y, rx, ry), &self.o, 1.1, None) }
    }

    fn box_o(&self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: &Brush) {
        let shape = rrf(x, y, w, h, r);
        unsafe {
            self.rt.FillRoundedRectangle(&shape, fill);
            self.rt.DrawRoundedRectangle(&shape, &self.o, 1.1, None);
        }
    }

    fn line(&self, from: P2, to: P2, brush: &Brush, w: f32) {
        unsafe { self.rt.DrawLine(pt(from.0, from.1), pt(to.0, to.1), brush, w, &self.d.stroke_round) }
    }

    fn poly(&self, pts: &[P2], fill: &Brush) {
        fill_poly(&self.d.factory, self.rt, fill, pts, None);
    }

    fn poly_o(&self, pts: &[P2], fill: &Brush) {
        fill_poly(&self.d.factory, self.rt, fill, pts, Some((&self.o, 1.1)));
    }

    fn tail(&self, pts: [P2; 4], brush: &Brush, w: f32) {
        for (br, width) in [(&self.o, w + 2.0), (brush, w)] {
            draw_cubic_curve(&self.d.factory, self.rt, br, &self.d.stroke_round, pts[0], pts[1], pts[2], pts[3], width);
        }
    }

    fn legs(&self, pose: &Pose, back_x: f32, front_x: f32, top: f32, leg: &Brush, sock: Option<&Brush>) {
        for x in [back_x + pose.stride, front_x - pose.stride] {
            self.box_o(x, top, 4.2, -top - 0.4, 1.9, leg);
            if let Some(s) = sock {
                unsafe { self.rt.FillRoundedRectangle(&rrf(x + 0.5, -3.2, 3.2, 2.5, 1.2), s) }
            }
        }
    }

    fn eyes(&self, pose: &Pose, x1: f32, x2: f32, y: f32, r: f32, iris: Option<&Brush>) {
        for x in [x1, x2] {
            if pose.closed_eyes {
                self.line((x - 1.7, y - 0.3), (x, y + 0.7), &self.eye_line(iris), 1.3);
                self.line((x, y + 0.7), (x + 1.7, y - 0.3), &self.eye_line(iris), 1.3);
                continue;
            }
            let x = x + pose.look_x * 0.8;
            if let Some(i) = iris {
                self.ell(x, y, r, r, i);
                self.ell(x + 0.2, y, r * 0.5, r * 0.8, &self.dark);
            } else {
                self.ell(x, y, r, r, &self.dark);
            }
            self.ell(x - r * 0.3, y - r * 0.4, r * 0.3, r * 0.3, &self.white);
        }
    }

    fn eye_line(&self, iris: Option<&Brush>) -> Brush {
        iris.unwrap_or(&self.dark).clone()
    }
}

/// Returns false when `id` is not one of the breeds in this module.
pub fn draw_breed(rt: &ID2D1RenderTarget, d: &D2DRenderer, id: &str, p: &CatPalette, pose: &Pose) -> bool {
    let brush = |c| make_brush(rt, c);
    let build = || -> Result<Pen> {
        Ok(Pen {
            rt,
            d,
            a: brush(cf(p.a))?,
            b: brush(cf(p.b))?,
            c: brush(cf(p.c))?,
            o: brush(cf(p.o))?,
            dark: brush(hex_cf(0x17191d, 1.0))?,
            white: brush(hex_cf(0xffffff, 0.95))?,
        })
    };
    let paint: fn(&Pen, &Pose) = match id {
        "siamese" => siamese,
        "tabby" => tabby,
        "tuxedo" => tuxedo,
        "persian" => persian,
        "sphynx" => sphynx,
        "munchkin" => munchkin,
        "fold" => fold,
        "bengal" => bengal,
        "neko" => neko,
        "astro" => astro,
        _ => return false,
    };
    if let Ok(pen) = build() {
        paint(&pen, pose);
    }
    true
}

fn siamese(k: &Pen, s: &Pose) {
    k.tail([(-10.0, -11.0), (-20.0, -11.0), (-15.0, -24.0 + s.tail), (-21.0, -28.0 + s.tail)], &k.b, 2.4);
    k.legs(s, -8.5, 4.5, -8.0, &k.a, Some(&k.b));
    k.ell_o(-1.5, -11.5, 11.0, 5.2, &k.a);
    k.poly_o(&[(4.0, -23.0), (3.6, -32.5), (10.0, -26.5)], &k.b);
    k.poly_o(&[(11.5, -26.5), (17.6, -32.5), (17.4, -22.5)], &k.b);
    k.ell_o(10.5, -20.5, 7.4, 6.8, &k.a);
    k.ell(12.0, -18.6, 4.9, 4.7, &k.b);
    k.eyes(s, 8.2, 14.0, -21.0, 1.9, Some(&k.c));
}

fn tabby(k: &Pen, s: &Pose) {
    k.tail([(-10.0, -11.0), (-21.0, -13.0), (-22.0, -24.0 + s.tail), (-15.0, -27.0 + s.tail)], &k.a, 4.0);
    k.line((-19.5, -19.0 + s.tail * 0.6), (-16.6, -17.6 + s.tail * 0.6), &k.b, 1.6);
    k.line((-19.4, -24.0 + s.tail), (-16.6, -23.0 + s.tail), &k.b, 1.6);
    k.legs(s, -8.5, 4.5, -7.0, &k.a, Some(&k.c));
    k.box_o(-12.5, -17.5, 22.5, 12.0, 5.8, &k.a);
    for x in [-8.5, -4.5, -0.5] {
        k.line((x, -16.6), (x - 0.8, -11.2), &k.b, 2.0);
    }
    k.poly_o(&[(2.4, -23.5), (4.0, -31.5), (9.2, -26.5)], &k.a);
    k.poly_o(&[(9.8, -26.5), (15.0, -31.5), (16.6, -23.0)], &k.a);
    k.ell_o(9.5, -20.0, 8.4, 7.8, &k.a);
    k.ell(11.0, -16.2, 4.4, 2.9, &k.c);
    for (x, len) in [(7.0, 3.0), (9.6, 3.9), (12.2, 3.0)] {
        k.line((x, -26.6), (x, -26.6 + len), &k.b, 1.4);
    }
    k.line((2.2, -18.8), (4.8, -18.2), &k.b, 1.3);
    k.eyes(s, 7.0, 13.0, -20.2, 1.7, None);
    k.ell(11.2, -17.2, 0.9, 0.7, &k.b);
}

fn tuxedo(k: &Pen, s: &Pose) {
    k.tail([(-10.0, -11.0), (-20.0, -13.0), (-22.0, -24.0 + s.tail), (-16.0, -28.0 + s.tail)], &k.a, 3.4);
    k.ell(-16.2, -27.6 + s.tail, 1.8, 1.8, &k.b);
    k.legs(s, -8.5, 4.5, -7.5, &k.a, Some(&k.b));
    k.box_o(-12.0, -17.5, 22.0, 11.5, 5.6, &k.a);
    k.poly(&[(4.0, -14.5), (9.6, -14.5), (9.2, -8.4), (6.6, -6.8)], &k.b);
    k.poly_o(&[(2.4, -23.5), (4.0, -31.5), (9.2, -26.5)], &k.a);
    k.poly_o(&[(9.8, -26.5), (15.0, -31.5), (16.6, -23.0)], &k.a);
    k.ell_o(9.5, -20.5, 8.0, 7.6, &k.a);
    k.poly(&[(10.4, -25.5), (13.6, -16.0), (7.4, -16.0)], &k.b);
    k.ell(10.5, -16.4, 4.4, 2.8, &k.b);
    k.poly(&[(9.6, -12.2), (5.4, -14.4), (5.4, -10.0)], &k.c);
    k.poly(&[(9.6, -12.2), (13.8, -14.4), (13.8, -10.0)], &k.c);
    k.ell(9.6, -12.2, 1.2, 1.2, &k.c);
    if let Ok(iris) = make_brush(k.rt, hex_cf(0xf5c451, 1.0)) {
        k.eyes(s, 6.6, 14.0, -20.6, 1.8, Some(&iris));
    }
    k.ell(10.6, -17.6, 0.9, 0.7, &k.dark);
}

fn persian(k: &Pen, s: &Pose) {
    let puffs = [(-13.0, -13.0, 3.6), (-16.0, -18.0 + s.tail * 0.5, 4.4), (-15.0, -24.0 + s.tail, 4.0)];
    for (x, y, r) in puffs {
        k.ell_o(x, y, r, r, &k.a);
    }
    for (x, y, r) in puffs {
        k.ell(x, y, r - 0.6, r - 0.6, &k.a);
    }
    k.legs(s, -8.5, 4.0, -5.0, &k.a, None);
    let coat = [(-9.0, -9.0, 5.0), (-3.5, -7.6, 5.0), (2.5, -7.8, 5.0), (7.0, -10.0, 4.6), (-7.5, -14.0, 5.0), (-0.5, -14.5, 5.5)];
    for (x, y, r) in coat {
        k.ell_o(x, y, r, r, &k.a);
    }
    for (x, y, r) in coat {
        k.ell(x, y, r - 0.55, r - 0.55, &k.a);
    }
    k.poly_o(&[(0.8, -25.0), (2.4, -30.6), (7.0, -27.6)], &k.a);
    k.poly_o(&[(10.0, -27.6), (14.6, -30.6), (16.2, -25.0)], &k.a);
    let face = [(8.5, -20.0, 9.0, 7.8), (1.4, -17.4, 3.4, 3.4), (15.6, -17.4, 3.4, 3.4)];
    for (x, y, rx, ry) in face {
        k.ell_o(x, y, rx, ry, &k.a);
    }
    for (x, y, rx, ry) in face {
        k.ell(x, y, rx - 0.55, ry - 0.55, &k.a);
    }
    k.ell(8.8, -16.2, 4.6, 2.9, &k.b);
    k.ell(8.8, -18.4, 1.1, 0.8, &k.o);
    k.eyes(s, 4.8, 12.6, -20.0, 2.2, Some(&k.c));
}

fn sphynx(k: &Pen, s: &Pose) {
    k.tail([(-9.0, -11.0), (-18.0, -8.0), (-22.0, -20.0 + s.tail), (-17.0, -27.0 + s.tail)], &k.a, 1.5);
    k.legs(s, -8.0, 4.0, -8.0, &k.a, None);
    k.ell_o(-1.5, -11.4, 10.4, 5.4, &k.a);
    for x in [-5.0, -2.0, 1.0] {
        k.line((x, -15.8), (x + 1.2, -12.8), &k.b, 0.9);
    }
    for (outer, inner) in [
        ([(3.0, -21.0), (-0.6, -33.0), (9.0, -25.5)], [(3.6, -23.4), (1.6, -30.2), (7.2, -25.8)]),
        ([(10.6, -25.5), (19.8, -33.0), (17.0, -20.5)], [(12.6, -25.8), (17.8, -30.2), (16.0, -23.2)]),
    ] {
        k.poly_o(&outer, &k.a);
        k.poly(&inner, &k.b);
    }
    k.poly_o(&[(3.2, -22.0), (5.6, -26.0), (14.2, -26.0), (16.6, -22.0), (15.0, -17.0), (11.6, -13.8), (8.2, -13.8), (4.8, -17.0)], &k.a);
    for y in [-24.4, -23.0] {
        k.line((7.8, y), (12.0, y), &k.b, 0.8);
    }
    k.eyes(s, 7.0, 13.0, -19.8, 2.1, Some(&k.c));
    k.ell(10.0, -16.6, 1.0, 0.7, &k.b);
}

fn munchkin(k: &Pen, s: &Pose) {
    k.tail([(-13.0, -7.5), (-22.0, -8.0), (-23.0, -18.0 + s.tail), (-17.0, -21.0 + s.tail)], &k.a, 4.0);
    k.legs(s, -11.0, 3.0, -4.0, &k.a, Some(&k.b));
    k.box_o(-15.0, -12.5, 25.0, 10.2, 5.0, &k.a);
    k.ell(-2.0, -4.6, 8.0, 1.8, &k.b);
    k.ell(-8.0, -10.0, 4.0, 2.0, &k.c);
    k.poly_o(&[(1.4, -18.5), (2.6, -26.4), (8.4, -21.8)], &k.a);
    k.poly_o(&[(9.6, -21.8), (15.4, -26.4), (16.6, -18.5)], &k.c);
    k.ell_o(9.0, -14.8, 9.0, 8.0, &k.a);
    k.ell(10.0, -11.2, 4.8, 3.0, &k.b);
    k.eyes(s, 5.8, 13.0, -15.2, 2.0, None);
    k.ell(9.8, -12.6, 0.9, 0.7, &k.o);
}

fn fold(k: &Pen, s: &Pose) {
    k.tail([(-10.0, -10.0), (-20.0, -11.0), (-22.0, -20.0 + s.tail), (-17.0, -24.0 + s.tail)], &k.a, 4.6);
    k.legs(s, -8.5, 4.0, -6.0, &k.a, None);
    k.box_o(-12.5, -17.0, 22.0, 12.4, 6.2, &k.a);
    k.ell_o(8.5, -19.6, 9.6, 8.8, &k.a);
    // Ears folded forward over the forehead
    k.poly_o(&[(0.4, -23.8), (3.0, -28.2), (7.6, -26.8), (4.4, -22.8)], &k.b);
    k.poly_o(&[(16.6, -23.8), (14.0, -28.2), (9.4, -26.8), (12.6, -22.8)], &k.b);
    k.eyes(s, 4.9, 12.7, -18.8, 2.7, Some(&k.c));
    k.ell(8.8, -15.4, 1.1, 0.8, &k.o);
    k.line((8.8, -14.6), (7.2, -13.6), &k.o, 0.9);
    k.line((8.8, -14.6), (10.4, -13.6), &k.o, 0.9);
}

fn bengal(k: &Pen, s: &Pose) {
    k.tail([(-10.0, -11.0), (-22.0, -11.0), (-20.0, -22.0 + s.tail), (-24.0, -26.0 + s.tail)], &k.a, 3.4);
    k.ell(-23.2, -25.0 + s.tail, 2.0, 2.0, &k.b);
    k.ell(-19.0, -14.4 + s.tail * 0.2, 1.3, 1.3, &k.b);
    k.legs(s, -9.0, 5.0, -8.0, &k.a, Some(&k.b));
    k.box_o(-13.0, -17.0, 23.5, 10.6, 5.2, &k.a);
    for (x, y, r) in [(-9.0, -13.4, 2.1), (-4.4, -10.0, 1.8), (-3.6, -14.4, 1.7), (1.0, -11.8, 2.0), (-9.6, -9.0, 1.2)] {
        k.ell(x, y, r + 0.2, r, &k.b);
        k.ell(x + 0.2, y + 0.1, r * 0.5, r * 0.45, &k.c);
    }
    k.poly_o(&[(3.4, -23.0), (5.4, -30.4), (9.8, -26.0)], &k.a);
    k.poly_o(&[(10.6, -26.0), (15.4, -30.4), (17.0, -22.4)], &k.a);
    k.ell_o(10.2, -20.0, 7.8, 7.0, &k.a);
    k.ell(12.0, -16.8, 3.8, 2.6, &k.c);
    for x in [7.2, 10.0, 12.8] {
        k.ell(x, -24.6, 0.9, 1.4, &k.b);
    }
    k.line((3.4, -18.4), (6.0, -17.4), &k.b, 1.3);
    if let Ok(iris) = make_brush(k.rt, hex_cf(0x9ccc4a, 1.0)) {
        k.eyes(s, 7.8, 13.8, -20.4, 1.8, Some(&iris));
    }
    k.ell(12.4, -17.8, 0.9, 0.7, &k.b);
}

fn neko(k: &Pen, s: &Pose) {
    let wave = (s.t * 4.2).sin() * 1.8;
    k.ell_o(-10.0, -5.0, 3.2, 3.2, &k.a);
    k.ell_o(0.0, -9.6, 10.0, 9.2, &k.a);
    k.ell_o(-4.6 + s.stride * 0.7, -1.9, 3.6, 1.8, &k.a);
    k.ell_o(5.0 - s.stride * 0.7, -1.9, 3.6, 1.8, &k.a);
    for (dx, x) in [(-1.0f32, -4.2f32), (1.0, 7.8)] {
        k.poly_o(&[(x - 3.6, -25.5), (x + dx * 1.6, -32.4), (x + 3.6, -25.5)], &k.a);
        k.poly(&[(x - 1.8, -26.5), (x + dx * 1.2, -30.4), (x + 1.8, -26.5)], &k.b);
    }
    k.ell_o(1.8, -21.8, 9.6, 7.8, &k.a);
    // Beckoning paw
    for (br, w) in [(&k.o, 6.2), (&k.a, 4.2)] {
        k.line((9.0, -11.5), (13.4, -23.5 + wave), br, w);
    }
    k.ell_o(13.2, -25.2 + wave, 3.0, 3.0, &k.a);
    k.ell(13.2, -24.9 + wave, 1.3, 1.2, &k.b);
    unsafe { k.rt.FillRoundedRectangle(&rrf(-6.0, -14.8, 15.2, 2.6, 1.3), &k.b) }
    k.ell_o(1.8, -8.6, 3.6, 4.4, &k.c);
    k.line((1.8, -10.8), (1.8, -6.6), &k.o, 1.0);
    k.eyes(s, -2.2, 5.8, -22.0, 1.7, None);
    k.ell(1.9, -19.8, 1.0, 0.7, &k.b);
    k.line((-6.2, -19.6), (-3.6, -19.8), &k.o, 0.7);
    k.line((7.4, -19.8), (10.0, -19.6), &k.o, 0.7);
}

fn astro(k: &Pen, s: &Pose) {
    k.tail([(-12.0, -11.0), (-20.0, -9.0), (-23.0, -17.0 + s.tail), (-19.0, -23.0 + s.tail)], &k.a, 3.0);
    k.box_o(-14.0, -20.0, 9.0, 11.0, 2.2, &k.b);
    k.legs(s, -8.5, 3.5, -7.0, &k.a, Some(&k.b));
    k.box_o(-10.5, -17.5, 20.0, 12.4, 5.0, &k.a);
    unsafe {
        k.rt.FillRectangle(&rf(-3.0, -17.0, 2.6, 11.4), &k.b);
        k.rt.FillRoundedRectangle(&rrf(1.4, -11.4, 5.0, 3.6, 1.0), &k.o);
    }
    k.ell(3.0, -9.6, 0.8, 0.8, &k.b);
    k.poly(&[(3.6, -22.0), (4.8, -28.2), (9.0, -25.0)], &k.c);
    k.poly(&[(10.0, -25.0), (14.2, -28.2), (15.4, -22.0)], &k.c);
    k.ell(9.5, -19.8, 6.6, 6.0, &k.c);
    k.eyes(s, 7.2, 12.4, -20.0, 1.6, None);
    k.ell(9.9, -17.4, 0.9, 0.6, &k.dark);
    if let (Ok(glass), Ok(shine)) = (make_brush(k.rt, hex_cf(0xa9d8f0, 0.24)), make_brush(k.rt, hex_cf(0xffffff, 0.75))) {
        k.ell(9.5, -20.6, 10.0, 10.0, &glass);
        unsafe { k.rt.DrawEllipse(&el(9.5, -20.6, 10.0, 10.0), &k.a, 2.0, None) }
        unsafe { k.rt.DrawEllipse(&el(9.5, -20.6, 11.0, 11.0), &k.o, 0.7, None) }
        k.line((14.4, -27.0), (16.4, -23.8), &shine, 1.5);
    }
    k.line((-9.6, -20.0), (-9.6, -25.0), &k.o, 1.1);
    if let Ok(lamp) = make_brush(k.rt, hex_cf(0xff5a4f, if (s.t * 2.4).sin() > 0.0 { 1.0 } else { 0.4 })) {
        k.ell(-9.6, -25.8, 1.6, 1.6, &lamp);
    }
}

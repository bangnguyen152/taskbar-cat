#[derive(Debug, Clone, Copy)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn hex(v: u32, a: f32) -> Self {
        Self {
            r: ((v >> 16) & 0xff) as f32 / 255.0,
            g: ((v >> 8) & 0xff) as f32 / 255.0,
            b: (v & 0xff) as f32 / 255.0,
            a,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CatPalette {
    pub name: &'static str,
    pub a: Rgba,
    pub b: Rgba,
    pub c: Rgba,
    pub o: Rgba,
}

#[derive(Debug, Clone, Copy)]
pub struct CatStyle {
    pub id: &'static str,
    pub name: &'static str,
    pub accent: u32,
    pub dark_accent: u32,
    pub word: &'static str,
    pub pals: [CatPalette; 5],
}

#[derive(Debug, Clone, Copy)]
pub struct CatRig {
    pub hx: f32,
    pub hy: f32,
    pub hw: f32,
    pub ex: f32,
    pub ey: f32,
    pub es: f32,
    pub nx: f32,
    pub ny: f32,
    pub nw: f32,
    pub ear_x: f32,
    pub ear_y: f32,
    pub lantern_x: f32,
    pub lantern_y: f32,
    pub profile: bool,
}

const fn p(name: &'static str, a: u32, b: u32, c: u32, o: u32) -> CatPalette {
    CatPalette {
        name,
        a: Rgba::hex(a, 1.0),
        b: Rgba::hex(b, 1.0),
        c: Rgba::hex(c, 1.0),
        o: Rgba::hex(o, 1.0),
    }
}

const fn pa(name: &'static str, a: u32, aa: f32, b: u32, ba: f32, c: u32) -> CatPalette {
    CatPalette {
        name,
        a: Rgba::hex(a, aa),
        b: Rgba::hex(b, ba),
        c: Rgba::hex(c, 1.0),
        o: Rgba::hex(0x0f172a, 1.0),
    }
}

pub const STYLES: [CatStyle; 25] = [
    CatStyle {
        id: "pixel",
        name: "Hạt Điểm",
        accent: 0xd96426,
        dark_accent: 0xf18d47,
        word: "meo~",
        pals: [
            p("Mướp Cam", 0xea8532, 0xb85416, 0xffe8cc, 0x261a12),
            p("Tam Thể", 0xf7f3eb, 0xe07a2c, 0x33363b, 0x232426),
            p("Mực Mun", 0x2d3238, 0x1a1e22, 0x484f57, 0x0e1012),
            p("Bò Sữa", 0xf4f6f8, 0x2a3036, 0xffffff, 0x1c2024),
            p("Xám Anh", 0x8e9ba6, 0x64707a, 0xd2dae0, 0x242b30),
        ],
    },
    CatStyle {
        id: "fluent",
        name: "Fluent",
        accent: 0x0067c0,
        dark_accent: 0x60cdff,
        word: "meo~",
        pals: [
            p("Cam Mượt", 0xee9240, 0xbc641c, 0x0067c0, 0x111827),
            p("Xanh Khói", 0x6b8eae, 0x456380, 0xe06d53, 0x111827),
            p("Mun Bóng", 0x273142, 0x131924, 0x60cdff, 0x111827),
            p("Kem Sữa", 0xf0e5d5, 0xb59d7f, 0x0f7b0f, 0x111827),
            p("Bạc Hà", 0x589e90, 0x396d63, 0xf59e0b, 0x111827),
        ],
    },
    CatStyle {
        id: "chibi",
        name: "Mũm Mĩm",
        accent: 0xe0644a,
        dark_accent: 0xf8967d,
        word: "meo~",
        pals: [
            p("Bánh Mì", 0xf7a467, 0x6b3b22, 0xf6869e, 0x6b3b22),
            p("Mochi Sữa", 0xfff7ef, 0x6d584f, 0xf8a0b2, 0x6d584f),
            p("Dâu Tây", 0xf7b2c3, 0x783c4b, 0xef6e8d, 0x783c4b),
            p("Matcha", 0xa8d0a1, 0x3a5736, 0xf398ad, 0x3a5736),
            p("Khoai Môn", 0xc5b1e2, 0x4d3c69, 0xf49abc, 0x4d3c69),
        ],
    },
    CatStyle {
        id: "ink",
        name: "Nét Mực",
        accent: 0xb83227,
        dark_accent: 0xe05a4d,
        word: "印",
        pals: [
            p("Mực Tàu", 0x1f1d1a, 0xece7dc, 0xb83227, 0x1f1d1a),
            p("Giấy Dó", 0xdfd6c5, 0x4a4339, 0xb83227, 0x4a4339),
            p("Ô Long", 0x9f724d, 0x8c6240, 0xc94a3c, 0x4a3525),
            p("Xám Đá", 0x7e8790, 0x616a73, 0xb83227, 0x334155),
            p("Đỏ Son", 0xb83227, 0xc94b40, 0xf5e6c8, 0x7f1d1d),
        ],
    },
    CatStyle {
        id: "glow",
        name: "Glow",
        accent: 0x0d9488,
        dark_accent: 0x2dd4bf,
        word: "♥",
        pals: [
            p("Ngọc Lam", 0x16242d, 0x2dd4bf, 0x99f6e4, 0x2dd4bf),
            p("Băng Xanh", 0x172336, 0x38bdf8, 0xbae6fd, 0x38bdf8),
            p("Hổ Phách", 0x2a2117, 0xfbbf24, 0xfef08a, 0xfbbf24),
            p("San Hô", 0x2d1c24, 0xfb7185, 0xfecdd3, 0xfb7185),
            p("Tím Mờ", 0x221a31, 0xa78bfa, 0xddd6fe, 0xa78bfa),
        ],
    },
    CatStyle {
        id: "origami",
        name: "Giấy Gấp",
        accent: 0xe11d48,
        dark_accent: 0xfb7185,
        word: "sột~",
        pals: [
            p("Hồng Hạc", 0xf43f5e, 0xbe123c, 0xfda4af, 0x0f172a),
            p("Washi", 0xf8fafc, 0x94a3b8, 0xe2e8f0, 0x0f172a),
            p("Chàm", 0x3b82f6, 0x1d4ed8, 0x93c5fd, 0x0f172a),
            p("Vàng Mơ", 0xfbbf24, 0xd97706, 0xfde68a, 0x0f172a),
            p("Ngọc Bích", 0x10b981, 0x047857, 0x6ee7b7, 0x0f172a),
        ],
    },
    CatStyle {
        id: "water",
        name: "Màu Nước",
        accent: 0x7c3aed,
        dark_accent: 0xc4b5fd,
        word: "êm~",
        pals: [
            pa("Oải Hương", 0xa78bfa, 0.85, 0xf472b6, 0.55, 0x4c1d95),
            pa("Bình Minh", 0xfb923c, 0.85, 0xfbbf24, 0.55, 0x7c2d12),
            pa("Biển Sương", 0x38bdf8, 0.82, 0x6ee7b7, 0.55, 0x0c4a6e),
            pa("Anh Đào", 0xf9a8d4, 0.88, 0xfed7aa, 0.60, 0x831843),
            pa("Khói Xanh", 0x94a3b8, 0.85, 0xa5b4fc, 0.55, 0x1e293b),
        ],
    },
    CatStyle {
        id: "crt",
        name: "CRT Dev",
        accent: 0x15803d,
        dark_accent: 0x4ade80,
        word: "ACK!",
        pals: [
            p("Phosphor", 0x4ade80, 0x15803d, 0x07100a, 0x15803d),
            p("Hổ Phách", 0xfbbf24, 0xb45309, 0x1a1103, 0xb45309),
            p("Cyan", 0x22d3ee, 0x0e7490, 0x04171c, 0x0e7490),
            p("Synth", 0xf472b6, 0xbe185d, 0x1a0612, 0xbe185d),
            p("Mono", 0xe2e8f0, 0x475569, 0x0f172a, 0x475569),
        ],
    },
    CatStyle {
        id: "nordic",
        name: "Bắc Âu",
        accent: 0x52796f,
        dark_accent: 0x84a98c,
        word: "ấm~",
        pals: [
            p("Gỗ Sồi", 0xb08968, 0x7f5539, 0x52796f, 0x111827),
            p("Xám Đá", 0x8d99ae, 0x5c677d, 0xc87d55, 0x111827),
            p("Tuyết Mờ", 0xe5e5e0, 0xb5b5ae, 0x52796f, 0x111827),
            p("Rêu Rừng", 0x52796f, 0x354f52, 0xddb892, 0x111827),
            p("Đất Nung", 0xb5654d, 0x8a4632, 0xe9edc9, 0x111827),
        ],
    },
    CatStyle {
        id: "plush",
        name: "Len Bông",
        accent: 0xb85d3b,
        dark_accent: 0xe6906c,
        word: "mềm~",
        pals: [
            p("Nâu Sữa", 0xd4a373, 0x6c4a2e, 0xfaedcd, 0x6c4a2e),
            p("Hồng Phấn", 0xe5989b, 0x6d3b3e, 0xffddd2, 0x6d3b3e),
            p("Xám Bông", 0xa8a29e, 0x44403c, 0xe7e5e4, 0x44403c),
            p("Kem Bơ", 0xede0d4, 0x7f5539, 0xffffff, 0x7f5539),
            p("Xanh Len", 0x8fa6c2, 0x334155, 0xe2e8f0, 0x334155),
        ],
    },
    CatStyle {
        id: "cad",
        name: "Bản Vẽ",
        accent: 0x0284c7,
        dark_accent: 0x7dd3fc,
        word: "OK!",
        pals: [
            p("Trắng CAD", 0xe0f2fe, 0x1d4ed8, 0x0284c7, 0x1d4ed8),
            p("Cyan CAD", 0x7dd3fc, 0x0284c7, 0x0369a1, 0x0284c7),
            p("Vàng Nét", 0xfde047, 0xb45309, 0x854d0e, 0xb45309),
            p("Cam Gióng", 0xfdba74, 0xc2410c, 0x9a3412, 0xc2410c),
            p("Xanh Chuẩn", 0x86efac, 0x15803d, 0x166534, 0x15803d),
        ],
    },
    CatStyle {
        id: "story",
        name: "Cổ Tích",
        accent: 0xa66c1a,
        dark_accent: 0xf0c068,
        word: "♪",
        pals: [
            p("Phù Thủy", 0x2d2638, 0xa66c1a, 0xf0c068, 0x1e1b26),
            p("Hạt Dẻ", 0x9c6644, 0x3d5a80, 0xffd166, 0x3d5a80),
            p("Sao Băng", 0x4a4e69, 0x9a8c98, 0xf2e9e4, 0x22223b),
            p("Rừng Sâu", 0x3a5a40, 0xbc6c25, 0xfefae0, 0x283618),
            p("Bóng Đêm", 0x1e1b26, 0x7c3aed, 0xfde047, 0x1e1b26),
        ],
    },
    CatStyle {
        id: "crystal",
        name: "Pha Lê",
        accent: 0x0284c7,
        dark_accent: 0x7dd3fc,
        word: "keng",
        pals: [
            pa("Thủy Tinh", 0x7dd3fc, 0.68, 0xc084fc, 0.50, 0x0284c7),
            pa("Băng Tuyết", 0xf0f9ff, 0.85, 0x93c5fd, 0.45, 0x38bdf8),
            pa("Thạch Anh", 0xf9a8d4, 0.70, 0xc4b5fd, 0.50, 0xdb2777),
            pa("Lục Bảo", 0x6ee7b7, 0.68, 0x38bdf8, 0.45, 0x059669),
            pa("Hổ Phách", 0xfde047, 0.64, 0xfb923c, 0.45, 0xd97706),
        ],
    },
    CatStyle {
        id: "comic",
        name: "Comic",
        accent: 0xdc2626,
        dark_accent: 0xff5c5c,
        word: "MEO!",
        pals: [
            p("Vàng Pop", 0xffde59, 0xff4d4d, 0x111111, 0x111111),
            p("Đỏ Siêu", 0xff5c5c, 0x38bdf8, 0x111111, 0x111111),
            p("Xanh Pop", 0x38bdf8, 0xffde59, 0x111111, 0x111111),
            p("Mực Đen", 0xffffff, 0xff4d4d, 0x111111, 0x111111),
            p("Hồng Pop", 0xf472b6, 0xfde047, 0x111111, 0x111111),
        ],
    },
    CatStyle {
        id: "clay",
        name: "Đất Sét",
        accent: 0x6366f1,
        dark_accent: 0xa5b4fc,
        word: "bóp~",
        pals: [
            p("Indigo", 0xa5b4fc, 0x6366f1, 0x4338ca, 0x1e1b4b),
            p("Đào Kem", 0xfed7aa, 0xfb923c, 0xc2410c, 0x431407),
            p("Hồng Sữa", 0xfbcfe8, 0xf472b6, 0xbe185d, 0x500724),
            p("Bạc Hà", 0xa7f3d0, 0x34d399, 0x047857, 0x064e3b),
            p("Mây Xám", 0xf1f5f9, 0xcbd5e1, 0x64748b, 0x1e293b),
        ],
    },
    CatStyle {
        id: "siamese",
        name: "Mèo Xiêm",
        accent: 0x2f6f9f,
        dark_accent: 0x8cc4ea,
        word: "ngao~",
        pals: [
            p("Seal Point", 0xf3e6d2, 0x4b3226, 0x5aa9e6, 0x6b5344),
            p("Blue Point", 0xeceff1, 0x64748b, 0x60a5fa, 0x56606e),
            p("Lilac", 0xf4ecee, 0xa58d97, 0x7cb7ea, 0x85707a),
            p("Lửa Cam", 0xfbeedb, 0xd9793a, 0x5aa9e6, 0xa05a2c),
            p("Socola", 0xf1e0cd, 0x7a4a30, 0x6fb6e8, 0x6a4a38),
        ],
    },
    CatStyle {
        id: "tabby",
        name: "Mướp Vằn",
        accent: 0xa65a16,
        dark_accent: 0xeba964,
        word: "rừ rừ",
        pals: [
            p("Mướp Vàng", 0xe8a04e, 0xa85a1c, 0xfff1dc, 0x6e3c16),
            p("Mướp Xám", 0xa3a8a6, 0x545c5c, 0xf0f2f1, 0x3a4040),
            p("Mướp Nâu", 0xa98258, 0x5a3d25, 0xecdcc4, 0x3f2c1c),
            p("Mướp Bạc", 0xcfd4d8, 0x747d86, 0xffffff, 0x4d555d),
            p("Mướp Kem", 0xf2d9b4, 0xcf9f68, 0xfffaf0, 0x8d673c),
        ],
    },
    CatStyle {
        id: "tuxedo",
        name: "Vest Đen",
        accent: 0xb3261e,
        dark_accent: 0xff8a80,
        word: "kính chào",
        pals: [
            p("Nơ Đỏ", 0x23262b, 0xf7f7f5, 0xd9342b, 0x8b939c),
            p("Nơ Vàng", 0x23262b, 0xf7f7f5, 0xe6b325, 0x8b939c),
            p("Vest Xám", 0x5c6570, 0xf7f7f5, 0x2f7dd1, 0xb4bcc4),
            p("Vest Nâu", 0x4f3627, 0xf8efe2, 0x2f9e6e, 0xa88a72),
            p("Vest Xanh", 0x25395c, 0xf4f7fb, 0xef8354, 0x8ba0c4),
        ],
    },
    CatStyle {
        id: "persian",
        name: "Ba Tư",
        accent: 0x8a5a3c,
        dark_accent: 0xe3b893,
        word: "hừm~",
        pals: [
            p("Trắng Tuyết", 0xfbfaf7, 0xf0ebe2, 0xe39a2d, 0xa89f92),
            p("Kem", 0xf3dfc0, 0xfbf1e0, 0xc8702a, 0xa5835a),
            p("Khói", 0x8c949c, 0xc3c9ce, 0xf0b030, 0x4c535a),
            p("Gừng", 0xdd8d48, 0xf6d4ae, 0x5a9a4a, 0x85481d),
            p("Đen Than", 0x33363c, 0x565b63, 0xf0a52c, 0x8f969e),
        ],
    },
    CatStyle {
        id: "sphynx",
        name: "Không Lông",
        accent: 0xa34f5f,
        dark_accent: 0xf0a5b2,
        word: "lạnh~",
        pals: [
            p("Hồng Da", 0xf0c4b8, 0xd99385, 0x4fa3c7, 0xa0655a),
            p("Xám Voi", 0xb9b0b2, 0x8f8387, 0x9ccc4a, 0x625a5e),
            p("Nâu Đất", 0xc79a7e, 0x9f6f54, 0xe6b325, 0x6f4a36),
            p("Đốm Đen", 0x6b6063, 0x8f7f83, 0xf0b030, 0xb7a9ad),
            p("Oải Hương", 0xd8c3dd, 0xb08fba, 0x4fb0a5, 0x7d6288),
        ],
    },
    CatStyle {
        id: "munchkin",
        name: "Chân Ngắn",
        accent: 0xb0641a,
        dark_accent: 0xf2b56b,
        word: "lạch bạch",
        pals: [
            p("Tam Thể", 0xf8f2e8, 0xffffff, 0xdd8038, 0x6a5644),
            p("Cam Trắng", 0xeda35a, 0xfff4e4, 0xd5803a, 0x7a4718),
            p("Xám Trắng", 0x9aa5ae, 0xf3f5f6, 0x6f7b85, 0x454f57),
            p("Nâu Sữa", 0xb98c68, 0xf3e4d2, 0x8f6443, 0x573c28),
            p("Đen Trắng", 0x383c42, 0xf3f4f5, 0x5b616a, 0x969da5),
        ],
    },
    CatStyle {
        id: "fold",
        name: "Tai Cụp",
        accent: 0x55606e,
        dark_accent: 0xb8c5d6,
        word: "hử?",
        pals: [
            p("Xám Xanh", 0x9fb0c0, 0x8496a8, 0xe8a33a, 0x4f5d6b),
            p("Kem Vàng", 0xf1d7ad, 0xdfba82, 0xc9762b, 0x8f6b3a),
            p("Trắng", 0xf8f8f6, 0xe3e4e3, 0x5aa9e6, 0x8d9296),
            p("Nâu Hạt", 0xa97f5e, 0x8d6546, 0xe6b325, 0x573a26),
            p("Bạc", 0xccd1d6, 0xb1b8bf, 0x6fae58, 0x656d75),
        ],
    },
    CatStyle {
        id: "bengal",
        name: "Báo Hoa",
        accent: 0x9a5b12,
        dark_accent: 0xeab158,
        word: "gàoo",
        pals: [
            p("Vàng Báo", 0xe2a550, 0x4d2f18, 0xf8dcae, 0x5b3a1c),
            p("Báo Tuyết", 0xe9e3da, 0x6b6259, 0xfdfcfa, 0x7a7168),
            p("Báo Bạc", 0xc4c9cd, 0x3f464d, 0xeef1f3, 0x4d545b),
            p("Báo Than", 0x5f6268, 0x26282c, 0x8f949b, 0xa2a8af),
            p("Báo Đỏ", 0xd27a42, 0x5a2a16, 0xf6cfa8, 0x632f18),
        ],
    },
    CatStyle {
        id: "neko",
        name: "Thần Tài",
        accent: 0xc02a20,
        dark_accent: 0xff8f7f,
        word: "phát tài",
        pals: [
            p("Trắng Tài Lộc", 0xfdfcf8, 0xd8322a, 0xf2c037, 0x7a5a4a),
            p("Vàng Kim", 0xf4c843, 0xc5281f, 0xfff0b0, 0x8a6312),
            p("Đen Trừ Tà", 0x2f3136, 0xd8322a, 0xf2c037, 0x9aa0a8),
            p("Hồng Duyên", 0xf8c6d0, 0xc8375c, 0xf6d668, 0x9b5566),
            p("Xanh Học Vấn", 0x8fc3a6, 0xc5442c, 0xf6d668, 0x3f6b52),
        ],
    },
    CatStyle {
        id: "astro",
        name: "Phi Hành",
        accent: 0x3b5bb5,
        dark_accent: 0xa3b8f5,
        word: "alo alo",
        pals: [
            p("Trắng NASA", 0xeef1f5, 0xe0632f, 0xeda24e, 0x59636f),
            p("Cam Phóng", 0xef8a3c, 0xf6f3ec, 0x8d959d, 0x7d421a),
            p("Xanh Đêm", 0x3f5688, 0xf0c24b, 0xf3e2c6, 0xa9b9dc),
            p("Bạc Trăng", 0xc5ccd4, 0x3f78c9, 0x3c4046, 0x545d68),
            p("Hồng Sao", 0xf0b9cc, 0x7a5bb8, 0xfbf4ea, 0x8b5a74),
        ],
    },
];

pub fn get_cat_rig(style_id: &str) -> CatRig {
    match style_id {
        "pixel" => CatRig { hx: 9.5, hy: -22.5, hw: 13.0, ex: 9.5, ey: -16.8, es: 5.0, nx: 8.5, ny: -10.8, nw: 11.5, ear_x: 14.5, ear_y: -24.2, lantern_x: -15.0, lantern_y: -17.0, profile: false },
        "origami" => CatRig { hx: 10.0, hy: -24.2, hw: 13.0, ex: 11.0, ey: -20.0, es: 6.0, nx: 8.0, ny: -13.5, nw: 10.5, ear_x: 15.0, ear_y: -26.5, lantern_x: -14.0, lantern_y: -17.0, profile: false },
        "crt" => CatRig { hx: 11.0, hy: -24.0, hw: 13.5, ex: 11.0, ey: -19.5, es: 6.0, nx: 10.0, ny: -13.8, nw: 12.0, ear_x: 16.0, ear_y: -26.2, lantern_x: -14.0, lantern_y: -16.0, profile: false },
        "cad" => CatRig { hx: 9.0, hy: -26.8, hw: 14.0, ex: 9.5, ey: -20.0, es: 5.0, nx: 8.5, ny: -13.2, nw: 11.5, ear_x: 14.2, ear_y: -27.2, lantern_x: -14.0, lantern_y: -17.0, profile: false },
        "chibi" => CatRig { hx: 0.5, hy: -24.8, hw: 15.5, ex: 3.5, ey: -15.5, es: 9.0, nx: 2.5, ny: -8.2, nw: 13.0, ear_x: 8.8, ear_y: -25.8, lantern_x: -15.0, lantern_y: -16.0, profile: false },
        "clay" => CatRig { hx: 8.0, hy: -28.8, hw: 15.0, ex: 8.5, ey: -21.0, es: 6.0, nx: 7.5, ny: -13.0, nw: 12.5, ear_x: 13.5, ear_y: -28.5, lantern_x: -14.0, lantern_y: -17.0, profile: false },
        "ink" => CatRig { hx: 12.5, hy: -24.6, hw: 9.5, ex: 12.5, ey: -21.0, es: 0.0, nx: 10.0, ny: -13.5, nw: 8.5, ear_x: 15.2, ear_y: -26.5, lantern_x: -14.0, lantern_y: -17.0, profile: true },
        "siamese" => CatRig { hx: 10.5, hy: -26.4, hw: 12.5, ex: 11.1, ey: -21.0, es: 5.8, nx: 8.0, ny: -13.6, nw: 9.5, ear_x: 16.0, ear_y: -27.0, lantern_x: -14.0, lantern_y: -17.0, profile: false },
        "tabby" => CatRig { hx: 9.5, hy: -27.0, hw: 14.0, ex: 10.0, ey: -20.2, es: 6.0, nx: 8.5, ny: -12.8, nw: 12.0, ear_x: 15.0, ear_y: -27.5, lantern_x: -14.0, lantern_y: -17.0, profile: false },
        "tuxedo" => CatRig { hx: 9.5, hy: -27.2, hw: 13.5, ex: 10.3, ey: -20.6, es: 7.2, nx: 9.6, ny: -12.2, nw: 11.0, ear_x: 15.0, ear_y: -27.5, lantern_x: -14.0, lantern_y: -17.0, profile: false },
        "persian" => CatRig { hx: 8.5, hy: -27.0, hw: 16.0, ex: 8.7, ey: -20.0, es: 7.8, nx: 8.5, ny: -12.4, nw: 14.0, ear_x: 14.4, ear_y: -27.0, lantern_x: -14.0, lantern_y: -17.0, profile: false },
        "sphynx" => CatRig { hx: 9.9, hy: -25.6, hw: 12.0, ex: 10.0, ey: -19.8, es: 6.0, nx: 8.5, ny: -13.0, nw: 9.5, ear_x: 16.4, ear_y: -26.0, lantern_x: -14.0, lantern_y: -17.0, profile: false },
        "munchkin" => CatRig { hx: 9.0, hy: -22.0, hw: 15.0, ex: 9.4, ey: -15.2, es: 7.2, nx: 8.0, ny: -7.4, nw: 13.0, ear_x: 14.6, ear_y: -22.4, lantern_x: -14.0, lantern_y: -17.0, profile: false },
        "fold" => CatRig { hx: 8.5, hy: -27.4, hw: 16.0, ex: 8.8, ey: -18.8, es: 7.8, nx: 8.0, ny: -11.4, nw: 14.0, ear_x: 15.0, ear_y: -25.6, lantern_x: -14.0, lantern_y: -17.0, profile: false },
        "bengal" => CatRig { hx: 10.2, hy: -26.4, hw: 13.0, ex: 10.8, ey: -20.4, es: 6.0, nx: 8.5, ny: -13.2, nw: 11.0, ear_x: 15.6, ear_y: -26.6, lantern_x: -14.0, lantern_y: -17.0, profile: false },
        "neko" => CatRig { hx: 1.8, hy: -28.8, hw: 15.0, ex: 1.8, ey: -22.0, es: 8.0, nx: 1.6, ny: -13.5, nw: 14.0, ear_x: 8.6, ear_y: -28.0, lantern_x: -14.0, lantern_y: -17.0, profile: false },
        "astro" => CatRig { hx: 9.5, hy: -31.0, hw: 16.0, ex: 9.8, ey: -20.0, es: 5.2, nx: 7.5, ny: -11.4, nw: 12.0, ear_x: 16.0, ear_y: -28.5, lantern_x: -14.0, lantern_y: -17.0, profile: false },
        _ => CatRig { hx: 9.0, hy: -26.8, hw: 14.0, ex: 9.75, ey: -20.0, es: 5.5, nx: 8.5, ny: -13.8, nw: 11.5, ear_x: 14.2, ear_y: -27.2, lantern_x: -14.0, lantern_y: -17.0, profile: false },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_models_have_valid_rigs_no_clip_no_overlap() {
        assert_eq!(STYLES.len(), 25);
        let mut ids: Vec<_> = STYLES.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 25);
        let foot_y = 74.0f32;
        let max_jump_y = 12.0f32;
        for st in &STYLES {
            let rig = get_cat_rig(st.id);
            let scarf_gap = rig.ny - rig.ey;
            let hat_gap = rig.ey - rig.hy;
            let top_y = foot_y - max_jump_y + (rig.hy - 12.5);
            assert!(rig.hw > 0.0 && rig.nw > 0.0, "{} invalid width", st.id);
            assert!(scarf_gap >= 4.0, "{} scarf_gap={scarf_gap}", st.id);
            assert!(hat_gap >= 3.0, "{} hat_gap={hat_gap}", st.id);
            assert!(top_y >= 10.0, "{} top_y={top_y}", st.id);
        }
    }
}

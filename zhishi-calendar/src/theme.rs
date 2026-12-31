//! 设计令牌：颜色与文字样式，数值与 index.html 的 CSS 一一对应。

use windows_canvas::ColorF;

// ---------- CSS 变量 ----------
pub const TEXT: ColorF = ColorF::from_rgb8(0x1a, 0x1c, 0x1f);
pub const TEXT2: ColorF = ColorF::from_rgb8(0x5c, 0x62, 0x70);
pub const TEXT3: ColorF = ColorF::from_rgb8(0x8b, 0x91, 0x9c);
pub const ACCENT: ColorF = ColorF::from_rgb8(0x00, 0x67, 0xc0);
pub const ACCENT_SOFT: ColorF = ColorF::from_rgb8(0xe8, 0xf1, 0xfb);
pub const ACCENT_HOVER: ColorF = ColorF::from_rgb8(0x0a, 0x76, 0xd3);
pub const REST: ColorF = ColorF::from_rgb8(0xc4, 0x2b, 0x1c);
pub const WORK: ColorF = ColorF::from_rgb8(0x0f, 0x6c, 0xbd);
pub const TERM: ColorF = ColorF::from_rgb8(0x2e, 0x8b, 0x57);
pub const WHITE: ColorF = ColorF::from_rgb8(0xff, 0xff, 0xff);

// ---------- 面板 / 卡片 ----------
pub const PANEL_TOP: ColorF = ColorF::from_rgb8(0xfb, 0xfb, 0xfc);
pub const PANEL_BOTTOM: ColorF = ColorF::from_rgb8(0xf5, 0xf6, 0xf8);
pub const HAIR_RGB: (u8, u8, u8) = (0, 0, 0);

// ---------- 黄历 ----------
pub const AL_BADGE_A: ColorF = ColorF::from_rgb8(0xc8, 0x40, 0x2f);
pub const AL_BADGE_B: ColorF = ColorF::from_rgb8(0xa8, 0x32, 0x22);
pub const AL_ZHIXING_FG: ColorF = ColorF::from_rgb8(0x8a, 0x5a, 0x1a);
pub const AL_ZHIXING_BG: ColorF = ColorF::from_rgb8(0xfb, 0xf1, 0xdc);
pub const AL_YI_KEY: ColorF = ColorF::from_rgb8(0x3a, 0x9a, 0x5f);
pub const AL_JI_KEY: ColorF = ColorF::from_rgb8(0xcf, 0x4a, 0x38);
pub const AL_YI_BG: ColorF = ColorF::from_rgb8(0xec, 0xf6, 0xf0);
pub const AL_YI_FG: ColorF = ColorF::from_rgb8(0x1f, 0x6b, 0x40);
pub const AL_JI_BG: ColorF = ColorF::from_rgb8(0xfb, 0xee, 0xec);
pub const AL_JI_FG: ColorF = ColorF::from_rgb8(0xa5, 0x35, 0x25);
pub const CHIP_BG: ColorF = ColorF::from_rgb8(0xf1, 0xf3, 0xf5);

pub const OUT_NUM: ColorF = ColorF::from_rgb8(0xc0, 0xc6, 0xce);
pub const OUT_SUB: ColorF = ColorF::from_rgb8(0xcc, 0xd2, 0xd9);
pub const LIGHT_TEXT: ColorF = ColorF::from_rgb8(255, 255, 255);

// ---------- 悬停天气卡 ----------
pub const WXC_A: ColorF = ColorF::from_rgb8(0x43, 0xa6, 0xf4);
pub const WXC_B: ColorF = ColorF::from_rgb8(0x24, 0x84, 0xe2);
pub const WXC_C: ColorF = ColorF::from_rgb8(0x13, 0x67, 0xc9);

// ---------- 天气详情弹窗 ----------
pub const WXW_BG: ColorF = ColorF::from_rgb8(0x0e, 0x1c, 0x2a);
pub const WXW_HERO_TOP: ColorF = ColorF::from_rgb8(0x40, 0x68, 0x8b);
pub const WXW_HERO_MID: ColorF = ColorF::from_rgb8(0x26, 0x46, 0x5f);
pub const WXW_HERO_BOT: ColorF = ColorF::from_rgb8(0x15, 0x29, 0x3d);
pub const WXW_POP: ColorF = ColorF::from_rgb8(0x7c, 0xc4, 0xff);

// ---------- 设置 / 选择器 ----------
pub const PK_CELL_BG: ColorF = ColorF::from_rgb8(0xf4, 0xf6, 0xf8);
pub const CHIP_SOFT: ColorF = ColorF::from_rgb8(0xee, 0xf0, 0xf3);
pub const OPT_SEL_BG: ColorF = ColorF::from_rgb8(0xf7, 0xfb, 0xff);
pub const PLACEHOLDER: ColorF = ColorF::from_rgb8(0xa2, 0xa8, 0xb2);
pub const ABOUT_LOGO_A: ColorF = ColorF::from_rgb8(0xed, 0x4c, 0x34);
pub const ABOUT_LOGO_B: ColorF = ColorF::from_rgb8(0xc5, 0x26, 0x16);

/// rgba(r, g, b, a)，a 为 0..1。
pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> ColorF {
    ColorF::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a)
}

/// 黑色半透明（CSS `rgba(0,0,0,a)`）。
pub const fn black(a: f32) -> ColorF {
    ColorF::new(0.0, 0.0, 0.0, a)
}

/// 白色半透明。
pub const fn white(a: f32) -> ColorF {
    ColorF::new(1.0, 1.0, 1.0, a)
}

/// 两色线性混合（t=0 取 a，t=1 取 b）。
pub fn mix(a: ColorF, b: ColorF, t: f32) -> ColorF {
    let t = t.clamp(0.0, 1.0);
    ColorF::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

// ---------------------------------------------------------------------------
// 调色板（浅色 / 深色）：界面绘制统一走 `pal()`，随「外观」设置或系统主题切换。
// ---------------------------------------------------------------------------

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::Mutex;

static DARK: AtomicBool = AtomicBool::new(false);

pub fn set_dark(v: bool) {
    DARK.store(v, Ordering::Relaxed);
}

pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub text: ColorF,
    pub text2: ColorF,
    pub text3: ColorF,
    /// 强调色实心填充（今日格、主按钮等，配白字）
    pub accent: ColorF,
    pub accent_hover: ColorF,
    /// 强调色文字 / 图标（显示在面板与卡片底色上）
    pub accent_text: ColorF,
    pub accent_soft: ColorF,
    pub accent_soft_hover: ColorF,
    pub accent_border: ColorF,
    pub accent_border_strong: ColorF,
    pub accent_ring: ColorF,
    pub rest: ColorF,
    pub work: ColorF,
    pub term: ColorF,
    /// 卡片 / 弹层底色（浅色为纯白）
    pub surface: ColorF,
    pub surface_hover: ColorF,
    pub panel_top: ColorF,
    pub panel_bottom: ColorF,
    /// 深色模式下悬停叠加用白、浅色用黑
    pub dark: bool,
    pub al_zhixing_fg: ColorF,
    pub al_zhixing_bg: ColorF,
    pub al_yi_key: ColorF,
    pub al_yi_bg: ColorF,
    pub al_yi_fg: ColorF,
    pub al_ji_key: ColorF,
    pub al_ji_bg: ColorF,
    pub al_ji_fg: ColorF,
    pub chip_bg: ColorF,
    pub chip_soft: ColorF,
    pub chip_soft_hover: ColorF,
    pub out_num: ColorF,
    pub out_sub: ColorF,
    pub pk_cell_bg: ColorF,
    pub pk_cell_hover: ColorF,
    pub opt_sel_bg: ColorF,
    pub placeholder: ColorF,
    pub toggle_off: ColorF,
    pub radio_off: ColorF,
    pub about_logo_a: ColorF,
    pub about_logo_b: ColorF,
}

impl Palette {
    /// 悬停 / 按压叠加色（浅色：黑 + a；深色：白 + 略高一点的 a）
    pub fn hover(&self, a: f32) -> ColorF {
        if self.dark {
            white((a * 1.15).min(1.0))
        } else {
            black(a)
        }
    }

    /// 细分隔线 / 卡片描边（浅色：黑 + a；深色：白 + a*1.3）
    pub fn line(&self, a: f32) -> ColorF {
        if self.dark {
            white((a * 1.3).min(1.0))
        } else {
            black(a)
        }
    }

    /// 卡片投影
    pub fn shadow(&self, a: f32) -> ColorF {
        if self.dark {
            black((a * 3.0).min(1.0))
        } else {
            black(a)
        }
    }

    /// 弹层（选择器 / 建议框）投影
    pub fn pop_shadow(&self) -> ColorF {
        if self.dark {
            rgba(0, 0, 0, 0.55)
        } else {
            rgba(10, 25, 50, 0.18)
        }
    }
}

static LIGHT_PAL: Palette = Palette {
    text: TEXT,
    text2: TEXT2,
    text3: TEXT3,
    accent: ACCENT,
    accent_hover: ACCENT_HOVER,
    accent_text: ACCENT,
    accent_soft: ACCENT_SOFT,
    accent_soft_hover: ColorF::from_rgb8(0xdd, 0xe9, 0xf7),
    accent_border: ColorF::new(0.0, 0.4039, 0.7529, 0.42),
    accent_border_strong: ColorF::new(0.0, 0.4039, 0.7529, 0.55),
    accent_ring: ColorF::new(0.0, 0.4039, 0.7529, 0.12),
    rest: REST,
    work: WORK,
    term: TERM,
    surface: WHITE,
    surface_hover: ColorF::from_rgb8(0xf1, 0xf5, 0xfa),
    panel_top: PANEL_TOP,
    panel_bottom: PANEL_BOTTOM,
    dark: false,
    al_zhixing_fg: AL_ZHIXING_FG,
    al_zhixing_bg: AL_ZHIXING_BG,
    al_yi_key: AL_YI_KEY,
    al_yi_bg: AL_YI_BG,
    al_yi_fg: AL_YI_FG,
    al_ji_key: AL_JI_KEY,
    al_ji_bg: AL_JI_BG,
    al_ji_fg: AL_JI_FG,
    chip_bg: CHIP_BG,
    chip_soft: CHIP_SOFT,
    chip_soft_hover: ColorF::from_rgb8(0xe2, 0xec, 0xf8),
    out_num: OUT_NUM,
    out_sub: OUT_SUB,
    pk_cell_bg: PK_CELL_BG,
    pk_cell_hover: ColorF::from_rgb8(0xe6, 0xef, 0xfa),
    opt_sel_bg: OPT_SEL_BG,
    placeholder: PLACEHOLDER,
    toggle_off: ColorF::from_rgb8(0xcf, 0xd5, 0xdd),
    radio_off: ColorF::from_rgb8(0x76, 0x76, 0x76),
    about_logo_a: ABOUT_LOGO_A,
    about_logo_b: ABOUT_LOGO_B,
};

static DARK_PAL: Palette = Palette {
    text: ColorF::from_rgb8(0xe8, 0xea, 0xed),
    text2: ColorF::from_rgb8(0xad, 0xb4, 0xc0),
    text3: ColorF::from_rgb8(0x86, 0x8e, 0x9c),
    accent: ColorF::from_rgb8(0x1c, 0x6d, 0xc4),
    accent_hover: ColorF::from_rgb8(0x2a, 0x7e, 0xd8),
    accent_text: ColorF::from_rgb8(0x6d, 0xb4, 0xff),
    accent_soft: ColorF::from_rgb8(0x1d, 0x32, 0x4a),
    accent_soft_hover: ColorF::from_rgb8(0x24, 0x3d, 0x59),
    accent_border: ColorF::new(0.4275, 0.7059, 1.0, 0.45),
    accent_border_strong: ColorF::new(0.4275, 0.7059, 1.0, 0.6),
    accent_ring: ColorF::new(0.4275, 0.7059, 1.0, 0.22),
    rest: ColorF::from_rgb8(0xff, 0x72, 0x69),
    work: ColorF::from_rgb8(0x6d, 0xb4, 0xff),
    term: ColorF::from_rgb8(0x5c, 0xcd, 0x8f),
    surface: ColorF::from_rgb8(0x25, 0x29, 0x30),
    surface_hover: ColorF::from_rgb8(0x2e, 0x3a, 0x48),
    panel_top: ColorF::from_rgb8(0x1c, 0x1f, 0x25),
    panel_bottom: ColorF::from_rgb8(0x17, 0x1a, 0x1f),
    dark: true,
    al_zhixing_fg: ColorF::from_rgb8(0xe8, 0xb8, 0x66),
    al_zhixing_bg: ColorF::from_rgb8(0x3a, 0x2f, 0x1c),
    al_yi_key: ColorF::from_rgb8(0x2f, 0x8a, 0x55),
    al_yi_bg: ColorF::from_rgb8(0x1c, 0x30, 0x26),
    al_yi_fg: ColorF::from_rgb8(0x74, 0xd7, 0xa0),
    al_ji_key: ColorF::from_rgb8(0xb8, 0x45, 0x36),
    al_ji_bg: ColorF::from_rgb8(0x35, 0x22, 0x20),
    al_ji_fg: ColorF::from_rgb8(0xff, 0x94, 0x85),
    chip_bg: ColorF::from_rgb8(0x2e, 0x33, 0x3c),
    chip_soft: ColorF::from_rgb8(0x2a, 0x2f, 0x37),
    chip_soft_hover: ColorF::from_rgb8(0x33, 0x41, 0x4f),
    out_num: ColorF::from_rgb8(0x59, 0x60, 0x6b),
    out_sub: ColorF::from_rgb8(0x4e, 0x55, 0x60),
    pk_cell_bg: ColorF::from_rgb8(0x2b, 0x2f, 0x37),
    pk_cell_hover: ColorF::from_rgb8(0x34, 0x40, 0x4f),
    opt_sel_bg: ColorF::from_rgb8(0x1d, 0x2c, 0x3c),
    placeholder: ColorF::from_rgb8(0x6c, 0x74, 0x82),
    toggle_off: ColorF::from_rgb8(0x3d, 0x43, 0x4d),
    radio_off: ColorF::from_rgb8(0x8b, 0x93, 0xa0),
    about_logo_a: ABOUT_LOGO_A,
    about_logo_b: ABOUT_LOGO_B,
};

// ---------- 预设颜色（原 9 套预设皮肤调色板）+ 自定义背景图 ----------

/// 预设颜色 id（config.json 的 accent_preset 字段）：
/// 0=default 经典、1=vermilion 朱砂红、2=celadon 青瓷、3=ink 墨蓝、4=lavender 暮紫、
/// 5=amber 琥珀、6=sakura 樱粉、7=ocean 碧涛、8=sandalwood 檀木。
pub const SKIN_PRESETS: [(&str, &str); 9] = [
    ("default", "经典"),
    ("vermilion", "朱砂红"),
    ("celadon", "青瓷"),
    ("ink", "墨蓝"),
    ("lavender", "暮紫"),
    ("amber", "琥珀"),
    ("sakura", "樱粉"),
    ("ocean", "碧涛"),
    ("sandalwood", "檀木"),
];

/// 当前「预设颜色」下标（0..8）
static ACCENT_IDX: AtomicUsize = AtomicUsize::new(0);
/// 自定义背景图是否生效（config.json 的 skin == "custom" 且有图片）
static CUSTOM_SKIN: AtomicBool = AtomicBool::new(false);
static SKIN_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

thread_local! {
    static CUSTOM_SKIN_FILE: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// 设置当前背景图开关：`"custom"` = 启用自定义背景图；其它值 = 不使用背景图（不改动预设颜色）。
pub fn set_skin(id: &str) {
    CUSTOM_SKIN.store(id == "custom", Ordering::Relaxed);
    bump_skin_epoch();
}

/// 背景图状态："custom"（启用背景图）| "default"（纯色/预设渐变底）
pub fn skin_id() -> &'static str {
    if is_custom_skin() {
        "custom"
    } else {
        "default"
    }
}

pub fn set_accent_preset(id: &str) {
    let idx = SKIN_PRESETS.iter().position(|(k, _)| *k == id).unwrap_or(0);
    ACCENT_IDX.store(idx.min(8), Ordering::Relaxed);
}

/// 当前预设颜色下标 0..8。
pub fn accent_preset_index() -> usize {
    ACCENT_IDX.load(Ordering::Relaxed).min(8)
}

pub fn accent_preset_id() -> &'static str {
    SKIN_PRESETS[accent_preset_index()].0
}

/// 预设颜色下标 → 名称（越界取 0）
pub fn accent_preset_name(i: usize) -> &'static str {
    SKIN_PRESETS[i.min(8)].1
}

/// 兼容旧接口：预设下标（现等于预设颜色下标）。
pub fn skin_index() -> usize {
    accent_preset_index()
}

/// 预设下标 0..8（供色点 / 预览取色）。
pub fn palette_skin_index() -> usize {
    accent_preset_index()
}

pub fn is_custom_skin() -> bool {
    CUSTOM_SKIN.load(Ordering::Relaxed)
}

/// 皮肤或图片文件版本号：每次切换皮肤/更换图片递增，供位图缓存失效重载。
pub fn skin_epoch() -> u64 {
    SKIN_EPOCH.load(Ordering::Relaxed)
}

fn bump_skin_epoch() {
    SKIN_EPOCH.fetch_add(1, Ordering::Relaxed);
}

/// 自定义皮肤图片库上限（最多保存 6 张，可点选切换、可删除）
pub const MAX_SKIN_IMAGES: usize = 6;

thread_local! {
    /// 自定义皮肤图片库（由宿主从 config.json 同步；空 / 失效路径会被宿主过滤）
    static SKIN_GALLERY: std::cell::RefCell<Vec<std::path::PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// 宿主写入当前自定义皮肤图片库（最多 6 张）。
pub fn set_skin_gallery(v: Vec<std::path::PathBuf>) {
    SKIN_GALLERY.with(|g| {
        let mut g = g.borrow_mut();
        g.clear();
        for p in v.into_iter().take(MAX_SKIN_IMAGES) {
            if !g.contains(&p) {
                g.push(p);
            }
        }
    });
}

pub fn skin_gallery() -> Vec<std::path::PathBuf> {
    SKIN_GALLERY.with(|g| g.borrow().clone())
}

pub fn set_custom_skin_file(p: Option<std::path::PathBuf>) {
    CUSTOM_SKIN_FILE.with(|c| *c.borrow_mut() = p);
    bump_skin_epoch();
}

pub fn custom_skin_file() -> Option<std::path::PathBuf> {
    CUSTOM_SKIN_FILE.with(|c| c.borrow().clone())
}

/// 自定义图片浓度档位（0..4，越大图片越清晰、底衬越薄）。
pub const SKIN_LEVEL_LABELS: [&str; 5] = ["淡雅", "偏淡", "适中", "清晰", "原图感"];

pub fn clamp_skin_level(lv: Option<u8>) -> usize {
    lv.map(|v| (v as usize).min(4)).unwrap_or(2)
}

/// 图片上方的半透明底衬 alpha：浅色外观用亮底衬、深色外观用暗底衬，保证文字对比度。
pub fn skin_overlay_alpha(level: usize, dark: bool) -> f32 {
    skin_overlay_alpha_pct((level.min(4) * 25) as u8, dark)
}

/// 连续浓度（0..=100，越大图片越清晰、底衬越薄）对应的半透明底衬 alpha。
pub fn skin_overlay_alpha_pct(pct: u8, dark: bool) -> f32 {
    const LIGHT_A: [f32; 5] = [0.84, 0.73, 0.62, 0.50, 0.36];
    const DARK_A: [f32; 5] = [0.88, 0.80, 0.70, 0.58, 0.46];
    let t = (pct.min(100) as f32) / 25.0;
    let i = (t.floor() as usize).min(4);
    let j = (i + 1).min(4);
    let f = (t - i as f32).clamp(0.0, 1.0);
    let a = if dark { DARK_A } else { LIGHT_A };
    a[i] + (a[j] - a[i]) * f
}

/// 浓度百分比（0..=100）→ 最接近的档位名称下标（0..4，用于界面文案）。
pub fn skin_level_name_index(pct: u8) -> usize {
    (((pct.min(100) as f32) / 25.0).round() as usize).min(4)
}

const fn with_skin_base(
    base: Palette,
    top: ColorF,
    bot: ColorF,
    accent: ColorF,
    accent_h: ColorF,
    accent_t: ColorF,
    soft: ColorF,
    soft_h: ColorF,
) -> Palette {
    Palette {
        panel_top: top,
        panel_bottom: bot,
        accent,
        accent_hover: accent_h,
        accent_text: accent_t,
        accent_soft: soft,
        accent_soft_hover: soft_h,
        accent_border: ColorF::new(accent.r, accent.g, accent.b, 0.42),
        accent_border_strong: ColorF::new(accent.r, accent.g, accent.b, 0.55),
        accent_ring: ColorF::new(accent.r, accent.g, accent.b, 0.12),
        chip_soft_hover: soft_h,
        pk_cell_hover: soft_h,
        ..base
    }
}

// 朱砂红（呼应朱砂黄历品牌）
static SKIN_VERMILION_L: Palette = with_skin_base(
    LIGHT_PAL,
    ColorF::from_rgb8(0xfd, 0xf8, 0xf2),
    ColorF::from_rgb8(0xf7, 0xee, 0xe3),
    ColorF::from_rgb8(0xd8, 0x35, 0x22),
    ColorF::from_rgb8(0xe5, 0x4a, 0x36),
    ColorF::from_rgb8(0xc4, 0x2b, 0x1c),
    ColorF::from_rgb8(0xfb, 0xe9, 0xe4),
    ColorF::from_rgb8(0xf6, 0xd9, 0xd1),
);
static SKIN_VERMILION_D: Palette = with_skin_base(
    DARK_PAL,
    ColorF::from_rgb8(0x26, 0x1c, 0x1a),
    ColorF::from_rgb8(0x1c, 0x14, 0x13),
    ColorF::from_rgb8(0xc9, 0x4a, 0x35),
    ColorF::from_rgb8(0xdb, 0x5d, 0x48),
    ColorF::from_rgb8(0xff, 0x8c, 0x7a),
    ColorF::from_rgb8(0x3d, 0x23, 0x1e),
    ColorF::from_rgb8(0x4d, 0x2b, 0x24),
);
// 青瓷竹绿
static SKIN_CELADON_L: Palette = with_skin_base(
    LIGHT_PAL,
    ColorF::from_rgb8(0xf2, 0xfa, 0xf6),
    ColorF::from_rgb8(0xe6, 0xf3, 0xec),
    ColorF::from_rgb8(0x1f, 0x8a, 0x5b),
    ColorF::from_rgb8(0x28, 0x9f, 0x6b),
    ColorF::from_rgb8(0x17, 0x75, 0x4c),
    ColorF::from_rgb8(0xe2, 0xf4, 0xea),
    ColorF::from_rgb8(0xd2, 0xed, 0xde),
);
static SKIN_CELADON_D: Palette = with_skin_base(
    DARK_PAL,
    ColorF::from_rgb8(0x17, 0x25, 0x20),
    ColorF::from_rgb8(0x11, 0x1c, 0x18),
    ColorF::from_rgb8(0x25, 0x8a, 0x5e),
    ColorF::from_rgb8(0x30, 0xa1, 0x6e),
    ColorF::from_rgb8(0x6f, 0xd8, 0xa3),
    ColorF::from_rgb8(0x1b, 0x37, 0x2b),
    ColorF::from_rgb8(0x23, 0x47, 0x37),
);
// 墨蓝靛青
static SKIN_INK_L: Palette = with_skin_base(
    LIGHT_PAL,
    ColorF::from_rgb8(0xf2, 0xf5, 0xfc),
    ColorF::from_rgb8(0xe6, 0xec, 0xfa),
    ColorF::from_rgb8(0x3b, 0x5b, 0xdb),
    ColorF::from_rgb8(0x4d, 0x6f, 0xe8),
    ColorF::from_rgb8(0x2f, 0x4b, 0xc7),
    ColorF::from_rgb8(0xe7, 0xec, 0xfc),
    ColorF::from_rgb8(0xd8, 0xe1, 0xf9),
);
static SKIN_INK_D: Palette = with_skin_base(
    DARK_PAL,
    ColorF::from_rgb8(0x19, 0x20, 0x34),
    ColorF::from_rgb8(0x12, 0x17, 0x25),
    ColorF::from_rgb8(0x3f, 0x63, 0xc4),
    ColorF::from_rgb8(0x51, 0x77, 0xdb),
    ColorF::from_rgb8(0x8f, 0xae, 0xff),
    ColorF::from_rgb8(0x21, 0x2d, 0x4f),
    ColorF::from_rgb8(0x2b, 0x3a, 0x62),
);
// 暮山紫
static SKIN_LAVENDER_L: Palette = with_skin_base(
    LIGHT_PAL,
    ColorF::from_rgb8(0xf8, 0xf4, 0xfc),
    ColorF::from_rgb8(0xef, 0xe7, 0xf8),
    ColorF::from_rgb8(0x7a, 0x4f, 0xd8),
    ColorF::from_rgb8(0x8c, 0x63, 0xe6),
    ColorF::from_rgb8(0x6b, 0x3f, 0xc4),
    ColorF::from_rgb8(0xf0, 0xe9, 0xfb),
    ColorF::from_rgb8(0xe5, 0xd9, 0xf7),
);
static SKIN_LAVENDER_D: Palette = with_skin_base(
    DARK_PAL,
    ColorF::from_rgb8(0x22, 0x1b, 0x30),
    ColorF::from_rgb8(0x17, 0x12, 0x21),
    ColorF::from_rgb8(0x7c, 0x55, 0xd4),
    ColorF::from_rgb8(0x90, 0x6b, 0xe6),
    ColorF::from_rgb8(0xc4, 0x9f, 0xff),
    ColorF::from_rgb8(0x33, 0x26, 0x4d),
    ColorF::from_rgb8(0x42, 0x30, 0x60),
);
// 琥珀暖橙
static SKIN_AMBER_L: Palette = with_skin_base(
    LIGHT_PAL,
    ColorF::from_rgb8(0xfd, 0xf9, 0xf2),
    ColorF::from_rgb8(0xf8, 0xef, 0xe1),
    ColorF::from_rgb8(0xc9, 0x74, 0x1a),
    ColorF::from_rgb8(0xdd, 0x88, 0x29),
    ColorF::from_rgb8(0xa6, 0x5a, 0x12),
    ColorF::from_rgb8(0xfb, 0xee, 0xe0),
    ColorF::from_rgb8(0xf5, 0xe0, 0xc8),
);
static SKIN_AMBER_D: Palette = with_skin_base(
    DARK_PAL,
    ColorF::from_rgb8(0x26, 0x20, 0x1a),
    ColorF::from_rgb8(0x1c, 0x17, 0x12),
    ColorF::from_rgb8(0xc4, 0x7a, 0x20),
    ColorF::from_rgb8(0xd9, 0x8c, 0x30),
    ColorF::from_rgb8(0xff, 0xbe, 0x73),
    ColorF::from_rgb8(0x3d, 0x2d, 0x1c),
    ColorF::from_rgb8(0x4d, 0x3a, 0x24),
);
// 樱粉
static SKIN_SAKURA_L: Palette = with_skin_base(
    LIGHT_PAL,
    ColorF::from_rgb8(0xfd, 0xf6, 0xfa),
    ColorF::from_rgb8(0xf9, 0xeb, 0xf2),
    ColorF::from_rgb8(0xd4, 0x50, 0x8a),
    ColorF::from_rgb8(0xe2, 0x67, 0x9e),
    ColorF::from_rgb8(0xb8, 0x3c, 0x72),
    ColorF::from_rgb8(0xfb, 0xe8, 0xf0),
    ColorF::from_rgb8(0xf6, 0xd7, 0xe5),
);
static SKIN_SAKURA_D: Palette = with_skin_base(
    DARK_PAL,
    ColorF::from_rgb8(0x28, 0x1d, 0x24),
    ColorF::from_rgb8(0x1e, 0x15, 0x1b),
    ColorF::from_rgb8(0xcf, 0x5a, 0x92),
    ColorF::from_rgb8(0xe0, 0x71, 0xa8),
    ColorF::from_rgb8(0xff, 0x9c, 0xc8),
    ColorF::from_rgb8(0x3f, 0x26, 0x34),
    ColorF::from_rgb8(0x52, 0x32, 0x44),
);
// 碧涛青蓝
static SKIN_OCEAN_L: Palette = with_skin_base(
    LIGHT_PAL,
    ColorF::from_rgb8(0xf1, 0xfa, 0xfb),
    ColorF::from_rgb8(0xe3, 0xf3, 0xf4),
    ColorF::from_rgb8(0x0d, 0x8c, 0x98),
    ColorF::from_rgb8(0x16, 0xa3, 0xb0),
    ColorF::from_rgb8(0x0a, 0x77, 0x82),
    ColorF::from_rgb8(0xe0, 0xf3, 0xf5),
    ColorF::from_rgb8(0xcd, 0xe9, 0xec),
);
static SKIN_OCEAN_D: Palette = with_skin_base(
    DARK_PAL,
    ColorF::from_rgb8(0x14, 0x23, 0x26),
    ColorF::from_rgb8(0x0e, 0x1a, 0x1c),
    ColorF::from_rgb8(0x17, 0x96, 0xa3),
    ColorF::from_rgb8(0x27, 0xab, 0xb8),
    ColorF::from_rgb8(0x6f, 0xd9, 0xe3),
    ColorF::from_rgb8(0x18, 0x34, 0x38),
    ColorF::from_rgb8(0x20, 0x45, 0x4a),
);
// 檀木棕
static SKIN_SANDALWOOD_L: Palette = with_skin_base(
    LIGHT_PAL,
    ColorF::from_rgb8(0xfa, 0xf6, 0xf1),
    ColorF::from_rgb8(0xf2, 0xe9, 0xde),
    ColorF::from_rgb8(0x9a, 0x6b, 0x3f),
    ColorF::from_rgb8(0xb0, 0x7e, 0x4e),
    ColorF::from_rgb8(0x85, 0x5a, 0x33),
    ColorF::from_rgb8(0xf2, 0xe7, 0xda),
    ColorF::from_rgb8(0xe8, 0xd7, 0xc2),
);
static SKIN_SANDALWOOD_D: Palette = with_skin_base(
    DARK_PAL,
    ColorF::from_rgb8(0x23, 0x1d, 0x18),
    ColorF::from_rgb8(0x1a, 0x15, 0x11),
    ColorF::from_rgb8(0xa6, 0x74, 0x46),
    ColorF::from_rgb8(0xbb, 0x86, 0x56),
    ColorF::from_rgb8(0xe0, 0xb0, 0x80),
    ColorF::from_rgb8(0x38, 0x2b, 0x20),
    ColorF::from_rgb8(0x47, 0x36, 0x28),
);

static SKIN_LIGHT_PALS: [Palette; 9] = [
    LIGHT_PAL,
    SKIN_VERMILION_L,
    SKIN_CELADON_L,
    SKIN_INK_L,
    SKIN_LAVENDER_L,
    SKIN_AMBER_L,
    SKIN_SAKURA_L,
    SKIN_OCEAN_L,
    SKIN_SANDALWOOD_L,
];
static SKIN_DARK_PALS: [Palette; 9] = [
    DARK_PAL,
    SKIN_VERMILION_D,
    SKIN_CELADON_D,
    SKIN_INK_D,
    SKIN_LAVENDER_D,
    SKIN_AMBER_D,
    SKIN_SAKURA_D,
    SKIN_OCEAN_D,
    SKIN_SANDALWOOD_D,
];

/// 取第 i 款预设颜色（0..8）在当前深浅外观下的调色板（供色点 / 预览取色）。
pub fn preset_palette(i: usize) -> &'static Palette {
    if is_dark() {
        &SKIN_DARK_PALS[i.min(8)]
    } else {
        &SKIN_LIGHT_PALS[i.min(8)]
    }
}

// ---------------------------------------------------------------------------
// 外观模式（自动 / 浅色 / 深色 / 自定义）与自定义样式（文字颜色 / 字号 / 透明度）
// ---------------------------------------------------------------------------

/// 外观模式：0=自动（跟随系统）1=浅色 2=深色 3=自定义样式
pub const APP_AUTO: u8 = 0;
pub const APP_LIGHT: u8 = 1;
pub const APP_DARK: u8 = 2;
pub const APP_CUSTOM: u8 = 3;

static APP_MODE: AtomicU8 = AtomicU8::new(APP_AUTO);
/// 自定义模式的明暗基准：0=自动 1=浅色 2=深色
static CUSTOM_BASE: AtomicU8 = AtomicU8::new(APP_AUTO);

pub fn set_app_mode(mode: u8) {
    APP_MODE.store(mode.min(APP_CUSTOM), Ordering::Relaxed);
}

pub fn app_mode() -> u8 {
    APP_MODE.load(Ordering::Relaxed)
}

/// 外观模式字符串（用于 E2E 观测快照等）。
pub fn app_mode_str() -> &'static str {
    match app_mode() {
        1 => "light",
        2 => "dark",
        3 => "custom",
        _ => "auto",
    }
}

pub fn set_custom_base(base: u8) {
    CUSTOM_BASE.store(base.min(APP_DARK), Ordering::Relaxed);
}

pub fn custom_base() -> u8 {
    CUSTOM_BASE.load(Ordering::Relaxed).min(APP_DARK)
}

/// 自定义样式是否生效（仅外观模式选中「自定义」时，文字颜色 / 字号 / 透明度覆盖生效；
/// 标准模式（自动/浅色/深色）使用内置标准样式，已保存的自定义配置保留但不启用）。
pub fn custom_on() -> bool {
    app_mode() == APP_CUSTOM
}

/// 当前有效深浅色是否随系统（自动模式，或自定义模式以自动为基准）
pub fn follows_system() -> bool {
    app_mode() == APP_AUTO || (app_mode() == APP_CUSTOM && custom_base() == APP_AUTO)
}

/// 在标准模式下改动任意自定义项 → 自动切到自定义（沿用当前明暗基准）；返回是否发生了切换。
pub fn mark_custom() -> bool {
    if app_mode() == APP_CUSTOM {
        return false;
    }
    let base = app_mode();
    CUSTOM_BASE.store(base, Ordering::Relaxed);
    APP_MODE.store(APP_CUSTOM, Ordering::Relaxed);
    true
}

fn resolve_dark(mode: u8, base: u8) -> bool {
    match mode {
        APP_LIGHT => false,
        APP_DARK => true,
        APP_CUSTOM => match base {
            APP_LIGHT => false,
            APP_DARK => true,
            _ => crate::store::system_dark_theme(),
        },
        _ => crate::store::system_dark_theme(),
    }
}

/// 应用外观模式与自定义明暗基准（自动 / 自定义+自动时读取系统深浅色）。返回最终是否为深色。
pub fn apply_appearance(mode: u8, base: u8) -> bool {
    let mode = mode.min(APP_CUSTOM);
    let base = base.min(APP_DARK);
    APP_MODE.store(mode, Ordering::Relaxed);
    CUSTOM_BASE.store(base, Ordering::Relaxed);
    let dark = resolve_dark(mode, base);
    set_dark(dark);
    dark
}

/// 跟随系统时重新解析系统深浅色；返回是否发生变化。
pub fn refresh_system_dark() -> bool {
    if !follows_system() {
        return false;
    }
    let dark = resolve_dark(app_mode(), custom_base());
    if dark != is_dark() {
        set_dark(dark);
        true
    } else {
        false
    }
}

/// 外观模式偏好索引 ↔ 配置字符串（0/1/2/3 ↔ "system"/"light"/"dark"/"custom"）。
pub fn theme_pref(i: u8) -> &'static str {
    match i {
        1 => "light",
        2 => "dark",
        3 => "custom",
        _ => "system",
    }
}

/// 配置字符串 → 外观模式索引（"system"/"auto"/未知 → 0 自动）。
pub fn theme_index(pref: &str) -> u8 {
    match pref {
        "light" => 1,
        "dark" => 2,
        "custom" => 3,
        _ => 0,
    }
}

/// 按偏好字符串切换外观（自定义模式沿用当前 custom_base；自动模式读取系统深浅色）。
pub fn apply_pref(pref: &str) -> bool {
    let mode = theme_index(pref);
    let base = if mode == APP_CUSTOM { custom_base() } else { mode };
    apply_appearance(mode, base)
}

// ---------- 角色自定义颜色（外观→文字：6 类文字角色，任意颜色 + 透明度） ----------

/// 文字角色数量与标识（config.json 的 style_colors 键）
pub const ROLE_COUNT: usize = 6;
pub const ROLE_IDS: [&str; ROLE_COUNT] = ["h1", "h2", "body", "accent", "special", "muted"];
pub const ROLE_NAMES: [&str; ROLE_COUNT] = ["一级标题", "二级标题", "正文", "强调文字", "特殊标记", "弱化文字"];
pub const ROLE_DESCS: [&str; ROLE_COUNT] = [
    "时钟、温度、年月、卡片标题",
    "天气描述、黄历标题、选项标题",
    "星期、农历小字、说明与版本号",
    "今天按钮、选中日期、激活项",
    "节日、节气、休/班角标",
    "上月/下月日期与副标签",
];
/// 「强调文字」角色下标（预设色点与自定义强调色联动）
pub const ROLE_ACCENT: usize = 3;

/// RGBA 颜色（0..=255；a=255 为完全不透明）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RoleColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl RoleColor {
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// 解析 "#RRGGBB" 或 "#RRGGBBAA"（可省略 #，大小写均可）。
    pub fn parse(s: &str) -> Option<Self> {
        let h = s.trim().trim_start_matches('#');
        if !h.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let hex = |r: &str| u8::from_str_radix(r, 16).ok();
        match h.len() {
            6 => Some(Self {
                r: hex(&h[0..2])?,
                g: hex(&h[2..4])?,
                b: hex(&h[4..6])?,
                a: 255,
            }),
            8 => Some(Self {
                r: hex(&h[0..2])?,
                g: hex(&h[2..4])?,
                b: hex(&h[4..6])?,
                a: hex(&h[6..8])?,
            }),
            _ => None,
        }
    }

    /// 输出 "#RRGGBBAA"（大写）。
    pub fn to_hex8(&self) -> String {
        format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
    }

    /// 输出 "#RRGGBB"（大写）。
    pub fn to_hex6(&self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    pub fn to_colorf(&self) -> ColorF {
        ColorF::new(
            self.r as f32 / 255.0,
            self.g as f32 / 255.0,
            self.b as f32 / 255.0,
            self.a as f32 / 255.0,
        )
    }

    /// 由 HSV（h 0..360, s/v 0..1）与透明度 a（0..1）构造。
    pub fn from_hsva(h: f32, s: f32, v: f32, a: f32) -> Self {
        let h = ((h % 360.0) + 360.0) % 360.0;
        let s = s.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);
        let c = v * s;
        let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = v - c;
        let (r, g, b) = match (h / 60.0) as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let to = |f: f32| ((f + m) * 255.0).clamp(0.0, 255.0).round() as u8;
        Self {
            r: to(r),
            g: to(g),
            b: to(b),
            a: (a.clamp(0.0, 1.0) * 255.0).round() as u8,
        }
    }

    /// 转为 (h 0..360, s 0..1, v 0..1, a 0..1)。
    pub fn to_hsva(&self) -> (f32, f32, f32, f32) {
        let (r, g, b) = (self.r as f32 / 255.0, self.g as f32 / 255.0, self.b as f32 / 255.0);
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let d = mx - mn;
        let h = if d <= 0.0 {
            0.0
        } else if (mx - r).abs() < 1e-6 {
            60.0 * (((g - b) / d) % 6.0)
        } else if (mx - g).abs() < 1e-6 {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        let h = (h + 360.0) % 360.0;
        let s = if mx > 0.0 { d / mx } else { 0.0 };
        (h, s, mx, self.a as f32 / 255.0)
    }
}

static ROLE_COLORS: Mutex<[Option<RoleColor>; ROLE_COUNT]> = Mutex::new([None; ROLE_COUNT]);

/// 设置某类文字角色的自定义颜色（None = 跟随主题 / 预设颜色）。
pub fn set_role_color(role: usize, col: Option<RoleColor>) {
    if role >= ROLE_COUNT {
        return;
    }
    if let Ok(mut g) = ROLE_COLORS.lock() {
        g[role] = col;
    }
}

pub fn role_color(role: usize) -> Option<RoleColor> {
    if role >= ROLE_COUNT {
        return None;
    }
    ROLE_COLORS.lock().ok().and_then(|g| g[role])
}

fn base_palette(idx: usize, dark: bool) -> &'static Palette {
    if dark {
        &SKIN_DARK_PALS[idx.min(8)]
    } else {
        &SKIN_LIGHT_PALS[idx.min(8)]
    }
}

/// 当前「文字」角色显示用颜色：(颜色, 是否自定义覆盖)。自定义仅在自定义模式下生效。
pub fn role_display(role: usize) -> (RoleColor, bool) {
    if role >= ROLE_COUNT {
        return (RoleColor::rgba(128, 128, 128, 255), false);
    }
    if custom_on() {
        if let Some(c) = role_color(role) {
            return (c, true);
        }
    }
    let mut base = *base_palette(accent_preset_index(), is_dark());
    if is_custom_skin() {
        lift_text_for_image(&mut base);
    }
    let cf = match role {
        0 => base.text,
        1 => base.text2,
        2 => base.text3,
        ROLE_ACCENT => base.accent,
        4 => base.rest,
        _ => base.out_num,
    };
    let to = |f: f32| (f * 255.0).clamp(0.0, 255.0).round() as u8;
    (RoleColor::rgba(to(cf.r), to(cf.g), to(cf.b), 255), false)
}

/// 自定义覆盖项计数（角色颜色数 + 非默认字号 + 非默认页面透明度 + 非默认卡片透明度）
pub fn custom_item_count() -> usize {
    let mut n = 0;
    if let Ok(g) = ROLE_COLORS.lock() {
        n += g.iter().filter(|c| c.is_some()).count();
    }
    if style_text_size() != 100 {
        n += 1;
    }
    if style_bg_alpha() != 100 {
        n += 1;
    }
    if style_card_alpha() != 100 {
        n += 1;
    }
    n
}

/// 外观模式卡片中的说明文案（随模式 / 当前深浅 / 已保存自定义项变化）
pub fn app_mode_desc() -> String {
    let n = custom_item_count();
    let mut txt = match app_mode() {
        APP_LIGHT => "始终使用浅色标准样式".to_string(),
        APP_DARK => "始终使用深色标准样式".to_string(),
        APP_CUSTOM => {
            if n > 0 {
                format!("自定义样式生效（{n} 项覆盖）· 与系统外观冲突时以自定义样式为准")
            } else {
                "自定义样式 · 在下方调整文字颜色、字号或透明度即可生效".to_string()
            }
        }
        _ => format!(
            "跟随 Windows 深浅色（当前{}）使用标准样式",
            if is_dark() { "深色" } else { "浅色" }
        ),
    };
    if app_mode() != APP_CUSTOM && n > 0 {
        txt.push_str(&format!(" · 已保存 {n} 项自定义样式，选中「自定义」启用"));
    }
    txt
}

static STYLE_TEXT_SIZE: AtomicU8 = AtomicU8::new(100);
static STYLE_BG_ALPHA: AtomicU8 = AtomicU8::new(100);
static STYLE_CARD_ALPHA: AtomicU8 = AtomicU8::new(100);

/// 文字大小百分比（90..=115，默认 100；原始保存值）
pub fn set_style_text_size(pct: u8) {
    STYLE_TEXT_SIZE.store(pct.clamp(90, 115), Ordering::Relaxed);
}

pub fn style_text_size() -> u8 {
    STYLE_TEXT_SIZE.load(Ordering::Relaxed)
}

/// 生效的文字大小百分比（非自定义模式恒为 100）
pub fn eff_text_size() -> u8 {
    if custom_on() {
        style_text_size()
    } else {
        100
    }
}

/// 页面背景透明度百分比（0..=100，默认 100 = 不透明；原始保存值，配置字段 style_bg_alpha）
pub fn set_style_bg_alpha(pct: u8) {
    STYLE_BG_ALPHA.store(pct.min(100), Ordering::Relaxed);
}

pub fn style_bg_alpha() -> u8 {
    STYLE_BG_ALPHA.load(Ordering::Relaxed)
}

/// 生效的页面背景不透明度（0..=1；非自定义模式恒为 1）
pub fn eff_page_alpha_f() -> f32 {
    if custom_on() {
        style_bg_alpha() as f32 / 100.0
    } else {
        1.0
    }
}

/// 生效的页面背景透明度百分比（用于界面数值显示）
pub fn eff_page_alpha() -> u8 {
    if custom_on() {
        style_bg_alpha()
    } else {
        100
    }
}

/// 卡片透明度百分比（0..=100，默认 100；原始保存值）
pub fn set_style_card_alpha(pct: u8) {
    STYLE_CARD_ALPHA.store(pct.min(100), Ordering::Relaxed);
}

pub fn style_card_alpha() -> u8 {
    STYLE_CARD_ALPHA.load(Ordering::Relaxed)
}

/// 生效的卡片不透明度（0..=1；非自定义模式恒为 1）
pub fn eff_card_alpha_f() -> f32 {
    if custom_on() {
        style_card_alpha() as f32 / 100.0
    } else {
        1.0
    }
}

/// 生效的卡片透明度百分比（用于界面数值显示）
pub fn eff_card_alpha() -> u8 {
    if custom_on() {
        style_card_alpha()
    } else {
        100
    }
}

/// 自定义背景图生效时的「文字对比度补偿」：
/// 图片从面板/卡片下透出后，标准调色板里的次级与弱化文字（text2/text3/非本月日期/占位）
/// 会在明亮的图片区域糊成一片（暗色下偏灰、浅色下偏淡）。这里把中低对比文字向高对比端拉近，
/// 让它们在任意图片上都清晰可读，同时保留「主文字 > 次级 > 弱化 > 非本月」的层次感。
fn lift_text_for_image(pal: &mut Palette) {
    let dark = pal.dark;
    let shift = |c: ColorF, t: f32| -> ColorF {
        if dark {
            ColorF::new(
                c.r + (1.0 - c.r) * t,
                c.g + (1.0 - c.g) * t,
                c.b + (1.0 - c.b) * t,
                c.a,
            )
        } else {
            ColorF::new(
                c.r * (1.0 - t),
                c.g * (1.0 - t),
                c.b * (1.0 - t),
                c.a,
            )
        }
    };
    pal.text = shift(pal.text, 0.10);
    pal.text2 = shift(pal.text2, 0.42);
    pal.text3 = shift(pal.text3, 0.50);
    pal.out_num = shift(pal.out_num, 0.52);
    pal.out_sub = shift(pal.out_sub, 0.50);
    pal.placeholder = shift(pal.placeholder, 0.42);
}

/// 当前调色板：预设颜色（0..8）作基底；自定义样式生效时按角色颜色覆盖
/// （强调文字同时派生 accent_text / accent_hover / accent_soft）。返回值按值拷贝，供 `pal().field` 直接使用。
pub fn pal() -> Palette {
    let idx = accent_preset_index();
    let dark = is_dark();
    let roles = if custom_on() {
        ROLE_COLORS.lock().map(|g| *g).unwrap_or([None; ROLE_COUNT])
    } else {
        [None; ROLE_COUNT]
    };
    let mut pal = *base_palette(idx, dark);
    if is_custom_skin() {
        lift_text_for_image(&mut pal);
    }
    if roles.iter().all(|r| r.is_none()) {
        return pal;
    }
    if let Some(c) = roles[0] {
        pal.text = c.to_colorf();
    }
    if let Some(c) = roles[1] {
        pal.text2 = c.to_colorf();
    }
    if let Some(c) = roles[2] {
        pal.text3 = c.to_colorf();
    }
    if let Some(c) = roles[ROLE_ACCENT] {
        let fr = c.r as f32 / 255.0;
        let fg = c.g as f32 / 255.0;
        let fb = c.b as f32 / 255.0;
        let soft_a = if dark { 0.24 } else { 0.12 };
        pal.accent = c.to_colorf();
        pal.accent_hover = ColorF::new(fr, fg, fb, 1.0);
        pal.accent_text = ColorF::new(fr, fg, fb, 1.0);
        pal.accent_soft = ColorF::new(fr, fg, fb, soft_a);
        pal.accent_soft_hover = ColorF::new(fr, fg, fb, (soft_a * 1.4).min(1.0));
        pal.accent_border = ColorF::new(fr, fg, fb, 0.42);
        pal.accent_border_strong = ColorF::new(fr, fg, fb, 0.55);
        pal.accent_ring = ColorF::new(fr, fg, fb, 0.12);
    }
    if let Some(c) = roles[4] {
        let cf = c.to_colorf();
        pal.rest = cf;
        pal.work = cf;
        pal.term = cf;
    }
    if let Some(c) = roles[5] {
        let cf = c.to_colorf();
        pal.out_num = cf;
        pal.out_sub = cf;
    }
    pal
}

/// 由 0xAARRGGBB 生成颜色（供图标几何数据使用）。
pub const fn argb(v: u32) -> ColorF {
    ColorF::new(
        ((v >> 16) & 0xff) as f32 / 255.0,
        ((v >> 8) & 0xff) as f32 / 255.0,
        (v & 0xff) as f32 / 255.0,
        ((v >> 24) & 0xff) as f32 / 255.0,
    )
}

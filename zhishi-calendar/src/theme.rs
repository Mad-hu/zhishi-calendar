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
pub const ABOUT_LOGO_A: ColorF = ColorF::from_rgb8(0x3d, 0x97, 0xe6);
pub const ABOUT_LOGO_B: ColorF = ColorF::from_rgb8(0x00, 0x67, 0xc0);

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

use std::sync::atomic::{AtomicBool, Ordering};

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

/// 当前调色板。
pub fn pal() -> &'static Palette {
    if is_dark() {
        &DARK_PAL
    } else {
        &LIGHT_PAL
    }
}

/// 外观偏好（0=跟随系统，1=浅色，2=深色）→ 配置字符串。
pub fn theme_pref(i: u8) -> &'static str {
    match i {
        1 => "light",
        2 => "dark",
        _ => "system",
    }
}

/// 配置字符串 → 外观偏好索引。
pub fn theme_index(pref: &str) -> u8 {
    match pref {
        "light" => 1,
        "dark" => 2,
        _ => 0,
    }
}

/// 按偏好切换调色板；"system" 时读取系统深浅色设置。返回最终是否为深色。
pub fn apply_pref(pref: &str) -> bool {
    let dark = match pref {
        "dark" => true,
        "light" => false,
        _ => crate::store::system_dark_theme(),
    };
    set_dark(dark);
    dark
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

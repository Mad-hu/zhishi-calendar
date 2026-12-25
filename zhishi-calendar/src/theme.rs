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

/// 由 0xAARRGGBB 生成颜色（供图标几何数据使用）。
pub const fn argb(v: u32) -> ColorF {
    ColorF::new(
        ((v >> 16) & 0xff) as f32 / 255.0,
        ((v >> 8) & 0xff) as f32 / 255.0,
        (v & 0xff) as f32 / 255.0,
        ((v >> 24) & 0xff) as f32 / 255.0,
    )
}

//! 设置覆盖层：常规设置（自动定位 / 指定城市 + 搜索建议）与关于页。

use windows_canvas::{ColorF, DrawingSession, Vector2};

use crate::gfx::{fw, Painter, Ts, W_BOLD, W_NORMAL, W_SEMI};
use crate::icons;
use crate::theme::*;
use crate::interact::Hot;
use crate::ui::{Ui, PANEL_W};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StTab {
    General,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WxMode {
    Auto,
    City,
}

#[derive(Clone, Debug)]
pub struct SgItem {
    pub name: String,
    pub sub: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub tab: StTab,
    pub mode: WxMode,
    pub city_name: String,
    /// 定位失败（autoHint 显示回退提示）
    pub geo_failed: bool,
    pub query: String,
    /// None = 不显示建议框；Some(list) = 显示（list 为空时显示“没有找到…”）
    pub suggest: Option<Vec<SgItem>>,
    pub focus: bool,
    pub chips: Vec<&'static str>,
    /// 开机自动启动
    pub auto_start: bool,
}

pub const QUICK_CITIES: [&str; 6] = ["北京", "上海", "广州", "深圳", "杭州", "成都"];

impl Settings {
    pub fn new(mode: WxMode, city_name: &str) -> Self {
        Self {
            tab: StTab::General,
            mode,
            city_name: city_name.to_string(),
            geo_failed: false,
            query: String::new(),
            suggest: None,
            focus: false,
            chips: QUICK_CITIES.to_vec(),
            auto_start: true,
        }
    }
}

pub fn draw_settings(p: &Painter, s: &DrawingSession, st: &Settings, ui: &Ui) {
    let ph = crate::ui::panel_height(p, ui);
    ui.add_hot(Hot::SettingsBg, 0.0, 0.0, PANEL_W, ph);
    // 面板底色（覆盖整个主面板）
    p.fill_rrect_linear(
        s,
        0.0,
        0.0,
        PANEL_W,
        ph,
        0.0,
        180.0,
        &[(0.0, PANEL_TOP), (1.0, PANEL_BOTTOM)],
    );

    // 顶栏：返回 + 标题
    ui.add_hot(Hot::StBack, 12.0, 12.0, 28.0, 28.0);
    let bh = ui.ham(Hot::StBack);
    if bh > 0.001 {
        p.fill_rrect(s, 12.0, 12.0, 28.0, 28.0, 8.0, mix(black(0.0), black(0.06), bh));
    }
    p.icon(s, &icons::CHEV_LEFT, 18.0, 18.0, 16.0, mix(TEXT2, TEXT, bh));
    let t_h2 = Ts::new(16.0, fw(650), 0.0).ls(0.2);
    p.text(s, 44.0, 16.65, "设置", &t_h2, TEXT);

    // 标签页
    let t_tab = Ts::new(12.5, W_SEMI, 0.0);
    let tabs = [("常规设置", StTab::General), ("关于", StTab::About)];
    let mut tx = 16.0f32;
    for (label, tab) in tabs {
        let tw = p.text_width(&t_tab, label);
        let bw = tw + 24.0;
        let active = st.tab == tab;
        ui.add_hot(Hot::StTab(tab), tx, 50.0, bw, 30.0);
        let hv = if active { 0.0 } else { ui.ham(Hot::StTab(tab)) };
        if active {
            p.fill_rrect(s, tx, 50.0, bw, 30.0, 8.0, ACCENT_SOFT);
        } else if hv > 0.001 {
            p.fill_rrect(s, tx, 50.0, bw, 30.0, 8.0, mix(black(0.0), black(0.05), hv));
        }
        let th = p.text_height(&t_tab);
        let col = if active { ACCENT } else { mix(TEXT2, TEXT, hv) };
        p.text(s, tx + 12.0, 50.0 + (30.0 - th) / 2.0 + 1.0, label, &t_tab, col);
        tx += bw + 4.0;
    }

    match st.tab {
        StTab::General => draw_general(p, s, st, ui),
        StTab::About => draw_about(p, s, ui),
    }
}

fn draw_radio(p: &Painter, s: &DrawingSession, x: f32, y: f32, checked: bool) {
    // 15×15 单选圆（Chrome accent-color 风格）
    let cx = x + 7.5;
    let cy = y + 7.5;
    if checked {
        p.fill_ellipse(s, cx, cy, 7.25, 7.25, WHITE);
        p.stroke_circle(s, cx, cy, 6.75, ACCENT, 1.5);
        p.fill_ellipse(s, cx, cy, 3.75, 3.75, ACCENT);
    } else {
        p.fill_ellipse(s, cx, cy, 6.9, 6.9, WHITE);
        p.stroke_circle(s, cx, cy, 6.4, ColorF::from_rgb8(0x76, 0x76, 0x76), 1.25);
    }
}

fn draw_general(p: &Painter, s: &DrawingSession, st: &Settings, ui: &Ui) {
    // 分组标题
    let t_label = Ts::new(11.5, W_NORMAL, 0.0).ls(0.4);
    p.text(s, 18.0, 97.0, "天气位置", &t_label, TEXT3);

    let t_opt_t = Ts::new(13.0, W_SEMI, 16.9);
    let t_opt_d = Ts::new(11.5, W_NORMAL, 15.525);

    let opts = [
        (
            118.5f32,
            st.mode == WxMode::Auto,
            "自动定位",
            if st.geo_failed {
                "当前无法获取定位，已回退到默认城市（北京）".to_string()
            } else {
                "使用当前所在位置（默认）".to_string()
            },
        ),
        (180.92f32, st.mode == WxMode::City, "指定城市", "手动选择一个固定城市".to_string()),
    ];
    for (oi, (y, checked, title, desc)) in opts.iter().enumerate() {
        let (y, checked) = (*y, *checked);
        let mode = if oi == 0 { WxMode::Auto } else { WxMode::City };
        ui.add_hot(Hot::Opt(mode), 16.0, y, 340.0, 54.42);
        if checked {
            p.fill_rrect(s, 16.0, y, 340.0, 54.42, 10.0, OPT_SEL_BG);
            p.inset_border(s, 16.0, y, 340.0, 54.42, 10.0, rgba(0, 103, 192, 0.55), 1.5);
        } else {
            p.fill_rrect(s, 16.0, y, 340.0, 54.42, 10.0, WHITE);
            p.inset_border(s, 16.0, y, 340.0, 54.42, 10.0, black(0.06), 1.0);
        }
        draw_radio(p, s, 28.0, y + 19.71, checked);
        p.text(s, 53.0, y + 10.5, title, &t_opt_t, TEXT);
        p.text(s, 53.0, y + 29.9, desc, &t_opt_d, TEXT3);
    }

    // 开机自动启动（开关）
    {
        let sy = 424.0f32;
        let sh = 54.42f32;
        ui.add_hot(Hot::AutoStart, 16.0, sy, 340.0, sh);
        let hv = ui.ham(Hot::AutoStart);
        p.fill_rrect(s, 16.0, sy, 340.0, sh, 10.0, WHITE);
        let border = if hv > 0.001 { mix(black(0.06), ACCENT, hv * 0.6) } else { black(0.06) };
        p.inset_border(s, 16.0, sy, 340.0, sh, 10.0, border, 1.0);
        p.text(s, 30.0, sy + 10.5, "开机自动启动", &t_opt_t, TEXT);
        let t_st_d = Ts::new(11.5, W_NORMAL, 0.0);
        p.text(s, 30.0, sy + 30.2, "登录 Windows 后自动在托盘运行", &t_st_d, TEXT3);
        // 开关轨道与滑块
        let tw = 40.0f32;
        let th = 22.0f32;
        let tx = 16.0 + 340.0 - 14.0 - tw;
        let ty = sy + (sh - th) / 2.0;
        let on = st.auto_start;
        let track = if on { ACCENT } else { ColorF::from_rgb8(0xcf, 0xd5, 0xdd) };
        p.fill_rrect(s, tx, ty, tw, th, 11.0, track);
        let kx = if on { tx + tw - 11.0 } else { tx + 11.0 };
        p.fill_ellipse(s, kx, ty + th / 2.0, 8.0, 8.0, WHITE);
    }

    let mut note_y = 251.34f32;
    if st.mode == WxMode::City {
        note_y = 348.84;
        // 当前城市
        let t_cur = Ts::new(12.0, W_NORMAL, 0.0);
        let t_cur_b = Ts::new(12.0, W_SEMI, 0.0);
        let lw = p.text(s, 18.0, 244.2, "当前城市：", &t_cur, TEXT2);
        p.text(s, 18.0 + lw, 244.2, &st.city_name, &t_cur_b, TEXT);

        // 搜索框
        let (bx, by, bw, bh) = (16.0f32, 267.34f32, 340.0f32, 32.0f32);
        ui.add_hot(Hot::StInput, bx, by, bw, bh);
        p.fill_rrect(s, bx, by, bw, bh, 8.0, WHITE);
        if st.focus {
            p.stroke_rrect(s, bx - 1.0, by - 1.0, bw + 2.0, bh + 2.0, 9.0, rgba(0, 103, 192, 0.12), 2.0);
            p.stroke_rrect(s, bx + 0.5, by + 0.5, bw - 1.0, bh - 1.0, 7.5, ACCENT, 1.0);
        } else {
            p.inset_border(s, bx, by, bw, bh, 8.0, black(0.10), 1.0);
        }
        let t_input = Ts::new(12.0, W_NORMAL, 0.0);
        let ih = p.text_height(&t_input);
        let iy = by + (bh - ih) / 2.0;
        if st.query.is_empty() {
            let t_ph = Ts::new(12.0, W_NORMAL, 0.0);
            p.text_trim(s, bx + 11.0, iy, bw - 22.0, "搜索城市，如 上海 / 杭州 / 成都", &t_ph, PLACEHOLDER);
        } else {
            p.text(s, bx + 11.0, iy, &st.query, &t_input, TEXT);
        }

        // 快捷城市
        let t_chip = Ts::new(11.5, W_NORMAL, 0.0);
        let t_chip_b = Ts::new(11.5, W_SEMI, 0.0);
        let mut cx = 16.0f32;
        for (i, name) in st.chips.iter().enumerate() {
            let active = *name == st.city_name;
            let ts = if active { &t_chip_b } else { &t_chip };
            let tw = p.text_width(ts, name);
            let cw = tw + 18.0;
            ui.add_hot(Hot::StChip(i), cx, 309.34, cw, 23.5);
            let hv = if active { 0.0 } else { ui.ham(Hot::StChip(i)) };
            if active {
                p.fill_rrect(s, cx, 309.34, cw, 23.5, 6.0, ACCENT_SOFT);
            } else {
                p.fill_rrect(s, cx, 309.34, cw, 23.5, 6.0, mix(CHIP_SOFT, ColorF::from_rgb8(0xe2, 0xec, 0xf8), hv));
            }
            let th = p.text_height(ts);
            p.text(s, cx + 9.0, 309.34 + (23.5 - th) / 2.0 + 1.0, name, ts, if active { ACCENT } else { mix(TEXT2, ACCENT, hv) });
            cx += cw + 6.0;
        }

        // 搜索建议
        if let Some(list) = &st.suggest {
            let sx = 16.0f32;
            let sy = 304.34f32;
            let sw = 340.0f32;
            let item_h = 28.25f32;
            let sh = 8.0 + if list.is_empty() { 32.0 } else { item_h * list.len() as f32 };
            ui.add_hot(Hot::SgBox, sx, sy, sw, sh);
            p.shadow_rrect(s, sx, sy, sw, sh, 10.0, 14.0, 8.0, rgba(10, 25, 50, 0.18));
            p.fill_rrect(s, sx, sy, sw, sh, 10.0, WHITE);
            p.inset_border(s, sx, sy, sw, sh, 10.0, black(0.07), 1.0);
            if list.is_empty() {
                let t_empty = Ts::new(12.0, W_NORMAL, 0.0);
                let eh = p.text_height(&t_empty);
                p.text_center(s, sx + sw / 2.0, sy + 4.0 + (32.0 - eh) / 2.0, &format!("没有找到“{}”", st.query), &t_empty, TEXT3);
            } else {
                let t_name = Ts::new(12.5, W_SEMI, 0.0);
                let t_sub = Ts::new(11.0, W_NORMAL, 0.0);
                for (i, it) in list.iter().enumerate() {
                    let iy = sy + 4.0 + i as f32 * item_h;
                    ui.add_hot(Hot::SgItem(i), sx + 4.0, iy, sw - 8.0, item_h);
                    let hv = ui.ham(Hot::SgItem(i));
                    if hv > 0.001 {
                        p.fill_rrect(s, sx + 4.0, iy, sw - 8.0, item_h, 6.0, mix(WHITE, ColorF::from_rgb8(0xf1, 0xf5, 0xfa), hv));
                    }
                    let ny = iy + 6.0;
                    let nw = p.text(s, sx + 4.0 + 8.0, ny, &it.name, &t_name, TEXT);
                    let sub_x = sx + 4.0 + 8.0 + nw + 8.0;
                    let sub_w = (sx + sw - 4.0 - 8.0) - sub_x;
                    if sub_w > 0.0 && !it.sub.is_empty() {
                        let sub_y = ny + 1.0;
                        p.text_trim(s, sub_x, sub_y, sub_w, &it.sub, &t_sub, TEXT3);
                    }
                }
            }
        }
    }

    // 底部说明
    let t_note = Ts::new(11.0, W_NORMAL, 18.15);
    p.text_wrap(
        s,
        16.0,
        note_y,
        340.0,
        "天气数据来自 Open-Meteo。自动定位通过 IP 归属地估算城市，仅用于获取天气，不会保存或上传。",
        &t_note,
        TEXT3,
        18.15,
    );
}

fn draw_about(p: &Painter, s: &DrawingSession, ui: &Ui) {
    // Hero：Logo + 名称 + 版本
    p.shadow_rrect(s, 158.0, 102.0, 56.0, 56.0, 15.0, 10.0, 7.0, rgba(0, 103, 192, 0.5));
    p.fill_rrect_linear(s, 158.0, 102.0, 56.0, 56.0, 15.0, 135.0, &[(0.0, ABOUT_LOGO_A), (1.0, ABOUT_LOGO_B)]);
    let t_logo = Ts::new(27.0, W_BOLD, 0.0).fam("STKaiti");
    let lw = p.text_width(&t_logo, "知");
    let lh = p.text_height(&t_logo);
    p.text(s, 157.5 + (56.0 - lw) / 2.0, 99.5 + (56.0 - lh) / 2.0, "知", &t_logo, WHITE);

    let t_name = Ts::new(17.0, W_BOLD, 0.0).ls(1.5);
    p.text_center(s, 186.0, 168.5, "知时日历", &t_name, TEXT);
    let t_ver = Ts::new(11.5, W_NORMAL, 0.0);
    p.text_center(s, 186.0, 194.3, "版本 1.0.0（预览版）", &t_ver, TEXT3);

    // 简介（两行居中）
    let t_desc = Ts::new(12.0, W_NORMAL, 21.0);
    p.text_center(s, 186.0, 232.1, "一款轻量的 Windows 桌面日历小工具，", &t_desc, TEXT2);
    p.text_center(s, 186.0, 253.1, "集月历、农历节气、法定节假日、黄历与天气于一体。", &t_desc, TEXT2);

    // 信息列表
    p.fill_rrect(s, 16.0, 287.5, 340.0, 178.0, 10.0, WHITE);
    p.inset_border(s, 16.0, 287.5, 340.0, 178.0, 10.0, black(0.06), 1.0);
    let rows = [
        ("版本号", "v1.0.0"),
        ("农历 / 节气 / 黄历", "tyme4rs 1.5"),
        ("天气与城市搜索", "Open-Meteo"),
        ("节假日数据", "国务院办公厅 2026 / 2027 年通知"),
        ("更新日期", "2026-12-25"),
    ];
    let t_row = Ts::new(12.0, W_NORMAL, 0.0);
    let t_row_b = Ts::new(12.0, W_SEMI, 0.0);
    let mut ry = 289.5f32;
    for (i, (k, v)) in rows.iter().enumerate() {
        let h = if i == rows.len() - 1 { 34.0 } else { 35.0 };
        let ty = ry + 9.75;
        p.text(s, 28.0, ty, k, &t_row, TEXT2);
        p.text_right(s, 344.0, ty, v, &t_row_b, TEXT);
        if i != rows.len() - 1 {
            p.fill_rect(s, 28.0, ry + h - 1.0, 316.0, 1.0, black(0.05));
        }
        ry += h;
    }

    // 底部
    let t_foot = Ts::new(11.0, W_NORMAL, 0.0);
    p.text_center(s, 186.0, 479.5, "界面与图标为本项目原创 · 以 MIT 协议开源", &t_foot, TEXT3);

    // 项目主页卡片：点击用默认浏览器打开仓库（完整版 / 商店版统一入口）
    draw_repo_card(p, s, ui);
}

/// 关于页底部的「项目主页」卡片；整卡可点击，跳转仓库，赞助二维码只展示在仓库 README 中。
fn draw_repo_card(p: &Painter, s: &DrawingSession, ui: &Ui) {
    let x = 16.0f32;
    let y = 502.0f32;
    let w = 340.0f32;
    let h = 154.0f32;
    ui.add_hot(Hot::RepoLink, x, y, w, h);
    let hv = ui.ham(Hot::RepoLink);

    let bg = mix(WHITE, ColorF::from_rgb8(0xf3, 0xf8, 0xfe), hv);
    let border = mix(black(0.06), ACCENT, hv * 0.7);
    p.fill_rrect(s, x, y, w, h, 10.0, bg);
    p.inset_border(s, x, y, w, h, 10.0, border, 1.0);

    let t_title = Ts::new(13.0, W_SEMI, 0.0).ls(0.3);
    p.text(s, 28.0, 518.0, "项目主页", &t_title, TEXT);

    let t_sub = Ts::new(11.5, W_NORMAL, 18.0);
    p.text(s, 28.0, 549.0, "知时日历已开源在 GitHub", &t_sub, TEXT2);
    p.text(s, 28.0, 567.0, "欢迎 Star、反馈问题；仓库内有赞助二维码", &t_sub, TEXT2);

    let t_note = Ts::new(10.5, W_NORMAL, 0.0);
    p.text(s, 28.0, 612.0, "纯自愿 · 不影响任何功能 · 使用默认浏览器打开", &t_note, TEXT3);

    // 右上角胶囊按钮「打开 GitHub ↗」：hover 时由浅蓝底蓝字过渡为强调色底白字
    let (pw, ph) = (92.0f32, 28.0f32);
    let px = x + w - 12.0 - pw;
    let py = y + 10.0;
    let pill_bg = mix(ACCENT_SOFT, ACCENT, hv);
    let pill_fg = mix(ACCENT, WHITE, hv);
    p.fill_rrect(s, px, py, pw, ph, ph / 2.0, pill_bg);

    let t_pill = Ts::new(11.5, W_SEMI, 0.0);
    let label = "打开 GitHub";
    let tw = p.text_width(&t_pill, label);
    let arrow = 8.0f32;
    let gap = 4.0f32;
    let total = tw + gap + arrow;
    let tx = px + (pw - total) / 2.0;
    let th = p.text_height(&t_pill);
    p.text(s, tx, py + (ph - th) / 2.0, label, &t_pill, pill_fg);
    let ax = tx + tw + gap;
    let ay = py + (ph - arrow) / 2.0;
    p.polyline(s, &[Vector2::new(ax, ay + arrow), Vector2::new(ax + arrow, ay)], pill_fg, 1.3);
    p.polyline(
        s,
        &[
            Vector2::new(ax + 2.8, ay),
            Vector2::new(ax + arrow, ay),
            Vector2::new(ax + arrow, ay + 5.2),
        ],
        pill_fg,
        1.3,
    );
}

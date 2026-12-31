//! 设置覆盖层：常规设置（布局 / 天气位置 / 外观 / 开机自启）与关于页。
//! 固定头部之下为可滚动内容区；左右布局（横版）下保持横向宽度、常规与关于均分两列展示。

use windows_canvas::{ColorF, DrawingSession, Matrix3x2, Rect, Vector2};

use crate::gfx::{fw, Painter, Ts, W_BOLD, W_NORMAL, W_SEMI};
use crate::icons;
use crate::interact::Hot;
use crate::theme::*;
use crate::ui::{CpState, Ui};
#[cfg(not(feature = "store"))]
use crate::update::UpdateUi;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StTab {
    General,
    /// 外观（外观模式 + 预设颜色 / 文字 / 自定义背景图 / 材质 / 透明度）
    Appearance,
    Features,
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

/// 功能页里点击展开的选择弹层类型。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StPickKind {
    StartHour,
    EndHour,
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
    /// 是否显示系统托盘图标
    pub tray_icon: bool,
    /// 液态玻璃特效开关
    pub glass: bool,
    /// 记事插件是否启用（设置→功能 开关显示）
    pub ev_on: bool,
    /// 记事插件状态说明（已加载 · 约 N KB / 未加载 · 0 占用）
    pub ev_mem: String,
    /// 插件内记事条数
    pub ev_count: usize,
    /// 报时与提醒配置（宿主独立保存）
    pub chime: crate::evui::ChimeCfg,
    /// 功能页选择弹层（开始 / 结束时段）
    pub pick: Option<StPickKind>,
    /// 待删除的自定义音频路径（非空 = 显示二次确认弹层）
    pub confirm_del: Option<String>,
    /// 内容区滚动偏移（像素）
    pub scroll: f32,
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
            tray_icon: true,
            glass: false,
            ev_on: false,
            ev_mem: "未加载 · 0 占用".into(),
            ev_count: 0,
            chime: crate::evui::ChimeCfg::default(),
            pick: None,
            confirm_del: None,
            scroll: 0.0,
        }
    }
}

// ---------------------------------------------------------------------------
// 布局常量（内容坐标，y=0 为固定头部下沿）
// ---------------------------------------------------------------------------

/// 固定头部高度：返回 + 标题 + 标签页
const HDR_H: f32 = 80.0;
const PAD_X: f32 = 16.0;
const COL_GAP: f32 = 20.0;
const PAD_BOTTOM: f32 = 12.0;
/// 分组标题 y
const LABEL_TOP: f32 = 16.0;
/// 天气位置两个选项（同一行）
const OPTS_TOP: f32 = 38.0;
const OPT_H: f32 = 52.0;
const OPT_GAP: f32 = 8.0;
/// 指定城市：当前城市 / 搜索框 / 快捷城市
const CITY_CUR_Y: f32 = 102.0;
const CITY_SEARCH_Y: f32 = 126.0;
const CITY_CHIPS_Y: f32 = 168.0;
const CITY_END: f32 = 191.5;
/// 卡片（开机自启 / 外观）高度与间距（横版加高一些以填满与主面板一致的高度）
const CARD_H: f32 = 54.0;
const CARD_GAP: f32 = 8.0;
const CARD_H_LAND: f32 = 62.0;
const CARD_GAP_LAND: f32 = 12.0;

fn card_h(ui: &Ui) -> f32 {
    if ui.landscape { CARD_H_LAND } else { CARD_H }
}

fn card_gap(ui: &Ui) -> f32 {
    if ui.landscape { CARD_GAP_LAND } else { CARD_GAP }
}
/// 两列时右列第一张卡片 / 竖版单列「通用」区第一张卡片的 y
const GEN_CARDS_2COL: f32 = 38.0;

const HELP_TEXT: &str = "天气数据来自 Open-Meteo（备用源 wttr.in，均失败时显示上次缓存）。自动定位通过 IP 归属地估算城市，仅用于获取天气，不会保存或上传。";
const HELP_W: f32 = 238.0;
const POP_LH: f32 = 18.4;

// ---------------------------------------------------------------------------
// 高度计算（与绘制共用同一套逻辑）
// ---------------------------------------------------------------------------

fn wrap_h(p: &Painter, text: &str, max_w: f32, ts: &Ts, line_h: f32) -> f32 {
    let l = p.fonts.layout_wrap(ts, text, max_w);
    let h = l.metrics().height;
    if h > 1.0 { h } else { line_h }
}

/// 「布局」说明文案（随当前选择与生效布局变化）
fn layout_desc(ui: &Ui, idx: u8) -> String {
    match idx {
        1 => "竖版：始终使用上下布局".to_string(),
        2 => "左右：左列天气、时间与黄历，右列月历；设置页保持横向宽度并自动分两列".to_string(),
        _ => format!(
            "自动：窗口高度不足时切换为左右布局（当前{}）",
            if ui.landscape { "左右" } else { "竖版" }
        ),
    }
}

fn layout_pad_top(ui: &Ui) -> f32 {
    if ui.landscape { 14.0 } else { 10.0 }
}

fn layout_card_h(p: &Painter, ui: &Ui, col_w: f32) -> f32 {
    let d = layout_desc(ui, ui.layout);
    let t = Ts::new(11.5, W_NORMAL, 16.1);
    let h = wrap_h(p, &d, col_w - 28.0, &t, 16.1);
    let pad = layout_pad_top(ui);
    pad + 26.0 + 8.0 + h + pad
}

/// 两张普通卡片（开机自动启动 / 显示托盘图标）的总高度
fn gen_cards_regular_h(ui: &Ui) -> f32 {
    card_h(ui) * 2.0 + card_gap(ui)
}

/// 竖版单列：「通用」区布局卡片的 y 偏移（相对通用区顶部 GEN_CARDS_2COL）
fn layout_card_y_portrait(ui: &Ui) -> f32 {
    GEN_CARDS_2COL + gen_cards_regular_h(ui) + card_gap(ui)
}

/// 竖版「通用」区（四张普通卡片 + 布局卡片）总高度
fn gen_cards_h(p: &Painter, ui: &Ui, col_w: f32) -> f32 {
    gen_cards_regular_h(ui) + card_gap(ui) + layout_card_h(p, ui, col_w)
}

/// 横版右列：布局卡片排在天气位置区（含城市搜索建议预留）下方 14px 处
fn layout_y_land(st: &Settings) -> f32 {
    let mut bottom = weather_end_y(st);
    if st.mode == WxMode::City {
        bottom = bottom.max(suggest_bottom(st, 0.0, true));
    }
    bottom + 14.0
}

/// 天气位置区（含城市搜索区）的高度
fn weather_end_y(st: &Settings) -> f32 {
    if st.mode == WxMode::City {
        CITY_END
    } else {
        OPTS_TOP + OPT_H
    }
}

/// 天气位置块整体下移偏移（局部坐标仍为 LABEL_TOP / OPTS_TOP / CITY_*）
/// 竖版：通用在上，天气位置排在通用卡片下方 14px 处
fn weather_offset_1col(p: &Painter, ui: &Ui, col_w: f32) -> f32 {
    let gen_end = GEN_CARDS_2COL + gen_cards_h(p, ui, col_w);
    gen_end + 14.0 - LABEL_TOP
}

/// 搜索建议框在内容坐标中的底部（用于预留空间，避免遮挡或被裁切）
fn suggest_bottom(st: &Settings, y_off: f32, land: bool) -> f32 {
    let sy = CITY_SEARCH_Y + 32.0 + 5.0 + y_off;
    let box_h = match &st.suggest {
        Some(list) if !(land && !list.is_empty()) => 8.0 + list.len() as f32 * 28.25,
        _ if land => 8.0 + 3.0 * 28.25,
        _ => 8.0 + 32.0,
    };
    sy + box_h + 4.0
}

/// 横版设置页内容总高度（供窗口自适应高度使用）
pub fn panel_height(p: &Painter, st: &Settings, ui: &Ui) -> f32 {
    let pw = ui.panel_w();
    let col_w = if ui.landscape {
        (pw - PAD_X * 2.0 - COL_GAP) / 2.0
    } else {
        pw - PAD_X * 2.0
    };
    let content_h = match st.tab {
        StTab::General => general_content_h(p, st, ui, col_w),
        StTab::Appearance => ap_content_h(p, ui, pw),
        StTab::Features => features_content_h(p, st, ui, col_w),
        StTab::About => about_content_h(ui),
    };
    let h = HDR_H + content_h + PAD_BOTTOM;
    if ui.landscape {
        // 横版设置页不低于主面板自然高度，打开设置时窗口不跳动
        h.max(crate::ui::panel_height_main_land(p, ui))
    } else {
        h
    }
}

fn general_content_h(p: &Painter, st: &Settings, ui: &Ui, col_w: f32) -> f32 {
    if ui.landscape {
        // 横版：左列通用（四张卡片），右列天气位置 + 布局卡片（布局卡排在天气区与搜索建议预留空间下方）
        let gen_h = GEN_CARDS_2COL + gen_cards_regular_h(ui);
        let layout_end = layout_y_land(st) + layout_card_h(p, ui, col_w);
        gen_h.max(layout_end)
    } else {
        // 竖版：通用在上，天气位置在下
        let w_off = weather_offset_1col(p, ui, col_w);
        let mut end = w_off + weather_end_y(st);
        if st.mode == WxMode::City {
            end = end.max(suggest_bottom(st, w_off, false));
        }
        end
    }
}

fn about_content_h(ui: &Ui) -> f32 {
    if ui.landscape {
        // 两列：左列 hero，右列信息列表 + 项目主页
        14.0 + 178.0 + 8.0 + 154.0
    } else {
        422.0 + 154.0
    }
}

// ---------------------------------------------------------------------------
// 入口
// ---------------------------------------------------------------------------

pub fn draw_settings(p: &Painter, s: &DrawingSession, st: &Settings, ui: &Ui) {
    let tf0 = s.transform();
    let pw = ui.panel_w();
    let ph = crate::ui::panel_height(p, ui);
    ui.add_hot(Hot::SettingsBg, 0.0, 0.0, pw, ph);
    // 面板底色（与主面板同源：支持预设颜色渐变与自定义背景图，实时预览；
    // 「页面背景透明度」同样作用于设置页底板，使其透出桌面）
    crate::ui::draw_settings_backdrop(p, s, pw, ph);

    let land = ui.landscape;
    let col_w = if land {
        (pw - PAD_X * 2.0 - COL_GAP) / 2.0
    } else {
        pw - PAD_X * 2.0
    };
    let col1_x = PAD_X;
    let col2_x = PAD_X + col_w + COL_GAP;

    let view_h = (ph - HDR_H).max(1.0);
    let content_h = match st.tab {
        StTab::General => general_content_h(p, st, ui, col_w),
        StTab::Appearance => ap_content_h(p, ui, pw),
        StTab::Features => features_content_h(p, st, ui, col_w),
        StTab::About => about_content_h(ui),
    };
    let max_scroll = (content_h + PAD_BOTTOM - view_h).max(0.0);
    ui.settings_max_scroll.set(max_scroll);
    let scroll = st.scroll.clamp(0.0, max_scroll);
    let y0 = HDR_H - scroll;

    // 内容区：裁剪在固定头部下方
    let clip = Rect::from_xywh(0.0, HDR_H, pw, view_h);
    s.with_clip(&clip, || {
        match st.tab {
            StTab::General => {
                if land {
                    // 左列：通用
                    with_col(s, &tf0, ui, col1_x, y0, || {
                        draw_general_label(p, s, LABEL_TOP);
                        draw_general_cards(p, s, st, ui, 0.0, GEN_CARDS_2COL, col_w);
                    });
                    // 右列：天气位置（含搜索建议）+ 布局卡片 + 问号气泡
                    with_col(s, &tf0, ui, col2_x, y0, || {
                        draw_weather(p, s, st, ui, col_w, 0.0);
                        if st.mode == WxMode::City {
                            draw_city_suggest(p, s, st, ui, col_w, 0.0);
                        }
                        draw_layout_card(p, s, ui, 0.0, layout_y_land(st), col_w);
                        draw_help_bubble(p, s, ui, 0.0);
                    });
                } else {
                    // 竖版：上「通用」，下「天气位置」
                    with_col(s, &tf0, ui, col1_x, y0, || {
                        draw_general_label(p, s, LABEL_TOP);
                        draw_general_cards(p, s, st, ui, 0.0, GEN_CARDS_2COL, col_w);
                        draw_layout_card(p, s, ui, 0.0, layout_card_y_portrait(ui), col_w);
                    });
                    let w_off = weather_offset_1col(p, ui, col_w);
                    with_col(s, &tf0, ui, col1_x, y0, || {
                        draw_weather(p, s, st, ui, col_w, w_off);
                        if st.mode == WxMode::City {
                            draw_city_suggest(p, s, st, ui, col_w, w_off);
                        }
                        draw_help_bubble(p, s, ui, w_off);
                    });
                }
            }
            StTab::About => {
                if land {
                    with_col(s, &tf0, ui, col1_x, y0, || draw_about_left(p, s, col_w, 246.0));
                    with_col(s, &tf0, ui, col2_x, y0, || draw_about_right(p, s, ui, col_w, 14.0, 200.0));
                } else {
                    with_col(s, &tf0, ui, col1_x, y0, || draw_about_left(p, s, col_w, 399.5));
                    with_col(s, &tf0, ui, col1_x, y0, || draw_about_right(p, s, ui, col_w, 207.5, 422.0));
                }
            }
            StTab::Appearance => {
                let lay = ap_layout(p, ui, pw);
                let fns: [fn(&Painter, &DrawingSession, &Ui, f32); 5] = [
                    draw_ap_mode,
                    draw_ap_text,
                    draw_ap_bg,
                    draw_ap_material,
                    draw_ap_alpha,
                ];
                for (k, f) in fns.iter().enumerate() {
                    let ((bx, ly), bw) = lay.blocks[k];
                    let f = *f;
                    with_col(s, &tf0, ui, bx, y0 + ly, || f(p, s, ui, bw));
                }
            }
            StTab::Features => {
                if land {
                    with_col(s, &tf0, ui, col1_x, y0, || draw_features_left(p, s, st, ui, col_w));
                    with_col(s, &tf0, ui, col2_x, y0, || draw_fe_data_card(p, s, st, ui, FE_TOP, col_w));
                } else {
                    with_col(s, &tf0, ui, col1_x, y0, || {
                        draw_features_left(p, s, st, ui, col_w);
                        let c1 = fe_switch_row_h(p, col_w, EV_DESC);
                        let c2 = chime_card_h(p, st, col_w);
                        let y3 = FE_TOP + c1 + FE_CARD_GAP + c2 + FE_CARD_GAP;
                        draw_fe_data_card(p, s, st, ui, y3, col_w);
                    });
                }
            }
        }
    });

    // 细滚动条（内容超出时）
    if max_scroll > 0.5 {
        let tx = pw - 8.0;
        let tt = HDR_H + 6.0;
        let th = view_h - 12.0;
        p.fill_rrect(s, tx, tt, 4.0, th, 2.0, pal().line(0.05));
        let visible = view_h / (content_h + PAD_BOTTOM).max(1.0);
        let thumb_h = (th * visible).clamp(28.0, th);
        let ty = tt + (th - thumb_h) * (scroll / max_scroll);
        p.fill_rrect(s, tx, ty, 4.0, thumb_h, 2.0, pal().line(0.22));
    }

    // 固定头部：标题 + 关闭按钮 + 标签页（后登记命中区，优先于滚动内容）
    draw_header(p, s, st, ui);

    // 功能页选择弹层 / 删除确认（最顶层，盖住头部也可点击遮罩关闭）
    if st.tab == StTab::Features {
        if let Some(kind) = st.pick {
            draw_feature_pick(p, s, st, ui, kind);
        }
        if st.confirm_del.is_some() {
            draw_del_confirm(p, s, st, ui);
        }
    }

    // 外观页颜色选择器浮层（最顶层，独立于滚动内容，位置按角色色块锚定）
    if st.tab == StTab::Appearance {
        if let Some(cp) = &ui.cp {
            ui.hot_off.set((0.0, 0.0));
            draw_color_picker(p, s, ui, cp, ph);
            ui.hot_off.set((0.0, 0.0));
        }
    }
}

/// 在平移后的列坐标中绘制（内容坐标 → 屏幕），命中区同步偏移。
fn with_col(s: &DrawingSession, tf: &Matrix3x2, ui: &Ui, x: f32, y0: f32, f: impl FnOnce()) {
    s.set_transform(&(Matrix3x2::translation(x, y0) * *tf));
    ui.hot_off.set((x, y0));
    crate::ui::set_glass_offset(x, y0);
    f();
    ui.hot_off.set((0.0, 0.0));
    crate::ui::set_glass_offset(0.0, 0.0);
    s.set_transform(tf);
}

fn draw_header(p: &Painter, s: &DrawingSession, st: &Settings, ui: &Ui) {
    // 顶栏：标题靠左 + 关闭按钮靠右（Windows 常规窗口操作）
    let t_h2 = Ts::new(16.0, fw(650), 0.0).ls(0.2);
    let hth = p.text_height(&t_h2);
    p.text(s, 16.0, 12.0 + (28.0 - hth) / 2.0, "设置", &t_h2, pal().text);

    let pw = ui.panel_w();
    let (bx, by, bs) = (pw - 40.0, 12.0, 28.0);
    ui.add_hot(Hot::StClose, bx, by, bs, bs);
    let bh = ui.ham(Hot::StClose);
    if bh > 0.001 {
        p.fill_rrect(s, bx, by, bs, bs, 8.0, mix(black(0.0), pal().hover(0.06), bh));
    }
    p.icon(s, &icons::CLOSE, bx + 6.0, by + 6.0, 16.0, mix(pal().text2, pal().text, bh));

    // 标签页
    let t_tab = Ts::new(12.5, W_SEMI, 0.0);
    let tabs = [
        ("常规设置", StTab::General),
        ("外观", StTab::Appearance),
        ("功能", StTab::Features),
        ("关于", StTab::About),
    ];
    let mut tx = 16.0f32;
    for (label, tab) in tabs {
        let tw = p.text_width(&t_tab, label);
        let bw = tw + 24.0;
        let active = st.tab == tab;
        ui.add_hot(Hot::StTab(tab), tx, 50.0, bw, 30.0);
        let hv = if active { 0.0 } else { ui.ham(Hot::StTab(tab)) };
        if active {
            p.fill_rrect(s, tx, 50.0, bw, 30.0, 8.0, pal().accent_soft);
        } else if hv > 0.001 {
            p.fill_rrect(s, tx, 50.0, bw, 30.0, 8.0, mix(black(0.0), pal().hover(0.05), hv));
        }
        let th = p.text_height(&t_tab);
        let col = if active { pal().accent_text } else { mix(pal().text2, pal().text, hv) };
        p.text(s, tx + 12.0, 50.0 + (30.0 - th) / 2.0 + 1.0, label, &t_tab, col);
        tx += bw + 4.0;
    }
}

fn draw_radio(p: &Painter, s: &DrawingSession, x: f32, y: f32, checked: bool) {
    // 15×15 单选圆（Chrome accent-color 风格）
    let cx = x + 7.5;
    let cy = y + 7.5;
    if checked {
        p.fill_ellipse(s, cx, cy, 7.25, 7.25, pal().surface);
        p.stroke_circle(s, cx, cy, 6.75, pal().accent, 1.5);
        p.fill_ellipse(s, cx, cy, 3.75, 3.75, pal().accent);
    } else {
        p.fill_ellipse(s, cx, cy, 6.9, 6.9, pal().surface);
        p.stroke_circle(s, cx, cy, 6.4, pal().radio_off, 1.25);
    }
}

// ---------------------------------------------------------------------------
// 常规设置：左列（天气位置 + 指定城市）
// ---------------------------------------------------------------------------

fn draw_weather(p: &Painter, s: &DrawingSession, st: &Settings, ui: &Ui, col_w: f32, y_off: f32) {
    let t_label = Ts::new(11.5, W_NORMAL, 0.0).ls(0.4);
    let lw = p.text(s, 0.0, LABEL_TOP + y_off, "天气位置", &t_label, pal().text3);

    // 问号：悬停显示天气来源与定位说明
    let hx = lw + 4.0;
    let hy = LABEL_TOP + 0.5 + y_off;
    ui.add_hot(Hot::Help, hx, hy, 14.0, 14.0);
    let hh = if matches!(ui.hover, Some(Hot::Help)) { 1.0 } else { ui.ham(Hot::Help) };
    p.fill_ellipse(
        s,
        hx + 7.0,
        hy + 7.0,
        7.0,
        7.0,
        mix(pal().hover(0.08), pal().accent, hh),
    );
    let t_q = Ts::new(10.0, W_BOLD, 0.0);
    let qw = p.text_width(&t_q, "?");
    let qh = p.text_height(&t_q);
    p.text(
        s,
        hx + 7.0 - qw / 2.0 - 0.2,
        hy + 7.0 - qh / 2.0,
        "?",
        &t_q,
        mix(pal().text2, WHITE, hh),
    );

    // 两个选项并排一行（等宽）
    let cw = (col_w - OPT_GAP) / 2.0;
    let t_opt_t = Ts::new(12.5, W_SEMI, 0.0);
    let t_opt_d = Ts::new(11.0, W_NORMAL, 0.0);
    let auto_desc = if st.geo_failed { "定位失败，已用北京" } else { "使用当前位置（默认）" };
    let opts = [
        (WxMode::Auto, "自动定位", auto_desc),
        (WxMode::City, "指定城市", "手动选择固定城市"),
    ];
    for (i, (mode, title, desc)) in opts.iter().enumerate() {
        let x = i as f32 * (cw + OPT_GAP);
        let y = OPTS_TOP + y_off;
        let checked = st.mode == *mode;
        ui.add_hot(Hot::Opt(*mode), x, y, cw, OPT_H);
        if checked {
            if crate::ui::glass_enabled() {
                crate::ui::fill_card(p, s, x, y, cw, OPT_H, 10.0);
                let bg = pal().opt_sel_bg;
                p.fill_rrect(s, x, y, cw, OPT_H, 10.0, windows_canvas::ColorF::new(bg.r, bg.g, bg.b, 0.55));
            } else {
                p.fill_rrect(s, x, y, cw, OPT_H, 10.0, pal().opt_sel_bg);
            }
            p.inset_border(s, x, y, cw, OPT_H, 10.0, pal().accent_border_strong, 1.5);
        } else {
            crate::ui::fill_card(p, s, x, y, cw, OPT_H, 10.0);
            p.inset_border(s, x, y, cw, OPT_H, 10.0, pal().line(0.06), 1.0);
        }
        draw_radio(p, s, x + 10.0, y + 10.0, checked);
        p.text(s, x + 32.0, y + 9.0, title, &t_opt_t, pal().text);
        p.text_trim(s, x + 32.0, y + 28.0, cw - 38.0, desc, &t_opt_d, pal().text3);
    }

    if st.mode == WxMode::City {
        draw_city_area(p, s, st, ui, col_w, y_off);
    }
}

fn draw_city_area(p: &Painter, s: &DrawingSession, st: &Settings, ui: &Ui, col_w: f32, y_off: f32) {
    // 当前城市
    let t_cur = Ts::new(12.0, W_NORMAL, 0.0);
    let t_cur_b = Ts::new(12.0, W_SEMI, 0.0);
    let cy_y = CITY_CUR_Y + y_off;
    let lw = p.text(s, 2.0, cy_y, "当前城市：", &t_cur, pal().text2);
    p.text(s, 2.0 + lw, cy_y, &st.city_name, &t_cur_b, pal().text);

    // 搜索框
    let (bx, by, bw, bh) = (0.0f32, CITY_SEARCH_Y + y_off, col_w, 32.0f32);
    ui.add_hot(Hot::StInput, bx, by, bw, bh);
    crate::ui::fill_card(p, s, bx, by, bw, bh, 8.0);
    if st.focus {
        p.stroke_rrect(s, bx - 1.0, by - 1.0, bw + 2.0, bh + 2.0, 9.0, pal().accent_ring, 2.0);
        p.stroke_rrect(s, bx + 0.5, by + 0.5, bw - 1.0, bh - 1.0, 7.5, pal().accent, 1.0);
    } else {
        p.inset_border(s, bx, by, bw, bh, 8.0, pal().line(0.10), 1.0);
    }
    let t_input = Ts::new(12.0, W_NORMAL, 0.0);
    let ih = p.text_height(&t_input);
    let iy = by + (bh - ih) / 2.0;
    if st.query.is_empty() {
        let t_ph = Ts::new(12.0, W_NORMAL, 0.0);
        p.text_trim(s, bx + 11.0, iy, bw - 22.0, "搜索城市，如 上海 / 杭州 / 成都", &t_ph, pal().placeholder);
    } else {
        p.text(s, bx + 11.0, iy, &st.query, &t_input, pal().text);
    }

    // 快捷城市
    let t_chip = Ts::new(11.5, W_NORMAL, 0.0);
    let t_chip_b = Ts::new(11.5, W_SEMI, 0.0);
    let mut cx = 0.0f32;
    for (i, name) in st.chips.iter().enumerate() {
        let active = *name == st.city_name;
        let ts = if active { &t_chip_b } else { &t_chip };
        let tw = p.text_width(ts, name);
        let cw = tw + 18.0;
        let ch_y = CITY_CHIPS_Y + y_off;
        ui.add_hot(Hot::StChip(i), cx, ch_y, cw, 23.5);
        let hv = if active { 0.0 } else { ui.ham(Hot::StChip(i)) };
        if active {
            p.fill_rrect(s, cx, ch_y, cw, 23.5, 6.0, pal().accent_soft);
        } else {
            p.fill_rrect(s, cx, ch_y, cw, 23.5, 6.0, mix(pal().chip_soft, pal().chip_soft_hover, hv));
        }
        let th = p.text_height(ts);
        p.text(
            s,
            cx + 9.0,
            ch_y + (23.5 - th) / 2.0 + 1.0,
            name,
            ts,
            if active { pal().accent_text } else { mix(pal().text2, pal().accent_text, hv) },
        );
        cx += cw + 6.0;
    }
}

fn draw_city_suggest(p: &Painter, s: &DrawingSession, st: &Settings, ui: &Ui, col_w: f32, y_off: f32) {
    let Some(list) = &st.suggest else { return };
    let sx = 0.0f32;
    let sy = CITY_SEARCH_Y + 32.0 + 5.0 + y_off;
    let sw = col_w;
    let item_h = 28.25f32;
    // 横版下搜索建议排成两列（最多 6 条 / 3 行），避免面板过度增高或需要滚动
    let two_col = ui.landscape && !list.is_empty();
    let visible = if two_col { list.len().min(6) } else { list.len() };
    let rows = if two_col { visible.div_ceil(2) } else { 0 };
    let sh = if two_col {
        8.0 + rows as f32 * item_h
    } else {
        8.0 + if list.is_empty() { 32.0 } else { item_h * list.len() as f32 }
    };
    ui.add_hot(Hot::SgBox, sx, sy, sw, sh);
    p.shadow_rrect(s, sx, sy, sw, sh, 10.0, 14.0, 8.0, pal().pop_shadow());
    crate::ui::fill_card(p, s, sx, sy, sw, sh, 10.0);
    p.inset_border(s, sx, sy, sw, sh, 10.0, pal().line(0.07), 1.0);
    if list.is_empty() {
        let t_empty = Ts::new(12.0, W_NORMAL, 0.0);
        let eh = p.text_height(&t_empty);
        p.text_center(
            s,
            sx + sw / 2.0,
            sy + 4.0 + (32.0 - eh) / 2.0,
            &format!("没有找到“{}”", st.query),
            &t_empty,
            pal().text3,
        );
    } else if two_col {
        let t_name = Ts::new(12.5, W_SEMI, 0.0);
        let t_sub = Ts::new(11.0, W_NORMAL, 0.0);
        let gap = 4.0f32;
        let cw = (sw - 8.0 - gap) / 2.0;
        for i in 0..visible {
            let it = &list[i];
            let col = i / rows;
            let row = i % rows;
            let ix = sx + 4.0 + col as f32 * (cw + gap);
            let iy = sy + 4.0 + row as f32 * item_h;
            ui.add_hot(Hot::SgItem(i), ix, iy, cw, item_h);
            let hv = ui.ham(Hot::SgItem(i));
            if hv > 0.001 {
                p.fill_rrect(s, ix, iy, cw, item_h, 6.0, pal().hover(0.06 * hv));
            }
            let ny = iy + 6.0;
            let nw = p.text(s, ix + 8.0, ny, &it.name, &t_name, pal().text);
            let sub_x = ix + 8.0 + nw + 6.0;
            let sub_w = (ix + cw - 6.0) - sub_x;
            if sub_w > 0.0 && !it.sub.is_empty() {
                p.text_trim(s, sub_x, ny + 1.0, sub_w, &it.sub, &t_sub, pal().text3);
            }
        }
    } else {
        let t_name = Ts::new(12.5, W_SEMI, 0.0);
        let t_sub = Ts::new(11.0, W_NORMAL, 0.0);
        for (i, it) in list.iter().enumerate() {
            let iy = sy + 4.0 + i as f32 * item_h;
            ui.add_hot(Hot::SgItem(i), sx + 4.0, iy, sw - 8.0, item_h);
            let hv = ui.ham(Hot::SgItem(i));
            if hv > 0.001 {
                p.fill_rrect(s, sx + 4.0, iy, sw - 8.0, item_h, 6.0, pal().hover(0.06 * hv));
            }
            let ny = iy + 6.0;
            let nw = p.text(s, sx + 12.0, ny, &it.name, &t_name, pal().text);
            let sub_x = sx + 12.0 + nw + 8.0;
            let sub_w = (sx + sw - 12.0) - sub_x;
            if sub_w > 0.0 && !it.sub.is_empty() {
                let sub_y = ny + 1.0;
                p.text_trim(s, sub_x, sub_y, sub_w, &it.sub, &t_sub, pal().text3);
            }
        }
    }
}

fn draw_help_bubble(p: &Painter, s: &DrawingSession, ui: &Ui, y_off: f32) {
    let hh = if matches!(ui.hover, Some(Hot::Help)) { 1.0 } else { ui.ham(Hot::Help) };
    if hh <= 0.001 {
        return;
    }
    let t_label = Ts::new(11.5, W_NORMAL, 0.0).ls(0.4);
    let lw = p.text_width(&t_label, "天气位置");
    let hx = lw + 4.0;
    let hy = LABEL_TOP + 0.5 + y_off;
    let t_pop = Ts::new(11.5, W_NORMAL, POP_LH);
    let th = wrap_h(p, HELP_TEXT, HELP_W - 22.0, &t_pop, POP_LH);
    let (bx, by, bw, bh) = (hx - 6.0, hy + 14.0 + 5.0, HELP_W, th + 18.0);
    // 气泡覆盖住下方卡片，悬停气泡本身保持问号状态
    ui.add_hot(Hot::Help, bx, hy + 14.0, bw, bh + 5.0);
    p.shadow_rrect(s, bx, by, bw, bh, 9.0, 12.0, 6.0, pal().pop_shadow());
    crate::ui::fill_card(p, s, bx, by, bw, bh, 9.0);
    p.inset_border(s, bx, by, bw, bh, 9.0, pal().line(0.07), 1.0);
    p.text_wrap(s, bx + 11.0, by + 9.0, HELP_W - 22.0, HELP_TEXT, &t_pop, pal().text2, POP_LH);
}

// ---------------------------------------------------------------------------
// 设置→外观：外观模式 / 预设颜色 / 文字 / 自定义背景图 / 材质 / 透明度 + 颜色选择器
// ---------------------------------------------------------------------------

const AP_PAD_X: f32 = 12.0;
const AP_TOP: f32 = 14.0;
/// 分组标题占位（标题行 + 与卡片间距）
const AP_LABEL_H: f32 = 21.0;
const AP_GAP: f32 = 12.0;
const AP_PAD_Y: f32 = 10.0;
/// 卡片内分隔线占位（上 8 + 1px 线 + 下 8）
const AP_DIV_H: f32 = 17.0;
const AP_RADIUS: f32 = 10.0;
const AP_TOG_H: f32 = 26.0;
/// 滑块轨道可点击高度
const AP_SLIDER_H: f32 = 24.0;
const AP_SWATCH: f32 = 22.0;
const AP_SWATCH_GAP: f32 = 8.0;
const AP_GALLERY_H: f32 = 48.0;
const AP_GALLERY_GAP: f32 = 8.0;
const AP_COLOR_ROW_H: f32 = 42.0;
/// 颜色选择器浮层尺寸（与 index.html 原型一致：宽 236，内容高度约 318）
const CP_W: f32 = 236.0;
const CP_H: f32 = 318.0;

const AP_PRESET_DESC: &str = "一键切换整套配色（面板底色 + 强调色），浅色 / 深色各自适配；自定义「强调文字」后以自定义为准";
const AP_TEXT_SIZE_DESC: &str = "全局字体缩放 90%～115%，只影响文字大小";
const AP_BG_HINT: &str = "点击 ＋ 添加图片，最多 6 张；点缩略图切换，右上角 × 删除";
const AP_BG_DESC: &str = "0% 全磨砂淡化，100% 原图清晰；未添加图片时无效果";
const AP_GLASS_DESC: &str = "所有卡片与面板呈现磨砂玻璃与高光质感";
const AP_PAGE_ALPHA_DESC: &str = "整个页面底板（主界面与设置页）透出桌面的程度";
const AP_CARD_ALPHA_DESC: &str = "页面上每个模块卡片底色的透明度；文字、图标与描边不受影响";

fn ap_desc_ts() -> Ts {
    Ts::new(11.0, W_NORMAL, 15.95)
}

fn ap_desc_h(p: &Painter, text: &str, w: f32) -> f32 {
    wrap_h(p, text, w, &ap_desc_ts(), 15.95)
}

/// 外观页卡片底色 + 1px 描边
fn ap_card(p: &Painter, s: &DrawingSession, x: f32, y: f32, w: f32, h: f32) {
    crate::ui::fill_card(p, s, x, y, w, h, AP_RADIUS);
    p.inset_border(s, x, y, w, h, AP_RADIUS, pal().line(0.06), 1.0);
}

/// 卡片内分隔线（占位 AP_DIV_H = 17，线位于 y + 8）
fn ap_div(p: &Painter, s: &DrawingSession, y: f32, w: f32) {
    p.fill_rect(s, AP_PAD_X, y + 8.0, (w - AP_PAD_X * 2.0).max(0.0), 1.0, pal().line(0.055));
}

/// 分组标题（块顶部 y=0），可选右侧计数/说明
fn ap_label(p: &Painter, s: &DrawingSession, text: &str, right: Option<&str>, w: f32) {
    let t_label = Ts::new(11.5, W_NORMAL, 0.0).ls(0.4);
    p.text(s, 2.0, 0.0, text, &t_label, pal().text3);
    if let Some(r) = right {
        p.text_right(s, w - 2.0, 0.0, r, &t_label, pal().text3);
    }
}

/// 通用滑块（文字大小 / 页面背景透明度 / 卡片透明度 / 背景图浓度共用）：
/// 拖拽实时预览，松手提交保存；轨道几何按 kind 记入 `ui.style_tracks`。
fn draw_ap_slider(p: &Painter, s: &DrawingSession, ui: &Ui, kind: u8, x0: f32, cy: f32, w: f32, frac: f32) {
    ui.add_hot(Hot::StStyleSlider(kind), x0, cy - 12.0, w, 24.0);
    let (ox, _oy) = ui.hot_off.get();
    let mut tracks = ui.style_tracks.get();
    tracks[kind as usize] = (ox + x0, w);
    ui.style_tracks.set(tracks);
    let track_h = 6.0f32;
    p.fill_rrect(s, x0, cy - track_h / 2.0, w, track_h, track_h / 2.0, pal().line(0.12));
    let frac = frac.clamp(0.0, 1.0);
    let thumb_x = x0 + w * frac;
    if thumb_x - x0 > 1.0 {
        let fill_w = (thumb_x - x0).max(track_h);
        p.fill_rrect(s, x0, cy - track_h / 2.0, fill_w, track_h, track_h / 2.0, pal().accent);
    }
    let hov = ui.ham(Hot::StStyleSlider(kind));
    let r = 8.0 + hov;
    p.fill_ellipse(s, thumb_x, cy + 1.0, r + 1.5, r + 1.5, pal().shadow(0.16));
    p.fill_ellipse(s, thumb_x, cy, r, r, WHITE);
    p.stroke_circle(s, thumb_x, cy, r - 0.5, pal().accent, 2.0);
}

/// 滑块块高度：标题行 18 + 间距 4 + 滑轨区 24 + 间距 4 + 说明
fn ap_slider_block_h(p: &Painter, desc: &str, inner: f32) -> f32 {
    18.0 + 4.0 + AP_SLIDER_H + 4.0 + ap_desc_h(p, desc, inner)
}

/// 绘制一个滑块块（标题 + 数值 + 滑块 + 说明），返回占用高度。
fn draw_ap_slider_block(
    p: &Painter,
    s: &DrawingSession,
    ui: &Ui,
    x0: f32,
    y: f32,
    inner: f32,
    kind: u8,
    label: &str,
    value: &str,
    frac: f32,
    desc: &str,
) -> f32 {
    let t_lab = Ts::new(12.5, W_SEMI, 0.0);
    let t_val = Ts::new(11.0, W_NORMAL, 0.0).tab();
    p.text(s, x0, y, label, &t_lab, pal().text);
    p.text_right(s, x0 + inner, y + 1.5, value, &t_val, pal().accent_text);
    let cy = y + 18.0 + 4.0 + AP_SLIDER_H / 2.0;
    draw_ap_slider(p, s, ui, kind, x0, cy, inner, frac);
    let dy = y + 18.0 + 4.0 + AP_SLIDER_H + 4.0;
    let h = p.text_wrap(s, x0, dy, inner, desc, &ap_desc_ts(), pal().text3, 15.95);
    dy + h - y
}

// ---------- 块高度 ----------

fn ap_mode_card_h(p: &Painter, w: f32) -> f32 {
    let inner = w - AP_PAD_X * 2.0;
    AP_PAD_Y
        + AP_TOG_H
        + 7.0
        + ap_desc_h(p, &crate::theme::app_mode_desc(), inner)
        + AP_DIV_H
        + 18.0
        + 4.0
        + AP_SWATCH
        + 4.0
        + ap_desc_h(p, AP_PRESET_DESC, inner)
        + AP_PAD_Y
}

fn ap_mode_block_h(p: &Painter, w: f32) -> f32 {
    AP_LABEL_H + ap_mode_card_h(p, w)
}

fn ap_text_card_h(p: &Painter, w: f32) -> f32 {
    let inner = w - AP_PAD_X * 2.0;
    let rows_h = crate::theme::ROLE_COUNT as f32 * AP_COLOR_ROW_H + (crate::theme::ROLE_COUNT as f32 - 1.0);
    AP_PAD_Y + rows_h + AP_DIV_H + ap_slider_block_h(p, AP_TEXT_SIZE_DESC, inner) + AP_PAD_Y
}

fn ap_text_block_h(p: &Painter, w: f32) -> f32 {
    AP_LABEL_H + ap_text_card_h(p, w)
}

fn ap_gallery_rows(n: usize) -> usize {
    let slots = n.min(crate::theme::MAX_SKIN_IMAGES) + usize::from(n < crate::theme::MAX_SKIN_IMAGES);
    if slots == 0 {
        1
    } else {
        slots.div_ceil(3)
    }
}

fn ap_bg_card_h(p: &Painter, ui: &Ui, w: f32) -> f32 {
    let inner = w - AP_PAD_X * 2.0;
    let rows = ap_gallery_rows(crate::theme::skin_gallery().len()) as f32;
    let gal_h = rows * AP_GALLERY_H + (rows - 1.0).max(0.0) * AP_GALLERY_GAP;
    let err_h = if ui.skin_err.is_some() { 4.0 + 16.0 } else { 0.0 };
    AP_PAD_Y
        + gal_h
        + 8.0
        + ap_desc_h(p, AP_BG_HINT, inner)
        + err_h
        + AP_DIV_H
        + ap_slider_block_h(p, AP_BG_DESC, inner)
        + AP_PAD_Y
}

fn ap_bg_block_h(p: &Painter, ui: &Ui, w: f32) -> f32 {
    AP_LABEL_H + ap_bg_card_h(p, ui, w)
}

fn ap_material_card_h(p: &Painter, w: f32) -> f32 {
    let inner = w - AP_PAD_X * 2.0;
    let desc_h = ap_desc_h(p, AP_GLASS_DESC, inner - 52.0);
    let row_h = (17.0 + 2.0 + desc_h).max(22.0);
    AP_PAD_Y + row_h + AP_PAD_Y
}

fn ap_material_block_h(p: &Painter, w: f32) -> f32 {
    AP_LABEL_H + ap_material_card_h(p, w)
}

fn ap_alpha_card_h(p: &Painter, w: f32) -> f32 {
    let inner = w - AP_PAD_X * 2.0;
    AP_PAD_Y
        + ap_slider_block_h(p, AP_PAGE_ALPHA_DESC, inner)
        + AP_DIV_H
        + ap_slider_block_h(p, AP_CARD_ALPHA_DESC, inner)
        + AP_PAD_Y
}

fn ap_alpha_block_h(p: &Painter, w: f32) -> f32 {
    AP_LABEL_H + ap_alpha_card_h(p, w)
}

/// 外观页布局：5 个块（外观模式 / 文字 / 自定义背景图 / 材质 / 透明度）的 (x, y) 与宽度，
/// 以及内容总高度。竖版单列依次堆叠；横版外观模式跨两列，其余两两成行。
struct ApLayout {
    blocks: [((f32, f32), f32); 5],
    content_h: f32,
}

fn ap_layout(p: &Painter, ui: &Ui, pw: f32) -> ApLayout {
    if ui.landscape {
        let col_w = (pw - PAD_X * 2.0 - COL_GAP) / 2.0;
        let sw = pw - PAD_X * 2.0;
        let x1 = PAD_X;
        let x2 = PAD_X + col_w + COL_GAP;
        let mode = ((x1, AP_TOP), sw);
        let y2 = AP_TOP + ap_mode_block_h(p, sw) + AP_GAP;
        let h_text = ap_text_block_h(p, col_w);
        let h_bg = ap_bg_block_h(p, ui, col_w);
        let text = ((x1, y2), col_w);
        let bg = ((x2, y2), col_w);
        let y3 = y2 + h_text.max(h_bg) + AP_GAP;
        let h_mat = ap_material_block_h(p, col_w);
        let h_alpha = ap_alpha_block_h(p, col_w);
        let mat = ((x1, y3), col_w);
        let alpha = ((x2, y3), col_w);
        let content_h = y3 + h_mat.max(h_alpha) + 10.0;
        ApLayout {
            blocks: [mode, text, bg, mat, alpha],
            content_h,
        }
    } else {
        let w = pw - PAD_X * 2.0;
        let x = PAD_X;
        let mut y = AP_TOP;
        let mode = ((x, y), w);
        y += ap_mode_block_h(p, w) + AP_GAP;
        let text = ((x, y), w);
        y += ap_text_block_h(p, w) + AP_GAP;
        let bg = ((x, y), w);
        y += ap_bg_block_h(p, ui, w) + AP_GAP;
        let mat = ((x, y), w);
        y += ap_material_block_h(p, w) + AP_GAP;
        let alpha = ((x, y), w);
        y += ap_alpha_block_h(p, w) + 10.0;
        ApLayout {
            blocks: [mode, text, bg, mat, alpha],
            content_h: y,
        }
    }
}

fn ap_content_h(p: &Painter, ui: &Ui, pw: f32) -> f32 {
    ap_layout(p, ui, pw).content_h
}

// ---------- 块 1：外观模式 + 预设颜色 ----------

fn draw_seg4(
    p: &Painter,
    s: &DrawingSession,
    ui: &Ui,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    labels: [&str; 4],
    current: u8,
    hot: impl Fn(u8) -> Hot,
) {
    let gap = 4.0f32;
    let seg_w = (w - gap * 3.0) / 4.0;
    for (i, label) in labels.iter().enumerate() {
        let idx = i as u8;
        let bx = x + i as f32 * (seg_w + gap);
        let hh = hot(idx);
        ui.add_hot(hh, bx, y, seg_w, h);
        let active = current == idx;
        let hv = if active { 0.0 } else { ui.ham(hh) };
        if active {
            p.fill_rrect(s, bx, y, seg_w, h, 7.0, pal().accent);
        } else {
            p.fill_rrect(s, bx, y, seg_w, h, 7.0, mix(pal().chip_soft, pal().chip_soft_hover, hv));
        }
        let ts = Ts::new(11.5, if active { W_SEMI } else { W_NORMAL }, 0.0);
        let tw = p.text_width(&ts, label);
        let th = p.text_height(&ts);
        let col = if active { WHITE } else { mix(pal().text2, pal().text, hv) };
        p.text(s, bx + (seg_w - tw) / 2.0, y + (h - th) / 2.0, label, &ts, col);
    }
}

/// 当前是否以自定义强调色覆盖了预设颜色
fn ap_accent_overridden() -> bool {
    crate::theme::custom_on() && crate::theme::role_color(crate::theme::ROLE_ACCENT).is_some()
}

fn draw_ap_mode(p: &Painter, s: &DrawingSession, ui: &Ui, w: f32) {
    ap_label(p, s, "外观模式", None, w);
    let y = AP_LABEL_H;
    let card_h = ap_mode_card_h(p, w);
    ap_card(p, s, 0.0, y, w, card_h);
    let x0 = AP_PAD_X;
    let inner = w - AP_PAD_X * 2.0;
    let mut cy = y + AP_PAD_Y;

    draw_seg4(p, s, ui, x0, cy, inner, AP_TOG_H, ["自动", "浅色", "深色", "自定义"], ui.theme, |i| Hot::Theme(i));
    cy += AP_TOG_H + 7.0;

    let desc = crate::theme::app_mode_desc();
    cy += p.text_wrap(s, x0, cy, inner, &desc, &ap_desc_ts(), pal().text3, 15.95);
    ap_div(p, s, cy, w);
    cy += AP_DIV_H;

    // 预设颜色标题行
    let t_lab = Ts::new(12.5, W_SEMI, 0.0);
    let t_val = Ts::new(11.0, W_NORMAL, 0.0);
    p.text(s, x0, cy, "预设颜色", &t_lab, pal().text);
    let name = if ap_accent_overridden() {
        "自定义".to_string()
    } else {
        crate::theme::accent_preset_name(crate::theme::accent_preset_index()).to_string()
    };
    p.text_right(s, x0 + inner, cy + 1.5, &name, &t_val, pal().accent_text);
    cy += 18.0 + 4.0;

    // 9 个预设色点
    let overridden = ap_accent_overridden();
    let cur_preset = crate::theme::accent_preset_index();
    for i in 0..crate::theme::SKIN_PRESETS.len() {
        let cx = x0 + i as f32 * (AP_SWATCH + AP_SWATCH_GAP) + AP_SWATCH / 2.0;
        let cyc = cy + AP_SWATCH / 2.0;
        let hot = Hot::StAccent(i as u8);
        ui.add_hot(hot, cx - 13.0, cyc - 13.0, 26.0, 26.0);
        let hv = ui.ham(hot);
        let col = crate::theme::preset_palette(i).accent;
        let col = ColorF::new(col.r, col.g, col.b, 1.0);
        let r = 11.0 + 1.2 * hv;
        let selected = !overridden && cur_preset == i;
        p.fill_ellipse(s, cx, cyc, r, r, col);
        p.stroke_circle(s, cx, cyc, r - 0.4, rgba(0, 0, 0, 0.10), 1.0);
        if selected {
            p.stroke_circle(s, cx, cyc, r + 3.0, col, 2.0);
            let t_chk = Ts::new(11.0, W_BOLD, 0.0);
            let ch = p.text_height(&t_chk);
            p.text_center(s, cx, cyc - ch / 2.0, "✓", &t_chk, WHITE);
        }
    }
    cy += AP_SWATCH + 4.0;

    p.text_wrap(s, x0, cy, inner, AP_PRESET_DESC, &ap_desc_ts(), pal().text3, 15.95);
}

// ---------- 块 2：文字（6 类角色色块 + 文字大小） ----------

/// 角色色块标签：自定义时显示 HEX（透明度 < 100% 时追加 " · NN%"），否则「跟随主题」
fn ap_chip_label(col: &crate::theme::RoleColor, custom: bool) -> String {
    if !custom {
        return "跟随主题".to_string();
    }
    let hex = col.to_hex6();
    if col.a < 254 {
        format!("{hex} · {}%", (col.a as f32 / 255.0 * 100.0).round() as u32)
    } else {
        hex
    }
}

fn draw_ap_text(p: &Painter, s: &DrawingSession, ui: &Ui, w: f32) {
    ap_label(p, s, "文字", None, w);
    let y = AP_LABEL_H;
    let card_h = ap_text_card_h(p, w);
    ap_card(p, s, 0.0, y, w, card_h);
    let x0 = AP_PAD_X;
    let inner = w - AP_PAD_X * 2.0;

    let t_name = Ts::new(12.5, W_SEMI, 0.0);
    let t_desc = Ts::new(10.5, W_NORMAL, 0.0);
    let t_chip = Ts::new(11.5, W_NORMAL, 0.0).tab();
    let rows_top = y + AP_PAD_Y;
    for i in 0..crate::theme::ROLE_COUNT {
        let ry = rows_top + i as f32 * (AP_COLOR_ROW_H + 1.0);
        if i > 0 {
            p.fill_rect(s, x0, ry - 1.0, inner, 1.0, pal().line(0.055));
        }
        let (col, custom) = crate::theme::role_display(i);
        let label = ap_chip_label(&col, custom);
        let tw = p.text_width(&t_chip, &label);
        let cw = 5.0 + 18.0 + 6.0 + tw + 8.0;
        let ch = 28.0;
        let cx = x0 + inner - cw;
        let cy = ry + (AP_COLOR_ROW_H - ch) / 2.0;
        let hot = Hot::StColorChip(i as u8);
        ui.add_hot(hot, cx, cy, cw, ch);
        let hv = ui.ham(hot);
        let (ox, oy) = ui.hot_off.get();
        let mut rects = ui.chip_rects.get();
        rects[i] = (ox + cx, oy + cy, cw, ch);
        ui.chip_rects.set(rects);

        // 左侧：角色名称 + 说明（可用宽度 = 色块左侧留 10px）
        let text_max = (cx - x0 - 10.0).max(20.0);
        p.text(s, x0, ry + 4.0, crate::theme::ROLE_NAMES[i], &t_name, pal().text);
        p.text_trim(s, x0, ry + 21.0, text_max, crate::theme::ROLE_DESCS[i], &t_desc, pal().text3);

        // 右侧色块
        let bg = crate::ui::card_surface(crate::theme::eff_card_alpha_f());
        p.fill_rrect(s, cx, cy, cw, ch, 7.0, bg);
        let border = if hv > 0.001 { pal().accent } else { pal().line(0.08) };
        p.inset_border(s, cx, cy, cw, ch, 7.0, border, 1.0);
        p.fill_rrect(s, cx + 5.0, cy + 5.0, 18.0, 18.0, 4.0, col.to_colorf());
        p.inset_border(s, cx + 5.0, cy + 5.0, 18.0, 18.0, 4.0, black(0.14), 1.0);
        let th = p.text_height(&t_chip);
        p.text(s, cx + 5.0 + 18.0 + 6.0, cy + (ch - th) / 2.0, &label, &t_chip, mix(pal().text2, pal().text, hv));
    }

    let rows_h = crate::theme::ROLE_COUNT as f32 * AP_COLOR_ROW_H + (crate::theme::ROLE_COUNT as f32 - 1.0);
    let mut cy = rows_top + rows_h;
    ap_div(p, s, cy, w);
    cy += AP_DIV_H;
    let pct = crate::theme::eff_text_size();
    let frac = (pct as f32 - 90.0) / 25.0;
    draw_ap_slider_block(p, s, ui, x0, cy, inner, 0, "文字大小", &format!("{pct}%"), frac, AP_TEXT_SIZE_DESC);
}

// ---------- 块 3：自定义背景图（图库 + 浓度） ----------

/// 圆角缩略图（cover 裁切；无图 / 解码失败时显示暖色占位渐变）
fn ap_draw_thumb(p: &Painter, s: &DrawingSession, path: &std::path::Path, px: f32, py: f32, pw: f32, ph: f32) {
    let mut drew = false;
    if let Some(bmp) = crate::ui::skin_image_bitmap(s, path) {
        let bw = bmp.width();
        let bh = bmp.height();
        if bw > 0.5 && bh > 0.5 {
            let sc = (pw / bw).max(ph / bh);
            let (dw, dh) = (bw * sc, bh * sc);
            let dest = Rect::from_xywh(px + (pw - dw) / 2.0, py + (ph - dh) / 2.0, dw, dh);
            let clip = Rect::from_xywh(px, py, pw, ph);
            s.with_clip(&clip, || s.draw_bitmap(&bmp, &dest, 1.0));
            drew = true;
        }
    }
    if !drew {
        p.fill_rrect_linear(
            s,
            px,
            py,
            pw,
            ph,
            8.0,
            180.0,
            &[
                (0.0, rgba(0xf7, 0xee, 0xe2, 1.0)),
                (1.0, rgba(0xe8, 0xd8, 0xc2, 1.0)),
            ],
        );
    }
}

fn draw_ap_bg(p: &Painter, s: &DrawingSession, ui: &Ui, w: f32) {
    let images = crate::theme::skin_gallery();
    let n = images.len().min(crate::theme::MAX_SKIN_IMAGES);
    let max_n = crate::theme::MAX_SKIN_IMAGES;
    ap_label(p, s, "自定义背景图", Some(&format!("{n}/{max_n}")), w);
    let y = AP_LABEL_H;
    let card_h = ap_bg_card_h(p, ui, w);
    ap_card(p, s, 0.0, y, w, card_h);

    let x0 = AP_PAD_X;
    let inner = w - AP_PAD_X * 2.0;
    let cw = (inner - AP_GALLERY_GAP * 2.0) / 3.0;
    let ch = AP_GALLERY_H;
    let gal_top = y + AP_PAD_Y;
    let active_path = if crate::theme::is_custom_skin() {
        crate::theme::custom_skin_file()
    } else {
        None
    };

    // 图库缩略图
    for idx in 0..n {
        let col = idx % 3;
        let row = idx / 3;
        let cx = x0 + col as f32 * (cw + AP_GALLERY_GAP);
        let cy = gal_top + row as f32 * (ch + AP_GALLERY_GAP);
        let selected = active_path.as_deref() == Some(images[idx].as_path());
        let hot = Hot::StSkinPick(idx as u8);
        ui.add_hot(hot, cx, cy, cw, ch);
        let hv = ui.ham(hot);
        ap_draw_thumb(p, s, &images[idx], cx, cy, cw, ch);
        // 圆角描边：选中 2px 强调色描边；悬停淡强调色；否则 1px 淡黑边
        if selected {
            p.inset_border(s, cx, cy, cw, ch, 8.0, pal().accent, 2.0);
        } else {
            let bc = mix(rgba(0, 0, 0, 0.08), pal().accent_text, hv * 0.6);
            p.inset_border(s, cx, cy, cw, ch, 8.0, bc, 1.0);
        }
        if selected {
            let ccx = cx + 4.0 + 8.0;
            let ccy = cy + ch - 4.0 - 8.0;
            p.fill_ellipse(s, ccx, ccy, 8.0, 8.0, pal().accent);
            let t_chk = Ts::new(10.0, W_BOLD, 0.0);
            let th = p.text_height(&t_chk);
            p.text_center(s, ccx, ccy - th / 2.0, "✓", &t_chk, WHITE);
        }
        // 右上角删除按钮（圆形 ×，热区放大到 24×24）
        let del_hot = Hot::StSkinDelete(idx as u8);
        let (dx, dy, ds) = (cx + cw - 4.0, cy + 4.0, 18.0);
        ui.add_hot(del_hot, dx - 3.0, dy - 3.0, 24.0, 24.0);
        let dhv = ui.ham(del_hot);
        let dcol = mix(rgba(0x1f, 0x23, 0x29, 0.95), rgba(0xd6, 0x3c, 0x36, 0.98), dhv);
        p.fill_ellipse(s, dx, dy, ds / 2.0, ds / 2.0, dcol);
        p.icon(s, &icons::CLOSE, dx - 4.5, dy - 4.5, 9.0, WHITE);
    }

    // 未满 6 张：末尾显示「添加」虚线格（＋）
    if n < max_n {
        let idx = n;
        let col = idx % 3;
        let row = idx / 3;
        let cx = x0 + col as f32 * (cw + AP_GALLERY_GAP);
        let cy = gal_top + row as f32 * (ch + AP_GALLERY_GAP);
        let hot = Hot::StSkinUpload;
        ui.add_hot(hot, cx, cy, cw, ch);
        let hv = ui.ham(hot);
        p.fill_rrect(s, cx, cy, cw, ch, 8.0, mix(pal().hover(0.025), pal().hover(0.055), hv));
        let stroke = mix(mix(pal().line(0.18), pal().text3, 0.0), pal().accent_text, hv * 0.85);
        p.stroke_rrect(s, cx + 0.75, cy + 0.75, cw - 1.5, ch - 1.5, 7.25, stroke, 1.5);
        let pc = mix(pal().text3, pal().accent_text, hv);
        let (pcx, pcy) = (cx + cw / 2.0, cy + ch / 2.0);
        p.fill_rrect(s, pcx - 9.0, pcy - 1.2, 18.0, 2.4, 1.2, pc);
        p.fill_rrect(s, pcx - 1.2, pcy - 9.0, 2.4, 18.0, 1.2, pc);
    }

    let rows = ap_gallery_rows(n) as f32;
    let gal_bottom = gal_top + rows * ch + (rows - 1.0).max(0.0) * AP_GALLERY_GAP;
    let mut cy = gal_bottom + 8.0;
    cy += p.text_wrap(s, x0, cy, inner, AP_BG_HINT, &ap_desc_ts(), pal().text3, 15.95);
    if let Some(err) = &ui.skin_err {
        cy += 4.0;
        p.text_trim(s, x0, cy, inner, &format!("添加失败：{err}"), &ap_desc_ts(), pal().rest);
        cy += 16.0;
    }
    ap_div(p, s, cy, w);
    cy += AP_DIV_H;
    let pct = crate::ui::skin_level_pct();
    draw_ap_slider_block(
        p,
        s,
        ui,
        x0,
        cy,
        inner,
        3,
        "背景图浓度",
        &format!("{pct}%"),
        pct as f32 / 100.0,
        AP_BG_DESC,
    );
}

// ---------- 块 4：材质（液态玻璃） ----------

fn draw_ap_material(p: &Painter, s: &DrawingSession, ui: &Ui, w: f32) {
    ap_label(p, s, "材质", None, w);
    let y = AP_LABEL_H;
    let card_h = ap_material_card_h(p, w);
    ap_card(p, s, 0.0, y, w, card_h);
    let x0 = AP_PAD_X;
    let inner = w - AP_PAD_X * 2.0;
    let row_y = y + AP_PAD_Y;

    ui.add_hot(Hot::Glass, x0, row_y, inner, card_h - AP_PAD_Y * 2.0);
    let hv = ui.ham(Hot::Glass);
    let t_title = Ts::new(12.5, W_SEMI, 0.0);
    p.text(s, x0, row_y, "液态玻璃", &t_title, pal().text);
    p.text_wrap(s, x0, row_y + 19.0, inner - 52.0, AP_GLASS_DESC, &ap_desc_ts(), pal().text3, 15.95);
    let (tw, th) = (40.0f32, 22.0f32);
    let tx = x0 + inner - tw;
    let ty = row_y + (card_h - AP_PAD_Y * 2.0 - th) / 2.0;
    let on = ui.glass;
    let track = if on { mix(pal().accent, pal().accent_hover, hv) } else { mix(pal().toggle_off, pal().text3, hv * 0.25) };
    p.fill_rrect(s, tx, ty, tw, th, 11.0, track);
    let kx = if on { tx + tw - 11.0 } else { tx + 11.0 };
    p.fill_ellipse(s, kx, ty + th / 2.0, 8.0, 8.0, WHITE);
}

// ---------- 块 5：透明度（页面背景 + 卡片） ----------

fn draw_ap_alpha(p: &Painter, s: &DrawingSession, ui: &Ui, w: f32) {
    ap_label(p, s, "透明度", None, w);
    let y = AP_LABEL_H;
    let card_h = ap_alpha_card_h(p, w);
    ap_card(p, s, 0.0, y, w, card_h);
    let x0 = AP_PAD_X;
    let inner = w - AP_PAD_X * 2.0;
    let mut cy = y + AP_PAD_Y;
    let pa = crate::theme::eff_page_alpha();
    cy += draw_ap_slider_block(
        p,
        s,
        ui,
        x0,
        cy,
        inner,
        1,
        "页面背景透明度",
        &format!("{pa}%"),
        pa as f32 / 100.0,
        AP_PAGE_ALPHA_DESC,
    );
    ap_div(p, s, cy, w);
    cy += AP_DIV_H;
    let ca = crate::theme::eff_card_alpha();
    draw_ap_slider_block(
        p,
        s,
        ui,
        x0,
        cy,
        inner,
        2,
        "卡片透明度",
        &format!("{ca}%"),
        ca as f32 / 100.0,
        AP_CARD_ALPHA_DESC,
    );
}

// ---------- 颜色选择器浮层（z-index 300） ----------

fn cp_round_thumb(p: &Painter, s: &DrawingSession, cx: f32, cy: f32) {
    p.fill_ellipse(s, cx, cy, 8.0, 8.0, rgba(0, 0, 0, 0.30));
    p.fill_ellipse(s, cx, cy, 6.9, 6.9, WHITE);
}

/// 绘制输入框（HEX / 透明度数值），返回框内文字起始 x（供光标定位）。
fn draw_cp_input(
    p: &Painter,
    s: &DrawingSession,
    ui: &Ui,
    hot: Hot,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    text: &str,
    focused: bool,
    align_right: bool,
) -> f32 {
    ui.add_hot(hot, x, y, w, h);
    let border = if focused { pal().accent } else { pal().line(0.12) };
    p.inset_border(s, x, y, w, h, 7.0, border, if focused { 1.5 } else { 1.0 });
    let t = Ts::new(11.5, W_NORMAL, 0.0).tab();
    let th = p.text_height(&t);
    let ty = y + (h - th) / 2.0;
    if align_right {
        p.text_right(s, x + w - 6.0, ty, text, &t, pal().text);
        x + w - 6.0 - p.text_width(&t, text)
    } else {
        let tx = x + 8.0;
        p.text(s, tx, ty, text, &t, pal().text);
        tx + p.text_width(&t, text)
    }
}

fn draw_color_picker(p: &Painter, s: &DrawingSession, ui: &Ui, cp: &CpState, ph: f32) {
    let pw = ui.panel_w();
    let anchors = ui.chip_rects.get();
    let (ax, ay, aw, ah) = anchors[(cp.role as usize).min(crate::theme::ROLE_COUNT - 1)];
    let (ax, ay, aw, ah) = if aw <= 0.0 { (pw - 44.0, 120.0, 12.0, 12.0) } else { (ax, ay, aw, ah) };
    let left = (ax + aw - CP_W).clamp(8.0, (pw - CP_W - 8.0).max(8.0));
    let mut top = ay + ah + 8.0;
    if top + CP_H > ph - 8.0 {
        top = (ay - CP_H - 8.0).max(8.0);
    }
    cp.pos.set((left, top));
    let (x, y) = (left, top);

    // 投影 + 浮层底
    p.shadow_rrect(
        s,
        x,
        y,
        CP_W,
        CP_H,
        12.0,
        22.0,
        10.0,
        if is_dark() { rgba(0, 0, 0, 0.60) } else { rgba(10, 25, 50, 0.32) },
    );
    p.fill_rrect(s, x, y, CP_W, CP_H, 12.0, pal().surface);
    p.inset_border(s, x, y, CP_W, CP_H, 12.0, pal().line(0.08), 1.0);
    ui.add_hot(Hot::CpPanel, x, y, CP_W, CP_H);

    let x0 = x + 12.0;
    let inner = CP_W - 24.0;
    let col = cp.color();
    let cf = col.to_colorf();
    let opaque = ColorF::new(cf.r, cf.g, cf.b, 1.0);

    // 头部：色块 + 角色名 + 「自定义色」
    let y0 = y + 12.0;
    p.fill_rrect(s, x0, y0, 18.0, 18.0, 5.0, cf);
    p.inset_border(s, x0, y0, 18.0, 18.0, 5.0, black(0.14), 1.0);
    let t_title = Ts::new(12.0, W_SEMI, 0.0);
    let th = p.text_height(&t_title);
    let role_name = crate::theme::ROLE_NAMES[(cp.role as usize).min(crate::theme::ROLE_COUNT - 1)];
    p.text(s, x0 + 26.0, y0 + (18.0 - th) / 2.0, role_name, &t_title, pal().text);
    let t_small = Ts::new(10.5, W_NORMAL, 0.0);
    let sh = p.text_height(&t_small);
    p.text_right(s, x0 + inner, y0 + (18.0 - sh) / 2.0, "自定义色", &t_small, pal().text3);

    // 色相-明度方块（底层纯色相 → 右白渐变 → 上黑渐变）
    let sv_y = y0 + 18.0 + 8.0;
    let (sv_w, sv_h) = (inner, 150.0);
    p.fill_rrect(s, x0, sv_y, sv_w, sv_h, 8.0, opaque);
    p.fill_rrect_linear(s, x0, sv_y, sv_w, sv_h, 8.0, 90.0, &[(0.0, white(1.0)), (1.0, white(0.0))]);
    p.fill_rrect_linear(s, x0, sv_y, sv_w, sv_h, 8.0, 0.0, &[(0.0, black(1.0)), (1.0, black(0.0))]);
    let dot_x = x0 + cp.sat * sv_w;
    let dot_y = sv_y + (1.0 - cp.val) * sv_h;
    p.fill_ellipse(s, dot_x, dot_y, 7.0, 7.0, rgba(0, 0, 0, 0.38));
    p.fill_ellipse(s, dot_x, dot_y, 6.0, 6.0, WHITE);
    p.fill_ellipse(s, dot_x, dot_y, 4.2, 4.2, opaque);

    // 色相条
    let hue_y = sv_y + sv_h + 10.0;
    let hue_h = 12.0;
    p.fill_rrect_linear(
        s,
        x0,
        hue_y,
        inner,
        hue_h,
        6.0,
        90.0,
        &[
            (0.0, rgba(255, 0, 0, 1.0)),
            (1.0 / 6.0, rgba(255, 255, 0, 1.0)),
            (2.0 / 6.0, rgba(0, 255, 0, 1.0)),
            (0.5, rgba(0, 255, 255, 1.0)),
            (4.0 / 6.0, rgba(0, 0, 255, 1.0)),
            (5.0 / 6.0, rgba(255, 0, 255, 1.0)),
            (1.0, rgba(255, 0, 0, 1.0)),
        ],
    );
    cp_round_thumb(p, s, x0 + (cp.hue / 360.0).clamp(0.0, 1.0) * inner, hue_y + hue_h / 2.0);

    // 透明度条（棋盘格底 + 当前色 alpha 渐变）
    let alpha_y = hue_y + hue_h + 9.0;
    let alpha_h = 12.0;
    p.fill_rrect(s, x0, alpha_y, inner, alpha_h, 6.0, rgba(0xd5, 0xd8, 0xdd, 1.0));
    s.with_clip(&Rect::from_xywh(x0 + 2.0, alpha_y + 2.0, inner - 4.0, alpha_h - 4.0), || {
        let mut i = 0;
        let mut bx = 0.0f32;
        while bx < inner {
            let mut by = 0.0f32;
            while by < alpha_h {
                if (i + (by / 8.0) as usize) % 2 == 0 {
                    p.fill_rect(s, x0 + bx + 4.0, alpha_y + by, 8.0, 8.0, white(1.0));
                }
                by += 8.0;
            }
            bx += 8.0;
            i += 1;
        }
    });
    p.fill_rrect_linear(
        s,
        x0,
        alpha_y,
        inner,
        alpha_h,
        6.0,
        90.0,
        &[
            (0.0, ColorF::new(cf.r, cf.g, cf.b, 0.0)),
            (1.0, ColorF::new(cf.r, cf.g, cf.b, 1.0)),
        ],
    );
    cp_round_thumb(p, s, x0 + cp.alpha.clamp(0.0, 1.0) * inner, alpha_y + alpha_h / 2.0);

    // 控件热区 / 几何
    let sv_rect = (x0, sv_y, sv_w, sv_h);
    let hue_rect = (x0, hue_y - 4.0, inner, hue_h + 8.0);
    let alpha_rect = (x0, alpha_y - 4.0, inner, alpha_h + 8.0);
    cp.tracks.set([sv_rect, hue_rect, alpha_rect]);
    ui.add_hot(Hot::CpSv, sv_rect.0, sv_rect.1, sv_rect.2, sv_rect.3);
    ui.add_hot(Hot::CpHue, hue_rect.0, hue_rect.1, hue_rect.2, hue_rect.3);
    ui.add_hot(Hot::CpAlpha, alpha_rect.0, alpha_rect.1, alpha_rect.2, alpha_rect.3);

    // 底部输入行：HEX + 透明度 %
    let foot_y = alpha_y + alpha_h + 9.0;
    let box_h = 30.0;
    let t_lab = Ts::new(10.5, W_SEMI, 0.0).ls(0.4);
    let hex_lab_w = p.text_width(&t_lab, "HEX");
    let t_unit = Ts::new(11.0, W_NORMAL, 0.0);
    let unit_w = p.text_width(&t_unit, "%");
    let a_w = 52.0;
    let gap = 6.0;
    let hex_w = (inner - hex_lab_w - a_w - unit_w - gap * 3.0).max(40.0);
    let lh = p.text_height(&t_lab);
    p.text(s, x0, foot_y + (box_h - lh) / 2.0, "HEX", &t_lab, pal().text3);
    let hex_x = x0 + hex_lab_w + gap;
    let hex_focus = cp.focus == 1;
    let hex_text = if hex_focus {
        cp.buf.clone()
    } else {
        col.to_hex6()
    };
    let caret_hex = draw_cp_input(p, s, ui, Hot::CpHex, hex_x, foot_y, hex_w, box_h, &hex_text, hex_focus, false);
    let a_x = hex_x + hex_w + gap;
    let a_focus = cp.focus == 2;
    let a_text = if a_focus {
        cp.buf.clone()
    } else {
        format!("{}", (cp.alpha * 100.0).round() as u32)
    };
    let caret_a = draw_cp_input(p, s, ui, Hot::CpAlphaInput, a_x, foot_y, a_w, box_h, &a_text, a_focus, true);
    let uh = p.text_height(&t_unit);
    p.text(s, a_x + a_w + gap, foot_y + (box_h - uh) / 2.0, "%", &t_unit, pal().text3);
    // 输入框光标（按当前焦点落在对应输入框内）
    if cp.focus != 0 {
        let caret_h = 15.0;
        let caret_x = if cp.focus == 2 { caret_a } else { caret_hex };
        p.fill_rect(s, caret_x + 1.0, foot_y + (box_h - caret_h) / 2.0, 1.3, caret_h, pal().accent_text);
    }

    // 操作行：跟随主题（左） + 完成（右）
    let act_y = foot_y + box_h + 10.0;
    let t_link = Ts::new(11.5, W_NORMAL, 0.0);
    let link_w = p.text_width(&t_link, "跟随主题");
    let hot_reset = Hot::CpReset;
    ui.add_hot(hot_reset, x0 - 4.0, act_y, link_w + 8.0, 26.0);
    let rl_h = p.text_height(&t_link);
    p.text(
        s,
        x0,
        act_y + (26.0 - rl_h) / 2.0,
        "跟随主题",
        &t_link,
        mix(pal().accent_text, pal().accent, ui.ham(hot_reset)),
    );
    let t_done = Ts::new(11.5, W_SEMI, 0.0);
    let dw = p.text_width(&t_done, "完成") + 24.0;
    let dx = x0 + inner - dw;
    let hot_done = Hot::CpDone;
    ui.add_hot(hot_done, dx, act_y, dw, 26.0);
    let dhv = ui.ham(hot_done);
    p.fill_rrect(s, dx, act_y, dw, 26.0, 7.0, mix(pal().accent, pal().accent_hover, dhv));
    let dh = p.text_height(&t_done);
    p.text_center(s, dx + dw / 2.0, act_y + (26.0 - dh) / 2.0, "完成", &t_done, WHITE);
}

// ---------------------------------------------------------------------------
// 常规设置：通用（开机自启 / 托盘图标 / 布局）
// ---------------------------------------------------------------------------

fn draw_general_label(p: &Painter, s: &DrawingSession, y: f32) {
    let t_label = Ts::new(11.5, W_NORMAL, 0.0).ls(0.4);
    p.text(s, 0.0, y, "通用", &t_label, pal().text3);
}

fn draw_general_cards(p: &Painter, s: &DrawingSession, st: &Settings, ui: &Ui, x0: f32, y0: f32, col_w: f32) {
    let t_opt_t = Ts::new(13.0, W_SEMI, 0.0);
    let t_desc = Ts::new(11.5, W_NORMAL, 0.0);
    let ch = card_h(ui);
    let gap = card_gap(ui);
    // 横版卡片更高，文本块整体下移居中
    let off = (ch - CARD_H) / 2.0;

    // 开机自动启动
    {
        let sy = y0;
        ui.add_hot(Hot::AutoStart, x0, sy, col_w, ch);
        let hv = ui.ham(Hot::AutoStart);
        crate::ui::fill_card(p, s, x0, sy, col_w, ch, 10.0);
        let border = if hv > 0.001 { mix(pal().line(0.06), pal().accent_text, hv * 0.6) } else { pal().line(0.06) };
        p.inset_border(s, x0, sy, col_w, ch, 10.0, border, 1.0);
        p.text(s, x0 + 14.0, sy + 10.5 + off, "开机自动启动", &t_opt_t, pal().text);
        p.text(s, x0 + 14.0, sy + 30.2 + off, "登录 Windows 后自动在托盘运行", &t_desc, pal().text3);
        let (tw, th) = (40.0f32, 22.0f32);
        let tx = x0 + col_w - 14.0 - tw;
        let ty = sy + (ch - th) / 2.0;
        let on = st.auto_start;
        let track = if on { pal().accent } else { pal().toggle_off };
        p.fill_rrect(s, tx, ty, tw, th, 11.0, track);
        let kx = if on { tx + tw - 11.0 } else { tx + 11.0 };
        p.fill_ellipse(s, kx, ty + th / 2.0, 8.0, 8.0, WHITE);
    }

    // 显示系统托盘图标（隐藏后仍可通过任务栏时钟左键弹日历、右键打开菜单）
    {
        let ty0 = y0 + ch + gap;
        ui.add_hot(Hot::TrayIcon, x0, ty0, col_w, ch);
        let hv = ui.ham(Hot::TrayIcon);
        crate::ui::fill_card(p, s, x0, ty0, col_w, ch, 10.0);
        let border = if hv > 0.001 { mix(pal().line(0.06), pal().accent_text, hv * 0.6) } else { pal().line(0.06) };
        p.inset_border(s, x0, ty0, col_w, ch, 10.0, border, 1.0);
        p.text(s, x0 + 14.0, ty0 + 10.5 + off, "显示托盘图标", &t_opt_t, pal().text);
        p.text(s, x0 + 14.0, ty0 + 30.2 + off, "隐藏后点任务栏时钟或双击桌面图标打开", &t_desc, pal().text3);
        let (tw, th) = (40.0f32, 22.0f32);
        let tx = x0 + col_w - 14.0 - tw;
        let ty = ty0 + (ch - th) / 2.0;
        let on = st.tray_icon;
        let track = if on { pal().accent } else { pal().toggle_off };
        p.fill_rrect(s, tx, ty, tw, th, 11.0, track);
        let kx = if on { tx + tw - 11.0 } else { tx + 11.0 };
        p.fill_ellipse(s, kx, ty + th / 2.0, 8.0, 8.0, WHITE);
    }
}

/// 布局卡片：自动 / 竖版 / 左右（第二行展示当前说明，自动换行）。
/// 竖版排在通用区末尾，横版排在右列天气位置下方。
fn draw_layout_card(p: &Painter, s: &DrawingSession, ui: &Ui, x0: f32, ly: f32, col_w: f32) {
    let t_opt_t = Ts::new(13.0, W_SEMI, 0.0);
    let lh = layout_card_h(p, ui, col_w);
    let lp = layout_pad_top(ui);
    crate::ui::fill_card(p, s, x0, ly, col_w, lh, 10.0);
    p.inset_border(s, x0, ly, col_w, lh, 10.0, pal().line(0.06), 1.0);
    p.text(
        s,
        x0 + 14.0,
        ly + lp + (26.0 - p.text_height(&t_opt_t)) / 2.0,
        "布局",
        &t_opt_t,
        pal().text,
    );
    draw_seg(p, s, ui, x0 + col_w - 10.0 - seg_total(), ly + lp, ["自动", "竖版", "左右"], ui.layout, |i| Hot::Layout(i));
    let d = layout_desc(ui, ui.layout);
    let t_ld = Ts::new(11.5, W_NORMAL, 16.1);
    p.text_wrap(s, x0 + 14.0, ly + lp + 26.0 + 8.0, col_w - 28.0, &d, &t_ld, pal().text3, 16.1);
}

fn seg_total() -> f32 {
    46.0 * 3.0 + 4.0 * 2.0
}

/// 三段式选择器（自动 / 竖版 / 左右）。
fn draw_seg(
    p: &Painter,
    s: &DrawingSession,
    ui: &Ui,
    sx: f32,
    sy: f32,
    labels: [&str; 3],
    current: u8,
    hot: impl Fn(u8) -> Hot,
) {
    let (seg_w, seg_h, gp) = (46.0f32, 26.0f32, 4.0f32);
    for (i, label) in labels.iter().enumerate() {
        let idx = i as u8;
        let x = sx + i as f32 * (seg_w + gp);
        let h = hot(idx);
        ui.add_hot(h, x, sy, seg_w, seg_h);
        let active = current == idx;
        let hv = if active { 0.0 } else { ui.ham(h) };
        if active {
            p.fill_rrect(s, x, sy, seg_w, seg_h, 7.0, pal().accent);
        } else {
            p.fill_rrect(s, x, sy, seg_w, seg_h, 7.0, mix(pal().chip_soft, pal().chip_soft_hover, hv));
        }
        let ts = Ts::new(11.5, if active { W_SEMI } else { W_NORMAL }, 0.0);
        let tw = p.text_width(&ts, label);
        let th = p.text_height(&ts);
        let col = if active { WHITE } else { mix(pal().text2, pal().text, hv) };
        p.text(s, x + (seg_w - tw) / 2.0, sy + (seg_h - th) / 2.0, label, &ts, col);
    }
}

// ---------------------------------------------------------------------------
// 功能页：记事插件 / 报时与提醒 / 手动重载与数据目录（竖版单列、横版双列）
// ---------------------------------------------------------------------------

const FE_TOP: f32 = 12.0;
const FE_CARD_GAP: f32 = 12.0;
const FE_PAD: f32 = 14.0;
const FE_PAD_Y: f32 = 11.0;
const FE_SWITCH_W: f32 = 40.0;
const FE_SWITCH_H: f32 = 22.0;
const FE_BTN_H: f32 = 28.0;
const FE_ROW_MID_H: f32 = FE_PAD_Y * 2.0 + FE_BTN_H;
const RELOAD_BTN_W: f32 = 100.0;
const SOUND_CHIP_H: f32 = 28.0;
const SOUND_CHIP_GAP: f32 = 7.0;
/// 自定义音频 chip 右侧「×」删除按钮预留宽度
const SOUND_X_W: f32 = 18.0;
const CUSTOM_NAME_MAX_W: f32 = 148.0;

const EV_DESC: &str = "待办、提醒、纪念日、备忘，支持农历与周期重复";
const CHIME_DESC: &str = "在指定时段内，每到整点播放提示音";
const CFG_RELOAD_SUB: &str = "重新读取 config.json 系统设置";
const NOTES_RELOAD_SUB: &str = "重新读取 notes.json 待办数据";

/// 副标题折行高度（用真实字体排版度量：窄列折行时自动撑高卡片，不与控件重叠）。
fn sub_h(p: &Painter, text: &str, max_w: f32) -> f32 {
    wrap_h(p, text, max_w.max(40.0), &Ts::new(11.0, W_NORMAL, 15.5), 15.5)
}

/// 带右侧开关的头部行高度（标题 + 副标题 + 开关）。
fn fe_switch_row_h(p: &Painter, col_w: f32, sub: &str) -> f32 {
    let th = p.text_height(&Ts::new(13.0, W_SEMI, 0.0));
    let avail = (col_w - FE_PAD * 2.0 - FE_SWITCH_W - 12.0).max(60.0);
    (FE_PAD_Y + th + 3.0 + sub_h(p, sub, avail) + FE_PAD_Y).max(56.0)
}

/// 带右侧固定宽按钮的文本行高度（重载配置 / 重载待办数据行）。
fn fe_reload_row_h(p: &Painter, col_w: f32, sub: &str) -> f32 {
    let th = p.text_height(&Ts::new(12.5, W_SEMI, 0.0));
    let avail = (col_w - FE_PAD * 2.0 - RELOAD_BTN_W - 12.0).max(60.0);
    (FE_PAD_Y + th + 3.0 + sub_h(p, sub, avail) + FE_PAD_Y).max(56.0)
}

fn draw_card_box(p: &Painter, s: &DrawingSession, y0: f32, col_w: f32, h: f32) {
    crate::ui::fill_card(p, s, 0.0, y0, col_w, h, 10.0);
    p.inset_border(s, 0.0, y0, col_w, h, 10.0, pal().line(0.06), 1.0);
}

fn draw_row_sep(p: &Painter, s: &DrawingSession, y: f32, col_w: f32) {
    p.fill_rect(s, FE_PAD, y, col_w - FE_PAD * 2.0, 1.0, pal().line(0.06));
}

fn draw_switch_row(p: &Painter, s: &DrawingSession, ui: &Ui, y0: f32, col_w: f32, title: &str, sub: &str, on: bool, hot: Hot) {
    let t_title = Ts::new(13.0, W_SEMI, 0.0);
    let t_sub = Ts::new(11.0, W_NORMAL, 15.5);
    let th = p.text_height(&t_title);
    let ty = y0 + FE_PAD_Y;
    p.text(s, FE_PAD, ty, title, &t_title, pal().text);
    let max_tw = (col_w - FE_PAD * 2.0 - FE_SWITCH_W - 12.0).max(40.0);
    p.text_wrap(s, FE_PAD, ty + th + 3.0, max_tw, sub, &t_sub, pal().text3, 15.5);
    let sx = col_w - FE_PAD - FE_SWITCH_W;
    let sy = y0 + (fe_switch_row_h(p, col_w, sub) - FE_SWITCH_H) / 2.0;
    fe_switch(p, s, ui, sx, sy, on, hot);
}

fn fe_switch(p: &Painter, s: &DrawingSession, ui: &Ui, x: f32, y: f32, on: bool, hot: Hot) {
    let (sw_w, sw_h) = (40.0f32, 22.0f32);
    ui.add_hot(hot, x - 8.0, y - 6.0, sw_w + 16.0, sw_h + 12.0);
    p.fill_rrect(s, x, y, sw_w, sw_h, 11.0, if on { pal().accent } else { pal().toggle_off });
    let kx = if on { x + sw_w - 11.0 } else { x + 11.0 };
    p.fill_ellipse(s, kx, y + sw_h / 2.0, 8.0, 8.0, WHITE);
}

/// 小圆角次按钮 / 主按钮（enabled=false 时不注册热区并按 42% 不透明度置灰）。
fn draw_fe_btn(p: &Painter, s: &DrawingSession, ui: &Ui, x: f32, y: f32, w: f32, h: f32, label: &str, hot: Hot, enabled: bool, primary: bool) {
    if enabled {
        ui.add_hot(hot, x, y, w, h);
    }
    let hv = if enabled { ui.ham(hot) } else { 0.0 };
    let alpha = if enabled { 1.0 } else { 0.42 };
    let ts = Ts::new(11.5, W_SEMI, 0.0);
    let (bg, fg) = if primary {
        let b = if enabled { mix(pal().accent, pal().accent_hover, hv) } else { pal().accent };
        (mix(pal().surface, b, alpha), mix(pal().surface, WHITE, alpha))
    } else {
        let b = if enabled { mix(pal().chip_soft, pal().chip_soft_hover, hv) } else { pal().chip_soft };
        let f = if enabled { mix(pal().text2, pal().text, hv) } else { pal().text2 };
        (mix(pal().surface, b, alpha), mix(pal().surface, f, alpha))
    };
    p.fill_rrect(s, x, y, w, h, 7.0, bg);
    let th = p.text_height(&ts);
    p.text_center(s, x + w / 2.0, y + (h - th) / 2.0, label, &ts, fg);
}

/// 重载按钮：固定宽避免文字切换时宽度跳动；点击后短暂变蓝底对勾反馈。
fn draw_fe_reload_btn(p: &Painter, s: &DrawingSession, ui: &Ui, x: f32, y: f32, label: &str, flash_label: &str, hot: Hot, flashed: bool) {
    ui.add_hot(hot, x, y, RELOAD_BTN_W, FE_BTN_H);
    let h = FE_BTN_H;
    if flashed {
        p.fill_rrect(s, x, y, RELOAD_BTN_W, h, 7.0, pal().accent);
        let ts = Ts::new(11.5, W_SEMI, 0.0);
        let th = p.text_height(&ts);
        let tw = p.text_width(&ts, flash_label);
        let total = 11.0 + 4.0 + tw;
        let sx = x + (RELOAD_BTN_W - total) / 2.0;
        p.icon(s, &icons::CHECK, sx, y + (h - 11.0) / 2.0, 11.0, WHITE);
        p.text(s, sx + 15.0, y + (h - th) / 2.0, flash_label, &ts, WHITE);
    } else {
        draw_fe_btn(p, s, ui, x, y, RELOAD_BTN_W, h, label, hot, true, false);
    }
}

/// 下拉按钮（外观类似 select）：enabled=false 时置灰且不可点击。
fn draw_drop_btn(p: &Painter, s: &DrawingSession, ui: &Ui, x: f32, y: f32, w: f32, h: f32, text: &str, hot: Hot, enabled: bool) {
    if enabled {
        ui.add_hot(hot, x, y, w, h);
    }
    let hv = if enabled { ui.ham(hot) } else { 0.0 };
    let alpha = if enabled { 1.0 } else { 0.42 };
    let bg = mix(pal().surface, mix(pal().chip_soft, pal().chip_soft_hover, hv), alpha);
    p.fill_rrect(s, x, y, w, h, 8.0, bg);
    let bc = mix(pal().surface, rgba(0, 0, 0, 0.10), alpha);
    p.inset_border(s, x, y, w, h, 8.0, if pal().dark { pal().line(0.10 * alpha) } else { bc }, 1.0);
    let ts = Ts::new(12.0, W_SEMI, 0.0).tab();
    let th = p.text_height(&ts);
    let tw = p.text_width(&ts, text);
    let tx = x + ((w - 18.0) - tw) / 2.0 + 2.0;
    p.text(s, tx, y + (h - th) / 2.0, text, &ts, mix(pal().surface, pal().text, alpha));
    p.icon(s, &icons::CHEV_DOWN, x + w - 19.0, y + (h - 12.0) / 2.0, 12.0, mix(pal().surface, pal().text3, alpha));
}

/// 自定义音频的显示名：只保留歌曲 / 文件名（去掉目录与扩展名）。
pub fn audio_stem(path: &str) -> String {
    crate::evui::audio_stem(path)
}

/// 音色 chips 流式排版结果项：(是否内置, 索引, x, y, w)
fn sound_chip_layout(p: &Painter, st: &Settings, avail_w: f32) -> (Vec<(bool, usize, f32, f32, f32)>, f32) {
    let t_chip = Ts::new(11.5, W_SEMI, 0.0);
    let avail = avail_w.max(80.0);
    let mut out = Vec::new();
    let mut cx = 0.0f32;
    let mut cy = 0.0f32;
    let push_chip = |is_builtin: bool, idx: usize, w: f32, out: &mut Vec<(bool, usize, f32, f32, f32)>, cx: &mut f32, cy: &mut f32| {
        if *cx > 0.0 && *cx + w > avail + 0.01 {
            *cx = 0.0;
            *cy += SOUND_CHIP_H + SOUND_CHIP_GAP;
        }
        out.push((is_builtin, idx, *cx, *cy, w));
        *cx += w + SOUND_CHIP_GAP;
    };
    for i in 0..3usize {
        let lab = ["清脆钟声", "叮咚", "木质轻敲"][i];
        let w = p.text_width(&t_chip, lab) + 16.0;
        push_chip(true, i, w, &mut out, &mut cx, &mut cy);
    }
    for (i, f) in st.chime.files.iter().enumerate() {
        let name = audio_stem(f);
        let tw = p.text_width(&t_chip, &name).min(CUSTOM_NAME_MAX_W);
        let w = tw + 16.0 + SOUND_X_W;
        push_chip(false, i, w, &mut out, &mut cx, &mut cy);
    }
    let h = (cy + SOUND_CHIP_H).max(SOUND_CHIP_H);
    (out, h)
}

fn sound_block_h(p: &Painter, st: &Settings, col_w: f32) -> f32 {
    let (_, chips_h) = sound_chip_layout(p, st, col_w - FE_PAD * 2.0);
    FE_PAD_Y + FE_BTN_H + 10.0 + chips_h + 12.0
}

fn chime_card_h(p: &Painter, st: &Settings, col_w: f32) -> f32 {
    fe_switch_row_h(p, col_w, CHIME_DESC) + 1.0 + FE_ROW_MID_H + 1.0 + sound_block_h(p, st, col_w)
}

fn data_dir_block_h() -> f32 {
    // 标题按钮行 28 + 间距 9 + 路径框 30 + 间距 9 + 三行提示 48 + 上下留白
    FE_PAD_Y + FE_BTN_H + 9.0 + 30.0 + 9.0 + 48.0 + 12.0
}

fn data_card_h(p: &Painter, col_w: f32) -> f32 {
    fe_reload_row_h(p, col_w, CFG_RELOAD_SUB) + 1.0 + fe_reload_row_h(p, col_w, NOTES_RELOAD_SUB) + 1.0 + data_dir_block_h()
}

/// 功能页内容高度（竖版单列累加；横版取左右两列较大底边，供滚动与窗口自适应高度使用）。
fn features_content_h(p: &Painter, st: &Settings, ui: &Ui, col_w: f32) -> f32 {
    let c1 = fe_switch_row_h(p, col_w, EV_DESC);
    let c2 = chime_card_h(p, st, col_w);
    let c3 = data_card_h(p, col_w);
    if ui.landscape {
        FE_TOP + (c1 + FE_CARD_GAP + c2).max(c3)
    } else {
        FE_TOP + c1 + FE_CARD_GAP + c2 + FE_CARD_GAP + c3
    }
}

/// 左列（或竖版上半）：记事插件卡 + 报时与提醒卡
fn draw_features_left(p: &Painter, s: &DrawingSession, st: &Settings, ui: &Ui, col_w: f32) {
    let c1_h = fe_switch_row_h(p, col_w, EV_DESC);
    draw_card_box(p, s, FE_TOP, col_w, c1_h);
    draw_switch_row(p, s, ui, FE_TOP, col_w, "记事插件", EV_DESC, st.ev_on, Hot::StEvSw);

    let c2_y = FE_TOP + c1_h + FE_CARD_GAP;
    draw_fe_chime_card(p, s, st, ui, c2_y, col_w);
}

fn draw_fe_chime_card(p: &Painter, s: &DrawingSession, st: &Settings, ui: &Ui, cy: f32, col_w: f32) {
    let ch = chime_card_h(p, st, col_w);
    draw_card_box(p, s, cy, col_w, ch);

    let r1_h = fe_switch_row_h(p, col_w, CHIME_DESC);
    draw_switch_row(p, s, ui, cy, col_w, "报时与提醒", CHIME_DESC, st.chime.on, Hot::StChimeSw);

    let on = st.chime.on;
    let sep1 = cy + r1_h;
    draw_row_sep(p, s, sep1, col_w);

    // 报时时段行（右侧两个下拉 + 「至」，整体右对齐）
    let r2_y = sep1 + 1.0;
    let t_row = Ts::new(12.0, W_NORMAL, 0.0);
    let t_lh = p.text_height(&t_row);
    p.text(s, FE_PAD, r2_y + (FE_ROW_MID_H - t_lh) / 2.0, "报时时段", &t_row, mix(pal().surface, pal().text2, if on { 1.0 } else { 0.42 }));
    let dw = 86.0f32;
    let to_w = p.text_width(&t_row, "至");
    let total_w = dw + 8.0 + to_w + 8.0 + dw;
    let x_start = col_w - FE_PAD - total_w;
    draw_drop_btn(p, s, ui, x_start, r2_y + (FE_ROW_MID_H - 28.0) / 2.0, dw, 28.0, &format!("{:02} 时", st.chime.from), Hot::StChimeFrom, on);
    p.text(s, x_start + dw + 8.0, r2_y + (FE_ROW_MID_H - t_lh) / 2.0, "至", &t_row, mix(pal().surface, pal().text3, if on { 1.0 } else { 0.42 }));
    draw_drop_btn(p, s, ui, x_start + dw + 8.0 + to_w + 8.0, r2_y + (FE_ROW_MID_H - 28.0) / 2.0, dw, 28.0, &format!("{:02} 时", st.chime.to), Hot::StChimeTo, on);

    let sep2 = r2_y + FE_ROW_MID_H;
    draw_row_sep(p, s, sep2, col_w);

    // 音色区块
    let b_y = sep2 + 1.0;
    let alpha = if on { 1.0 } else { 0.42 };
    let dim_txt = mix(pal().surface, pal().text2, alpha);
    p.text(s, FE_PAD, b_y + FE_PAD_Y + (FE_BTN_H - p.text_height(&t_row)) / 2.0, "提示音色", &t_row, dim_txt);

    // 右上角：「+ 添加音频」次按钮 + 「试听 / 停止」主按钮并排固定
    let t_btn = Ts::new(11.5, W_SEMI, 0.0);
    let test_w = 74.0f32;
    let test_x = col_w - FE_PAD - test_w;
    let add_w = p.text_width(&t_btn, "+ 添加音频") + 22.0;
    let add_x = test_x - 7.0 - add_w;
    let btn_y = b_y + FE_PAD_Y;
    draw_fe_btn(p, s, ui, add_x, btn_y, add_w, FE_BTN_H, "+ 添加音频", Hot::StChimeFile, on, false);

    // 试听 / 停止主按钮（固定宽 74）
    if on {
        ui.add_hot(Hot::StChimeTest, test_x, btn_y, test_w, FE_BTN_H);
    }
    let thv = if on { ui.ham(Hot::StChimeTest) } else { 0.0 };
    let playing = ui.sound_playing && on;
    let tbg = mix(pal().surface, if thv > 0.001 { pal().accent_hover } else { pal().accent }, alpha);
    p.fill_rrect(s, test_x, btn_y, test_w, FE_BTN_H, 7.0, tbg);
    let test_label = if playing { "停止" } else { "试听" };
    let ts = Ts::new(11.5, W_SEMI, 0.0);
    let tth = p.text_height(&ts);
    let tw2 = p.text_width(&ts, test_label);
    let total_w = 12.0 + 5.0 + tw2;
    let ix = test_x + (test_w - total_w) / 2.0;
    let fg = mix(pal().surface, WHITE, alpha);
    if playing {
        p.fill_rrect(s, ix, btn_y + (FE_BTN_H - 9.0) / 2.0, 9.0, 9.0, 2.0, fg);
    } else {
        p.icon(s, &icons::BELL, ix, btn_y + (FE_BTN_H - 12.0) / 2.0, 12.0, fg);
    }
    p.text(s, ix + 17.0, btn_y + (FE_BTN_H - tth) / 2.0, test_label, &ts, fg);

    // 音色标签流（内置 3 个 + 自定义音频，统一选中态与换行规则）
    let chips_y = btn_y + FE_BTN_H + 10.0;
    let (layout, _) = sound_chip_layout(p, st, col_w - FE_PAD * 2.0);
    for (is_builtin, idx, rx, ry, w) in layout {
        let x = FE_PAD + rx;
        let y = chips_y + ry;
        let (active, hot) = if is_builtin {
            let key = ["chime", "bell", "wood"][idx];
            (st.chime.sound == key, Hot::StChimeSound(idx as u8))
        } else {
            let path = &st.chime.files[idx];
            (st.chime.sound == "custom" && st.chime.file.as_str() == path.as_str(), Hot::StChimeCustom(idx))
        };
        if on {
            ui.add_hot(hot, x, y, w, SOUND_CHIP_H);
        }
        let hov = if on { ui.ham(hot) } else { 0.0 };
        let bg = if active {
            mix(pal().surface, pal().accent_soft, alpha)
        } else {
            mix(pal().surface, mix(pal().chip_soft, pal().chip_soft_hover, hov), alpha)
        };
        p.fill_rrect(s, x, y, w, SOUND_CHIP_H, 7.0, bg);
        if active {
            let bcol = pal().accent_border;
            p.inset_border(s, x, y, w, SOUND_CHIP_H, 7.0, mix(pal().surface, bcol, alpha), 1.0);
        }
        let fg = if active { mix(pal().surface, pal().accent_text, alpha) } else { mix(pal().surface, pal().text2, alpha) };
        let c_ts = Ts::new(11.5, if active { W_SEMI } else { W_NORMAL }, 0.0);
        let cth = p.text_height(&c_ts);
        if is_builtin {
            let lab = ["清脆钟声", "叮咚", "木质轻敲"][idx];
            p.text_center(s, x + w / 2.0, y + (SOUND_CHIP_H - cth) / 2.0, lab, &c_ts, fg);
        } else {
            let name = audio_stem(&st.chime.files[idx]);
            let avail_tw = (w - 16.0 - SOUND_X_W).max(8.0);
            p.text_trim(s, x + 8.0, y + (SOUND_CHIP_H - cth) / 2.0, avail_tw, &name, &c_ts, fg);
            // 右侧删除 X（后注册，优先于整条 chip 的选用热区）
            let dx = x + w - 8.0 - 14.0;
            if on {
                ui.add_hot(Hot::StChimeCustomDel(idx), dx - 3.0, y + 3.0, 20.0, 22.0);
                let dhv = ui.ham(Hot::StChimeCustomDel(idx));
                if dhv > 0.001 {
                    p.fill_ellipse(s, dx + 7.0, y + SOUND_CHIP_H / 2.0, 8.0, 8.0, rgba(214, 60, 54, 0.16 * dhv));
                }
            }
            let xcol = if active { fg } else { mix(pal().surface, pal().text3, alpha) };
            p.icon(s, &icons::CLOSE, dx + 1.0, y + (SOUND_CHIP_H - 12.0) / 2.0, 12.0, xcol);
        }
    }
}

/// 数据与重载卡（竖版排在下方；横版单独作为右列）
fn draw_fe_data_card(p: &Painter, s: &DrawingSession, _st: &Settings, ui: &Ui, y0: f32, col_w: f32) {
    let r_cfg_h = fe_reload_row_h(p, col_w, CFG_RELOAD_SUB);
    let r_notes_h = fe_reload_row_h(p, col_w, NOTES_RELOAD_SUB);
    let h = data_card_h(p, col_w);
    draw_card_box(p, s, y0, col_w, h);

    let t_title = Ts::new(12.5, W_SEMI, 0.0);
    let t_sub = Ts::new(11.0, W_NORMAL, 15.5);
    let th = p.text_height(&t_title);
    let btn_x = col_w - FE_PAD - RELOAD_BTN_W;

    // 重载系统配置行
    let ty1 = y0 + FE_PAD_Y;
    p.text(s, FE_PAD, ty1, "重载系统配置", &t_title, pal().text);
    p.text_wrap(s, FE_PAD, ty1 + th + 3.0, col_w - FE_PAD * 2.0 - RELOAD_BTN_W - 12.0, CFG_RELOAD_SUB, &t_sub, pal().text3, 15.5);
    let fl_cfg = ui.now < ui.cfg_reload_flash_until;
    draw_fe_reload_btn(p, s, ui, btn_x, y0 + (r_cfg_h - FE_BTN_H) / 2.0, "重载配置", "已重载配置", Hot::StReloadCfg, fl_cfg);

    // 重载待办数据行
    let sep1 = y0 + r_cfg_h;
    draw_row_sep(p, s, sep1, col_w);
    let r2_y = sep1 + 1.0;
    let ty2 = r2_y + FE_PAD_Y;
    p.text(s, FE_PAD, ty2, "重载待办数据", &t_title, pal().text);
    p.text_wrap(s, FE_PAD, ty2 + th + 3.0, col_w - FE_PAD * 2.0 - RELOAD_BTN_W - 12.0, NOTES_RELOAD_SUB, &t_sub, pal().text3, 15.5);
    let fl_notes = ui.now < ui.notes_reload_flash_until;
    draw_fe_reload_btn(p, s, ui, btn_x, r2_y + (r_notes_h - FE_BTN_H) / 2.0, "重载待办数据", "已重载数据", Hot::StReloadNotes, fl_notes);

    // 数据目录区块
    let sep2 = r2_y + r_notes_h;
    draw_row_sep(p, s, sep2, col_w);
    let b_y = sep2 + 1.0;
    let t_row = Ts::new(12.0, W_NORMAL, 0.0);
    let t_lh = p.text_height(&t_row);
    p.text(s, FE_PAD, b_y + FE_PAD_Y + (FE_BTN_H - t_lh) / 2.0, "数据目录", &t_row, pal().text2);

    let sk_w = p.text_width(&t_btn_width_ts(), "AI 技能说明") + 22.0;
    let op_w = p.text_width(&t_btn_width_ts(), "打开目录") + 22.0;
    let sk_x = col_w - FE_PAD - sk_w;
    let op_x = sk_x - 7.0 - op_w;
    draw_fe_btn(p, s, ui, op_x, b_y + FE_PAD_Y, op_w, FE_BTN_H, "打开目录", Hot::StDataDir, true, false);
    draw_fe_btn(p, s, ui, sk_x, b_y + FE_PAD_Y, sk_w, FE_BTN_H, "AI 技能说明", Hot::StSkills, true, false);

    // 路径条（单行省略号，完整路径不折行）
    let path_y = b_y + FE_PAD_Y + FE_BTN_H + 9.0;
    p.fill_rrect(s, FE_PAD, path_y, col_w - FE_PAD * 2.0, 30.0, 7.0, pal().chip_soft);
    let p_ts = Ts::new(11.0, W_NORMAL, 0.0);
    let pth = p.text_height(&p_ts);
    let dir_str = crate::store::dir().display().to_string();
    p.text_trim(s, FE_PAD + 10.0, path_y + (30.0 - pth) / 2.0, col_w - FE_PAD * 2.0 - 20.0, &dir_str, &p_ts, pal().text2);

    // 三行生效方式提示
    let n_ts = Ts::new(11.0, W_NORMAL, 16.0);
    let ny = path_y + 30.0 + 9.0;
    p.text(s, FE_PAD, ny, "文件修改生效方式：", &n_ts, pal().text3);
    p.text(s, FE_PAD, ny + 16.0, "① 点上方按钮手动重载；② 重启日历自动加载；", &n_ts, pal().text3);
    p.text(s, FE_PAD, ny + 32.0, "③ 外部发送重载信号后，立即重载配置与数据。", &n_ts, pal().text3);
}

fn t_btn_width_ts() -> Ts {
    Ts::new(11.5, W_SEMI, 0.0)
}

fn draw_pick_cell(
    p: &Painter,
    s: &DrawingSession,
    ui: &Ui,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    active: bool,
    hot: Hot,
) {
    ui.add_hot(hot, x, y, w, h);
    let hv = if active { 0.0 } else { ui.ham(hot) };
    let bg = if active {
        pal().accent
    } else if hv > 0.001 {
        pal().chip_soft_hover
    } else {
        pal().chip_soft
    };
    p.fill_rrect(s, x, y, w, h, 8.0, bg);
    let ts = Ts::new(12.0, W_SEMI, 0.0).tab();
    let th = p.text_height(&ts);
    p.text_center(
        s,
        x + w / 2.0,
        y + (h - th) / 2.0,
        label,
        &ts,
        if active { WHITE } else { pal().text2 },
    );
}

/// 功能页选择弹层：整点时段（小时网格）。
fn draw_feature_pick(p: &Painter, s: &DrawingSession, st: &Settings, ui: &Ui, kind: StPickKind) {
    let pw = ui.panel_w();
    let ph = crate::ui::panel_height(p, ui);
    ui.add_hot(Hot::StPickMask, 0.0, 0.0, pw, ph);
    p.fill_rrect(s, 0.0, 0.0, pw, ph, crate::ui::PANEL_CORNER_R, rgba(10, 18, 30, 0.36));

    let (w, h) = (304.0, 226.0);
    let x = ((pw - w) / 2.0).max(8.0);
    let y = ((ph - h) / 2.0).max(88.0);
    p.shadow_rrect(s, x, y, w, h, 12.0, 16.0, 8.0, rgba(0, 0, 0, 0.30));
    crate::ui::fill_card_modal(p, s, x, y, w, h, 12.0);
    p.inset_border(s, x, y, w, h, 12.0, pal().line(0.10), 1.0);

    let t_title = Ts::new(13.0, W_SEMI, 0.0);
    let t_hint = Ts::new(11.0, W_NORMAL, 0.0);
    let (title, sub) = match kind {
        StPickKind::StartHour => ("开始时段", format!("{:02} 时", st.chime.from)),
        StPickKind::EndHour => ("结束时段", format!("{:02} 时", st.chime.to)),
    };
    p.text(s, x + 16.0, y + 14.0, title, &t_title, pal().text);
    let tw = p.text_width(&t_title, title);
    p.text(s, x + 16.0 + tw + 8.0, y + 16.0, &sub, &t_hint, pal().text3);

    // 右上角关闭
    let cb = 24.0;
    let cx = x + w - 12.0 - cb;
    let cy = y + 10.0;
    ui.add_hot(Hot::StPickMask, cx, cy, cb, cb);
    let hv = ui.ham(Hot::StPickMask);
    if hv > 0.001 {
        p.fill_rrect(s, cx, cy, cb, cb, 6.0, pal().hover(0.06));
    }
    p.icon(s, &icons::CLOSE, cx + 5.0, cy + 5.0, 14.0, mix(pal().text2, pal().text, hv));

    let grid_top = y + 46.0;
    let cols = 6usize;
    let gap = 6.0f32;
    let cell_h = 30.0f32;
    let gx = x + 16.0;
    let gw = w - 32.0;
    let cw = (gw - gap * (cols as f32 - 1.0)) / cols as f32;

    let (start, cur) = if kind == StPickKind::StartHour {
        (0u32, st.chime.from)
    } else {
        (1u32, st.chime.to)
    };
    for i in 0..24usize {
        let val = start + i as u32;
        let r = i / cols;
        let c = i % cols;
        let bx = gx + c as f32 * (cw + gap);
        let by = grid_top + r as f32 * (cell_h + gap);
        draw_pick_cell(
            p,
            s,
            ui,
            bx,
            by,
            cw,
            cell_h,
            &format!("{val:02}"),
            val == cur,
            Hot::StPickVal(val as u16),
        );
    }
    p.text(s, x + 16.0, y + h - 24.0, "选择小时，整点触发报时", &t_hint, pal().text3);
}

/// 删除自定义音频的二次确认弹层。
fn draw_del_confirm(p: &Painter, s: &DrawingSession, st: &Settings, ui: &Ui) {
    let Some(path) = st.confirm_del.as_ref() else { return };
    let pw = ui.panel_w();
    let ph = crate::ui::panel_height(p, ui);
    ui.add_hot(Hot::StDelMask, 0.0, 0.0, pw, ph);
    p.fill_rrect(s, 0.0, 0.0, pw, ph, crate::ui::PANEL_CORNER_R, rgba(10, 18, 30, 0.36));

    let w = 300.0f32;
    let h = 158.0f32;
    let x = ((pw - w) / 2.0).max(8.0);
    let y = ((ph - h) / 2.0).max(88.0);
    p.shadow_rrect(s, x, y, w, h, 12.0, 16.0, 8.0, rgba(0, 0, 0, 0.30));
    crate::ui::fill_card_modal(p, s, x, y, w, h, 12.0);
    p.inset_border(s, x, y, w, h, 12.0, pal().line(0.10), 1.0);

    let t_title = Ts::new(13.0, W_SEMI, 0.0);
    p.text(s, x + 16.0, y + 14.0, "删除音频", &t_title, pal().text);
    let name = audio_stem(path);
    let t_body = Ts::new(12.0, W_NORMAL, 0.0);
    p.text_trim(
        s,
        x + 16.0,
        y + 46.0,
        w - 32.0,
        &format!("从音色列表中移除「{name}」？"),
        &t_body,
        pal().text2,
    );
    let t_sub = Ts::new(11.0, W_NORMAL, 0.0);
    p.text(s, x + 16.0, y + 70.0, "删除后该音频不再出现在音色选项中", &t_sub, pal().text3);

    // 按钮：取消 / 删除（红底白字）
    let bw = (w - 32.0 - 10.0) / 2.0;
    let bh = 32.0f32;
    let by = y + h - 16.0 - bh;
    let t_btn = Ts::new(12.0, W_SEMI, 0.0);
    let tbh = p.text_height(&t_btn);

    ui.add_hot(Hot::StDelCancel, x + 16.0, by, bw, bh);
    let chv = ui.ham(Hot::StDelCancel);
    p.fill_rrect(s, x + 16.0, by, bw, bh, 8.0, mix(pal().chip_soft, pal().chip_soft_hover, chv));
    p.text_center(s, x + 16.0 + bw / 2.0, by + (bh - tbh) / 2.0, "取消", &t_btn, pal().text2);

    let bx = x + 16.0 + bw + 10.0;
    ui.add_hot(Hot::StDelOk, bx, by, bw, bh);
    let dhv = ui.ham(Hot::StDelOk);
    let danger = if pal().dark { rgba(224, 76, 68, 1.0) } else { rgba(214, 60, 54, 1.0) };
    let danger_h = if pal().dark { rgba(238, 96, 88, 1.0) } else { rgba(190, 48, 44, 1.0) };
    p.fill_rrect(s, bx, by, bw, bh, 8.0, if dhv > 0.001 { danger_h } else { danger });
    p.text_center(s, bx + bw / 2.0, by + (bh - tbh) / 2.0, "删除", &t_btn, WHITE);
}

// ---------------------------------------------------------------------------
// 关于页
// ---------------------------------------------------------------------------

// 与 zhishi-calendar/assets/logo.svg 同源的矢量字形（G3 知中藏时），坐标已按 512 viewBox 预变换。
static ABOUT_LOGO_PAPER: icons::Icon = icons::Icon {
    vb: 512.0,
    shapes: &[
        icons::Shape { fill: Some(0xFFFBF5E8u32), stroke: None, width: 0.0, round_cap: false, round_join: false, opacity: 1.0, cmds: &[
            icons::Cmd { op: 0, v: [138.000, 88.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [374.000, 88.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [394.987, 88.000, 412.000, 105.013, 412.000, 126.000] },
            icons::Cmd { op: 1, v: [412.000, 384.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [368.000, 428.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [138.000, 428.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [117.013, 428.000, 100.000, 410.987, 100.000, 390.000] },
            icons::Cmd { op: 1, v: [100.000, 126.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [100.000, 105.013, 117.013, 88.000, 138.000, 88.000] },
            icons::Cmd { op: 3, v: [0.000, 0.000, 0.000, 0.000, 0.000, 0.000] },
        ] },
        icons::Shape { fill: Some(0xFFE7DAC0u32), stroke: None, width: 0.0, round_cap: false, round_join: false, opacity: 1.0, cmds: &[
            icons::Cmd { op: 0, v: [412.000, 382.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [384.000, 382.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [374.059, 382.000, 366.000, 390.059, 366.000, 400.000] },
            icons::Cmd { op: 1, v: [366.000, 428.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 3, v: [0.000, 0.000, 0.000, 0.000, 0.000, 0.000] },
        ] },
        icons::Shape { fill: Some(0xFFF1E6CFu32), stroke: None, width: 0.0, round_cap: false, round_join: false, opacity: 1.0, cmds: &[
            icons::Cmd { op: 0, v: [366.000, 428.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [366.000, 400.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [366.000, 384.536, 378.536, 382.000, 394.000, 382.000] },
            icons::Cmd { op: 1, v: [412.000, 382.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 3, v: [0.000, 0.000, 0.000, 0.000, 0.000, 0.000] },
        ] },
    ],
};
static ABOUT_LOGO_ZHI_SHI: icons::Icon = icons::Icon {
    vb: 512.0,
    shapes: &[
        icons::Shape { fill: Some(0xFFD83522u32), stroke: None, width: 0.0, round_cap: false, round_join: false, opacity: 1.0, cmds: &[
            icons::Cmd { op: 0, v: [123.090, 409.340, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [132.000, 401.800, 140.050, 392.720, 147.230, 382.100] },
            icons::Cmd { op: 2, v: [154.430, 371.480, 160.430, 360.520, 165.230, 349.220] },
            icons::Cmd { op: 2, v: [170.020, 337.900, 173.110, 326.770, 174.470, 315.820] },
            icons::Cmd { op: 2, v: [149.130, 315.820, 130.960, 316.160, 120.000, 316.840] },
            icons::Cmd { op: 1, v: [120.000, 297.310, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [130.270, 297.990, 149.470, 298.330, 177.550, 298.330] },
            icons::Cmd { op: 2, v: [179.610, 283.950, 180.640, 266.490, 180.640, 245.920] },
            icons::Cmd { op: 1, v: [157.000, 245.920, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [153.570, 255.510, 148.440, 266.830, 141.590, 279.840] },
            icons::Cmd { op: 2, v: [134.050, 277.790, 127.200, 276.080, 121.030, 274.710] },
            icons::Cmd { op: 2, v: [125.830, 267.850, 130.620, 258.780, 135.420, 247.460] },
            icons::Cmd { op: 2, v: [140.220, 236.160, 144.150, 225.190, 147.230, 214.580] },
            icons::Cmd { op: 2, v: [150.320, 203.960, 152.550, 194.540, 153.910, 186.320] },
            icons::Cmd { op: 2, v: [160.770, 188.370, 168.650, 190.080, 177.550, 191.450] },
            icons::Cmd { op: 2, v: [174.130, 196.250, 171.380, 201.740, 169.330, 207.890] },
            icons::Cmd { op: 2, v: [167.280, 214.060, 164.880, 220.920, 162.140, 228.450] },
            icons::Cmd { op: 2, v: [201.190, 228.450, 225.520, 228.110, 235.110, 227.430] },
            icons::Cmd { op: 1, v: [235.110, 245.920, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [200.170, 245.920, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [200.170, 261.000, 199.480, 278.470, 198.110, 298.330] },
            icons::Cmd { op: 2, v: [214.560, 298.330, 228.940, 297.990, 241.280, 297.310] },
            icons::Cmd { op: 1, v: [241.280, 316.840, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [228.940, 316.160, 213.520, 315.820, 195.020, 315.820] },
            icons::Cmd { op: 2, v: [194.340, 323.340, 192.970, 330.540, 190.920, 337.390] },
            icons::Cmd { op: 2, v: [197.090, 342.190, 203.930, 347.490, 211.470, 353.320] },
            icons::Cmd { op: 2, v: [219.000, 359.150, 228.590, 368.910, 240.250, 382.620] },
            icons::Cmd { op: 2, v: [235.450, 384.670, 229.980, 389.460, 223.810, 397.000] },
            icons::Cmd { op: 2, v: [217.640, 386.720, 211.300, 378.330, 204.780, 371.820] },
            icons::Cmd { op: 2, v: [198.290, 365.320, 191.600, 359.320, 184.750, 353.830] },
            icons::Cmd { op: 2, v: [180.640, 364.790, 174.300, 376.450, 165.740, 388.770] },
            icons::Cmd { op: 2, v: [157.180, 401.110, 148.440, 412.070, 139.540, 421.660] },
            icons::Cmd { op: 2, v: [136.100, 417.560, 130.620, 413.440, 123.090, 409.340] },
            icons::Cmd { op: 3, v: [0.000, 0.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 0, v: [245.920, 224.550, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [387.990, 224.550, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [387.990, 403.450, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [245.920, 403.450, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 3, v: [0.000, 0.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 0, v: [261.710, 242.960, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [261.710, 382.410, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [372.210, 382.410, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [372.210, 242.960, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 3, v: [0.000, 0.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 0, v: [304.770, 278.400, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [304.510, 287.540, 304.390, 298.590, 304.390, 311.550] },
            icons::Cmd { op: 2, v: [304.390, 324.500, 304.510, 334.660, 304.770, 342.030] },
            icons::Cmd { op: 1, v: [296.760, 342.030, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [296.760, 334.790, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [281.520, 334.790, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [281.520, 347.360, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [273.520, 347.360, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [273.770, 335.670, 273.900, 323.990, 273.900, 312.310] },
            icons::Cmd { op: 2, v: [273.900, 300.370, 273.770, 289.060, 273.520, 278.400] },
            icons::Cmd { op: 3, v: [0.000, 0.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 0, v: [340.580, 289.820, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [340.580, 282.210, 340.450, 275.100, 340.200, 268.490] },
            icons::Cmd { op: 1, v: [348.580, 268.490, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [348.330, 275.100, 348.200, 282.210, 348.200, 289.820] },
            icons::Cmd { op: 2, v: [352.010, 289.820, 356.070, 289.700, 360.390, 289.440] },
            icons::Cmd { op: 1, v: [360.390, 296.690, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [356.070, 296.430, 352.010, 296.310, 348.200, 296.310] },
            icons::Cmd { op: 1, v: [348.200, 347.360, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [348.200, 351.170, 346.670, 353.580, 343.630, 354.600] },
            icons::Cmd { op: 2, v: [340.580, 355.610, 336.640, 356.380, 331.820, 356.880] },
            icons::Cmd { op: 2, v: [331.820, 353.830, 330.420, 350.910, 327.620, 348.120] },
            icons::Cmd { op: 2, v: [332.450, 348.630, 335.820, 348.760, 337.720, 348.500] },
            icons::Cmd { op: 2, v: [339.630, 348.250, 340.580, 346.600, 340.580, 343.550] },
            icons::Cmd { op: 1, v: [340.580, 296.310, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [327.880, 296.310, 317.210, 296.430, 308.580, 296.690] },
            icons::Cmd { op: 1, v: [308.580, 289.440, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [316.710, 289.700, 327.370, 289.820, 340.580, 289.820] },
            icons::Cmd { op: 3, v: [0.000, 0.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 0, v: [296.760, 328.310, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [296.760, 309.260, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [281.520, 309.260, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [281.520, 328.310, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 3, v: [0.000, 0.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 0, v: [296.760, 302.780, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [296.760, 284.870, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [281.520, 284.870, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 1, v: [281.520, 302.780, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 3, v: [0.000, 0.000, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 0, v: [320.390, 306.590, 0.000, 0.000, 0.000, 0.000] },
            icons::Cmd { op: 2, v: [323.690, 311.930, 326.860, 317.640, 329.910, 323.740] },
            icons::Cmd { op: 2, v: [327.370, 324.500, 324.700, 325.640, 321.910, 327.170] },
            icons::Cmd { op: 2, v: [319.880, 321.070, 316.960, 315.360, 313.150, 310.020] },
            icons::Cmd { op: 2, v: [315.430, 309.010, 317.850, 307.860, 320.390, 306.590] },
            icons::Cmd { op: 3, v: [0.000, 0.000, 0.000, 0.000, 0.000, 0.000] },
        ] },
    ],
};
fn draw_about_left(p: &Painter, s: &DrawingSession, col_w: f32, foot_y: f32) {
    let cx = col_w / 2.0;
    // Hero：Logo + 名称 + 版本
    let lx = cx - 28.0;
    let ly = 22.0;
    // 与 assets/logo.svg 完全同源的矢量构图：图标红底在 512 画布中占 28..484，放大到 62 画布使红底视觉宽约 55px
    let k = 62.0 / 512.0;
    let ox = lx - 3.0;
    let oy = ly - 3.0;
    let paper = rgba(251, 245, 232, 1.0);
    let seal_red = rgba(216, 53, 34, 1.0);
    p.shadow_rrect(s, ox + 28.0 * k, oy + 28.0 * k, 456.0 * k, 456.0 * k, 112.0 * k, 3.5, 2.0, rgba(109, 17, 7, 0.22));
    p.fill_rrect_linear(s, ox + 28.0 * k, oy + 28.0 * k, 456.0 * k, 456.0 * k, 112.0 * k, 135.0, &[(0.0, pal().about_logo_a), (1.0, pal().about_logo_b)]);
    p.stroke_rrect(s, ox + 30.0 * k, oy + 30.0 * k, 452.0 * k, 452.0 * k, 110.0 * k, rgba(255, 255, 255, 0.22), 4.0 * k);
    p.icon(s, &ABOUT_LOGO_PAPER, ox, oy, 62.0, paper);
    p.fill_ellipse(s, ox + 187.4 * k, oy + 128.0 * k, 14.0 * k, 14.0 * k, seal_red);
    p.fill_ellipse(s, ox + 324.6 * k, oy + 128.0 * k, 14.0 * k, 14.0 * k, seal_red);
    // 撕线虚线（等比复刻 SVG 中 stroke-width 5 / dasharray 10 12 的撕线）
    let mut dx = 138.0_f32;
    while dx < 374.0 {
        let dw = 10.0_f32.min(374.0 - dx);
        p.fill_rect(s, ox + dx * k, oy + (170.0 - 2.5) * k, dw * k, 5.0 * k, rgba(226, 214, 190, 1.0));
        dx += 22.0;
    }
    p.icon(s, &ABOUT_LOGO_ZHI_SHI, ox, oy, 62.0, seal_red);

    let t_name = Ts::new(17.0, W_BOLD, 0.0).ls(1.5);
    p.text_center(s, cx, 88.5, "知时日历", &t_name, pal().text);
    let t_ver = Ts::new(11.5, W_NORMAL, 0.0);
    let ver_text = format!("版本 {}", env!("CARGO_PKG_VERSION"));
    p.text_center(s, cx, 114.3, &ver_text, &t_ver, pal().text3);

    // 简介（两行居中）
    let t_desc = Ts::new(12.0, W_NORMAL, 21.0);
    p.text_center(s, cx, 152.1, "一款轻量的 Windows 桌面日历小工具，", &t_desc, pal().text2);
    p.text_center(s, cx, 173.1, "集月历、农历节气、法定节假日、黄历与天气于一体。", &t_desc, pal().text2);

    // 底部版权说明
    let t_foot = Ts::new(11.0, W_NORMAL, 0.0);
    p.text_center(s, cx, foot_y, "界面与图标为本项目原创 · 以 MIT 协议开源", &t_foot, pal().text3);
}

fn draw_about_right(p: &Painter, s: &DrawingSession, ui: &Ui, col_w: f32, list_y: f32, repo_y: f32) {
    // 信息列表
    crate::ui::fill_card(p, s, 0.0, list_y, col_w, 178.0, 10.0);
    p.inset_border(s, 0.0, list_y, col_w, 178.0, 10.0, pal().line(0.06), 1.0);
    let ver_v = format!("v{}", env!("CARGO_PKG_VERSION"));
    let rows = [
        ("版本号", ver_v.as_str()),
        ("农历 / 节气 / 黄历", "tyme4rs 1.5"),
        ("天气与城市搜索", "Open-Meteo"),
        ("节假日数据", "国务院办公厅 2026 / 2027 年通知"),
    ];
    let t_row = Ts::new(12.0, W_NORMAL, 0.0);
    let t_row_b = Ts::new(12.0, W_SEMI, 0.0);
    let mut ry = list_y + 2.0;
    for (k, v) in rows.iter() {
        let h = 35.0;
        let ty = ry + 9.75;
        p.text(s, 12.0, ty, k, &t_row, pal().text2);
        p.text_right(s, col_w - 12.0, ty, v, &t_row_b, pal().text);
        p.fill_rect(s, 12.0, ry + h - 1.0, col_w - 24.0, 1.0, pal().line(0.05));
        ry += h;
    }
    // 末行：软件更新（检查状态 / 「立即更新」按钮 / 失败重试）
    draw_update_row(p, s, ui, ry, 36.0, col_w);

    // 项目主页卡片：点击用默认浏览器打开仓库（完整版 / 商店版统一入口）
    draw_repo_card(p, s, ui, repo_y, col_w);
}

/// 关于页信息列表的「软件更新」行：
/// 平时显示状态（已是最新版本 / 下载中 / 检查失败可重试），新版本就绪后显示「立即更新」按钮。
#[cfg(not(feature = "store"))]
fn draw_update_row(p: &Painter, s: &DrawingSession, ui: &Ui, y: f32, h: f32, w: f32) {
    let t_row = Ts::new(12.0, W_NORMAL, 0.0);
    let ty = y + 9.75;
    let right = w - 12.0;
    p.text(s, 12.0, ty, "软件更新", &t_row, pal().text2);
    match &ui.update {
        UpdateUi::Idle => {}
        UpdateUi::Checking => {
            let t = Ts::new(11.5, W_NORMAL, 0.0);
            p.text_right(s, right, ty + 0.3, "正在检查…", &t, pal().text3);
        }
        UpdateUi::UpToDate => {
            let t = Ts::new(11.5, W_NORMAL, 0.0);
            let label = "已是最新版本";
            let tw = p.text_width(&t, label);
            ui.add_hot(Hot::UpdateAction, right - tw - 8.0, y, tw + 12.0, h);
            let hv = ui.ham(Hot::UpdateAction);
            p.text_right(s, right, ty + 0.3, label, &t, mix(pal().text2, pal().accent_text, hv));
        }
        UpdateUi::Downloading { version } => {
            let t = Ts::new(11.5, W_NORMAL, 0.0);
            let label = format!("发现 v{version} · 下载中…");
            p.text_right(s, right, ty + 0.3, &label, &t, pal().text2);
        }
        UpdateUi::Ready { version, .. } => {
            let (pw, ph) = (72.0f32, 24.0f32);
            let px = right - pw;
            let py = y + (h - ph) / 2.0;
            ui.add_hot(Hot::UpdateAction, px, py, pw, ph);
            let hv = ui.ham(Hot::UpdateAction);
            p.fill_rrect(s, px, py, pw, ph, ph / 2.0, mix(pal().accent, pal().accent_hover, hv));
            let tp = Ts::new(11.5, W_SEMI, 0.0);
            let label = "立即更新";
            let tw = p.text_width(&tp, label);
            let th = p.text_height(&tp);
            p.text(s, px + (pw - tw) / 2.0, py + (ph - th) / 2.0, label, &tp, WHITE);
            let tv = Ts::new(11.0, W_NORMAL, 0.0);
            let vlabel = format!("发现 v{version}");
            let vw = p.text_width(&tv, &vlabel);
            let vx = px - 8.0 - vw;
            if vx > 82.0 {
                p.text(s, vx, ty + 0.5, &vlabel, &tv, pal().text2);
            }
        }
        UpdateUi::Failed { .. } => {
            let t = Ts::new(11.5, W_NORMAL, 0.0);
            let label = "检查失败，点击重试";
            let tw = p.text_width(&t, label);
            ui.add_hot(Hot::UpdateAction, right - tw - 8.0, y, tw + 12.0, h);
            let hv = ui.ham(Hot::UpdateAction);
            p.text_right(s, right, ty + 0.3, label, &t, mix(pal().text3, pal().accent_text, hv));
        }
    }
}

#[cfg(feature = "store")]
fn draw_update_row(p: &Painter, s: &DrawingSession, _ui: &Ui, y: f32, h: f32, w: f32) {
    let _ = h;
    let t = Ts::new(12.0, W_NORMAL, 0.0);
    p.text(s, 12.0, y + 9.75, "软件更新", &t, pal().text2);
    let t2 = Ts::new(11.5, W_NORMAL, 0.0);
    p.text_right(s, w - 12.0, y + 10.05, "由 Microsoft Store 自动更新", &t2, pal().text2);
}

/// 关于页底部的「项目主页」卡片；整卡可点击，跳转仓库，赞助二维码只展示在仓库 README 中。
fn draw_repo_card(p: &Painter, s: &DrawingSession, ui: &Ui, y: f32, w: f32) {
    let h = 154.0f32;
    ui.add_hot(Hot::RepoLink, 0.0, y, w, h);
    let hv = ui.ham(Hot::RepoLink);

    let border = mix(pal().line(0.06), pal().accent_text, hv * 0.7);
    crate::ui::fill_card(p, s, 0.0, y, w, h, 10.0);
    if hv > 0.001 {
        p.fill_rrect(s, 0.0, y, w, h, 10.0, pal().hover(0.035 * hv));
    }
    p.inset_border(s, 0.0, y, w, h, 10.0, border, 1.0);

    let t_title = Ts::new(13.0, W_SEMI, 0.0).ls(0.3);
    p.text(s, 12.0, y + 16.0, "项目主页", &t_title, pal().text);

    let t_sub = Ts::new(11.5, W_NORMAL, 18.0);
    p.text(s, 12.0, y + 47.0, "知时日历已开源在 GitHub", &t_sub, pal().text2);
    p.text(s, 12.0, y + 65.0, "欢迎 Star、反馈问题；仓库内有赞助二维码", &t_sub, pal().text2);

    let t_note = Ts::new(10.5, W_NORMAL, 0.0);
    p.text(s, 12.0, y + 110.0, "纯自愿 · 不影响任何功能 · 使用默认浏览器打开", &t_note, pal().text3);

    // 右上角胶囊按钮「打开 GitHub ↗」：hover 时由浅蓝底蓝字过渡为强调色底白字
    let (pw, ph) = (92.0f32, 28.0f32);
    let px = w - 12.0 - pw;
    let py = y + 10.0;
    let pill_bg = mix(pal().accent_soft, pal().accent, hv);
    let pill_fg = mix(pal().accent_text, WHITE, hv);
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

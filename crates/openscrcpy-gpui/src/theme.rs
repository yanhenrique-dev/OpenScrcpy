//! OpenScrcpy GPUI design system.
//!
//! Three layers keep the visual language predictable:
//!
//! 1. **Primitives** (private hex constants below): one neutral ramp, one
//!    cobalt brand ramp and three status ramps (success, warning, danger).
//! 2. **Semantic tokens** ([`Tokens`]): every view reads surfaces, text,
//!    borders, focus, accent, status and terminal colors through role names,
//!    never raw hex values. Light and dark are authored independently.
//! 3. **GPUI Kit projection** ([`apply_color_mode`]): the semantic tokens are
//!    mapped onto `gpui-component`'s theme so built-in controls (`Button`,
//!    `Input`, `Switch`, `TabBar`, `Tag`, `Accordion`, `Slider`, `Tooltip`,
//!    `StatusBar`, ...) share the exact same palette.
//!
//! Color pairs are verified with WCAG 2.x and APCA (see
//! `docs/GPUI-DESIGN.md`): text ≥ 4.5:1, UI borders/focus ≥ 3:1 in light and
//! dark. The Inter font (SIL OFL) is embedded for consistent typography on
//! every Linux desktop.

use std::borrow::Cow;

use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::*;
use openscrcpy_core::ColorMode;

/// Shared corner radii (px): controls, panels and floating surfaces.
pub const RADIUS_SM: Pixels = px(6.);
pub const RADIUS_MD: Pixels = px(8.);
pub const RADIUS_LG: Pixels = px(12.);

/// Base spacing scale (px): 4, 8, 12, 16, 20, 24, 32.
#[allow(dead_code)]
pub const SPACE_1: Pixels = px(4.);
#[allow(dead_code)]
pub const SPACE_2: Pixels = px(8.);
pub const SPACE_3: Pixels = px(12.);
pub const SPACE_4: Pixels = px(16.);
pub const SPACE_5: Pixels = px(20.);
pub const SPACE_6: Pixels = px(24.);
#[allow(dead_code)]
pub const SPACE_8: Pixels = px(32.);

#[derive(Clone, Copy)]
pub struct Tokens {
    // ── Surfaces ─────────────────────────────────────────────────────────
    /// Application canvas behind the three workbench panes.
    pub bg_base: Hsla,
    /// Primary pane/panel surface (left and right panes, settings surface).
    pub bg_surface: Hsla,
    /// Quiet inset surface for grouped rows and secondary panels.
    pub bg_surface_alt: Hsla,
    /// Text inputs and select fields.
    pub bg_input: Hsla,
    /// Hover state for rows, list items and subtle controls.
    pub bg_hover: Hsla,

    // ── Text ─────────────────────────────────────────────────────────────
    pub text_base: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub on_primary: Hsla,

    // ── Borders and focus ────────────────────────────────────────────────
    /// Hairline separators and pane dividers.
    pub border_subtle: Hsla,
    /// Standard container/control border.
    pub border_base: Hsla,
    /// Strong border for inputs and interactive boundaries (≥ 3:1).
    pub border_strong: Hsla,
    /// Keyboard focus ring (≥ 3:1 on surfaces).
    pub focus_ring: Hsla,

    // ── Brand / action ───────────────────────────────────────────────────
    pub primary: Hsla,
    pub primary_hover: Hsla,
    pub primary_active: Hsla,
    /// Text/icon accent on neutral surfaces (≥ 4.5:1).
    pub primary_text: Hsla,
    /// Tinted fill for selected rows and soft badges.
    pub primary_soft: Hsla,
    pub primary_soft_border: Hsla,

    // ── Status ───────────────────────────────────────────────────────────
    pub status_info: Hsla,
    pub status_ok: Hsla,
    pub status_warn: Hsla,
    pub status_err: Hsla,
    pub status_info_soft: Hsla,
    pub status_ok_soft: Hsla,
    pub status_warn_soft: Hsla,
    pub status_err_soft: Hsla,

    // ── Terminal (dark in both themes) ───────────────────────────────────
    pub log_bg: Hsla,
    pub log_border: Hsla,
    pub log_text: Hsla,
    pub log_muted: Hsla,
    pub log_info: Hsla,
    pub log_warn: Hsla,
    pub log_err: Hsla,
    pub log_ok: Hsla,
}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn light_tokens() -> Tokens {
    // Porcelain light mode: cool-neutral surfaces, cobalt brand, crisp status.
    Tokens {
        bg_base: c(0xF4F5F8),
        bg_surface: c(0xFFFFFF),
        bg_surface_alt: c(0xF8F9FB),
        bg_input: c(0xFFFFFF),
        bg_hover: c(0xF1F3F7),

        text_base: c(0x12151C),
        text_secondary: c(0x475061),
        text_muted: c(0x546072),
        on_primary: c(0xFAFAFA),

        border_subtle: c(0xE8EBF1),
        border_base: c(0xDCE1E9),
        border_strong: c(0x7A879A),
        focus_ring: c(0x3B5CF6),

        primary: c(0x3B5CF6),
        primary_hover: c(0x2F4BD8),
        primary_active: c(0x263DB5),
        primary_text: c(0x2B46C9),
        primary_soft: c(0xEEF2FF),
        primary_soft_border: c(0xC1CEFF),

        status_info: c(0x2B46C9),
        status_ok: c(0x157A43),
        status_warn: c(0x8A5600),
        status_err: c(0xB42318),
        status_info_soft: c(0xEEF2FF),
        status_ok_soft: c(0xEAF8EF),
        status_warn_soft: c(0xFFF7E5),
        status_err_soft: c(0xFEF0EF),

        log_bg: c(0x0F131A),
        log_border: c(0x252C38),
        log_text: c(0xE8ECF3),
        log_muted: c(0xB8C2D2),
        log_info: c(0xC8D2FF),
        log_warn: c(0xF2D27A),
        log_err: c(0xFFC2C2),
        log_ok: c(0xA0F0B8),
    }
}

fn dark_tokens() -> Tokens {
    // Graphite dark mode: layered blue-black surfaces, calm cobalt, soft status.
    Tokens {
        bg_base: c(0x0F1218),
        bg_surface: c(0x171B23),
        bg_surface_alt: c(0x1D222C),
        bg_input: c(0x11151C),
        bg_hover: c(0x232936),

        text_base: c(0xF4F6FA),
        text_secondary: c(0xCFD5E1),
        text_muted: c(0xA3ADBF),
        on_primary: c(0xFAFAFA),

        border_subtle: c(0x222831),
        border_base: c(0x2D3442),
        border_strong: c(0x65748C),
        focus_ring: c(0x8FA6FF),

        primary: c(0x3B5CF6),
        primary_hover: c(0x4D6BFF),
        primary_active: c(0x2F4BD8),
        primary_text: c(0xA9BBFF),
        primary_soft: c(0x1D2550),
        primary_soft_border: c(0x2E3B72),

        status_info: c(0xA9BBFF),
        status_ok: c(0x7BE39A),
        status_warn: c(0xF2CE6E),
        status_err: c(0xFFA8A8),
        status_info_soft: c(0x1D2550),
        status_ok_soft: c(0x163324),
        status_warn_soft: c(0x332A17),
        status_err_soft: c(0x3A2024),

        log_bg: c(0x0A0D12),
        log_border: c(0x1F2530),
        log_text: c(0xE8ECF3),
        log_muted: c(0xB8C2D2),
        log_info: c(0xC8D2FF),
        log_warn: c(0xF2D27A),
        log_err: c(0xFFC2C2),
        log_ok: c(0xA0F0B8),
    }
}

pub fn tokens(cx: &App) -> Tokens {
    if cx.theme().mode.is_dark() {
        dark_tokens()
    } else {
        light_tokens()
    }
}

/// Registers the bundled UI typeface once per application instance.
pub fn init_fonts(cx: &mut App) {
    let fonts = vec![Cow::Borrowed(
        include_bytes!("../assets/fonts/InterVariable.ttf").as_slice(),
    )];
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("[font] could not load bundled Inter: {error}");
    }
}

pub fn effective_mode(mode: ColorMode, cx: &App) -> ThemeMode {
    match mode {
        ColorMode::Light => ThemeMode::Light,
        ColorMode::Dark => ThemeMode::Dark,
        ColorMode::System => match cx.window_appearance() {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeMode::Dark,
            _ => ThemeMode::Light,
        },
    }
}

/// Applies the color mode and projects the semantic palette onto the GPUI Kit
/// theme so built-in components and custom views stay in lockstep.
pub fn apply_color_mode(mode: ColorMode, cx: &mut App) {
    let theme_mode = effective_mode(mode, cx);
    Theme::change(theme_mode, None, cx);
    let t = tokens(cx);
    let dark = theme_mode == ThemeMode::Dark;
    Theme::update(cx, |theme| {
        theme.font_family = "Inter Variable".into();
        theme.font_size = px(13.);
        theme.radius = RADIUS_MD;
        theme.radius_lg = RADIUS_LG;
        theme.shadow = false;
        theme.focus_ring = true;

        theme.colors.primary = t.primary;
        theme.colors.primary_hover = t.primary_hover;
        theme.colors.primary_active = t.primary_active;
        theme.colors.primary_foreground = t.on_primary;
        theme.colors.background = t.bg_base;
        theme.colors.foreground = t.text_base;
        theme.colors.border = t.border_base;
        theme.colors.input = t.border_strong;
        theme.colors.ring = t.focus_ring;
        theme.colors.caret = t.primary_text;
        theme.colors.selection = rgba(0x3B5CF640).into();

        theme.colors.muted = t.bg_surface_alt;
        theme.colors.muted_foreground = t.text_muted;
        theme.colors.secondary = t.bg_surface_alt;
        theme.colors.secondary_hover = t.bg_hover;
        theme.colors.secondary_active = t.bg_hover;
        theme.colors.secondary_foreground = t.text_base;
        theme.colors.accent = t.bg_hover;
        theme.colors.accent_foreground = t.text_base;

        theme.colors.success = t.status_ok;
        theme.colors.success_hover = t.status_ok;
        theme.colors.success_active = t.status_ok;
        theme.colors.success_foreground = if dark { c(0x0F1218) } else { t.on_primary };
        theme.colors.warning = t.status_warn;
        theme.colors.warning_hover = t.status_warn;
        theme.colors.warning_active = t.status_warn;
        theme.colors.warning_foreground = if dark { c(0x0F1218) } else { t.on_primary };
        theme.colors.danger = t.status_err;
        theme.colors.danger_hover = t.status_err;
        theme.colors.danger_active = t.status_err;
        theme.colors.danger_foreground = if dark { c(0x0F1218) } else { t.on_primary };
        theme.colors.info = t.status_info;
        theme.colors.info_hover = t.status_info;
        theme.colors.info_active = t.status_info;
        theme.colors.info_foreground = if dark { c(0x0F1218) } else { t.on_primary };

        theme.colors.button = t.bg_surface_alt;
        theme.colors.button_hover = t.bg_hover;
        theme.colors.button_active = t.bg_hover;
        theme.colors.button_foreground = t.text_base;
        theme.colors.button_primary = t.primary;
        theme.colors.button_primary_hover = t.primary_hover;
        theme.colors.button_primary_active = t.primary_active;
        theme.colors.button_primary_foreground = t.on_primary;
        theme.colors.button_secondary = t.bg_surface_alt;
        theme.colors.button_secondary_hover = t.bg_hover;
        theme.colors.button_secondary_active = t.bg_hover;
        theme.colors.button_secondary_foreground = t.text_base;
        theme.colors.button_danger = t.status_err;
        theme.colors.button_danger_hover = t.status_err;
        theme.colors.button_danger_active = t.status_err;
        theme.colors.button_danger_foreground = theme.colors.danger_foreground;
        theme.colors.button_info = t.status_info;
        theme.colors.button_info_hover = t.status_info;
        theme.colors.button_info_active = t.status_info;
        theme.colors.button_info_foreground = theme.colors.info_foreground;
        theme.colors.button_success = t.status_ok;
        theme.colors.button_success_hover = t.status_ok;
        theme.colors.button_success_active = t.status_ok;
        theme.colors.button_success_foreground = theme.colors.success_foreground;
        theme.colors.button_warning = t.status_warn;
        theme.colors.button_warning_hover = t.status_warn;
        theme.colors.button_warning_active = t.status_warn;
        theme.colors.button_warning_foreground = theme.colors.warning_foreground;

        theme.colors.popover = t.bg_surface;
        theme.colors.popover_foreground = t.text_base;
        theme.colors.group_box = t.bg_surface_alt;
        theme.colors.group_box_foreground = t.text_base;
        theme.colors.accordion = t.bg_surface;
        theme.colors.link = t.primary_text;
        theme.colors.link_hover = t.primary_text;
        theme.colors.link_active = t.primary_text;

        theme.colors.list = t.bg_surface;
        theme.colors.list_hover = t.bg_hover;
        theme.colors.list_active = t.primary_soft;
        theme.colors.list_active_border = t.primary;
        theme.colors.list_even = t.bg_surface;
        theme.colors.list_head = t.bg_surface_alt;
        theme.colors.list_highlight_foreground = t.primary_text;

        theme.colors.sidebar = t.bg_surface;
        theme.colors.sidebar_border = t.border_subtle;
        theme.colors.sidebar_foreground = t.text_base;
        theme.colors.sidebar_accent = t.bg_hover;
        theme.colors.sidebar_accent_foreground = t.text_base;
        theme.colors.sidebar_primary = t.primary_soft;
        theme.colors.sidebar_primary_foreground = t.primary_text;

        theme.colors.title_bar = t.bg_surface;
        theme.colors.title_bar_border = t.border_subtle;
        theme.colors.status_bar = t.bg_surface;
        theme.colors.status_bar_border = t.border_subtle;
        theme.colors.window_border = t.border_base;
        theme.colors.overlay = rgba(0x06080CB8).into();

        theme.colors.tab_bar = t.bg_surface_alt;
        theme.colors.tab_bar_segmented = t.bg_surface_alt;
        theme.colors.tab = t.bg_surface;
        theme.colors.tab_active = t.bg_surface;
        theme.colors.tab_active_foreground = t.text_base;
        theme.colors.tab_foreground = t.text_secondary;

        theme.colors.switch = t.border_strong;
        theme.colors.switch_thumb = t.bg_surface;
        theme.colors.slider_bar = t.border_base;
        theme.colors.slider_thumb = t.primary;
        theme.colors.progress_bar = t.bg_surface_alt;
        theme.colors.skeleton = t.border_base;
        theme.colors.drag_border = t.primary;
        theme.colors.drop_target = t.primary_soft;
        theme.colors.description_list_label = t.bg_surface_alt;
        theme.colors.description_list_label_foreground = t.text_muted;

        theme.colors.scrollbar = t.bg_surface;
        theme.colors.scrollbar_thumb = t.border_strong;
        theme.colors.scrollbar_thumb_hover = t.text_muted;
    });
}

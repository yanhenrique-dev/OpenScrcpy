//! Design tokens applied to GPUI's global component theme so both the custom
//! views and GPUI Kit controls follow the same palette.

use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::*;
use openscrcpy_core::ColorMode;

#[derive(Clone, Copy)]
pub struct Tokens {
    pub primary: Hsla,
    /// Accent color used for text/icons on surfaces (higher contrast than the
    /// saturated primary fill in dark mode).
    pub accent_text: Hsla,
    pub on_primary: Hsla,
    pub bg_base: Hsla,
    pub bg_surface: Hsla,
    pub bg_input: Hsla,
    pub text_base: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub border_base: Hsla,
    pub status_info: Hsla,
    pub status_ok: Hsla,
    pub status_warn: Hsla,
    pub status_err: Hsla,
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

pub fn tokens(cx: &App) -> Tokens {
    let dark = cx.theme().mode.is_dark();
    if dark {
        // Dark-mode semantic tokens.
        Tokens {
            primary: c(0x3B5CF6),
            accent_text: c(0x8FA6FF),
            on_primary: c(0xFAFAFA),
            bg_base: c(0x202020),
            bg_surface: c(0x323232),
            bg_input: c(0x2A2A2A),
            text_base: c(0xFAFAFA),
            text_secondary: c(0xEEEEEE),
            text_muted: c(0xAEAEAE),
            border_base: c(0x808080),
            status_info: c(0x8FA6FF),
            status_ok: c(0x57D06F),
            status_warn: c(0xE0C559),
            status_err: c(0xF88686),
            log_bg: c(0x181818),
            log_border: c(0x707070),
            log_text: c(0xE6E6E6),
            log_muted: c(0x9A9A9A),
            log_info: c(0x8FA6FF),
            log_warn: c(0xE0C559),
            log_err: c(0xF88686),
            log_ok: c(0x57D06F),
        }
    } else {
        Tokens {
            primary: c(0x3B5CF6),
            accent_text: c(0x3B5CF6),
            on_primary: c(0xFAFAFA),
            bg_base: c(0xEEEEEE),
            bg_surface: c(0xFAFAFA),
            bg_input: c(0xF2F2F2),
            text_base: c(0x2E2E2E),
            text_secondary: c(0x5C5C5C),
            text_muted: c(0x636363),
            border_base: c(0x858585),
            status_info: c(0x3B5CF6),
            status_ok: c(0x1E7F3C),
            status_warn: c(0x8A5A00),
            status_err: c(0xB3261E),
            log_bg: c(0x1F1F1F),
            log_border: c(0x707070),
            log_text: c(0xE6E6E6),
            log_muted: c(0xA8A8A8),
            log_info: c(0x8FA6FF),
            log_warn: c(0xE0C559),
            log_err: c(0xF88686),
            log_ok: c(0x57D06F),
        }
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

/// Applies the color mode to GPUI's component theme and overrides the
/// semantic colors with the OpenScrcpy palette.
pub fn apply_color_mode(mode: ColorMode, cx: &mut App) {
    let theme_mode = effective_mode(mode, cx);
    Theme::change(theme_mode, None, cx);
    let t = tokens(cx);
    // Darken hover/active so white primary labels keep WCAG AA contrast.
    let primary_hover = Hsla {
        l: (t.primary.l - 0.06).max(0.0),
        ..t.primary
    };
    let primary_active = Hsla {
        l: (t.primary.l - 0.10).max(0.0),
        ..t.primary
    };
    // Solid semantic buttons use white text, so their fills must be dark
    // enough for WCAG AA in both themes. The lighter status_* tokens remain
    // reserved for text, icons and outline badges.
    let dark = theme_mode.is_dark();
    let shade = |color: Hsla, delta: f32| Hsla {
        l: (color.l - delta).max(0.0),
        ..color
    };
    let (button_danger, button_danger_hover, button_danger_active) = if dark {
        let base = c(0xC62828);
        (base, shade(base, 0.05), shade(base, 0.10))
    } else {
        let base = t.status_err;
        (base, shade(base, 0.04), shade(base, 0.08))
    };
    let (button_success, button_success_hover, button_success_active) = if dark {
        let base = c(0x1E7F3C);
        (base, shade(base, 0.04), shade(base, 0.08))
    } else {
        let base = t.status_ok;
        (base, shade(base, 0.04), shade(base, 0.08))
    };
    let (button_warning, button_warning_hover, button_warning_active) = if dark {
        let base = c(0x8A5A00);
        (base, shade(base, 0.05), shade(base, 0.10))
    } else {
        let base = t.status_warn;
        (base, shade(base, 0.04), shade(base, 0.08))
    };
    let (button_info, button_info_hover, button_info_active) =
        (t.primary, primary_hover, primary_active);
    let neutral_hover = if theme_mode.is_dark() {
        Hsla {
            l: (t.bg_input.l + 0.06).min(1.0),
            ..t.bg_input
        }
    } else {
        Hsla {
            l: (t.bg_input.l - 0.04).max(0.0),
            ..t.bg_input
        }
    };
    let (link_hover, link_active) = if theme_mode.is_dark() {
        (
            Hsla {
                l: (t.accent_text.l + 0.08).min(1.0),
                ..t.accent_text
            },
            Hsla {
                l: (t.accent_text.l + 0.14).min(1.0),
                ..t.accent_text
            },
        )
    } else {
        (primary_hover, primary_active)
    };
    Theme::update(cx, |theme| {
        theme.colors.primary = t.primary;
        theme.colors.primary_foreground = t.on_primary;
        theme.colors.primary_hover = primary_hover;
        theme.colors.primary_active = primary_active;
        theme.colors.background = t.bg_base;
        theme.colors.foreground = t.text_base;
        theme.colors.border = t.border_base;
        theme.colors.info = t.status_info;
        // `input` is the GPUI Kit border token for inputs and default/outlined
        // buttons; keeping it at the border palette makes those edges visible.
        theme.colors.input = t.border_base;
        theme.colors.link = t.accent_text;
        theme.colors.link_hover = link_hover;
        theme.colors.link_active = link_active;
        theme.colors.ring = if theme_mode.is_dark() {
            t.accent_text
        } else {
            t.primary
        };
        theme.colors.muted = t.bg_input;
        theme.colors.muted_foreground = t.text_muted;
        theme.colors.secondary = t.bg_input;
        theme.colors.secondary_foreground = t.text_base;
        theme.colors.accent = t.bg_input;
        theme.colors.accent_foreground = t.text_base;
        theme.colors.success = t.status_ok;
        theme.colors.success_foreground = t.on_primary;
        theme.colors.success_hover = t.status_ok;
        theme.colors.success_active = t.status_ok;
        theme.colors.warning = t.status_warn;
        theme.colors.warning_foreground = t.on_primary;
        theme.colors.warning_hover = t.status_warn;
        theme.colors.warning_active = t.status_warn;
        theme.colors.danger = t.status_err;
        theme.colors.danger_foreground = t.on_primary;
        theme.colors.danger_hover = t.status_err;
        theme.colors.danger_active = t.status_err;
        theme.colors.info = t.status_info;
        theme.colors.info_foreground = t.on_primary;
        theme.colors.info_hover = t.status_info;
        theme.colors.info_active = t.status_info;
        theme.colors.sidebar = t.bg_surface;
        theme.colors.title_bar = t.bg_surface;
        theme.colors.tab_bar = t.bg_input;
        theme.colors.list = t.bg_surface;
        theme.colors.list_hover = t.bg_input;
        theme.colors.list_active = t.bg_input;
        theme.colors.button = t.bg_input;
        theme.colors.button_hover = neutral_hover;
        theme.colors.button_active = t.bg_base;
        theme.colors.button_foreground = t.text_base;
        theme.colors.button_primary = t.primary;
        theme.colors.button_primary_foreground = t.on_primary;
        theme.colors.button_primary_hover = primary_hover;
        theme.colors.button_primary_active = primary_active;
        theme.colors.button_secondary = t.bg_input;
        theme.colors.button_secondary_foreground = t.text_base;
        theme.colors.button_secondary_hover = neutral_hover;
        theme.colors.button_secondary_active = t.bg_base;
        theme.colors.button_success = button_success;
        theme.colors.button_success_foreground = t.on_primary;
        theme.colors.button_success_hover = button_success_hover;
        theme.colors.button_success_active = button_success_active;
        theme.colors.button_warning = button_warning;
        theme.colors.button_warning_foreground = t.on_primary;
        theme.colors.button_warning_hover = button_warning_hover;
        theme.colors.button_warning_active = button_warning_active;
        theme.colors.button_danger = button_danger;
        theme.colors.button_danger_foreground = t.on_primary;
        theme.colors.button_danger_hover = button_danger_hover;
        theme.colors.button_danger_active = button_danger_active;
        theme.colors.button_info = button_info;
        theme.colors.button_info_foreground = t.on_primary;
        theme.colors.button_info_hover = button_info_hover;
        theme.colors.button_info_active = button_info_active;
        theme.font_size = px(15.);
        theme.radius = px(4.);
        theme.radius_lg = px(6.);
    });
}

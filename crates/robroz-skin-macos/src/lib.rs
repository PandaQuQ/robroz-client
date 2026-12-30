//! macOS desktop skin for `robroz-ui`.
//!
//! Keeps the robroz brand palette intact (warm cream light canvas, dark
//! charcoal dark canvas, vermilion primary `#c8551f`, dark vermilion
//! `#9f4217` for pressed/warning accents — never macOS system blue) while
//! adapting chrome, radii, borders, shadows and control geometry to a
//! restrained native macOS craft feel:
//!
//! - Warm light-grey sidebar partition (`#ece8e0` light / `#1c1d20` dark)
//!   with crisp hover and selected row fills.
//! - Restrained 1px thin hairlines and dividers.
//! - Unified 8–10px border radii across cards, panels, buttons and rows.
//! - Compact top bar (`44px`) and compact control geometry (`30px` buttons,
//!   `12px` horizontal padding, `32px` desktop touch target, `44pt` on iOS).
//! - Subtle warm card and flyout elevation shadows.
//! - Existing chat bubble and card visual language preserved (vermilion own
//!   bubbles, warm surface bro cards — never iMessage blue/green).

use robroz_tokens as tokens;
use robroz_ui::theme::{
    Chrome, Controls, MaterialKind, Metrics, Mode, Motion, Palette, Radii, Shadow, Shadows, Skin,
    Stroke,
};

/// Canonical identifier for this skin (`ROBROZ_SKIN=macos` / `--skin macos`).
pub const NAME: &str = "macos";

/// Desktop macOS minimum interactive hit target (logical px).
pub const TOUCH_TARGET: f32 = 32.0;

/// iOS minimum interactive hit target (pt); iOS shares the macOS skin
/// parameters with a larger hit target per `docs/roadmap-phase2.md`.
pub const IOS_TOUCH_TARGET: f32 = 44.0;

/// Build the macOS skin for `mode`.
pub fn skin(mode: Mode) -> Skin {
    match mode {
        Mode::Light => light(),
        Mode::Dark => dark(),
    }
}

/// macOS skin, light appearance.
pub fn light() -> Skin {
    build(Mode::Light)
}

/// macOS skin, dark appearance.
pub fn dark() -> Skin {
    build(Mode::Dark)
}

/// iOS variant: shares the macOS skin parameters with a `44pt` touch target.
pub fn ios(mode: Mode) -> Skin {
    let mut s = skin(mode);
    s.controls.touch_target = IOS_TOUCH_TARGET;
    s
}

fn build(mode: Mode) -> Skin {
    let base = Skin::for_mode(mode);
    let palette = macos_palette(mode, base.palette);
    let mut chat = base.chat;
    // Sync bro-card hairline border with the macOS hairline divider while
    // keeping chat bubble fills and typography strictly on-brand.
    chat.bro_border = palette.border;

    Skin {
        chrome: Some(Chrome {
            field_radius: 6.0,
            field_border: 1.0,
            field_label_gap: 6.0,
            field_group_gap: 14.0,
            save_h: 30.0,
            search_h: 28.0,
            search_radius: 6.0,
            search_touch_h: 44.0,
            search_touch_radius: 10.0,
            search_gap: 8.0,
            conversation_h: tokens::home::ROW,
            conversation_radius: 8.0,
            sidebar_button_h: 28.0,
            dismiss_fill: match mode {
                Mode::Light => None,
                Mode::Dark => Some([0x2a, 0x2b, 0x2f]),
            },
            selected_pill: None,
            content_card: None,
            control_radius: None,
            primary_colors: None,
            pending_tag: None,
            radio_off: None,
            button_radius: None,
            boxed_list: None,
            hide_selected_bar: false,
            flat_chat_title: false,
            boxed_routines: None,
            ink_primary: false,
            flat_back: false,
            compact_card_head: false,
            composer_send_inside: false,
            row_name_size: None,
        }),
        mode,
        material: MaterialKind::Vibrancy,
        palette,
        chat,
        status: base.status,
        radii: macos_radii(),
        stroke: macos_stroke(),
        shadows: macos_shadows(mode),
        controls: macos_controls(base.controls),
        metrics: macos_metrics(base.metrics),
        type_: base.type_,
        motion: Motion {
            hover_ms: 150,
            reduced_ms: 0,
            toggle_ms: 180,
            note_visible_ms: tokens::motion::NOTE_VISIBLE,
        },
        narrow: false,
        phone: false,
    }
}

fn macos_palette(mode: Mode, mut p: Palette) -> Palette {
    match mode {
        Mode::Light => {
            // Brand warm cream canvas (#f4f1ea) and cotton card surface (#fbfaf7)
            // come straight from `base.palette`. Partition the sidebar with a
            // warm light-grey tint and crisp 1px hairlines.
            p.sidebar = [0xec, 0xe8, 0xe0];
            p.sunken = [0xeb, 0xe6, 0xdd];
            p.border = [0xdf, 0xd9, 0xcd];
            p.border2 = [0xc9, 0xc2, 0xb4];
            p.divider = [0xdf, 0xd9, 0xcd];
            p.control_hover = [0xe6, 0xe1, 0xd8];
            p.control_checked = [0xdf, 0xd9, 0xce];
            p.toggle_off = [0xaa, 0xa3, 0x96];
            // Brand vermilion focus ring — never macOS system blue.
            p.focus = tokens::BRAND_ORANGE;
        }
        Mode::Dark => {
            // Keep the dark brand canvas (#17181a) and warm off-white ink
            // (#ece8df); partition the sidebar with warm dark graphite and
            // restrained 1px hairlines.
            p.sidebar = [0x1c, 0x1d, 0x20];
            p.sunken = [0x1e, 0x20, 0x24];
            p.border = [0x2c, 0x2f, 0x35];
            p.border2 = [0x3d, 0x41, 0x4a];
            p.divider = [0x2c, 0x2f, 0x35];
            p.control_hover = [0x24, 0x26, 0x2b];
            p.control_checked = [0x2b, 0x2d, 0x33];
            p.focus = tokens::BRAND_ORANGE;
        }
    }
    p
}

/// Unified 8–10px border radii across cards, panels, buttons and rows.
fn macos_radii() -> Radii {
    Radii {
        card: 10.0,
        panel: 10.0,
        button: 8.0,
        tag: 8.0,
        path_chip: 8.0,
        preview: 8.0,
        switch: 11.0,
        row: 8.0,
        checkbox: 4.0,
        status_card: 10.0,
    }
}

/// Restrained 1px thin hairlines and dividers.
fn macos_stroke() -> Stroke {
    Stroke {
        card: 1.0,
        control: 1.0,
        focus: 2.0,
        focus_offset: 1.0,
        divider: 1.0,
        selected: 1.5,
        tag: 1.0,
        checkbox: 1.2,
        status_outline: 1.0,
    }
}

/// Subtle warm elevation shadows for cards and flyouts.
fn macos_shadows(mode: Mode) -> Shadows {
    match mode {
        Mode::Light => Shadows {
            card: Some(Shadow {
                color: [0x28, 0x1e, 0x14],
                alpha: 0.06,
                offset: (0.0, 1.0),
                blur: 6.0,
            }),
            flyout: Some(Shadow {
                color: [0x28, 0x1e, 0x14],
                alpha: 0.14,
                offset: (0.0, 6.0),
                blur: 20.0,
            }),
        },
        Mode::Dark => Shadows {
            card: Some(Shadow {
                color: [0x00, 0x00, 0x00],
                alpha: 0.24,
                offset: (0.0, 1.0),
                blur: 8.0,
            }),
            flyout: Some(Shadow {
                color: [0x00, 0x00, 0x00],
                alpha: 0.36,
                offset: (0.0, 6.0),
                blur: 24.0,
            }),
        },
    }
}

/// Compact macOS control geometry.
fn macos_controls(mut c: Controls) -> Controls {
    c.button_h = 30.0;
    c.button_px = 12.0;
    c.button_gap = 8.0;
    c.checkbox = 15.0;
    c.switch_w = 38.0;
    c.switch_h = 22.0;
    c.knob = 18.0;
    c.row_h = 50.0;
    c.sidebar_w = 224.0;
    c.card_pad_v = 12.0;
    c.card_pad_h = 14.0;
    c.touch_target = TOUCH_TARGET;
    c
}

/// Compact macOS top bar and panel header metrics.
fn macos_metrics(mut m: Metrics) -> Metrics {
    m.panel_head_height = 44.0;
    m
}

/// Relative luminance per WCAG 2.1 (used by contrast tests).
#[cfg(test)]
fn luminance(rgb: robroz_ui::theme::Rgb) -> f64 {
    fn channel(c: u8) -> f64 {
        let s = f64::from(c) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])
}

#[cfg(test)]
fn contrast_ratio(a: robroz_ui::theme::Rgb, b: robroz_ui::theme::Rgb) -> f64 {
    let la = luminance(a);
    let lb = luminance(b);
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;
    use robroz_ui::theme::{Rgb, TOUCH_FLOOR};

    #[test]
    fn preserves_brand_palette_and_never_uses_macos_system_blue() {
        let system_blues: [Rgb; 4] = [
            [0x00, 0x7a, 0xff], // macOS light systemBlue
            [0x0a, 0x84, 0xff], // macOS dark systemBlue
            [0x00, 0x71, 0xe3], // Apple link blue
            [0x34, 0xc7, 0x59], // iMessage green
        ];

        for mode in [Mode::Light, Mode::Dark] {
            let s = skin(mode);
            assert_eq!(s.mode, mode);
            assert_eq!(s.material, MaterialKind::Vibrancy);
            assert_eq!(s.palette.accent, [0xc8, 0x55, 0x1f]);
            assert_eq!(s.palette.accent_strong, [0xb8, 0x4d, 0x1b]);
            assert_eq!(s.palette.accent_hover, [0xb2, 0x4a, 0x1a]);
            assert_eq!(s.palette.accent_pressed, [0x9f, 0x42, 0x17]);
            assert_eq!(s.palette.focus, [0xc8, 0x55, 0x1f]);
            assert_eq!(s.chat.own_bg, [0xb8, 0x4d, 0x1b]);
            assert_eq!(s.chat.own_text, [0xff, 0xff, 0xff]);

            let all_colors = [
                s.palette.window,
                s.palette.sidebar,
                s.palette.content,
                s.palette.surface,
                s.palette.sunken,
                s.palette.border,
                s.palette.border2,
                s.palette.text,
                s.palette.text2,
                s.palette.text3,
                s.palette.accent,
                s.palette.accent_strong,
                s.palette.accent_hover,
                s.palette.accent_pressed,
                s.palette.on_accent,
                s.palette.control_hover,
                s.palette.control_checked,
                s.palette.toggle_off,
                s.palette.knob,
                s.palette.divider,
                s.palette.focus,
                s.chat.own_bg,
                s.chat.bro_bg,
                s.chat.bro_border,
                s.chat.accent,
            ];
            for c in all_colors {
                assert!(
                    !system_blues.contains(&c),
                    "macOS skin must never use Apple system blue or iMessage green: {c:?}"
                );
            }
        }
    }

    #[test]
    fn sidebar_partition_and_selection_are_distinct() {
        for mode in [Mode::Light, Mode::Dark] {
            let s = skin(mode);
            assert_ne!(
                s.palette.sidebar, s.palette.window,
                "sidebar should visually partition from the main canvas"
            );
            assert_ne!(
                s.palette.sidebar, s.palette.surface,
                "sidebar should differ from card surface"
            );
            assert_ne!(
                s.palette.control_checked, s.palette.sidebar,
                "selected sidebar row must stand out from sidebar background"
            );
            assert_ne!(
                s.palette.control_hover, s.palette.sidebar,
                "hovered sidebar row must stand out from sidebar background"
            );
        }
    }

    #[test]
    fn unified_radii_and_hairline_strokes() {
        let s = light();
        for r in [
            s.radii.card,
            s.radii.panel,
            s.radii.status_card,
            s.radii.button,
            s.radii.row,
            s.radii.preview,
            s.radii.path_chip,
            s.radii.tag,
        ] {
            assert!(
                (8.0..=10.0).contains(&r),
                "radius {r} outside unified 8..=10px range"
            );
        }
        assert_eq!(s.stroke.card, 1.0);
        assert_eq!(s.stroke.control, 1.0);
        assert_eq!(s.stroke.divider, 1.0);
        assert_eq!(s.stroke.tag, 1.0);
        assert_eq!(s.stroke.status_outline, 1.0);
    }

    #[test]
    fn compact_topbar_controls_and_touch_floor() {
        let solid = Skin::light();
        let mac = light();
        assert!(mac.metrics.panel_head_height < solid.metrics.panel_head_height);
        assert!(mac.controls.button_h <= solid.controls.button_h);
        assert!(mac.controls.button_px <= solid.controls.button_px);
        assert_eq!(mac.controls.touch_target, 32.0);
        assert_eq!(ios(Mode::Light).controls.touch_target, 44.0);

        // Narrow window or touch input still respects robroz-ui's 44px floor.
        let narrow = mac.for_input(false, 390.0);
        assert!(narrow.narrow);
        assert!(narrow.controls.touch_target >= TOUCH_FLOOR);

        let touch = mac.for_input(true, 1040.0);
        assert!(!touch.narrow);
        assert!(touch.controls.touch_target >= TOUCH_FLOOR);
    }

    #[test]
    fn reviewed_chrome_applies_only_to_macos() {
        for mode in [Mode::Light, Mode::Dark] {
            assert!(Skin::for_mode(mode).chrome.is_none());
            let mac = skin(mode);
            let c = mac.chrome.expect("macOS component geometry");
            assert_eq!((c.field_radius, c.field_border), (6.0, 1.0));
            assert_eq!((c.field_label_gap, c.field_group_gap), (6.0, 14.0));
            assert_eq!(c.save_h, mac.controls.button_h);
            assert_eq!(c.save_h, 30.0);
            assert_eq!((c.search_h, c.search_radius), (28.0, 6.0));
            assert_eq!((c.search_touch_h, c.search_touch_radius), (44.0, 10.0));
            assert_eq!(c.search_gap, 8.0);
            assert_eq!(c.conversation_h, 64.0);
            assert_eq!(c.conversation_radius, 8.0);
            assert_eq!(c.sidebar_button_h, 28.0);
            assert_eq!(
                mac.for_input(false, 390.0).chrome,
                Some(c),
                "narrow layout keeps the same chrome"
            );
        }
        assert!(light().chrome.unwrap().dismiss_fill.is_none());
        assert_eq!(
            dark().chrome.unwrap().dismiss_fill,
            Some([0x2a, 0x2b, 0x2f])
        );
    }

    #[test]
    fn shadows_present_in_both_modes() {
        for mode in [Mode::Light, Mode::Dark] {
            let s = skin(mode);
            assert!(s.shadows.card.is_some());
            assert!(s.shadows.flyout.is_some());
        }
    }

    #[test]
    fn contrast_meets_wcag_aa() {
        for mode in [Mode::Light, Mode::Dark] {
            let s = skin(mode);
            // Primary text on window, sidebar, surface, and selected row.
            for bg in [
                s.palette.window,
                s.palette.sidebar,
                s.palette.surface,
                s.palette.control_checked,
            ] {
                let ratio = contrast_ratio(s.palette.text, bg);
                assert!(
                    ratio >= 7.0,
                    "primary text contrast too low in {mode:?}: {ratio:.2}"
                );
            }
            // Secondary text on window, sidebar, and surface.
            for bg in [s.palette.window, s.palette.sidebar, s.palette.surface] {
                let ratio = contrast_ratio(s.palette.text2, bg);
                assert!(
                    ratio >= 4.5,
                    "secondary text contrast too low in {mode:?}: {ratio:.2}"
                );
            }
            // White text on accent_strong primary buttons / own bubbles.
            let btn_ratio = contrast_ratio(s.palette.on_accent, s.palette.accent_strong);
            assert!(
                btn_ratio >= 4.5,
                "on_accent on accent_strong contrast too low: {btn_ratio:.2}"
            );
        }

        // Light mode warning / accent_pressed (#9f4217) on warm cream and card surface.
        let l = light();
        for bg in [l.palette.window, l.palette.surface, l.palette.sidebar] {
            let ratio = contrast_ratio(l.palette.accent_pressed, bg);
            assert!(
                ratio >= 4.5,
                "warning/accent_pressed contrast too low on light bg: {ratio:.2}"
            );
        }
    }
}

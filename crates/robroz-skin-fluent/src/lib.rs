//! Fluent (Windows 11) desktop skin for `robroz-ui`.
//!
//! Keeps the robroz brand palette intact (warm cream light canvas, brand
//! dark canvas, vermilion primary `#c8551f` / `#b84d1b`, dark vermilion
//! `#9f4217` for pressed/warning accents — never Windows system blue) while
//! adapting surfaces, radii, strokes and control geometry to a Fluent feel:
//!
//! - Mica-like warm layered surfaces: a deeper warm navigation layer, the
//!   cream canvas as the content layer, cotton cards on top, and
//!   reveal-like hover fills that lighten towards the card surface.
//! - 4px control radius (buttons, fields, search, rows) and 8px card and
//!   flyout radius, with subtle 1px strokes.
//! - Fluent-style vermilion accent pill on the selected conversation row.
//! - Compact 32px controls on desktop; the 44px touch floor on narrow
//!   windows and touch input is kept by `robroz-ui`.
//! - Visible 2px vermilion focus rings.
//! - Existing chat bubble and card visual language preserved.

use robroz_tokens as tokens;
use robroz_ui::theme::{
    Chrome, Controls, MaterialKind, Metrics, Mode, Motion, Palette, Radii, Shadow, Shadows, Skin,
    Stroke, Type,
};

/// Canonical identifier for this skin (`ROBROZ_SKIN=fluent` / `--skin fluent`).
pub const NAME: &str = "fluent";

/// Desktop Fluent minimum interactive hit target (logical px).
pub const TOUCH_TARGET: f32 = 32.0;

/// iOS minimum interactive hit target (pt); iOS shares the Fluent skin
/// parameters with a larger hit target per `docs/roadmap-phase2.md`.
pub const IOS_TOUCH_TARGET: f32 = 44.0;

/// Build the Fluent skin for `mode`.
pub fn skin(mode: Mode) -> Skin {
    match mode {
        Mode::Light => light(),
        Mode::Dark => dark(),
    }
}

/// Fluent skin, light appearance.
pub fn light() -> Skin {
    build(Mode::Light)
}

/// Fluent skin, dark appearance.
pub fn dark() -> Skin {
    build(Mode::Dark)
}

/// iOS variant: shares the Fluent skin parameters with a `44pt` touch target.
pub fn ios(mode: Mode) -> Skin {
    let mut s = skin(mode);
    s.controls.touch_target = IOS_TOUCH_TARGET;
    s
}

fn build(mode: Mode) -> Skin {
    let base = Skin::for_mode(mode);
    let palette = fluent_palette(mode, base.palette);
    let mut chat = base.chat;
    // Sync bro-card hairline border with the Fluent hairline divider while
    // keeping chat bubble fills and typography strictly on-brand.
    chat.bro_border = palette.border;

    Skin {
        chrome: Some(Chrome {
            field_radius: 4.0,
            field_border: 1.0,
            field_label_gap: 6.0,
            field_group_gap: 14.0,
            save_h: 32.0,
            search_h: 32.0,
            search_radius: 4.0,
            search_touch_h: 44.0,
            search_touch_radius: 4.0,
            search_gap: 8.0,
            conversation_h: 56.0,
            conversation_radius: 4.0,
            sidebar_button_h: 32.0,
            dismiss_fill: match mode {
                Mode::Light => None,
                Mode::Dark => Some([0x2a, 0x2b, 0x2f]),
            },
            selected_pill: Some((3.0, 16.0, 2.0)),
            content_card: Some((6.0, 8.0)),
            control_radius: Some(4.0),
            primary_colors: Some(robroz_ui::theme::PrimaryColors {
                fill: [0xb8, 0x4d, 0x1b],
                hover: [0x9f, 0x42, 0x17],
                pressed: [0x8f, 0x3c, 0x17],
            }),
            pending_tag: match mode {
                Mode::Light => None,
                Mode::Dark => Some(([0xf0, 0x91, 0x5f], [0x3a, 0x2a, 0x22])),
            },
            radio_off: Some([0x8a, 0x85, 0x78]),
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
        material: MaterialKind::Mica,
        palette,
        chat,
        status: base.status,
        radii: fluent_radii(),
        stroke: fluent_stroke(),
        shadows: fluent_shadows(mode),
        controls: fluent_controls(base.controls),
        metrics: fluent_metrics(base.metrics),
        type_: Type {
            list_title: 20.0,
            ..base.type_
        },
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

fn fluent_palette(mode: Mode, mut p: Palette) -> Palette {
    match mode {
        Mode::Light => {
            // UI review rules: window layer #f3f1ec, cards #fbfaf8 with a
            // 1px #e5e0d6 stroke. The navigation layer matches the window
            // layer; the content pane is an elevated card on top of it.
            p.window = [0xf3, 0xf1, 0xec];
            p.content = [0xf3, 0xf1, 0xec];
            p.sidebar = [0xf3, 0xf1, 0xec];
            p.surface = [0xfb, 0xfa, 0xf8];
            p.sunken = [0xeb, 0xe6, 0xdc];
            p.border = [0xe5, 0xe0, 0xd6];
            p.border2 = [0xc9, 0xc2, 0xb4];
            p.divider = [0xe5, 0xe0, 0xd6];
            // Hover: very faint fill only. Selected row: #ebe6dc.
            p.control_hover = [0xee, 0xea, 0xe2];
            p.control_checked = [0xeb, 0xe6, 0xdc];
            p.toggle_off = [0xaa, 0xa3, 0x96];
            // Primary actions: fill #b84d1b, hover #9f4217, pressed #8f3c17.
            p.accent_strong = [0xb8, 0x4d, 0x1b];
            p.accent_hover = [0x9f, 0x42, 0x17];
            p.focus = tokens::BRAND_ORANGE;
        }
        Mode::Dark => {
            // UI review rules: window #1f1f1f, cards #2b2b2b.
            p.window = [0x1f, 0x1f, 0x1f];
            p.content = [0x1f, 0x1f, 0x1f];
            p.sidebar = [0x1a, 0x1a, 0x1a];
            p.surface = [0x2b, 0x2b, 0x2b];
            p.sunken = [0x26, 0x26, 0x26];
            p.border = [0x3a, 0x3a, 0x3a];
            p.border2 = [0x4a, 0x4a, 0x4a];
            p.divider = [0x33, 0x33, 0x33];
            p.control_hover = [0x26, 0x26, 0x26];
            p.control_checked = [0x36, 0x32, 0x2c];
            p.accent_strong = [0xb8, 0x4d, 0x1b];
            p.accent_hover = [0x9f, 0x42, 0x17];
            p.focus = tokens::BRAND_ORANGE;
        }
    }
    p
}

/// 4px controls, 8px cards and flyouts.
fn fluent_radii() -> Radii {
    Radii {
        card: 8.0,
        panel: 8.0,
        button: 4.0,
        tag: 4.0,
        path_chip: 4.0,
        preview: 4.0,
        switch: 10.0,
        row: 4.0,
        checkbox: 4.0,
        status_card: 8.0,
    }
}

/// Subtle 1px strokes and a visible 2px focus ring.
fn fluent_stroke() -> Stroke {
    Stroke {
        card: 1.0,
        control: 1.0,
        focus: 2.0,
        focus_offset: 2.0,
        divider: 1.0,
        selected: 1.0,
        tag: 1.0,
        checkbox: 1.0,
        status_outline: 1.0,
    }
}

/// Soft Fluent elevation for cards and deeper flyout shadows.
fn fluent_shadows(mode: Mode) -> Shadows {
    match mode {
        Mode::Light => Shadows {
            card: Some(Shadow {
                color: [0x28, 0x1e, 0x14],
                alpha: 0.07,
                offset: (0.0, 2.0),
                blur: 4.0,
            }),
            flyout: Some(Shadow {
                color: [0x28, 0x1e, 0x14],
                alpha: 0.16,
                offset: (0.0, 8.0),
                blur: 16.0,
            }),
        },
        Mode::Dark => Shadows {
            card: Some(Shadow {
                color: [0x00, 0x00, 0x00],
                alpha: 0.28,
                offset: (0.0, 2.0),
                blur: 4.0,
            }),
            flyout: Some(Shadow {
                color: [0x00, 0x00, 0x00],
                alpha: 0.40,
                offset: (0.0, 8.0),
                blur: 16.0,
            }),
        },
    }
}

/// Compact Fluent control geometry (32px controls).
fn fluent_controls(mut c: Controls) -> Controls {
    c.button_h = 32.0;
    c.button_px = 12.0;
    c.button_gap = 8.0;
    c.checkbox = 16.0;
    c.switch_w = 40.0;
    c.switch_h = 20.0;
    c.knob = 12.0;
    c.row_h = 48.0;
    c.sidebar_w = 224.0;
    c.card_pad_v = 12.0;
    c.card_pad_h = 14.0;
    c.touch_target = TOUCH_TARGET;
    c
}

/// Compact Fluent top bar and panel header metrics.
fn fluent_metrics(mut m: Metrics) -> Metrics {
    m.panel_head_height = 48.0;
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
    fn preserves_brand_palette_and_never_uses_windows_system_blue() {
        let system_blues: [Rgb; 5] = [
            [0x00, 0x78, 0xd4], // Windows 11 light accent blue
            [0x00, 0x67, 0xc0], // Windows accent blue (darker)
            [0x60, 0xcd, 0xff], // Windows 11 dark accent blue
            [0x4c, 0xc2, 0xff], // Windows 11 dark accent blue (light)
            [0x00, 0x5f, 0xb8], // Windows accent blue (pressed)
        ];

        for mode in [Mode::Light, Mode::Dark] {
            let s = skin(mode);
            assert_eq!(s.mode, mode);
            assert_eq!(s.material, MaterialKind::Mica);
            assert_eq!(s.palette.accent, [0xc8, 0x55, 0x1f]);
            // Primary button fill is #b84d1b; own
            // bubbles keep #b84d1b through chat.own_bg.
            assert_eq!(s.palette.accent_strong, [0xb8, 0x4d, 0x1b]);
            assert_eq!(s.palette.accent_hover, [0x9f, 0x42, 0x17]);
            assert_eq!(s.chat.own_bg, [0xb8, 0x4d, 0x1b]);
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
                    "Fluent skin must never use Windows system blue: {c:?}"
                );
            }
        }
    }

    #[test]
    fn sidebar_partition_and_selection_are_distinct() {
        for mode in [Mode::Light, Mode::Dark] {
            let s = skin(mode);
            // Light: the navigation layer shares the #f3f1ec window layer and
            // the content pane is an elevated card; dark keeps a deeper nav.
            if mode == Mode::Dark {
                assert_ne!(s.palette.sidebar, s.palette.window);
            }
            assert!(s.chrome.unwrap().content_card.is_some());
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
    fn fluent_radii_and_subtle_strokes() {
        let s = light();
        for r in [
            s.radii.button,
            s.radii.row,
            s.radii.preview,
            s.radii.path_chip,
            s.radii.tag,
            s.radii.checkbox,
        ] {
            assert_eq!(r, 4.0, "controls use the Fluent 4px radius");
        }
        for r in [s.radii.card, s.radii.panel, s.radii.status_card] {
            assert_eq!(r, 8.0, "cards and flyouts use the Fluent 8px radius");
        }
        assert_eq!(s.stroke.card, 1.0);
        assert_eq!(s.stroke.control, 1.0);
        assert_eq!(s.stroke.divider, 1.0);
        assert_eq!(s.stroke.tag, 1.0);
        assert_eq!(s.stroke.status_outline, 1.0);
        assert!(s.stroke.focus >= 2.0, "focus ring stays visible");
    }

    #[test]
    fn layered_surfaces_differ_from_solid_and_macos() {
        for mode in [Mode::Light, Mode::Dark] {
            let f = skin(mode);
            let solid = Skin::for_mode(mode);
            // robroz-skin-macos sidebar and selected-row fills.
            let (mac_sidebar, mac_checked) = match mode {
                Mode::Light => ([0xec, 0xe8, 0xe0], [0xdf, 0xd9, 0xce]),
                Mode::Dark => ([0x1c, 0x1d, 0x20], [0x2b, 0x2d, 0x33]),
            };
            assert_ne!(f.palette.sidebar, solid.palette.sidebar);
            assert_ne!(f.palette.sidebar, mac_sidebar);
            assert_ne!(f.palette.control_checked, mac_checked);
            assert_ne!(f.radii.button, 8.0, "macos buttons use 8px");
            // Layering keeps the brand canvas and chat language.
            assert_ne!(f.palette.window, solid.palette.window);
            assert_eq!(f.chat.own_bg, solid.chat.own_bg);
            assert_eq!(f.chat.bro_bg, solid.chat.bro_bg);
        }
    }

    #[test]
    fn compact_controls_and_touch_floor() {
        let solid = Skin::light();
        let mac = light();
        assert!(mac.metrics.panel_head_height <= solid.metrics.panel_head_height);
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
    fn reviewed_chrome_applies_only_to_fluent() {
        for mode in [Mode::Light, Mode::Dark] {
            assert!(Skin::for_mode(mode).chrome.is_none());
            let mac = skin(mode);
            let c = mac.chrome.expect("Fluent component geometry");
            assert_eq!((c.field_radius, c.field_border), (4.0, 1.0));
            assert_eq!((c.field_label_gap, c.field_group_gap), (6.0, 14.0));
            assert_eq!(c.save_h, mac.controls.button_h);
            assert_eq!(c.save_h, 32.0);
            assert_eq!((c.search_h, c.search_radius), (32.0, 4.0));
            assert_eq!((c.search_touch_h, c.search_touch_radius), (44.0, 4.0));
            assert_eq!(c.search_gap, 8.0);
            assert_eq!(c.conversation_h, 56.0);
            assert_eq!(c.conversation_radius, 4.0);
            assert_eq!(c.selected_pill, Some((3.0, 16.0, 2.0)));
            assert_eq!(c.content_card, Some((6.0, 8.0)));
            assert_eq!(c.radio_off, Some([0x8a, 0x85, 0x78]));
            assert_eq!(c.sidebar_button_h, 32.0);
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
    fn review_round_controls_colours_and_pending_tag() {
        assert_eq!(Skin::light().control_radius(999.0), 999.0);
        assert!(Skin::light().primary_colors().is_none());
        for mode in [Mode::Light, Mode::Dark] {
            let s = skin(mode);
            let c = s.chrome.unwrap();
            assert_eq!(c.control_radius, Some(4.0));
            assert_eq!(s.control_radius(999.0), 4.0);
            assert_eq!(
                c.primary_colors,
                Some(robroz_ui::theme::PrimaryColors {
                    fill: [0xb8, 0x4d, 0x1b],
                    hover: [0x9f, 0x42, 0x17],
                    pressed: [0x8f, 0x3c, 0x17],
                })
            );
            match mode {
                Mode::Light => {
                    assert_eq!(s.palette.control_checked, [0xeb, 0xe6, 0xdc]);
                    assert_eq!(c.pending_tag, None);
                }
                Mode::Dark => {
                    assert_eq!(s.palette.control_checked, [0x36, 0x32, 0x2c]);
                    let (fg, bg) = c.pending_tag.unwrap();
                    assert_eq!((fg, bg), ([0xf0, 0x91, 0x5f], [0x3a, 0x2a, 0x22]));
                    assert!(contrast_ratio(fg, bg) >= 4.5);
                }
            }
        }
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
            // White text on primary buttons (rest, hover, pressed) and own bubbles.
            let primary = s.primary_colors().expect("Fluent primary button colours");
            for bg in [
                s.palette.accent_strong,
                s.palette.accent_hover,
                primary.fill,
                primary.hover,
                primary.pressed,
                s.chat.own_bg,
            ] {
                let btn_ratio = contrast_ratio(s.palette.on_accent, bg);
                assert_ne!(
                    bg,
                    tokens::BRAND_ORANGE,
                    "brand accent must not sit under white text"
                );
                assert!(
                    btn_ratio >= 4.5,
                    "on_accent contrast too low on {bg:?}: {btn_ratio:.2}"
                );
            }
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

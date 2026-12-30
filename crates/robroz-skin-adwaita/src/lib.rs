//! Adwaita (GNOME / libadwaita) desktop skin for `robroz-ui`.
//!
//! Keeps the robroz brand palette (warm cream `#f4f1ea`, brand dark,
//! vermilion `#c8551f` for accents, `#b84d1b` under white text, `#9f4217`
//! for pressed/warning; never GNOME system blue) while adapting surfaces,
//! radii and list geometry to a libadwaita feel:
//!
//! - Flat header bar flush with the content (no elevated content card).
//! - Sidebar in a slightly darker shade than the content.
//! - Large 12px rounded cards and boxed lists, 6px controls and entries,
//!   pill-shaped buttons and header-bar buttons.
//! - Conversation list drawn as a boxed list: rows inside one rounded
//!   card with 1px separators, selected row filled, no accent bar.
//! - Suggested-action primary fill `#b84d1b` (white text >= 4.5:1).

use robroz_tokens as tokens;
use robroz_ui::theme::{
    Chrome, Controls, MaterialKind, Metrics, Mode, Motion, Palette, Radii, Shadow, Shadows, Skin,
    Stroke, Type,
};

/// Canonical identifier for this skin (`ROBROZ_SKIN=adwaita` / `--skin adwaita`).
pub const NAME: &str = "adwaita";

/// Desktop Adwaita minimum interactive hit target (logical px).
pub const TOUCH_TARGET: f32 = 34.0;

/// iOS minimum interactive hit target (pt).
pub const IOS_TOUCH_TARGET: f32 = 44.0;

/// Build the Adwaita skin for `mode`.
pub fn skin(mode: Mode) -> Skin {
    match mode {
        Mode::Light => light(),
        Mode::Dark => dark(),
    }
}

/// Adwaita skin, light appearance.
pub fn light() -> Skin {
    build(Mode::Light)
}

/// Adwaita skin, dark appearance.
pub fn dark() -> Skin {
    build(Mode::Dark)
}

/// iOS variant: shares the Adwaita skin parameters with a `44pt` touch target.
pub fn ios(mode: Mode) -> Skin {
    let mut s = skin(mode);
    s.controls.touch_target = IOS_TOUCH_TARGET;
    s
}

fn build(mode: Mode) -> Skin {
    let base = Skin::for_mode(mode);
    let palette = adwaita_palette(mode, base.palette);
    let mut chat = base.chat;
    // Sync bro-card hairline border with the Adwaita hairline while
    // keeping chat bubble fills and typography strictly on-brand.
    chat.bro_border = palette.border;

    Skin {
        chrome: Some(Chrome {
            field_radius: 6.0,
            field_border: 1.0,
            field_label_gap: 6.0,
            field_group_gap: 14.0,
            save_h: 34.0,
            search_h: 34.0,
            search_radius: 999.0,
            search_touch_h: 44.0,
            search_touch_radius: 999.0,
            search_gap: 8.0,
            conversation_h: 56.0,
            conversation_radius: 6.0,
            sidebar_button_h: 34.0,
            dismiss_fill: match mode {
                Mode::Light => None,
                Mode::Dark => Some([0x2a, 0x2b, 0x2f]),
            },
            selected_pill: None,
            content_card: None,
            control_radius: Some(6.0),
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
            button_radius: Some(999.0),
            boxed_list: Some(12.0),
            hide_selected_bar: true,
            flat_chat_title: true,
            boxed_routines: Some(12.0),
            ink_primary: false,
            flat_back: false,
            compact_card_head: false,
            composer_send_inside: false,
            row_name_size: None,
        }),
        mode,
        material: MaterialKind::Tonal,
        palette,
        chat,
        status: base.status,
        radii: adwaita_radii(),
        stroke: adwaita_stroke(),
        shadows: adwaita_shadows(mode),
        controls: adwaita_controls(base.controls),
        metrics: adwaita_metrics(base.metrics),
        type_: Type {
            list_title: 20.0,
            ..base.type_
        },
        motion: Motion {
            hover_ms: 150,
            reduced_ms: 0,
            toggle_ms: 200,
            note_visible_ms: tokens::motion::NOTE_VISIBLE,
        },
        narrow: false,
        phone: false,
    }
}

fn adwaita_palette(mode: Mode, mut p: Palette) -> Palette {
    match mode {
        Mode::Light => {
            // Brand cream content, sidebar one step darker (libadwaita
            // sidebar shade), boxed lists and cards on cotton.
            p.window = [0xf4, 0xf1, 0xea];
            p.content = [0xf4, 0xf1, 0xea];
            p.sidebar = [0xe9, 0xe4, 0xda];
            p.surface = [0xfb, 0xfa, 0xf7];
            p.sunken = [0xee, 0xea, 0xe1];
            p.border = [0xdc, 0xd6, 0xc9];
            p.border2 = [0xc4, 0xbd, 0xae];
            p.divider = [0xdc, 0xd6, 0xc9];
            p.control_hover = [0xe1, 0xdb, 0xcf];
            p.control_checked = [0xdb, 0xd3, 0xc4];
            p.toggle_off = [0xaa, 0xa3, 0x96];
            p.accent_strong = [0xb8, 0x4d, 0x1b];
            p.accent_hover = [0x9f, 0x42, 0x17];
            p.focus = tokens::BRAND_ORANGE;
        }
        Mode::Dark => {
            // libadwaita-like dark tones, warm tinted: window #242424,
            // cards/boxed lists #303030, sidebar #1e1e1e.
            p.window = [0x24, 0x24, 0x24];
            p.content = [0x24, 0x24, 0x24];
            p.sidebar = [0x1e, 0x1e, 0x1e];
            p.surface = [0x30, 0x30, 0x30];
            p.sunken = [0x2a, 0x2a, 0x2a];
            p.border = [0x3d, 0x3d, 0x3d];
            p.border2 = [0x4d, 0x4d, 0x4d];
            p.divider = [0x3a, 0x3a, 0x3a];
            // Secondary text on #303030 cards needs a lighter grey to stay >= 4.5:1.
            p.text2 = [0xa0, 0xa4, 0xab];
            p.control_hover = [0x2c, 0x2b, 0x2a];
            p.control_checked = [0x3a, 0x36, 0x31];
            p.accent_strong = [0xb8, 0x4d, 0x1b];
            p.accent_hover = [0x9f, 0x42, 0x17];
            p.focus = tokens::BRAND_ORANGE;
        }
    }
    p
}

/// Pill buttons, 6px controls, 12px cards and boxed lists.
fn adwaita_radii() -> Radii {
    Radii {
        card: 12.0,
        panel: 12.0,
        button: 999.0,
        tag: 6.0,
        path_chip: 6.0,
        preview: 6.0,
        switch: 12.0,
        row: 6.0,
        checkbox: 6.0,
        status_card: 12.0,
    }
}

/// 1px strokes and a visible 2px focus ring.
fn adwaita_stroke() -> Stroke {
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

/// Soft Adwaita card shadow and deeper popover shadow.
fn adwaita_shadows(mode: Mode) -> Shadows {
    match mode {
        Mode::Light => Shadows {
            card: Some(Shadow {
                color: [0x28, 0x1e, 0x14],
                alpha: 0.06,
                offset: (0.0, 1.0),
                blur: 3.0,
            }),
            flyout: Some(Shadow {
                color: [0x28, 0x1e, 0x14],
                alpha: 0.18,
                offset: (0.0, 6.0),
                blur: 18.0,
            }),
        },
        Mode::Dark => Shadows {
            card: Some(Shadow {
                color: [0x00, 0x00, 0x00],
                alpha: 0.30,
                offset: (0.0, 1.0),
                blur: 3.0,
            }),
            flyout: Some(Shadow {
                color: [0x00, 0x00, 0x00],
                alpha: 0.45,
                offset: (0.0, 6.0),
                blur: 18.0,
            }),
        },
    }
}

/// Adwaita control geometry (34px buttons, like libadwaita).
fn adwaita_controls(mut c: Controls) -> Controls {
    c.button_h = 34.0;
    c.button_px = 16.0;
    c.button_gap = 6.0;
    c.checkbox = 18.0;
    c.switch_w = 46.0;
    c.switch_h = 24.0;
    c.knob = 18.0;
    c.row_h = 50.0;
    c.sidebar_w = 240.0;
    c.card_pad_v = 12.0;
    c.card_pad_h = 14.0;
    c.touch_target = TOUCH_TARGET;
    c
}

/// Adwaita header bar height.
fn adwaita_metrics(mut m: Metrics) -> Metrics {
    m.panel_head_height = 47.0;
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
    fn preserves_brand_palette_and_never_uses_gnome_system_blue() {
        let system_blues: [Rgb; 6] = [
            [0x35, 0x84, 0xe4], // GNOME / libadwaita accent blue
            [0x1c, 0x71, 0xd8], // libadwaita accent blue (darker)
            [0x1a, 0x5f, 0xb4], // GNOME blue 4
            [0x62, 0xa0, 0xea], // libadwaita dark accent blue
            [0x78, 0xae, 0xed],
            [0x00, 0x78, 0xd4], // Windows accent blue, for good measure
        ];
        for mode in [Mode::Light, Mode::Dark] {
            let s = skin(mode);
            assert_eq!(s.mode, mode);
            assert_eq!(s.material, MaterialKind::Tonal);
            assert_eq!(s.palette.accent, [0xc8, 0x55, 0x1f]);
            assert_eq!(s.palette.accent_strong, [0xb8, 0x4d, 0x1b]);
            assert_eq!(s.palette.accent_hover, [0x9f, 0x42, 0x17]);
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
                    "Adwaita skin must never use GNOME system blue: {c:?}"
                );
            }
        }
        assert_eq!(light().palette.window, [0xf4, 0xf1, 0xea]);
        let d = dark();
        assert_eq!(d.palette.window, [0x24, 0x24, 0x24]);
        assert_eq!(d.palette.surface, [0x30, 0x30, 0x30]);
        assert_eq!(d.palette.sidebar, [0x1e, 0x1e, 0x1e]);
    }

    #[test]
    fn sidebar_is_darker_and_selection_stands_out() {
        for mode in [Mode::Light, Mode::Dark] {
            let s = skin(mode);
            let lum = |c: Rgb| c.iter().map(|&v| u32::from(v)).sum::<u32>();
            assert!(
                lum(s.palette.sidebar) < lum(s.palette.window),
                "sidebar should be a slightly darker shade in {mode:?}"
            );
            assert_ne!(s.palette.sidebar, s.palette.surface);
            assert_ne!(s.palette.control_checked, s.palette.sidebar);
            assert_ne!(s.palette.control_hover, s.palette.sidebar);
            // Header bar flush with content: no elevated content card.
            assert!(s.chrome.unwrap().content_card.is_none());
        }
    }

    #[test]
    fn adwaita_radii_pills_and_strokes() {
        let s = light();
        assert!(s.radii.button >= 999.0, "Adwaita buttons are pill-shaped");
        for r in [
            s.radii.row,
            s.radii.preview,
            s.radii.path_chip,
            s.radii.tag,
            s.radii.checkbox,
        ] {
            assert_eq!(r, 6.0, "controls use the Adwaita 6px radius");
        }
        for r in [s.radii.card, s.radii.panel, s.radii.status_card] {
            assert_eq!(r, 12.0, "cards and boxed lists use the Adwaita 12px radius");
        }
        assert_eq!(s.stroke.card, 1.0);
        assert_eq!(s.stroke.divider, 1.0);
        assert!(s.stroke.focus >= 2.0, "focus ring stays visible");
    }

    #[test]
    fn distinct_from_solid_macos_and_fluent() {
        for mode in [Mode::Light, Mode::Dark] {
            let a = skin(mode);
            let solid = Skin::for_mode(mode);
            let (mac_sidebar, fluent_window, fluent_card) = match mode {
                Mode::Light => ([0xec, 0xe8, 0xe0], [0xf3, 0xf1, 0xec], 8.0),
                Mode::Dark => ([0x1c, 0x1d, 0x20], [0x1f, 0x1f, 0x1f], 8.0),
            };
            assert_ne!(a.palette.sidebar, solid.palette.sidebar);
            assert_ne!(a.palette.sidebar, mac_sidebar);
            assert_ne!(a.palette.window, fluent_window);
            assert_ne!(a.radii.card, fluent_card);
            assert_ne!(a.radii.button, solid.radii.button);
            let c = a.chrome.unwrap();
            // Fluent draws an accent pill and an elevated content card; Adwaita does not.
            assert!(c.selected_pill.is_none());
            assert!(c.content_card.is_none());
            assert!(c.hide_selected_bar);
            assert_eq!(c.boxed_list, Some(12.0));
            assert_eq!(c.boxed_routines, Some(12.0));
            assert!(c.flat_chat_title);
            assert_eq!(c.button_radius, Some(999.0));
            assert_eq!(a.chat.own_bg, solid.chat.own_bg);
            assert_eq!(a.chat.bro_bg, solid.chat.bro_bg);
        }
    }

    #[test]
    fn touch_floor_on_narrow_and_touch() {
        assert_eq!(light().controls.touch_target, 34.0);
        assert_eq!(ios(Mode::Light).controls.touch_target, 44.0);
        let narrow = light().for_input(false, 390.0);
        assert!(narrow.narrow);
        assert!(narrow.controls.touch_target >= TOUCH_FLOOR);
        let touch = light().for_input(true, 1040.0);
        assert!(touch.controls.touch_target >= TOUCH_FLOOR);
    }

    #[test]
    fn adwaita_chrome_fields() {
        for mode in [Mode::Light, Mode::Dark] {
            assert!(Skin::for_mode(mode).chrome.is_none());
            let s = skin(mode);
            let c = s.chrome.expect("Adwaita component geometry");
            assert_eq!((c.field_radius, c.field_border), (6.0, 1.0));
            assert_eq!(c.control_radius, Some(6.0));
            assert_eq!(s.control_radius(999.0), 6.0);
            assert_eq!(s.button_radius(4.0), 999.0);
            assert_eq!((c.search_h, c.search_radius), (34.0, 999.0));
            assert_eq!(c.search_touch_h, 44.0);
            assert_eq!(c.conversation_h, 56.0);
            assert_eq!(
                c.primary_colors,
                Some(robroz_ui::theme::PrimaryColors {
                    fill: [0xb8, 0x4d, 0x1b],
                    hover: [0x9f, 0x42, 0x17],
                    pressed: [0x8f, 0x3c, 0x17],
                })
            );
            assert_eq!(s.for_input(false, 390.0).chrome, Some(c));
            if mode == Mode::Dark {
                let (fg, bg) = c.pending_tag.unwrap();
                assert!(contrast_ratio(fg, bg) >= 4.5);
            }
        }
        assert_eq!(Skin::light().button_radius(4.0), 4.0);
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
            for bg in [s.palette.window, s.palette.sidebar, s.palette.surface] {
                let ratio = contrast_ratio(s.palette.text2, bg);
                assert!(
                    ratio >= 4.5,
                    "secondary text contrast too low in {mode:?}: {ratio:.2}"
                );
            }
            let primary = s.primary_colors().expect("Adwaita primary button colours");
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
        let l = light();
        for bg in [l.palette.window, l.palette.surface, l.palette.sidebar] {
            let ratio = contrast_ratio(l.palette.accent_pressed, bg);
            assert!(
                ratio >= 4.5,
                "warning contrast too low on light bg: {ratio:.2}"
            );
        }
    }
}

//! Web browser skin for `robroz-ui`.
//!
//! Keeps the robroz brand palette (warm paper canvas `#f6f4ef`, pure cotton
//! cards `#ffffff`, vermilion `#c8551f` accents, `#b84d1b` primary fill with
//! white text >= 4.5:1) while tuning surfaces, radii and spacing for a clean
//! modern web app that scales smoothly from desktop browsers (1040px+) down
//! to 390px mobile viewports.

use robroz_tokens as tokens;
use robroz_ui::theme::{
    Chrome, Controls, MaterialKind, Metrics, Mode, Motion, Palette, PrimaryColors, Radii, Shadow,
    Shadows, Skin, Stroke, Type,
};

/// Canonical identifier for this skin (`ROBROZ_SKIN=web` / `--skin web`).
pub const NAME: &str = "web";

/// Desktop browser minimum interactive hit target (logical px).
pub const TOUCH_TARGET: f32 = 36.0;

/// Mobile / narrow-viewport touch target (logical px, meets 44pt iOS / 44px WCAG).
pub const MOBILE_TOUCH_TARGET: f32 = 44.0;

/// Build the web skin for `mode`.
pub fn skin(mode: Mode) -> Skin {
    match mode {
        Mode::Light => light(),
        Mode::Dark => dark(),
    }
}

/// Web skin, light appearance.
pub fn light() -> Skin {
    build(Mode::Light)
}

/// Web skin, dark appearance.
pub fn dark() -> Skin {
    build(Mode::Dark)
}

/// Mobile-web variant: uses `44px` touch targets and narrow/phone layout flags.
pub fn mobile(mode: Mode) -> Skin {
    let mut s = skin(mode);
    s.controls.touch_target = MOBILE_TOUCH_TARGET;
    // Approval, deny and other card buttons are drawn at button_h.
    s.controls.button_h = s.controls.button_h.max(MOBILE_TOUCH_TARGET);
    s.chat.composer_send = s.chat.composer_send.max(MOBILE_TOUCH_TARGET);
    s.narrow = true;
    s.phone = true;
    s
}

fn build(mode: Mode) -> Skin {
    let base = Skin::for_mode(mode);
    let palette = web_palette(mode, base.palette);
    let mut chat = base.chat;
    chat.bro_border = palette.border;
    chat.bro_bg = palette.surface;

    Skin {
        chrome: Some(Chrome {
            field_radius: 8.0,
            field_border: 1.0,
            field_label_gap: 6.0,
            field_group_gap: 14.0,
            save_h: 36.0,
            search_h: 36.0,
            search_radius: 8.0,
            search_touch_h: 44.0,
            search_touch_radius: 10.0,
            search_gap: 8.0,
            conversation_h: 56.0,
            conversation_radius: 8.0,
            sidebar_button_h: 36.0,
            dismiss_fill: match mode {
                Mode::Light => Some([0xef, 0xec, 0xe5]),
                Mode::Dark => Some([0x28, 0x2b, 0x32]),
            },
            selected_pill: None,
            content_card: None,
            control_radius: Some(8.0),
            primary_colors: Some(PrimaryColors {
                fill: [0xb8, 0x4d, 0x1b],
                hover: [0x9f, 0x42, 0x17],
                pressed: [0x8c, 0x3a, 0x14],
            }),
            pending_tag: match mode {
                Mode::Light => Some(([0x9f, 0x42, 0x17], [0xfa, 0xec, 0xe4])),
                Mode::Dark => Some(([0xf2, 0x99, 0x6b], [0x38, 0x26, 0x1d])),
            },
            radio_off: Some([0x7a, 0x76, 0x6d]),
            button_radius: Some(8.0),
            boxed_list: None,
            hide_selected_bar: false,
            flat_chat_title: true,
            boxed_routines: None,
            ink_primary: true,
            flat_back: true,
            compact_card_head: true,
            composer_send_inside: true,
            row_name_size: Some(17.0),
        }),
        mode,
        material: MaterialKind::Solid,
        palette,
        chat,
        status: base.status,
        radii: web_radii(),
        stroke: web_stroke(),
        shadows: web_shadows(mode),
        controls: web_controls(base.controls),
        metrics: web_metrics(base.metrics),
        type_: Type {
            list_title: 17.0,
            ..base.type_
        },
        motion: Motion {
            hover_ms: 120,
            reduced_ms: 0,
            toggle_ms: 160,
            note_visible_ms: tokens::motion::NOTE_VISIBLE,
        },
        narrow: false,
        phone: false,
    }
}

fn web_palette(mode: Mode, mut p: Palette) -> Palette {
    match mode {
        Mode::Light => {
            p.window = [0xf6, 0xf4, 0xef];
            p.content = [0xf6, 0xf4, 0xef];
            p.sidebar = [0xef, 0xec, 0xe5];
            p.surface = [0xff, 0xff, 0xff];
            p.sunken = [0xeb, 0xe7, 0xde];
            p.border = [0xe2, 0xdd, 0xd3];
            p.border2 = [0xc9, 0xc2, 0xb5];
            p.divider = [0xe2, 0xdd, 0xd3];
            p.text = [0x1c, 0x1b, 0x19];
            p.text2 = [0x57, 0x53, 0x4c];
            p.text3 = [0x6e, 0x69, 0x60];
            p.control_hover = [0xe6, 0xe2, 0xd8];
            p.control_checked = [0xdf, 0xd9, 0xcc];
            p.toggle_off = [0x9e, 0x98, 0x8d];
            p.accent = [0xb8, 0x4d, 0x1b];
            p.accent_strong = [0xb8, 0x4d, 0x1b];
            p.accent_hover = [0x9f, 0x42, 0x17];
            p.accent_pressed = [0x8c, 0x3a, 0x14];
            p.on_accent = [0xff, 0xff, 0xff];
            p.focus = tokens::BRAND_ORANGE;
        }
        Mode::Dark => {
            p.window = [0x16, 0x17, 0x1a];
            p.content = [0x16, 0x17, 0x1a];
            p.sidebar = [0x1a, 0x1c, 0x20];
            p.surface = [0x22, 0x25, 0x2b];
            p.sunken = [0x1c, 0x1e, 0x23];
            p.border = [0x32, 0x36, 0x3f];
            p.border2 = [0x45, 0x4a, 0x56];
            p.divider = [0x2d, 0x31, 0x39];
            p.text = [0xf2, 0xf0, 0xec];
            p.text2 = [0xa8, 0xad, 0xb8];
            p.text3 = [0x8d, 0x93, 0x9f];
            p.control_hover = [0x2b, 0x2f, 0x37];
            p.control_checked = [0x33, 0x38, 0x42];
            p.toggle_off = [0x55, 0x5b, 0x66];
            p.accent = [0xe8, 0x7a, 0x45];
            p.accent_strong = [0xb8, 0x4d, 0x1b];
            p.accent_hover = [0x9f, 0x42, 0x17];
            p.accent_pressed = [0x8c, 0x3a, 0x14];
            p.on_accent = [0xff, 0xff, 0xff];
            p.focus = [0xe8, 0x7a, 0x45];
        }
    }
    p
}

fn web_radii() -> Radii {
    Radii {
        card: 10.0,
        panel: 12.0,
        button: 8.0,
        tag: 6.0,
        path_chip: 6.0,
        preview: 8.0,
        switch: 999.0,
        row: 8.0,
        checkbox: 5.0,
        status_card: 10.0,
    }
}

fn web_stroke() -> Stroke {
    Stroke {
        card: 1.0,
        control: 1.0,
        divider: 1.0,
        focus: 2.0,
        focus_offset: 2.0,
        selected: 1.5,
        tag: 1.0,
        checkbox: 1.5,
        status_outline: 1.0,
    }
}

fn web_shadows(mode: Mode) -> Shadows {
    match mode {
        Mode::Light => Shadows {
            card: Some(Shadow {
                color: [0x1c, 0x19, 0x15],
                alpha: 0.05,
                offset: (0.0, 1.0),
                blur: 4.0,
            }),
            flyout: Some(Shadow {
                color: [0x1c, 0x19, 0x15],
                alpha: 0.12,
                offset: (0.0, 6.0),
                blur: 18.0,
            }),
        },
        Mode::Dark => Shadows {
            card: Some(Shadow {
                color: [0x00, 0x00, 0x00],
                alpha: 0.28,
                offset: (0.0, 2.0),
                blur: 6.0,
            }),
            flyout: Some(Shadow {
                color: [0x00, 0x00, 0x00],
                alpha: 0.45,
                offset: (0.0, 8.0),
                blur: 24.0,
            }),
        },
    }
}

fn web_controls(mut c: Controls) -> Controls {
    c.touch_target = TOUCH_TARGET;
    c
}

fn web_metrics(mut m: Metrics) -> Metrics {
    m.panel_head_height = 48.0;
    m
}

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
    use robroz_ui::theme::{DANGER, TOUCH_FLOOR};

    #[test]
    fn desktop_skins_keep_web_review_flags_off() {
        let mut skins = vec![
            ("solid light", robroz_ui::Skin::light()),
            ("solid dark", robroz_ui::Skin::dark()),
        ];
        for mode in [Mode::Light, Mode::Dark] {
            skins.push(("adwaita", robroz_skin_adwaita::skin(mode)));
            skins.push(("fluent", robroz_skin_fluent::skin(mode)));
            skins.push(("macos", robroz_skin_macos::skin(mode)));
        }
        for (name, s) in skins {
            if let Some(c) = s.chrome {
                assert!(!c.ink_primary, "{name}: ink_primary");
                assert!(!c.flat_back, "{name}: flat_back");
                assert!(!c.compact_card_head, "{name}: compact_card_head");
                assert!(!c.composer_send_inside, "{name}: composer_send_inside");
                assert_eq!(c.row_name_size, None, "{name}: row_name_size");
            }
        }
        assert!(robroz_ui::Skin::light().chrome.is_none());
    }

    #[test]
    fn narrow_web_approve_deny_and_send_are_at_least_44px() {
        for mode in [Mode::Light, Mode::Dark] {
            let m = mobile(mode);
            // Approval 「批准」 and 「拒绝」 are drawn at controls.button_h.
            assert!(
                m.controls.button_h >= MOBILE_TOUCH_TARGET,
                "[{mode:?}] button_h {} < 44",
                m.controls.button_h
            );
            // Composer send button is drawn at chat.composer_send.
            assert!(
                m.chat.composer_send >= MOBILE_TOUCH_TARGET,
                "[{mode:?}] composer_send {} < 44",
                m.chat.composer_send
            );
            assert!(m.controls.touch_target >= MOBILE_TOUCH_TARGET);
        }
    }

    #[test]
    fn secondary_grey_contrast_at_least_4_5_light_and_dark() {
        for mode in [Mode::Light, Mode::Dark] {
            for s in [skin(mode), mobile(mode)] {
                let p = s.palette;
                for (label, bg) in [
                    ("window", p.window),
                    ("content", p.content),
                    ("surface", p.surface),
                    ("sidebar", p.sidebar),
                    ("sunken", p.sunken),
                ] {
                    let ratio = contrast_ratio(p.text2, bg);
                    assert!(
                        ratio >= 4.5,
                        "[{mode:?}] text2 on {label} contrast {ratio:.2}:1 < 4.5:1"
                    );
                }
            }
        }
    }

    #[test]
    fn web_review_flags_are_on_only_for_the_web_skin() {
        let c = skin(Mode::Light).chrome.expect("web skin has chrome");
        assert!(c.ink_primary && c.flat_back && c.compact_card_head && c.composer_send_inside);
        assert_eq!(c.row_name_size, Some(17.0));
    }

    #[test]
    fn canonical_name_and_touch_targets() {
        assert_eq!(NAME, "web");
        assert_eq!(light().controls.touch_target, TOUCH_TARGET);
        assert_eq!(dark().controls.touch_target, TOUCH_TARGET);
        let m = mobile(Mode::Light);
        assert!(m.controls.touch_target >= TOUCH_FLOOR);
        assert_eq!(m.controls.touch_target, MOBILE_TOUCH_TARGET);
        assert!(m.narrow && m.phone);
    }

    #[test]
    fn wcag_aa_contrast_all_pairs_light_and_dark() {
        for mode in [Mode::Light, Mode::Dark] {
            let s = skin(mode);
            let p = s.palette;
            let pairs: [(&str, robroz_ui::theme::Rgb, robroz_ui::theme::Rgb); 13] = [
                ("text on window", p.text, p.window),
                ("text on content", p.text, p.content),
                ("text on sidebar", p.text, p.sidebar),
                ("text on surface", p.text, p.surface),
                ("text on sunken", p.text, p.sunken),
                ("text2 on surface", p.text2, p.surface),
                ("text2 on window", p.text2, p.window),
                ("text2 on sidebar", p.text2, p.sidebar),
                ("on_accent on accent_strong", p.on_accent, p.accent_strong),
                ("on_accent on accent_hover", p.on_accent, p.accent_hover),
                ("on_accent on accent_pressed", p.on_accent, p.accent_pressed),
                ("accent on surface", p.accent, p.surface),
                ("own_text on own_bg", s.chat.own_text, s.chat.own_bg),
            ];
            for (label, fg, bg) in pairs {
                let ratio = contrast_ratio(fg, bg);
                assert!(
                    ratio >= 4.5,
                    "[{mode:?}] {label} contrast {ratio:.2}:1 < 4.5:1 (fg={fg:?}, bg={bg:?})"
                );
            }
            if let Some((tag_fg, tag_bg)) = s.chrome.and_then(|c| c.pending_tag) {
                let ratio = contrast_ratio(tag_fg, tag_bg);
                assert!(
                    ratio >= 4.5,
                    "[{mode:?}] pending_tag contrast {ratio:.2}:1 < 4.5:1"
                );
            }
            if mode == Mode::Light {
                let ratio = contrast_ratio(DANGER, p.surface);
                assert!(
                    ratio >= 4.5,
                    "[Light] DANGER on surface contrast {ratio:.2}:1 < 4.5:1"
                );
            }
        }
    }

    #[test]
    fn distinct_light_and_dark_and_web_radii() {
        let l = light();
        let d = dark();
        assert_ne!(l.palette.window, d.palette.window);
        assert_ne!(l.palette.surface, d.palette.surface);
        assert_eq!(l.material, MaterialKind::Solid);
        assert_eq!(l.radii.card, 10.0);
        assert_eq!(l.radii.button, 8.0);
        assert!(l.shadows.card.is_some());
        assert!(d.shadows.card.is_some());
    }
}

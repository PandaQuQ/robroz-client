//! iced views for bro avatars: the shape glyph, the stacked title
//! avatars, the picker, and the create-bro and avatar pages. Geometry and
//! colours come from [`crate::avatar`]; sizes from `robroz-tokens`
//! (`base.avatar`).

use iced::widget::image;
use iced::widget::{button, column, container, row, space, text, text_input};
use iced::{
    Alignment, Border, Element, Fill, Length, Padding, Shadow as IcedShadow, Theme as IcedTheme,
};
use robroz_tokens::base::avatar as tok;

use crate::avatar::{self, BroAvatar, COLORS, SHAPES};
use crate::i18n::Key;
use crate::theme::{Mode, Rgb, Skin};
use crate::view::{bold, color, faded, Action};

/// Widget id of the create-bro name field.
pub const NEW_BRO_NAME: &str = "robroz-new-bro-name";

/// Raster scale: glyphs are drawn at this many pixels per logical pixel
/// and filtered down, so they stay sharp on 2x screens.
const RASTER_SCALE: f32 = 2.0;

type GlyphKey = (BroAvatar, bool, u32);

/// One bro avatar as an image: the filled shape and two round eyes,
/// drawn with tiny-skia ([`avatar::rasterize`]).
///
/// Not a `canvas`: iced 0.14's wgpu backend drops most canvas meshes when
/// several sit over quads in one layer (picker cells, preview, list rows),
/// while images draw reliably on both backends. Handles are cached so a
/// glyph is rasterised and uploaded once.
fn glyph_handle(a: BroAvatar, dark: bool, size: f32) -> image::Handle {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<GlyphKey, image::Handle>>> = OnceLock::new();
    let key: GlyphKey = (a, dark, size.to_bits());
    let cache = CACHE.get_or_init(Default::default);
    if let Some(h) = cache.lock().expect("glyph cache").get(&key) {
        return h.clone();
    }
    let px = (size * RASTER_SCALE).round().max(1.0) as u32;
    let rgba = avatar::rasterize(a, dark, None, px);
    let h = image::Handle::from_rgba(px, px, rgba);
    cache.lock().expect("glyph cache").insert(key, h.clone());
    h
}

fn glyph<'a, M: 'a>(a: BroAvatar, dark: bool, size: f32) -> Element<'a, M> {
    image(glyph_handle(a, dark, size))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

fn dark(t: &Skin) -> bool {
    t.mode == Mode::Dark
}

/// A bro avatar of `size` px.
pub fn bro_avatar<'a, M: 'a>(t: &Skin, a: BroAvatar, size: f32) -> Element<'a, M> {
    glyph(a, dark(t), size)
}

/// Title-capsule avatars: 24px, each overlapping the previous by 8px,
/// the first on top, with a 2px band in `bg` so overlaps stay readable;
/// then `+N`. Drawn as one bitmap so the stacking order is the same on
/// every renderer.
pub fn avatar_stack<'a, M: 'a>(
    t: &Skin,
    avatars: &[BroAvatar],
    more: usize,
    bg: Rgb,
) -> Element<'a, M> {
    avatar_stack_at(t, avatars, more, bg, tok::TITLE_SIZE, tok::TITLE_OVERLAP)
}

/// Stacked avatars at a given `size` and overlap. Used for the 16px
/// working-row stack as well as the 24px title capsule.
pub fn avatar_stack_at<'a, M: 'a>(
    t: &Skin,
    avatars: &[BroAvatar],
    more: usize,
    bg: Rgb,
    size: f32,
    overlap: f32,
) -> Element<'a, M> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    type Key = (Vec<BroAvatar>, bool, Rgb, u32, u32);
    static CACHE: OnceLock<Mutex<HashMap<Key, image::Handle>>> = OnceLock::new();
    let width = avatar::stack_width(avatars.len(), size, overlap);
    let key: Key = (
        avatars.to_vec(),
        dark(t),
        bg,
        size.to_bits(),
        overlap.to_bits(),
    );
    let cache = CACHE.get_or_init(Default::default);
    let cached = cache.lock().expect("stack cache").get(&key).cloned();
    let handle = cached.unwrap_or_else(|| {
        let px = (size * RASTER_SCALE).round() as u32;
        let step = ((size - overlap) * RASTER_SCALE).round() as u32;
        let (w, rgba) = avatar::rasterize_stack(
            avatars,
            dark(t),
            (
                bg,
                tok::TITLE_RING * RASTER_SCALE * (size / tok::TITLE_SIZE),
            ),
            px,
            step,
        );
        let h = image::Handle::from_rgba(w, px, rgba);
        cache.lock().expect("stack cache").insert(key, h.clone());
        h
    });
    let mut r = row![image(handle)
        .width(Length::Fixed(width))
        .height(Length::Fixed(size))]
    .spacing(4)
    .align_y(Alignment::Center);
    if more > 0 {
        r = r.push(
            text(format!("+{more}"))
                .size(t.type_.foot)
                .color(color(t.palette.text2)),
        );
    }
    r.into()
}

fn round_button_style(t: Skin) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => t.palette.control_hover,
            _ => t.palette.surface,
        };
        button::Style {
            background: Some(color(bg).into()),
            text_color: color(t.palette.text),
            border: Border::default()
                .width(t.stroke.card)
                .color(color(t.palette.border))
                .rounded(t.button_radius(tok::MORE_BUTTON / 2.0)),
            shadow: IcedShadow::default(),
            snap: false,
        }
    }
}

/// Round 32px button with a 16px line icon (`•••`, `‹`).
pub fn round_button<'a>(t: &Skin, glyph: crate::icons::Glyph, on: Action) -> Element<'a, Action> {
    let s = tok::MORE_BUTTON;
    button(
        container(crate::icons::icon(
            glyph,
            t.palette.text,
            robroz_tokens::home::MORE_ICON,
            RASTER_SCALE,
        ))
        .width(Length::Fixed(s))
        .height(Length::Fixed(s))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
    )
    .padding(0)
    .width(Length::Fixed(s))
    .height(Length::Fixed(s))
    .style(round_button_style(*t))
    .on_press(on)
    .into()
}

/// The capsule behind the chat title: surface fill, fully rounded.
pub fn capsule_style(t: Skin) -> impl Fn(&IcedTheme) -> container::Style {
    move |_| {
        if t.chrome.is_some_and(|c| c.flat_chat_title) {
            return container::Style::default();
        }
        container::Style {
            background: Some(color(t.palette.surface).into()),
            border: Border::default()
                .width(t.stroke.card)
                .color(color(t.palette.border))
                .rounded(t.button_radius(tok::TITLE_HEIGHT / 2.0)),
            ..container::Style::default()
        }
    }
}

/// Inline note under the preview (save or create errors). One line.
fn preview_note<'a>(t: &Skin, note: Option<&'a str>) -> Element<'a, Action> {
    match note {
        Some(n) => container(
            text(n.to_string())
                .size(t.type_.foot)
                .color(color(crate::theme::DANGER)),
        )
        .width(Fill)
        .center_x(Fill)
        .into(),
        None => space::vertical().height(0).into(),
    }
}

/// 160px preview tile, radius 32, with a 112px avatar.
pub fn avatar_preview<'a, M: 'a>(t: &Skin, a: BroAvatar) -> Element<'a, M> {
    let sunken = t.palette.sunken;
    container(bro_avatar(t, a, tok::PREVIEW_GLYPH))
        .width(Length::Fixed(tok::PREVIEW))
        .height(Length::Fixed(tok::PREVIEW))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(color(sunken).into()),
            border: Border::default().rounded(tok::PREVIEW_RADIUS),
            ..container::Style::default()
        })
        .into()
}

fn section_label<'a>(t: &Skin, key: Key) -> Element<'a, Action> {
    text(key.as_str())
        .size(t.type_.foot)
        .color(color(t.palette.text3))
        .into()
}

fn cell_style(t: Skin, selected: bool) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => t.palette.control_hover,
            _ => t.palette.surface,
        };
        let border = if selected {
            Border::default()
                .width(tok::SELECTED_RING)
                .color(color(t.palette.text))
        } else {
            Border::default()
                .width(t.stroke.card)
                .color(color(t.palette.border))
        };
        button::Style {
            background: Some(color(bg).into()),
            text_color: color(t.palette.text),
            border: border.rounded(tok::SHAPE_CELL / 4.0),
            shadow: IcedShadow::default(),
            snap: false,
        }
    }
}

/// 12 shapes, six per row, 56px cells (the selected one has a 2px `text`
/// ring); then 10 colour circles, 32px inside a 44px hit area. Each cell
/// shows the shape in the current colour.
pub fn avatar_picker<'a>(t: &Skin, current: BroAvatar) -> Element<'a, Action> {
    let cell = tok::SHAPE_CELL;
    let cols = tok::SHAPE_COLS as usize;
    let gap = (tok::PAGE_MAX - cell * cols as f32) / (cols as f32 - 1.0);
    let mut grid = column![].spacing(gap.min(16.0));
    let mut line = row![].spacing(gap);
    for s in 0..SHAPES {
        let selected = s == current.shape;
        let b = button(
            container(bro_avatar(
                t,
                BroAvatar {
                    shape: s,
                    color: current.color,
                },
                tok::SHAPE_GLYPH,
            ))
            .width(Fill)
            .height(Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .padding(0)
        .width(Length::Fixed(cell))
        .height(Length::Fixed(cell))
        .style(cell_style(*t, selected))
        .on_press(Action::AvatarShape(s));
        line = line.push(b);
        if (usize::from(s) + 1) % cols == 0 {
            grid = grid.push(line);
            line = row![].spacing(gap);
        }
    }
    // 12 shapes and 6 columns fill complete rows; don't push an empty
    // trailing row, or its column spacing adds a phantom 16px gap.
    if usize::from(SHAPES) % cols != 0 {
        grid = grid.push(line);
    }

    let swatch = tok::SWATCH;
    let hit = tok::SWATCH_HIT;
    let ring = tok::SELECTED_RING;
    let mut swatches = row![].spacing(0);
    for c in 0..COLORS {
        let selected = c == current.color;
        let fill = avatar::color(c, dark(t));
        let dot = container(space::horizontal().width(0))
            .width(Length::Fixed(swatch))
            .height(Length::Fixed(swatch))
            .style(move |_| container::Style {
                background: Some(color(fill).into()),
                border: Border::default().rounded(swatch / 2.0),
                ..container::Style::default()
            });
        let outer = swatch + 4.0 * ring;
        let text_c = t.palette.text;
        let ringed = container(dot)
            .width(Length::Fixed(outer))
            .height(Length::Fixed(outer))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                border: if selected {
                    Border::default()
                        .width(ring)
                        .color(color(text_c))
                        .rounded(outer / 2.0)
                } else {
                    Border::default()
                },
                ..container::Style::default()
            });
        swatches = swatches.push(
            button(
                container(ringed)
                    .width(Fill)
                    .height(Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .padding(0)
            .width(Length::Fixed(hit))
            .height(Length::Fixed(hit))
            .style(|_, _| button::Style::default())
            .on_press(Action::AvatarColor(c)),
        );
    }
    column![
        section_label(t, Key::AvatarShape),
        grid,
        // Column spacing (8px) sits on both sides of this spacer, so
        // SECTION_GAP - 16 makes the group gap 24px. Label-to-content
        // stays the column's 8px.
        space::vertical().height(tok::SECTION_GAP - 16.0),
        section_label(t, Key::AvatarColor),
        swatches.wrap(),
    ]
    .spacing(8)
    .into()
}

fn name_input_style(t: Skin) -> impl Fn(&IcedTheme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let border = match status {
            text_input::Status::Focused { .. } => t.palette.focus,
            _ => t.palette.border,
        };
        let sel = t.palette.selection;
        text_input::Style {
            background: color(t.palette.surface).into(),
            border: Border::default()
                .width(t.stroke.card)
                .color(color(border))
                .rounded(tok::NAME_RADIUS),
            icon: color(t.palette.text),
            placeholder: color(t.palette.text3),
            value: color(t.palette.text),
            selection: faded(sel.rgb, sel.alpha),
        }
    }
}

fn primary_style(t: Skin, alpha: f32) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(
            faded(
                match t.primary_colors() {
                    Some(p) => match status {
                        button::Status::Hovered => p.hover,
                        button::Status::Pressed => p.pressed,
                        _ => p.fill,
                    },
                    None => t.palette.accent_strong,
                },
                alpha,
            )
            .into(),
        ),
        text_color: faded(t.palette.on_accent, alpha),
        border: Border::default().rounded(tok::NAME_RADIUS),
        shadow: IcedShadow::default(),
        snap: false,
    }
}

fn secondary_style(t: Skin) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => t.palette.control_hover,
            _ => t.palette.surface,
        };
        button::Style {
            background: Some(color(bg).into()),
            text_color: color(t.palette.text),
            border: Border::default()
                .width(t.stroke.card)
                .color(color(t.palette.border))
                .rounded(tok::NAME_RADIUS),
            shadow: IcedShadow::default(),
            snap: false,
        }
    }
}

fn page_head<'a>(t: &Skin, title: String, trailing: Element<'a, Action>) -> Element<'a, Action> {
    row![
        text(title)
            .size(t.type_.list_title)
            .font(bold())
            .color(color(t.palette.text)),
        space::horizontal(),
        trailing,
    ]
    .align_y(Alignment::Center)
    .height(Length::Fixed(tok::TITLE_HEIGHT))
    .into()
}

fn page_frame<'a>(t: &Skin, body: iced::widget::Column<'a, Action>) -> Element<'a, Action> {
    iced::widget::scrollable(
        container(container(body).max_width(tok::PAGE_MAX))
            .width(Fill)
            .center_x(Fill)
            .padding(t.metrics.stream_padding),
    )
    .height(Fill)
    .width(Fill)
    .into()
}

/// The create-bro page: preview, name, shape and colour, then 引入.
/// 引入 is at 40% opacity and inert while the name is empty.
pub fn create_bro_page<'a>(
    t: &Skin,
    name: &'a str,
    a: BroAvatar,
    note: Option<&'a str>,
    busy: bool,
) -> Element<'a, Action> {
    let can = !busy && !name.trim().is_empty();
    let mut input = text_input(Key::CreateBroNamePlaceholder.as_str(), name)
        .id(NEW_BRO_NAME)
        .size(16)
        .padding(Padding::from([0.0, 16.0]))
        .line_height(iced::widget::text::LineHeight::Absolute(iced::Pixels(
            tok::NAME_HEIGHT - 2.0 * t.stroke.card,
        )))
        .style(name_input_style(*t));
    if !busy {
        input = input.on_input(|text| Action::NewBroName { text });
        if can {
            input = input.on_submit(Action::NewBroCreate);
        }
    }
    let alpha = if can { 1.0 } else { tok::CREATE_EMPTY_OPACITY };
    let mut create = button(
        container(text(Key::CreateBroCreate.as_str()).size(t.type_.body))
            .width(Fill)
            .height(Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .padding(0)
    .width(Fill)
    .height(Length::Fixed(tok::NAME_HEIGHT))
    .style(primary_style(*t, alpha));
    if can {
        create = create.on_press(Action::NewBroCreate);
    }
    let cancel = button(text(Key::ViewRenameCancel.as_str()).size(t.type_.body))
        .padding(Padding::from([6.0, 12.0]))
        .style(secondary_style(*t))
        .on_press(Action::AvatarPageClose);
    let body = column![
        page_head(
            t,
            Key::ConversationsNewBro.as_str().to_string(),
            cancel.into()
        ),
        container(avatar_preview(t, a)).width(Fill).center_x(Fill),
        preview_note(t, note),
        input,
        avatar_picker(t, a),
        create,
    ]
    .spacing(tok::SECTION_GAP);
    page_frame(t, body)
}

/// Back button on the left, then the title, like the group profile page.
fn back_head<'a>(t: &Skin, title: String, on: Action) -> Element<'a, Action> {
    container(
        row![
            round_button(t, crate::icons::Glyph::Back, on),
            text(title)
                .size(robroz_tokens::settings::TITLE)
                .font(bold())
                .color(color(t.palette.text)),
            space::horizontal(),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding(Padding::from([8.0, t.metrics.stream_padding]))
    .into()
}

/// Wave 5 P4-3: Per-bot runtime isolation card.
/// - Owner: interactive 2-option radio group (`group_shared` / `per_bot`).

/// Owner-only toggle for `acceptDelegationsFromOthers` (`contract-v0.4.13`).
fn bro_delegation_card<'a>(
    t: &Skin,
    bot_id: &'a str,
    runtime: &'a crate::cards::v048::BroRuntimeState,
) -> Element<'a, Action> {
    let t_copy = *t;
    let warn_col = match t.mode {
        Mode::Light => color(t.palette.accent_pressed),
        Mode::Dark => color(t.status.blocked),
    };
    let on = runtime.accept_delegations_from_others;

    let mut header = row![text(Key::BroDelegationTitle)
        .size(14)
        .font(bold())
        .color(color(t.palette.text))]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Fill);

    if runtime.delegation_saving {
        header = header.push(space::horizontal()).push(
            text(Key::BroRuntimeSaving)
                .size(12)
                .color(color(t.palette.text3)),
        );
    } else if runtime.delegation_saved {
        header = header.push(space::horizontal()).push(
            text(Key::BroRuntimeSaved)
                .size(12)
                .color(color(t.status.done)),
        );
    }

    let badge_text = if on {
        Key::BroDelegationOn
    } else {
        Key::BroDelegationOff
    };
    let badge_fg = if on {
        color(t.palette.accent_strong)
    } else {
        color(t.palette.text2)
    };
    let border_col = if on {
        t_copy.palette.accent_strong
    } else {
        t_copy.palette.border
    };
    let fill_col = if on {
        t_copy.palette.control_checked
    } else {
        t_copy.palette.window
    };

    let row_body = row![
        container(crate::view::radio_dot(t_copy, on)).padding(Padding {
            top: 2.0,
            ..Padding::ZERO
        }),
        text(Key::BroDelegationToggleLabel)
            .size(13)
            .font(if on { bold() } else { iced::Font::DEFAULT })
            .color(color(t.palette.text))
            .width(Fill),
        text(badge_text)
            .size(12)
            .font(bold())
            .color(badge_fg)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .width(Fill);

    let mut toggle_btn = button(
        container(row_body)
            .width(Fill)
            .padding(Padding::from([9.0, 11.0])),
    )
    .padding(0)
    .width(Fill)
    .style(move |_, st| {
        let bg = match st {
            button::Status::Hovered if !on => t_copy.palette.control_hover,
            _ => fill_col,
        };
        button::Style {
            background: Some(color(bg).into()),
            text_color: color(t_copy.palette.text),
            border: Border {
                color: color(border_col),
                width: 1.0,
                radius: 8.0.into(),
            },
            shadow: IcedShadow::default(),
            snap: false,
        }
    });
    if !runtime.delegation_saving {
        toggle_btn = toggle_btn.on_press(Action::BroDelegationToggle {
            bot_id: bot_id.to_string(),
            accept: !on,
        });
    }

    let mut col = column![
        header,
        toggle_btn,
        text(Key::BroDelegationNote)
            .size(11.5)
            .color(color(t.palette.text3)),
    ]
    .spacing(10)
    .width(Fill);

    if let Some(err) = runtime.delegation_error.as_deref() {
        col = col.push(text(err.to_string()).size(12).font(bold()).color(warn_col));
    }

    container(col)
        .width(Fill)
        .padding(Padding::from([14.0, 16.0]))
        .style(move |_| container::Style {
            background: Some(color(t_copy.palette.surface).into()),
            border: Border {
                color: color(t_copy.palette.border2),
                width: 1.0,
                radius: t_copy.radii.card.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// - Non-owner: read-only display ONLY — never renders a switch control.
fn bro_runtime_card<'a>(
    t: &Skin,
    bot_id: &'a str,
    is_owner: bool,
    runtime: &'a crate::cards::v048::BroRuntimeState,
) -> Element<'a, Action> {
    let t_copy = *t;
    let warn_col = match t.mode {
        Mode::Light => color(t.palette.accent_pressed),
        Mode::Dark => color(t.status.blocked),
    };

    let mut header = row![text(Key::BroRuntimeTitle)
        .size(14)
        .font(bold())
        .color(color(t.palette.text))]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Fill);

    if is_owner {
        if runtime.saving {
            header = header.push(space::horizontal()).push(
                text(Key::BroRuntimeSaving)
                    .size(12)
                    .color(color(t.palette.text3)),
            );
        } else if runtime.saved {
            header = header.push(space::horizontal()).push(
                text(Key::BroRuntimeSaved)
                    .size(12)
                    .color(color(t.status.done)),
            );
        }
    }

    let mut col = column![header].spacing(10).width(Fill);

    if is_owner {
        for iso in crate::cards::v048::RUNTIME_ISOLATIONS {
            let selected = runtime.isolation == iso;
            let (title_key, desc_key) = crate::cards::v048::runtime_isolation_copy(iso);
            let row_body = row![
                container(crate::view::radio_dot(t_copy, selected)).padding(Padding {
                    top: 2.0,
                    ..Padding::ZERO
                }),
                column![
                    text(title_key)
                        .size(13)
                        .font(if selected {
                            bold()
                        } else {
                            iced::Font::DEFAULT
                        })
                        .color(color(t.palette.text)),
                    text(desc_key).size(11.5).color(color(t.palette.text3)),
                ]
                .spacing(2)
                .width(Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Start)
            .width(Fill);

            let border_col = if selected {
                t_copy.palette.accent_strong
            } else {
                t_copy.palette.border
            };
            let fill_col = if selected {
                t_copy.palette.control_checked
            } else {
                t_copy.palette.window
            };

            let mut opt_btn = button(
                container(row_body)
                    .width(Fill)
                    .padding(Padding::from([9.0, 11.0])),
            )
            .padding(0)
            .width(Fill)
            .style(move |_, st| {
                let bg = match st {
                    button::Status::Hovered if !selected => t_copy.palette.control_hover,
                    _ => fill_col,
                };
                button::Style {
                    background: Some(color(bg).into()),
                    text_color: color(t_copy.palette.text),
                    border: Border {
                        color: color(border_col),
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    shadow: IcedShadow::default(),
                    snap: false,
                }
            });
            if !runtime.saving && !selected {
                opt_btn = opt_btn.on_press(Action::BroRuntimeSelect {
                    bot_id: bot_id.to_string(),
                    isolation: iso,
                });
            }
            col = col.push(opt_btn);
        }
    } else {
        // Non-owner: read-only display only; do NOT render the switch control.
        let (title_key, desc_key) = crate::cards::v048::runtime_isolation_copy(runtime.isolation);
        col = col.push(
            container(
                column![
                    text(title_key)
                        .size(13)
                        .font(bold())
                        .color(color(t.palette.text)),
                    text(desc_key).size(12).color(color(t.palette.text2)),
                ]
                .spacing(4)
                .width(Fill),
            )
            .width(Fill)
            .padding(Padding::from([10.0, 12.0]))
            .style(move |_| container::Style {
                background: Some(color(t_copy.palette.sunken).into()),
                border: Border {
                    color: color(t_copy.palette.border),
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..container::Style::default()
            }),
        );
        col = col.push(
            text(Key::BroRuntimeReadOnlyHint)
                .size(11.5)
                .color(color(t.palette.text3)),
        );
    }

    col = col.push(
        text(Key::BroRuntimeScopeNote)
            .size(11.5)
            .color(color(t.palette.text3)),
    );

    if let Some(err) = runtime.error.as_deref() {
        col = col.push(text(err.to_string()).size(12).font(bold()).color(warn_col));
    }

    container(col)
        .width(Fill)
        .padding(Padding::from([14.0, 16.0]))
        .style(move |_| container::Style {
            background: Some(color(t_copy.palette.surface).into()),
            border: Border {
                color: color(t_copy.palette.border2),
                width: 1.0,
                radius: 10.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// A bro's avatar page (owner only): preview, name, picker; each pick
/// saves at once. 「用默认头像」 only while an avatar is stored.
pub fn avatar_page<'a>(
    t: &Skin,
    name: &'a str,
    a: BroAvatar,
    stored: bool,
    note: Option<&'a str>,
) -> Element<'a, Action> {
    let mut body = column![
        container(avatar_preview(t, a)).width(Fill).center_x(Fill),
        preview_note(t, note),
        container(
            text(name.to_string())
                .size(16)
                .font(bold())
                .color(color(t.palette.text))
        )
        .width(Fill)
        .center_x(Fill),
        avatar_picker(t, a),
    ]
    .spacing(tok::SECTION_GAP);
    if stored {
        body = body.push(
            button(
                container(text(Key::AvatarUseDefault.as_str()).size(t.type_.body))
                    .width(Fill)
                    .height(Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .padding(0)
            .width(Fill)
            .height(Length::Fixed(tok::NAME_HEIGHT))
            .style(secondary_style(*t))
            .on_press(Action::AvatarReset),
        );
    }
    iced::widget::scrollable(
        column![
            back_head(
                t,
                Key::AvatarTitle.as_str().to_string(),
                Action::AvatarPageClose
            ),
            container(container(body).max_width(tok::PAGE_MAX))
                .width(Fill)
                .center_x(Fill)
                .padding(Padding {
                    top: 12.0,
                    right: t.metrics.stream_padding,
                    bottom: t.metrics.stream_padding,
                    left: t.metrics.stream_padding,
                }),
        ]
        .width(Fill),
    )
    .height(Fill)
    .width(Fill)
    .into()
}

/// A bro's detail page (`contract-v0.4.11`): avatar, paused state, pin/hide,
/// description (owner editable, ≤500 chars), groups, routine count, runtime
/// settings (visible to anyone who can see the bro), and owner-only
/// pause/resume/copy/delete controls.
#[allow(clippy::too_many_arguments)]
pub fn bro_profile_page<'a>(
    t: &Skin,
    bot_id: &'a str,
    name: &'a str,
    a: BroAvatar,
    is_owner: bool,
    runtime: Option<&'a crate::cards::v048::BroRuntimeState>,
    detail: Option<&'a crate::cards::v0411::BroDetailState>,
    is_paused: bool,
    pinned: bool,
    hidden: bool,
    scale: f32,
) -> Element<'a, Action> {
    use robroz_tokens::home as h;
    let t_copy = *t;
    let warn = crate::view::admin_warning_color(&t_copy);
    let det = detail.and_then(|d| d.detail.as_ref());
    let paused = det.map_or(is_paused, |d| d.paused);
    let is_pinned = pinned;
    let is_hidden = hidden;
    let busy = detail.and_then(|d| d.busy);

    let mut name_row = row![text(name.to_string())
        .size(h::PROFILE_NAME)
        .font(bold())
        .color(color(t_copy.palette.text))]
    .spacing(8)
    .align_y(Alignment::Center);
    if paused {
        name_row = name_row.push(
            container(
                text(Key::BroPausedBadge)
                    .size(12.0)
                    .font(bold())
                    .color(warn)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .padding(Padding::from([2.0, 8.0]))
            .style(move |_| container::Style {
                border: Border {
                    color: warn,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..container::Style::default()
            }),
        );
    }

    let card_box = move |inner: Element<'a, Action>| -> Element<'a, Action> {
        container(
            container(inner)
                .width(Fill)
                .max_width(h::PROFILE_CARD_MAX)
                .padding(Padding::from([12.0, 14.0]))
                .style(move |_| container::Style {
                    background: Some(color(t_copy.palette.surface).into()),
                    border: Border {
                        color: color(t_copy.palette.border),
                        width: 1.0,
                        radius: t_copy.radii.card.into(),
                    },
                    ..container::Style::default()
                }),
        )
        .width(Fill)
        .center_x(Fill)
        .padding(Padding {
            top: 12.0,
            left: h::PROFILE_SIDE,
            right: h::PROFILE_SIDE,
            bottom: 0.0,
        })
        .into()
    };

    let mut col = column![
        back_head(
            t,
            Key::MemoriesKindProfile.as_str().to_string(),
            Action::BroProfileClose
        ),
        container(avatar_preview(t, a)).padding(Padding {
            top: 12.0,
            ..Padding::ZERO
        }),
        container(name_row).padding(Padding {
            top: h::PROFILE_NAME_GAP,
            ..Padding::ZERO
        }),
    ]
    .spacing(0)
    .align_x(Alignment::Center)
    .width(Fill);

    // Per-user pin / hide controls (visible to every signed-in viewer).
    let prefs_row = row![
        crate::view::admin_outline_btn(
            t_copy,
            crate::i18n::t(crate::cards::v0411::pin_button_label(is_pinned)).to_string(),
            color(t_copy.palette.text),
            color(t_copy.palette.border2),
            busy.is_none(),
            Action::BroTogglePin(bot_id.to_string()),
        ),
        crate::view::admin_outline_btn(
            t_copy,
            crate::i18n::t(crate::cards::v0411::hide_button_label(is_hidden)).to_string(),
            color(t_copy.palette.text),
            color(t_copy.palette.border2),
            busy.is_none(),
            Action::BroToggleHide(bot_id.to_string()),
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    col = col.push(container(prefs_row).padding(Padding {
        top: 10.0,
        ..Padding::ZERO
    }));

    // Description card (visible to everyone; editable by owner only).
    let desc_editing = detail.is_some_and(|d| d.desc_editing) && is_owner;
    let mut desc_col = column![].spacing(8).width(Fill);
    let mut desc_hdr = row![
        text(Key::BroDescTitle)
            .size(13.0)
            .font(bold())
            .color(color(t_copy.palette.text)),
        iced::widget::Space::new().width(Fill),
    ]
    .align_y(Alignment::Center)
    .width(Fill);
    if is_owner && !desc_editing {
        desc_hdr = desc_hdr.push(crate::view::admin_outline_btn(
            t_copy,
            crate::i18n::t(Key::BroDescEditBtn).to_string(),
            color(t_copy.palette.text2),
            color(t_copy.palette.border2),
            true,
            Action::BroDescEditStart,
        ));
    }
    desc_col = desc_col.push(desc_hdr);
    if desc_editing {
        let dstate = detail.expect("desc_editing implies detail");
        let count = dstate.desc_draft.chars().count();
        let over = count > robroz_contract::BRO_DESCRIPTION_MAX;
        let input = iced::widget::text_input(Key::BroDescPlaceholder.as_str(), &dstate.desc_draft)
            .on_input(Action::BroDescDraft)
            .padding(Padding::from([6.0, 10.0]))
            .size(13);
        desc_col = desc_col.push(input);
        let foot = row![
            text(format!(
                "{count} / {}",
                robroz_contract::BRO_DESCRIPTION_MAX
            ))
            .size(11.5)
            .color(if over {
                warn
            } else {
                color(t_copy.palette.text3)
            }),
            iced::widget::Space::new().width(Fill),
            crate::view::admin_outline_btn(
                t_copy,
                crate::i18n::t(Key::AdminCreateUserCancel).to_string(),
                color(t_copy.palette.text2),
                color(t_copy.palette.border2),
                !dstate.desc_saving,
                Action::BroDescCancel,
            ),
            crate::view::admin_primary_btn(
                t_copy,
                crate::i18n::t(if dstate.desc_saving {
                    Key::BroDescSaving
                } else {
                    Key::BroDescSaveBtn
                })
                .to_string(),
                !dstate.desc_saving && !over,
                Action::BroDescSave,
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Fill);
        if let Some(err) = dstate.desc_error.as_deref() {
            desc_col = desc_col.push(text(err.to_string()).size(12.0).color(warn));
        }
        let _ = &foot;
        desc_col = desc_col.push(foot);
    } else {
        let desc_text = det
            .and_then(|d| d.description.as_deref())
            .filter(|s| !s.trim().is_empty());
        desc_col = desc_col.push(
            text(desc_text.unwrap_or_else(|| crate::i18n::t(Key::BroDescEmpty)))
                .size(13.0)
                .color(color(if desc_text.is_some() {
                    t_copy.palette.text
                } else {
                    t_copy.palette.text3
                })),
        );
    }
    col = col.push(card_box(desc_col.into()));

    // Groups & routine count card (visible to everyone).
    if let Some(d) = det {
        let mut info_col = column![row![text(Key::BroGroupsTitle)
            .size(13.0)
            .font(bold())
            .color(color(t_copy.palette.text)),]
        .align_y(Alignment::Center)
        .width(Fill),]
        .spacing(8)
        .width(Fill);
        if d.groups.is_empty() {
            info_col = info_col.push(
                text(Key::BroGroupsEmpty)
                    .size(12.5)
                    .color(color(t_copy.palette.text3)),
            );
        } else {
            let mut chips = row![].spacing(6);
            for g in &d.groups {
                let lbl = if g.dm {
                    format!("{} · {}", g.name, crate::i18n::t(Key::ViewDmTag))
                } else {
                    g.name.clone()
                };
                chips = chips.push(
                    container(text(lbl).size(12.0).color(color(t_copy.palette.text2)))
                        .padding(Padding::from([3.0, 8.0]))
                        .style(move |_| container::Style {
                            background: Some(color(t_copy.palette.sunken).into()),
                            border: Border {
                                color: color(t_copy.palette.border),
                                width: 1.0,
                                radius: 6.0.into(),
                            },
                            ..container::Style::default()
                        }),
                );
            }
            info_col = info_col.push(chips.wrap());
        }
        col = col.push(card_box(info_col.into()));
        col = col.push(
            container(crate::view::bro_routines_row(t, d.routine_count, scale))
                .width(Fill)
                .center_x(Fill)
                .padding(Padding {
                    top: 12.0,
                    left: h::PROFILE_SIDE,
                    right: h::PROFILE_SIDE,
                    bottom: 0.0,
                }),
        );
    }

    if is_owner {
        col = col.push(
            container(crate::view::bro_avatar_row(t, scale))
                .width(Fill)
                .center_x(Fill)
                .padding(Padding {
                    top: 12.0,
                    left: h::PROFILE_SIDE,
                    right: h::PROFILE_SIDE,
                    bottom: 0.0,
                }),
        );
    }
    if let Some(rt) = runtime {
        col = col.push(
            container(
                container(bro_runtime_card(t, bot_id, is_owner, rt))
                    .width(Fill)
                    .max_width(h::PROFILE_CARD_MAX),
            )
            .width(Fill)
            .center_x(Fill)
            .padding(Padding {
                top: 12.0,
                left: h::PROFILE_SIDE,
                right: h::PROFILE_SIDE,
                bottom: if is_owner { 0.0 } else { h::PROFILE_SIDE },
            }),
        );
        if is_owner {
            col = col.push(
                container(
                    container(bro_delegation_card(t, bot_id, rt))
                        .width(Fill)
                        .max_width(h::PROFILE_CARD_MAX),
                )
                .width(Fill)
                .center_x(Fill)
                .padding(Padding {
                    top: 12.0,
                    left: h::PROFILE_SIDE,
                    right: h::PROFILE_SIDE,
                    bottom: 0.0,
                }),
            );
        }
    }

    // Owner-only management controls (hidden completely for non-owners).
    if is_owner {
        let mut mgmt = column![text(Key::BroManageTitle)
            .size(13.0)
            .font(bold())
            .color(color(t_copy.palette.text))]
        .spacing(10)
        .width(Fill);
        let pause_btn = if paused {
            crate::view::admin_primary_btn(
                t_copy,
                crate::i18n::t(Key::BroResumeBtn).to_string(),
                busy.is_none(),
                Action::BroResume(bot_id.to_string()),
            )
        } else {
            crate::view::admin_outline_btn(
                t_copy,
                crate::i18n::t(Key::BroPauseBtn).to_string(),
                warn,
                warn,
                busy.is_none(),
                Action::BroPause(bot_id.to_string()),
            )
        };
        let danger = crate::view::color(crate::cards::v0411::DELETE_RED);
        let actions_row = row![
            pause_btn,
            crate::view::admin_outline_btn(
                t_copy,
                crate::i18n::t(Key::BroCopyBtn).to_string(),
                color(t_copy.palette.text),
                color(t_copy.palette.border2),
                busy.is_none(),
                Action::BroCopyAsk,
            ),
        ]
        .spacing(8)
        .wrap();
        let batch_row = row![
            crate::view::admin_outline_btn(
                t_copy,
                crate::i18n::t(Key::BroPauseAllBtn).to_string(),
                color(t_copy.palette.text2),
                color(t_copy.palette.border2),
                busy.is_none(),
                Action::BroPauseAll,
            ),
            crate::view::admin_outline_btn(
                t_copy,
                crate::i18n::t(Key::BroResumeAllBtn).to_string(),
                color(t_copy.palette.text2),
                color(t_copy.palette.border2),
                busy.is_none(),
                Action::BroResumeAll,
            ),
        ]
        .spacing(8)
        .wrap();
        mgmt = mgmt.push(actions_row).push(batch_row);
        if let Some(err) = detail.and_then(|d| d.action_error.as_deref()) {
            mgmt = mgmt.push(text(err.to_string()).size(12.0).color(warn));
        }
        let divider_color = color(t_copy.palette.border2);
        mgmt = mgmt.push(
            container(iced::widget::Space::new().width(Fill).height(1.0))
                .width(Fill)
                .height(1.0)
                .style(move |_| container::Style {
                    background: Some(divider_color.into()),
                    ..container::Style::default()
                }),
        );
        let mut delete_btn = button(
            text(Key::BroDeleteBtn)
                .size(12.5)
                .font(crate::view::semibold())
                .color(if busy.is_none() {
                    danger
                } else {
                    color(t_copy.palette.text3)
                }),
        )
        .width(Fill)
        .padding(Padding::from([5.0, 0.0]))
        .style(move |_, status| button::Style {
            background: Some(match status {
                button::Status::Hovered | button::Status::Pressed => {
                    color(t_copy.palette.control_hover).into()
                }
                _ => iced::Color::TRANSPARENT.into(),
            }),
            text_color: danger,
            ..button::Style::default()
        });
        if busy.is_none() {
            delete_btn = delete_btn.on_press(Action::BroDeleteAsk);
        }
        mgmt = mgmt.push(delete_btn);
        col = col.push(container(card_box(mgmt.into())).padding(Padding {
            bottom: h::PROFILE_SIDE,
            ..Padding::ZERO
        }));
    }

    let mut scroll = iced::widget::scrollable(col).height(Fill).width(Fill);
    if detail.is_some_and(|d| d.screenshot_bottom) {
        scroll = scroll.anchor_bottom();
    }
    let base: Element<'a, Action> = scroll.into();

    // Copy confirm modal
    if is_owner && detail.is_some_and(|d| d.copy_confirm) {
        let copying = busy == Some(crate::cards::v0411::BroActionBusy::Copy);
        let body = column![
            text(Key::BroCopyConfirmTitle)
                .size(16)
                .font(bold())
                .color(color(t_copy.palette.text)),
            text(name.to_string())
                .size(13.5)
                .font(bold())
                .color(color(t_copy.palette.text)),
            text(Key::BroCopyConfirmBody)
                .size(13)
                .color(color(t_copy.palette.text2)),
            row![
                iced::widget::Space::new().width(Fill),
                crate::view::admin_outline_btn(
                    t_copy,
                    crate::i18n::t(Key::AdminCreateUserCancel).to_string(),
                    color(t_copy.palette.text2),
                    color(t_copy.palette.border2),
                    !copying,
                    Action::BroCopyCancel,
                ),
                crate::view::admin_primary_btn(
                    t_copy,
                    crate::i18n::t(if copying {
                        Key::BroCopying
                    } else {
                        Key::BroCopyConfirmBtn
                    })
                    .to_string(),
                    !copying,
                    Action::BroCopyConfirm,
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(10)
        .width(Fill);
        let card = container(body)
            .max_width(420.0)
            .width(Fill)
            .padding(Padding::from([18.0, 20.0]))
            .style(move |_| container::Style {
                background: Some(color(t_copy.palette.surface).into()),
                border: Border {
                    color: color(t_copy.palette.border2),
                    width: 1.0,
                    radius: t_copy.radii.card.into(),
                },
                ..container::Style::default()
            });
        let overlay = container(card)
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .center_y(Fill)
            .padding(20.0)
            .style(move |_| container::Style {
                background: Some(
                    iced::Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.42,
                    }
                    .into(),
                ),
                ..container::Style::default()
            });
        return iced::widget::stack![base, overlay].into();
    }

    // Delete confirm modal
    if is_owner && detail.is_some_and(|d| d.delete_confirm) {
        let deleting = busy == Some(crate::cards::v0411::BroActionBusy::Delete);
        let mut body = column![
            text(Key::BroDeleteConfirmTitle)
                .size(16)
                .font(bold())
                .color(color(t_copy.palette.text)),
            text(name.to_string())
                .size(13.5)
                .font(bold())
                .color(color(t_copy.palette.text)),
            text(Key::BroDeleteConfirmBody)
                .size(13)
                .color(color(t_copy.palette.text2)),
        ]
        .spacing(10)
        .width(Fill);
        if let Some(err) = detail.and_then(|d| d.delete_error.as_deref()) {
            body = body.push(text(err.to_string()).size(12.5).color(warn));
        }
        let mut confirm_btn = button(
            text(crate::i18n::t(if deleting {
                Key::BroDeleting
            } else {
                Key::BroDeleteConfirmBtn
            }))
            .size(13)
            .font(bold())
            .color(iced::Color::WHITE)
            .wrapping(iced::widget::text::Wrapping::None),
        )
        .padding(Padding::from([6.0, 14.0]))
        .style(move |_, status| {
            let bg = delete_confirm_background(status);
            button::Style {
                background: Some(bg.into()),
                border: Border {
                    color: bg,
                    width: 1.0,
                    radius: t_copy.control_radius(8.0).into(),
                },
                text_color: iced::Color::WHITE,
                ..button::Style::default()
            }
        });
        if !deleting {
            confirm_btn = confirm_btn.on_press(Action::BroDeleteConfirm);
        }
        body = body.push(
            row![
                iced::widget::Space::new().width(Fill),
                crate::view::admin_outline_btn(
                    t_copy,
                    crate::i18n::t(Key::AdminCreateUserCancel).to_string(),
                    color(t_copy.palette.text2),
                    color(t_copy.palette.border2),
                    !deleting,
                    Action::BroDeleteCancel,
                ),
                confirm_btn,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
        let card = container(body)
            .max_width(420.0)
            .width(Fill)
            .padding(Padding::from([18.0, 20.0]))
            .style(move |_| container::Style {
                background: Some(color(t_copy.palette.surface).into()),
                border: Border {
                    color: color(t_copy.palette.border2),
                    width: 1.0,
                    radius: t_copy.radii.card.into(),
                },
                ..container::Style::default()
            });
        let overlay = container(card)
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .center_y(Fill)
            .padding(20.0)
            .style(move |_| container::Style {
                background: Some(
                    iced::Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.42,
                    }
                    .into(),
                ),
                ..container::Style::default()
            });
        return iced::widget::stack![base, overlay].into();
    }

    base
}

fn delete_confirm_background(status: button::Status) -> iced::Color {
    use crate::cards::v0411::{DELETE_RED, DELETE_RED_HOVER};
    color(match status {
        button::Status::Hovered | button::Status::Pressed => DELETE_RED_HOVER,
        _ => DELETE_RED,
    })
}

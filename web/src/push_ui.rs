//! Web settings page with the 「通知」 (push) section. Web only.

use iced::widget::{button, column, container, row, scrollable, space, text};
use iced::{Alignment, Background, Border, Element, Fill, Length, Padding};
use robroz_contract::v0415::PushSubscriptionInfo;
use robroz_ui::i18n::Locale;
use robroz_ui::view::color;
use robroz_ui::Skin;

use crate::app::{App, Message};
use crate::push::{Permission, PushFailure, PushSupport};

#[derive(Debug, Clone, Default)]
pub struct PushSettings {
    pub support: Option<PushSupport>,
    pub permission: Permission,
    /// This browser currently has a push subscription.
    pub subscribed: bool,
    /// Id registered for this browser (`robroz.push.deviceId`).
    pub current_id: Option<String>,
    pub devices: Vec<PushSubscriptionInfo>,
    pub loading: bool,
    pub busy: bool,
    pub error: Option<PushFailure>,
}

pub fn settings_label(locale: Locale) -> &'static str {
    if locale == Locale::Zh {
        "设置"
    } else {
        "Settings"
    }
}

fn zh(locale: Locale) -> bool {
    locale == Locale::Zh
}

/// `2026-12-30T08:00:00Z` -> `2026-12-30 08:00`.
fn short_time(rfc3339: &str) -> String {
    let s = rfc3339.replace('T', " ");
    s.chars().take(16).collect()
}

impl App {
    pub(crate) fn view_settings(&self, t: &Skin) -> Element<'_, Message> {
        let zh = zh(self.locale);
        let back = button(text("‹").size(22).color(color(t.palette.text)))
            .padding(Padding::from([2, 12]))
            .style(crate::app::flat_btn_public(t))
            .on_press(Message::CloseSettings);
        let header = row![
            back,
            text(settings_label(self.locale))
                .size(20)
                .color(color(t.palette.text)),
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        let mut body = column![header, self.notifications_section(t, zh)]
            .spacing(18)
            .width(Fill)
            .max_width(560.0);

        if self.demo_mode {
            body = body.push(
                text(if zh {
                    "演示模式不会登记通知"
                } else {
                    "Demo mode does not register notifications"
                })
                .size(13)
                .color(color(t.palette.text2)),
            );
        }

        let page = container(scrollable(
            container(body)
                .padding(Padding::from([20, 16]))
                .center_x(Fill),
        ))
        .width(Fill)
        .height(Fill)
        .style({
            let bg = color(t.palette.window);
            move |_| container::Style {
                background: Some(Background::Color(bg)),
                ..Default::default()
            }
        });
        page.into()
    }

    fn notifications_section(&self, t: &Skin, zh: bool) -> Element<'_, Message> {
        let p = &self.push;
        let title = text(if zh { "通知" } else { "Notifications" })
            .size(13)
            .color(color(t.palette.text2));

        let mut card = column![].spacing(0).width(Fill);
        let support = p.support.unwrap_or(PushSupport::Unsupported);

        match support {
            PushSupport::IosNeedsInstall => {
                card = card.push(note_row(
                    t,
                    if zh {
                        "在 iOS 上要先添加到主屏幕：在 Safari 里点分享按钮，再选“添加到主屏幕”"
                    } else {
                        "On iOS, add to Home Screen first: in Safari, tap the Share button, then choose “Add to Home Screen”"
                    },
                ));
            }
            PushSupport::Unsupported => {
                card = card.push(note_row(
                    t,
                    if zh {
                        "此浏览器不支持推送通知"
                    } else {
                        "This browser does not support push notifications"
                    },
                ));
            }
            PushSupport::Supported => {
                let label = column![
                    text(if zh {
                        "在此设备上开启通知"
                    } else {
                        "Notifications on this device"
                    })
                    .size(15)
                    .color(color(t.palette.text)),
                    text(if p.subscribed {
                        if zh {
                            "已开启"
                        } else {
                            "On"
                        }
                    } else if zh {
                        "已关闭"
                    } else {
                        "Off"
                    })
                    .size(12)
                    .color(color(t.palette.text2)),
                ]
                .spacing(2)
                .width(Fill);
                let denied = p.permission == Permission::Denied;
                let toggle = switch(
                    t,
                    p.subscribed,
                    !denied && !p.busy && !self.demo_mode,
                    denied,
                );
                card = card.push(
                    container(row![label, toggle].spacing(12).align_y(Alignment::Center))
                        .padding(Padding::from([12, 16]))
                        .width(Fill),
                );
                if denied {
                    let denied_note = if zh {
                        "通知权限已被拒绝。请在浏览器的网站设置中允许通知后再试"
                    } else {
                        "Notification permission was denied. Allow notifications in the browser's site settings, then try again."
                    };
                    card = card.push(
                        container(text(denied_note).size(14).color(color(t.palette.text2)))
                            .padding(Padding::from([12, 16]))
                            .width(Fill),
                    );
                }
            }
        }

        if let Some(err) = p.error {
            card = card.push(
                container(text(err.text(zh)).size(13).color(danger(t)))
                    .padding(Padding {
                        top: 0.0,
                        right: 16.0,
                        bottom: 12.0,
                        left: 16.0,
                    })
                    .width(Fill),
            );
        }

        let mut col = column![title, card_box(t, card.into())]
            .spacing(8)
            .width(Fill);

        if support != PushSupport::IosNeedsInstall {
            col = col.push(space::vertical().height(Length::Fixed(8.0)));
            col = col.push(
                text(if zh {
                    "已登记的设备"
                } else {
                    "Registered devices"
                })
                .size(13)
                .color(color(t.palette.text2)),
            );
            let mut list = column![].width(Fill);
            if p.devices.is_empty() {
                list = list.push(note_row(
                    t,
                    if p.loading {
                        if zh {
                            "正在加载…"
                        } else {
                            "Loading…"
                        }
                    } else if zh {
                        "还没有登记的设备"
                    } else {
                        "No registered devices"
                    },
                ));
            }
            for (i, d) in p.devices.iter().enumerate() {
                if i > 0 {
                    list = list.push(divider(t));
                }
                let current = p.current_id.as_deref() == Some(d.id.as_str());
                let os = if current {
                    crate::push_browser::current_os()
                } else {
                    None
                };
                let mut name = row![
                    text(crate::push::device_name(&d.endpoint_host, current, os))
                        .size(15)
                        .color(color(t.palette.text))
                ]
                .spacing(8)
                .align_y(Alignment::Center);
                if current {
                    name = name.push(
                        container(
                            text(if zh { "此设备" } else { "This device" })
                                .size(11)
                                .color(color(t.palette.accent)),
                        )
                        .padding(Padding::from([2, 6]))
                        .style({
                            let b = color(t.palette.accent);
                            move |_| container::Style {
                                border: Border {
                                    color: b,
                                    width: 1.0,
                                    radius: 6.0.into(),
                                },
                                ..Default::default()
                            }
                        }),
                    );
                }
                let info = column![
                    name,
                    text(format!(
                        "{} {}",
                        if zh { "登记于" } else { "Registered" },
                        short_time(&d.created_at)
                    ))
                    .size(12)
                    .color(color(t.palette.text2)),
                ]
                .spacing(2)
                .width(Fill);
                let id = d.id.clone();
                let remove = button(
                    text(if zh { "移除" } else { "Remove" })
                        .size(13)
                        .color(danger(t)),
                )
                .padding(Padding::from([6, 10]))
                .style(crate::app::flat_btn_public(t))
                .on_press_maybe((!p.busy).then_some(Message::PushRemove(id)));
                list = list.push(
                    container(row![info, remove].spacing(8).align_y(Alignment::Center))
                        .padding(Padding::from([10, 16]))
                        .width(Fill),
                );
            }
            col = col.push(card_box(t, list.into()));
        }
        col.into()
    }
}

fn note_row<'a>(t: &Skin, s: &'a str) -> Element<'a, Message> {
    container(text(s).size(14).color(color(t.palette.text)))
        .padding(Padding::from([12, 16]))
        .width(Fill)
        .into()
}

fn card_box<'a>(t: &Skin, inner: Element<'a, Message>) -> Element<'a, Message> {
    let bg = color(t.palette.surface);
    let border = color(t.palette.border);
    let radius = t.radii.card;
    container(inner)
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: border,
                width: 1.0,
                radius: radius.into(),
            },
            ..Default::default()
        })
        .into()
}

fn divider<'a>(t: &Skin) -> Element<'a, Message> {
    let c = color(t.palette.border);
    container(space::vertical().height(Length::Fixed(1.0)))
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(c)),
            ..Default::default()
        })
        .into()
}

fn switch<'a>(t: &Skin, on: bool, enabled: bool, faded: bool) -> Element<'a, Message> {
    let (w, h, k) = (44.0_f32, 26.0_f32, 20.0_f32);
    let knob = container(space::horizontal())
        .width(Length::Fixed(k))
        .height(Length::Fixed(k))
        .style(move |_| container::Style {
            background: Some(Background::Color(iced::Color {
                a: if faded { 0.45 } else { 1.0 },
                ..iced::Color::WHITE
            })),
            border: Border::default().rounded(k / 2.0),
            ..Default::default()
        });
    let track_color = if on {
        color(t.palette.accent)
    } else {
        color(t.palette.text3)
    };
    let track_color = if faded {
        iced::Color {
            a: 0.35,
            ..track_color
        }
    } else {
        track_color
    };
    let track = container(knob)
        .width(Length::Fixed(w))
        .height(Length::Fixed(h))
        .padding(Padding::from([3, 3]))
        .align_x(if on { Alignment::End } else { Alignment::Start })
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(track_color)),
            border: Border::default().rounded(h / 2.0),
            ..Default::default()
        });
    button(track)
        .padding(0)
        .style(|_, _| button::Style::default())
        .on_press_maybe(enabled.then_some(Message::PushToggle))
        .into()
}

/// Error and remove text with at least 4.5:1 contrast on the surface.
fn danger(t: &Skin) -> iced::Color {
    if t.palette.surface[0] < 128 {
        iced::Color::from_rgb8(0xff, 0x9b, 0x8f)
    } else {
        iced::Color::from_rgb8(0xa8, 0x32, 0x27)
    }
}

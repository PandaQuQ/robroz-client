//! Main iced application for `robroz-web`.
//!
//! Supports:
//! - Connect screen with host URL + bearer token (`rbzu_...`, stored in `sessionStorage` only)
//! - Responsive wide (1040px+) 2-column layout and narrow (390px) single-pane layout with 44px touch targets
//! - Complete send-task and approval flows against a live robroz host or offline demo mode
//! - Live SSE stream via `fetch()` + `ReadableStream` with zero threads

use std::collections::HashMap;

use iced::widget::{button, column, container, row, scrollable, space, text, text_input};
use iced::{
    Alignment, Background, Border, Color, Element, Fill, Length, Padding, Shadow, Subscription,
    Task, Theme, Vector,
};
use robroz_contract::{Event, TaskState};
use robroz_ui::cards::interact::CardUi;
use robroz_ui::cards::{ApprovalCard, ApprovalState};
use robroz_ui::storage::Store;
use robroz_ui::view::{self, color, Action};
use robroz_ui::{Mode, Skin};

use crate::fake::{self, FeedItem, TaskStatus};
use crate::protocol::{
    is_unencrypted_remote, normalize_base_url, ApiError, GroupSummary, Token, WebApi,
};
use crate::sse::StreamUpdate;
use crate::storage::{BrowserStore, KEY_HOST, KEY_THEME, KEY_TOKEN};

/// Width threshold below which the app uses single-pane mobile layout + 44px touch targets.
pub const NARROW_BREAKPOINT: f32 = 480.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Connect,
    Chat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NarrowPane {
    List,
    Conversation,
}

#[derive(Debug, Clone)]
pub enum Message {
    HostChanged(String),
    TokenChanged(String),
    ConnectPressed,
    DemoPressed,
    DisconnectPressed,
    ToggleTheme,
    SelectGroup(String),
    BackToList,
    ComposerChanged(String),
    SendTask,
    UiAction(Action),
    WindowResized(f32, f32),
    GroupsLoaded(Result<(Option<String>, Vec<GroupSummary>), ApiError>),
    EventsLoaded(String, Result<Vec<Event>, ApiError>),
    SayFinished(String, Result<(), ApiError>),
    ApprovalFinished(String, bool, Result<(), ApiError>),
    StreamEvent(StreamUpdate),
}

pub struct App {
    screen: Screen,
    narrow_pane: NarrowPane,
    demo_mode: bool,
    mode: Mode,
    width: f32,
    host_input: String,
    token_input: String,
    connecting: bool,
    conn_error: Option<String>,
    live_connected: bool,
    me_id: Option<String>,
    groups: Vec<GroupSummary>,
    active_group: Option<String>,
    feeds: HashMap<String, Vec<FeedItem>>,
    composer: String,
    sending: bool,
    status_banner: Option<String>,
    next_demo_seq: u32,
    card_ui: CardUi,
    local_store: BrowserStore,
    session_store: BrowserStore,
}

impl App {
    pub fn boot() -> (Self, Task<Message>) {
        let local_store = BrowserStore::local();
        let session_store = BrowserStore::session();

        let mut mode = match local_store.get(KEY_THEME).as_deref() {
            Some("dark") => Mode::Dark,
            _ => Mode::Light,
        };
        let saved_host = local_store
            .get(KEY_HOST)
            .unwrap_or_else(default_host_origin);
        let saved_token = session_store.get(KEY_TOKEN).unwrap_or_default();

        let width = initial_viewport_width();
        let params = url_query_params();
        if let Some(theme) = params.get("theme") {
            if theme.eq_ignore_ascii_case("dark") {
                mode = Mode::Dark;
            } else if theme.eq_ignore_ascii_case("light") {
                mode = Mode::Light;
            }
        }

        let mut app = Self {
            screen: Screen::Connect,
            narrow_pane: NarrowPane::Conversation,
            demo_mode: false,
            mode,
            width,
            host_input: saved_host,
            token_input: saved_token,
            connecting: false,
            conn_error: None,
            live_connected: false,
            me_id: None,
            groups: Vec::new(),
            active_group: None,
            feeds: HashMap::new(),
            composer: String::new(),
            sending: false,
            status_banner: None,
            next_demo_seq: 10,
            card_ui: CardUi::default(),
            local_store,
            session_store,
        };

        if let Some(demo) = params.get("demo").map(String::as_str) {
            match demo {
                "connect" => {
                    app.host_input = String::from(fake::FAKE_HOST);
                    app.token_input = String::from(fake::FAKE_TOKEN);
                    app.screen = Screen::Connect;
                }
                "send" => {
                    app.enter_demo();
                    app.composer = String::from("@Ada verify the web bundle and report status");
                }
                "sent" => {
                    app.enter_demo();
                    app.composer = String::from("@Ada verify the web bundle and report status");
                    let _ = app.update(Message::SendTask);
                }
                "approved" => {
                    app.enter_demo();
                    let _ = app.update(Message::UiAction(Action::Decide {
                        card: String::from("apr-demo-1"),
                        approve: true,
                    }));
                }
                _ => {
                    app.enter_demo();
                }
            }
        }

        if let Some(view) = params.get("view").map(String::as_str) {
            if view == "list" {
                app.narrow_pane = NarrowPane::List;
            } else if view == "chat" {
                app.narrow_pane = NarrowPane::Conversation;
            }
        }

        (app, Task::none())
    }

    fn enter_demo(&mut self) {
        self.demo_mode = true;
        self.screen = Screen::Chat;
        self.conn_error = None;
        self.connecting = false;
        self.live_connected = true;
        self.me_id = Some(String::from("u-me"));
        self.groups = fake::demo_groups();
        self.feeds.clear();
        for g in &self.groups {
            self.feeds.insert(g.id.clone(), fake::demo_feed(&g.id));
        }
        self.active_group = self.groups.first().map(|g| g.id.clone());
    }

    pub fn is_narrow(&self) -> bool {
        self.width <= NARROW_BREAKPOINT
    }

    pub fn skin(&self) -> Skin {
        if self.is_narrow() {
            robroz_skin_web::mobile(self.mode)
        } else {
            robroz_skin_web::skin(self.mode)
        }
    }

    pub fn theme(&self) -> Theme {
        match self.mode {
            Mode::Light => Theme::Light,
            Mode::Dark => Theme::Dark,
        }
    }

    fn api(&self) -> WebApi {
        WebApi::new(
            self.host_input.clone(),
            Token::new(self.token_input.clone()),
        )
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let resize = iced::window::resize_events()
            .map(|(_id, size)| Message::WindowResized(size.width, size.height));

        #[cfg(target_arch = "wasm32")]
        let sse = if self.screen == Screen::Chat && !self.demo_mode {
            if let Some(group_id) = self.active_group.clone() {
                let base_url = normalize_base_url(&self.host_input);
                let token = Token::new(self.token_input.clone());
                Subscription::run_with((base_url, token, group_id), |(base, tok, gid)| {
                    crate::sse::group_stream(base.clone(), tok.clone(), gid.clone())
                })
                .map(Message::StreamEvent)
            } else {
                Subscription::none()
            }
        } else {
            Subscription::none()
        };

        #[cfg(not(target_arch = "wasm32"))]
        let sse = Subscription::none();

        Subscription::batch([resize, sse])
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::HostChanged(v) => {
                self.host_input = v;
                self.conn_error = None;
                Task::none()
            }
            Message::TokenChanged(v) => {
                self.token_input = v;
                self.conn_error = None;
                Task::none()
            }
            Message::ToggleTheme => {
                self.mode = self.mode.toggled();
                let val = if self.mode == Mode::Dark {
                    "dark"
                } else {
                    "light"
                };
                let _ = self.local_store.set(KEY_THEME, val);
                Task::none()
            }
            Message::DemoPressed => {
                self.enter_demo();
                self.narrow_pane = NarrowPane::Conversation;
                Task::none()
            }
            Message::DisconnectPressed => {
                self.screen = Screen::Connect;
                self.demo_mode = false;
                self.live_connected = false;
                self.status_banner = None;
                let _ = self.session_store.remove(KEY_TOKEN);
                self.token_input.clear();
                Task::none()
            }
            Message::ConnectPressed => {
                self.connecting = true;
                self.conn_error = None;
                let normalized = normalize_base_url(&self.host_input);
                let _ = self.local_store.set(KEY_HOST, &normalized);
                let tok = Token::new(self.token_input.clone());
                if tok.is_empty() {
                    let _ = self.session_store.remove(KEY_TOKEN);
                } else {
                    let _ = self.session_store.set(KEY_TOKEN, tok.as_secret_str());
                }
                let api = self.api();
                Task::perform(
                    async move {
                        let me = api.get_me().await?.map(|m| m.id);
                        let groups = api.get_groups().await?;
                        Ok((me, groups))
                    },
                    Message::GroupsLoaded,
                )
            }
            Message::GroupsLoaded(Ok((me_id, groups))) => {
                self.connecting = false;
                self.demo_mode = false;
                self.screen = Screen::Chat;
                self.me_id = me_id;
                self.groups = groups;
                let first = self.groups.first().map(|g| g.id.clone());
                self.active_group = first.clone();
                if let Some(gid) = first {
                    let api = self.api();
                    let gid_clone = gid.clone();
                    Task::perform(
                        async move { api.get_events(&gid_clone).await },
                        move |res| Message::EventsLoaded(gid.clone(), res),
                    )
                } else {
                    Task::none()
                }
            }
            Message::GroupsLoaded(Err(err)) => {
                self.connecting = false;
                self.conn_error = Some(match err {
                    ApiError::Unauthorized => {
                        String::from("Token rejected (401). Check your rbzu_ token.")
                    }
                    other => format!("Connection failed: {other}"),
                });
                Task::none()
            }
            Message::SelectGroup(gid) => {
                self.active_group = Some(gid.clone());
                self.narrow_pane = NarrowPane::Conversation;
                if let Some(g) = self.groups.iter_mut().find(|g| g.id == gid) {
                    g.unread = 0;
                }
                if self.demo_mode {
                    Task::none()
                } else {
                    let api = self.api();
                    let gid_clone = gid.clone();
                    Task::perform(
                        async move { api.get_events(&gid_clone).await },
                        move |res| Message::EventsLoaded(gid.clone(), res),
                    )
                }
            }
            Message::BackToList => {
                self.narrow_pane = NarrowPane::List;
                Task::none()
            }
            Message::EventsLoaded(gid, Ok(events)) => {
                let items = events
                    .iter()
                    .filter_map(event_to_feed_item)
                    .collect::<Vec<_>>();
                self.feeds.insert(gid, items);
                Task::none()
            }
            Message::EventsLoaded(_gid, Err(err)) => {
                self.status_banner = Some(format!("Failed to load events: {err}"));
                Task::none()
            }
            Message::ComposerChanged(v) => {
                self.composer = v;
                Task::none()
            }
            Message::SendTask => {
                let text = self.composer.trim().to_owned();
                if text.is_empty() {
                    return Task::none();
                }
                let Some(gid) = self.active_group.clone() else {
                    return Task::none();
                };
                self.composer.clear();
                if self.demo_mode {
                    self.next_demo_seq += 1;
                    let seq = self.next_demo_seq;
                    let feed = self.feeds.entry(gid).or_default();
                    feed.push(FeedItem::UserMessage {
                        id: format!("m-demo-{seq}"),
                        sender: String::from("Me"),
                        text: text.clone(),
                        time: String::from("Just now"),
                    });
                    feed.push(FeedItem::TaskCard {
                        id: format!("t-demo-{seq}"),
                        bot: String::from("Ada"),
                        title: text,
                        status: TaskStatus::Running,
                        detail: String::from("Dispatched to Ada on web client."),
                        elapsed: String::from("1s"),
                    });
                    self.status_banner = Some(String::from("Task dispatched."));
                    return Task::none();
                }
                self.sending = true;
                let api = self.api();
                let gid_req = gid.clone();
                Task::perform(
                    async move {
                        let _ = api.say(&gid_req, &text).await?;
                        Ok(())
                    },
                    move |res| Message::SayFinished(gid.clone(), res),
                )
            }
            Message::SayFinished(gid, Ok(())) => {
                self.sending = false;
                self.status_banner = Some(String::from("Task sent."));
                let api = self.api();
                let gid_req = gid.clone();
                Task::perform(async move { api.get_events(&gid_req).await }, move |res| {
                    Message::EventsLoaded(gid.clone(), res)
                })
            }
            Message::SayFinished(_gid, Err(err)) => {
                self.sending = false;
                self.status_banner = Some(format!("Send failed: {err}"));
                Task::none()
            }
            Message::UiAction(Action::Decide { card, approve }) => {
                if self.demo_mode {
                    self.apply_local_approval(&card, approve);
                    self.status_banner = Some(if approve {
                        String::from("Approved.")
                    } else {
                        String::from("Denied.")
                    });
                    return Task::none();
                }
                let api = self.api();
                let card_req = card.clone();
                Task::perform(
                    async move { api.decide_approval(&card_req, approve).await },
                    move |res| Message::ApprovalFinished(card.clone(), approve, res),
                )
            }
            Message::UiAction(_) => Task::none(),
            Message::ApprovalFinished(card, approve, Ok(())) => {
                self.apply_local_approval(&card, approve);
                self.status_banner = Some(if approve {
                    String::from("Approved.")
                } else {
                    String::from("Denied.")
                });
                Task::none()
            }
            Message::ApprovalFinished(_card, _approve, Err(err)) => {
                self.status_banner = Some(format!("Approval failed: {err}"));
                Task::none()
            }
            Message::StreamEvent(StreamUpdate::Connected) => {
                self.live_connected = true;
                Task::none()
            }
            Message::StreamEvent(StreamUpdate::Disconnected) => {
                self.live_connected = false;
                Task::none()
            }
            Message::StreamEvent(StreamUpdate::Event(ev)) => {
                if let (Some(gid), Some(item)) =
                    (self.active_group.clone(), event_to_feed_item(&ev))
                {
                    let feed = self.feeds.entry(gid).or_default();
                    upsert_feed_item(feed, item);
                }
                Task::none()
            }
            Message::WindowResized(w, _h) => {
                self.width = w;
                Task::none()
            }
        }
    }

    fn apply_local_approval(&mut self, card_id: &str, approve: bool) {
        let now = chrono::Utc::now().timestamp();
        for feed in self.feeds.values_mut() {
            for item in feed.iter_mut() {
                if let FeedItem::Approval(card) = item {
                    if card.id == card_id {
                        card.state = if approve {
                            ApprovalState::Approved {
                                by: Some(String::from("Me")),
                                at: now,
                            }
                        } else {
                            ApprovalState::Denied {
                                by: Some(String::from("Me")),
                                at: now,
                            }
                        };
                    }
                }
                if let FeedItem::TaskCard { status, detail, .. } = item {
                    if *status == TaskStatus::AwaitingApproval {
                        *status = if approve {
                            TaskStatus::Running
                        } else {
                            TaskStatus::Failed
                        };
                        *detail = if approve {
                            String::from("Approved — executing deploy/preflight.sh...")
                        } else {
                            String::from("Denied by owner.")
                        };
                    }
                }
            }
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let t = self.skin();
        match self.screen {
            Screen::Connect => self.view_connect(&t),
            Screen::Chat => self.view_workspace(&t),
        }
    }

    fn view_connect(&self, t: &Skin) -> Element<'_, Message> {
        let touch_h = t.controls.touch_target.max(40.0);
        let card_w = if self.is_narrow() {
            Fill
        } else {
            Length::Fixed(420.0)
        };

        let header = row![
            column![
                text("robroz")
                    .size(24)
                    .font(view::bold())
                    .color(color(t.palette.text)),
                text("Connect to your robroz host")
                    .size(13)
                    .color(color(t.palette.text2)),
            ]
            .spacing(4),
            space::horizontal(),
            button(
                text(if self.mode == Mode::Dark {
                    "Light"
                } else {
                    "Dark"
                })
                .size(13)
            )
            .padding(Padding::from([8, 12]))
            .style(secondary_btn(t))
            .on_press(Message::ToggleTheme),
        ]
        .align_y(Alignment::Center);

        let host_field = column![
            text("Host URL")
                .size(13)
                .font(view::semibold())
                .color(color(t.palette.text)),
            text_input(
                "https://host.example (blank for same origin)",
                &self.host_input
            )
            .on_input(Message::HostChanged)
            .padding(10)
            .size(14),
        ]
        .spacing(6);

        let token_field = column![
            text("Bearer Token (rbzu_...)")
                .size(13)
                .font(view::semibold())
                .color(color(t.palette.text)),
            text_input("rbzu_...", &self.token_input)
                .secure(true)
                .on_input(Message::TokenChanged)
                .on_submit(Message::ConnectPressed)
                .padding(10)
                .size(14),
            text("Stored only in sessionStorage for this tab; never logged.")
                .size(12)
                .color(color(t.palette.text2)),
        ]
        .spacing(6);

        let mut card_col = column![header, host_field, token_field].spacing(16);

        if is_unencrypted_remote(&self.host_input) {
            card_col = card_col.push(
                text("Warning: unencrypted http:// sends bearer tokens in plaintext.")
                    .size(12)
                    .color(color(robroz_ui::theme::DANGER)),
            );
        }

        if let Some(err) = &self.conn_error {
            card_col = card_col.push(text(err).size(13).color(color(robroz_ui::theme::DANGER)));
        }

        let connect_btn = button(
            text(if self.connecting {
                "Connecting..."
            } else {
                "Connect"
            })
            .size(14)
            .font(view::semibold())
            .color(color(t.palette.on_accent))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .width(Fill)
            .height(Fill),
        )
        .height(Length::Fixed(touch_h))
        .width(Fill)
        .style(primary_btn(t))
        .on_press_maybe((!self.connecting).then_some(Message::ConnectPressed));

        let demo_btn = button(
            text("Open Demo Workspace")
                .size(14)
                .color(color(t.palette.text))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .width(Fill)
                .height(Fill),
        )
        .height(Length::Fixed(touch_h))
        .width(Fill)
        .style(secondary_btn(t))
        .on_press(Message::DemoPressed);

        card_col = card_col.push(column![connect_btn, demo_btn].spacing(10));

        let card = container(card_col)
            .width(card_w)
            .padding(24)
            .style(surface_card_style(t));

        container(card)
            .width(Fill)
            .height(Fill)
            .padding(if self.is_narrow() { 16 } else { 32 })
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(window_bg_style(t))
            .into()
    }

    fn view_workspace(&self, t: &Skin) -> Element<'_, Message> {
        if self.is_narrow() {
            match self.narrow_pane {
                NarrowPane::List => self.view_sidebar(t, Fill),
                NarrowPane::Conversation => self.view_chat_pane(t),
            }
        } else {
            row![
                self.view_sidebar(t, Length::Fixed(268.0)),
                self.view_chat_pane(t),
            ]
            .width(Fill)
            .height(Fill)
            .into()
        }
    }

    fn view_sidebar(&self, t: &Skin, width: Length) -> Element<'_, Message> {
        let touch_h = t.controls.touch_target.max(44.0);
        let head = row![
            text("Chats")
                .size(19)
                .font(view::bold())
                .color(color(t.palette.text)),
            space::horizontal(),
            button(
                text(if self.mode == Mode::Dark {
                    "Light"
                } else {
                    "Dark"
                })
                .size(12)
            )
            .padding(Padding::from([6, 10]))
            .style(secondary_btn(t))
            .on_press(Message::ToggleTheme),
            button(text("Disconnect").size(12))
                .padding(Padding::from([6, 10]))
                .style(secondary_btn(t))
                .on_press(Message::DisconnectPressed),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let mut list = column![].spacing(6);
        for g in &self.groups {
            let selected = self.active_group.as_deref() == Some(g.id.as_str());
            let mut item_row = row![
                column![
                    text(&g.name)
                        .size(14)
                        .font(if selected {
                            view::semibold()
                        } else {
                            view::regular()
                        })
                        .color(color(t.palette.text)),
                    text(if g.dm { "Direct message" } else { "Group" })
                        .size(12)
                        .color(color(t.palette.text2)),
                ]
                .spacing(2),
                space::horizontal(),
            ]
            .align_y(Alignment::Center);

            if g.unread > 0 {
                let badge = container(
                    text(g.unread.to_string())
                        .size(11)
                        .font(view::semibold())
                        .color(color(t.palette.on_accent))
                        .align_y(Alignment::Center)
                        .height(Fill),
                )
                .padding(Padding::from([2, 7]))
                .style(badge_style(t));
                item_row = item_row.push(badge);
            }

            let btn = button(item_row)
                .width(Fill)
                .height(Length::Fixed(touch_h.max(52.0)))
                .padding(Padding::from([8, 12]))
                .style(sidebar_row_btn(t, selected))
                .on_press(Message::SelectGroup(g.id.clone()));
            list = list.push(btn);
        }

        let status_line = text(if self.demo_mode {
            "Demo mode (offline)"
        } else if self.live_connected {
            "Connected (SSE live)"
        } else {
            "Connected"
        })
        .size(12)
        .color(color(t.palette.text2));

        let body = column![head, scrollable(list).height(Fill), status_line,]
            .spacing(12)
            .height(Fill);

        container(body)
            .width(width)
            .height(Fill)
            .padding(14)
            .style(sidebar_bg_style(t))
            .into()
    }

    fn view_chat_pane(&self, t: &Skin) -> Element<'_, Message> {
        let touch_h = t.controls.touch_target.max(40.0);
        let active_name = self
            .active_group
            .as_deref()
            .and_then(|id| self.groups.iter().find(|g| g.id == id))
            .map(|g| g.name.as_str())
            .unwrap_or("robroz");

        let mut header = row![].spacing(8).align_y(Alignment::Center);
        if self.is_narrow() {
            header = header.push(
                button(
                    text("< Chats")
                        .size(13)
                        .font(view::semibold())
                        .color(color(t.palette.text))
                        .align_y(Alignment::Center)
                        .height(Fill),
                )
                .height(Length::Fixed(touch_h))
                .padding(Padding::from([0, 12]))
                .style(secondary_btn(t))
                .on_press(Message::BackToList),
            );
        }
        header = header
            .push(
                text(active_name)
                    .size(17)
                    .font(view::bold())
                    .color(color(t.palette.text)),
            )
            .push(space::horizontal());

        if self.is_narrow() {
            header = header.push(
                button(
                    text(if self.mode == Mode::Dark {
                        "Light"
                    } else {
                        "Dark"
                    })
                    .size(12)
                    .align_y(Alignment::Center)
                    .height(Fill),
                )
                .height(Length::Fixed(touch_h))
                .padding(Padding::from([0, 10]))
                .style(secondary_btn(t))
                .on_press(Message::ToggleTheme),
            );
        } else {
            let pill_label = if self.demo_mode {
                "Demo"
            } else if self.live_connected {
                "Live"
            } else {
                "Online"
            };
            header = header.push(
                container(
                    text(pill_label)
                        .size(11)
                        .font(view::semibold())
                        .color(color(t.palette.accent)),
                )
                .padding(Padding::from([4, 9]))
                .style(pill_style(t)),
            );
        }

        let header_bar = container(header)
            .width(Fill)
            .padding(Padding::from([10, 16]))
            .style(header_bar_style(t));

        let card_width = if self.is_narrow() {
            (self.width - 28.0).max(280.0)
        } else {
            (self.width - 310.0).clamp(360.0, 680.0)
        };

        let mut feed_col = column![].spacing(12).width(Fill);
        if let Some(items) = self
            .active_group
            .as_deref()
            .and_then(|id| self.feeds.get(id))
        {
            for item in items {
                feed_col = feed_col.push(self.view_feed_item(t, item, card_width));
            }
        }

        if let Some(banner) = &self.status_banner {
            feed_col = feed_col.push(text(banner).size(12).color(color(t.palette.text2)));
        }

        let stream = scrollable(
            container(feed_col)
                .width(Fill)
                .padding(Padding::from([14, if self.is_narrow() { 12 } else { 20 }])),
        )
        .height(Fill);

        let composer_bar = container(
            row![
                text_input("Send a task to your bro...", &self.composer)
                    .on_input(Message::ComposerChanged)
                    .on_submit(Message::SendTask)
                    .padding(10)
                    .size(14)
                    .width(Fill),
                button(
                    text(if self.sending { "..." } else { "Send" })
                        .size(14)
                        .font(view::semibold())
                        .color(color(t.palette.on_accent))
                        .align_y(Alignment::Center)
                        .height(Fill),
                )
                .height(Length::Fixed(touch_h))
                .padding(Padding::from([0, 18]))
                .style(primary_btn(t))
                .on_press_maybe((!self.sending).then_some(Message::SendTask)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .width(Fill)
        .padding(Padding::from([10, if self.is_narrow() { 10 } else { 16 }]))
        .style(composer_bar_style(t));

        container(column![header_bar, stream, composer_bar].height(Fill))
            .width(Fill)
            .height(Fill)
            .style(window_bg_style(t))
            .into()
    }

    fn view_feed_item<'a>(
        &'a self,
        t: &Skin,
        item: &'a FeedItem,
        card_width: f32,
    ) -> Element<'a, Message> {
        match item {
            FeedItem::UserMessage {
                text: body, time, ..
            } => {
                let bubble = container(
                    column![
                        text(body).size(14).color(color(t.chat.own_text)),
                        text(time)
                            .size(11)
                            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.8)),
                    ]
                    .spacing(4),
                )
                .max_width(card_width * 0.85)
                .padding(Padding::from([10, 14]))
                .style(own_bubble_style(t));
                row![space::horizontal(), bubble].width(Fill).into()
            }
            FeedItem::BotMessage {
                bot,
                text: body,
                time,
                ..
            } => {
                let bubble = container(
                    column![
                        row![
                            text(bot)
                                .size(12)
                                .font(view::semibold())
                                .color(color(t.palette.accent)),
                            space::horizontal(),
                            text(time).size(11).color(color(t.palette.text2)),
                        ],
                        text(body).size(14).color(color(t.palette.text)),
                    ]
                    .spacing(4),
                )
                .max_width(card_width)
                .padding(Padding::from([10, 14]))
                .style(surface_card_style(t));
                row![bubble, space::horizontal()].width(Fill).into()
            }
            FeedItem::TaskCard {
                bot,
                title,
                status,
                detail,
                elapsed,
                ..
            } => {
                let (status_label, dot_rgb) = match status {
                    TaskStatus::Queued => ("Queued", t.status.waiting),
                    TaskStatus::Running => ("Running", t.palette.accent),
                    TaskStatus::AwaitingApproval => ("Waiting approval", t.status.waiting),
                    TaskStatus::Done => ("Done", t.status.done),
                    TaskStatus::Failed => ("Stopped", t.status.blocked),
                };
                let card = container(
                    column![
                        row![
                            view::rgb_dot(t, dot_rgb),
                            text(bot)
                                .size(13)
                                .font(view::semibold())
                                .color(color(t.palette.text)),
                            text(status_label).size(12).color(color(t.palette.text2)),
                            space::horizontal(),
                            text(elapsed).size(12).color(color(t.palette.text2)),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        text(title)
                            .size(14)
                            .font(view::semibold())
                            .color(color(t.palette.text)),
                        text(detail).size(13).color(color(t.palette.text2)),
                    ]
                    .spacing(6),
                )
                .width(Length::Fixed(card_width))
                .padding(14)
                .style(surface_card_style(t));
                row![card, space::horizontal()].width(Fill).into()
            }
            FeedItem::Approval(card) => {
                let el = view::approval(
                    t,
                    card,
                    &self.card_ui,
                    card_width,
                    false,
                    false,
                    self.me_id.as_deref(),
                )
                .map(Message::UiAction);
                container(el).width(Length::Fixed(card_width)).into()
            }
        }
    }
}

fn event_to_feed_item(event: &Event) -> Option<FeedItem> {
    if let Some(card) = ApprovalCard::from_event(event) {
        return Some(FeedItem::Approval(card));
    }
    match event {
        Event::Message {
            id,
            body,
            created_at,
            ..
        } => Some(FeedItem::UserMessage {
            id: id.clone(),
            sender: String::from("User"),
            text: body.clone(),
            time: short_time(created_at),
        }),
        Event::Delivery {
            id,
            bot_name,
            summary,
            created_at,
            ..
        } => Some(FeedItem::BotMessage {
            id: id.clone(),
            bot: bot_name.clone().unwrap_or_else(|| String::from("Bro")),
            text: summary.clone(),
            time: short_time(created_at),
        }),
        Event::Status {
            id,
            bot_name,
            state,
            progress,
            failure,
            ..
        } => {
            let status = match state {
                TaskState::Queued => TaskStatus::Queued,
                TaskState::Running => TaskStatus::Running,
                TaskState::Done => TaskStatus::Done,
                TaskState::Blocked => TaskStatus::Failed,
            };
            let detail = failure
                .clone()
                .or_else(|| progress.clone())
                .unwrap_or_else(|| String::from("Working on task"));
            Some(FeedItem::TaskCard {
                id: id.clone(),
                bot: bot_name.clone(),
                title: format!("{bot_name} task"),
                status,
                detail,
                elapsed: String::new(),
            })
        }
        _ => None,
    }
}

fn upsert_feed_item(feed: &mut Vec<FeedItem>, item: FeedItem) {
    let id = match &item {
        FeedItem::UserMessage { id, .. }
        | FeedItem::BotMessage { id, .. }
        | FeedItem::TaskCard { id, .. } => id.as_str(),
        FeedItem::Approval(c) => c.id.as_str(),
    };
    if let Some(existing) = feed.iter_mut().find(|existing| {
        let eid = match existing {
            FeedItem::UserMessage { id, .. }
            | FeedItem::BotMessage { id, .. }
            | FeedItem::TaskCard { id, .. } => id.as_str(),
            FeedItem::Approval(c) => c.id.as_str(),
        };
        eid == id
    }) {
        *existing = item;
    } else {
        feed.push(item);
    }
}

fn short_time(iso: &str) -> String {
    iso.split('T')
        .nth(1)
        .and_then(|t| t.get(0..5))
        .unwrap_or(iso)
        .to_owned()
}

fn default_host_origin() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.location().origin().ok())
            .unwrap_or_default()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        String::new()
    }
}

fn initial_viewport_width() -> f32 {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.inner_width().ok())
            .and_then(|v| v.as_f64())
            .map(|w| w as f32)
            .unwrap_or(1040.0)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        1040.0
    }
}

fn url_query_params() -> HashMap<String, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let mut out = HashMap::new();
        let search = web_sys::window()
            .and_then(|w| w.location().search().ok())
            .unwrap_or_default();
        if let Ok(params) = web_sys::UrlSearchParams::new_with_str(&search) {
            for key in ["demo", "theme", "lang", "view"] {
                if let Some(val) = params.get(key) {
                    out.insert(key.to_owned(), val);
                }
            }
        }
        out
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        HashMap::new()
    }
}

fn window_bg_style(t: &Skin) -> impl Fn(&Theme) -> container::Style {
    let bg = color(t.palette.window);
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        ..Default::default()
    }
}

fn sidebar_bg_style(t: &Skin) -> impl Fn(&Theme) -> container::Style {
    let bg = color(t.palette.sidebar);
    let border = color(t.palette.divider);
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

fn header_bar_style(t: &Skin) -> impl Fn(&Theme) -> container::Style {
    let bg = color(t.palette.surface);
    let border = color(t.palette.divider);
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

fn composer_bar_style(t: &Skin) -> impl Fn(&Theme) -> container::Style {
    let bg = color(t.palette.surface);
    let border = color(t.palette.divider);
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

fn surface_card_style(t: &Skin) -> impl Fn(&Theme) -> container::Style {
    let bg = color(t.palette.surface);
    let border = color(t.palette.border);
    let radius = t.radii.card;
    let shadow = t.shadows.card.map(|s| Shadow {
        color: Color::from_rgba(
            f32::from(s.color[0]) / 255.0,
            f32::from(s.color[1]) / 255.0,
            f32::from(s.color[2]) / 255.0,
            s.alpha,
        ),
        offset: Vector::new(s.offset.0, s.offset.1),
        blur_radius: s.blur,
    });
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border,
            width: 1.0,
            radius: radius.into(),
        },
        shadow: shadow.unwrap_or_default(),
        ..Default::default()
    }
}

fn own_bubble_style(t: &Skin) -> impl Fn(&Theme) -> container::Style {
    let bg = color(t.chat.own_bg);
    let radius = t.radii.card;
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: radius.into(),
        },
        ..Default::default()
    }
}

fn badge_style(t: &Skin) -> impl Fn(&Theme) -> container::Style {
    let bg = color(t.palette.accent_strong);
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

fn pill_style(t: &Skin) -> impl Fn(&Theme) -> container::Style {
    let bg = color(t.palette.sunken);
    let border = color(t.palette.border);
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border,
            width: 1.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

fn primary_btn(t: &Skin) -> impl Fn(&Theme, button::Status) -> button::Style {
    let fill = color(t.palette.accent_strong);
    let hover = color(t.palette.accent_hover);
    let pressed = color(t.palette.accent_pressed);
    let fg = color(t.palette.on_accent);
    let radius = t.radii.button;
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => hover,
            button::Status::Pressed => pressed,
            _ => fill,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: radius.into(),
            },
            ..Default::default()
        }
    }
}

fn secondary_btn(t: &Skin) -> impl Fn(&Theme, button::Status) -> button::Style {
    let fill = color(t.palette.surface);
    let hover = color(t.palette.control_hover);
    let border = color(t.palette.border);
    let fg = color(t.palette.text);
    let radius = t.radii.button;
    move |_, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => hover,
            _ => fill,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: border,
                width: 1.0,
                radius: radius.into(),
            },
            ..Default::default()
        }
    }
}

fn sidebar_row_btn(t: &Skin, selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    let base = if selected {
        color(t.palette.control_checked)
    } else {
        Color::TRANSPARENT
    };
    let hover = color(t.palette.control_hover);
    let fg = color(t.palette.text);
    let radius = t.radii.row;
    move |_, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => hover,
            _ => base,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: radius.into(),
            },
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_390px_flow_send_task_and_approve() {
        let (mut app, _) = App::boot();
        let _ = app.update(Message::WindowResized(390.0, 844.0));
        assert!(app.is_narrow());
        assert!(app.skin().controls.touch_target >= 44.0);

        // Enter demo workspace and navigate list -> chat
        let _ = app.update(Message::DemoPressed);
        assert_eq!(app.screen, Screen::Chat);
        let _ = app.update(Message::BackToList);
        assert_eq!(app.narrow_pane, NarrowPane::List);
        let _ = app.update(Message::SelectGroup(String::from("g-launch")));
        assert_eq!(app.narrow_pane, NarrowPane::Conversation);

        // Send a task
        let _ = app.update(Message::ComposerChanged(String::from("@Ada run tests")));
        let _ = app.update(Message::SendTask);
        assert!(app.composer.is_empty());
        let feed = app.feeds.get("g-launch").unwrap();
        assert!(feed
            .iter()
            .any(|i| matches!(i, FeedItem::TaskCard { title, .. } if title == "@Ada run tests")));

        // Approve the pending approval card
        let _ = app.update(Message::UiAction(Action::Decide {
            card: String::from("apr-demo-1"),
            approve: true,
        }));
        let feed = app.feeds.get("g-launch").unwrap();
        assert!(feed.iter().any(|i| matches!(
            i,
            FeedItem::Approval(c) if c.id == "apr-demo-1" && matches!(c.state, ApprovalState::Approved { .. })
        )));
    }
}

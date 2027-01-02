//! Shell glue for the `robroz-web` iced application.
//!
//! The visible pieces are the shared `robroz_ui` views, so the browser build
//! looks like the desktop client and picks up later card work:
//! - conversation list: `view::conversation_list` (desktop rows, unread dot)
//! - chat header: `view::chat_header` (narrow back chevron + unread count)
//! - composer: `view::composer` (centred ↑ send button)
//! - cards: `view::card` (choice, approval, draft, confirm)
//! - bubbles: `view::bubble_style` / `view::bubble_padding`
//!
//! This file owns only the connect screen, the responsive shell, the host
//! calls and the browser storage. Every UI string goes through
//! `robroz_ui::i18n`; the product default language is Chinese.

use std::collections::{HashMap, HashSet};

use iced::widget::{button, column, container, row, scrollable, space, stack, text, text_input};
use iced::{
    Alignment, Background, Border, Color, Element, Fill, Length, Padding, Shadow, Subscription,
    Task, Theme, Vector,
};
use robroz_contract::{Event, TaskState};
use robroz_ui::cards::interact::CardUi;
use robroz_ui::cards::{ApprovalState, Card};
use robroz_ui::conversations::{self, Conversations};
use robroz_ui::i18n::{self, Key, Locale};
use robroz_ui::storage::Store;
use robroz_ui::view::{self, color, Action};
use robroz_ui::{Mode, Skin};

use crate::fake::{self, FeedItem, TaskStatus};
use crate::ime::{self, ImeBridgeEvent};
use crate::ime_state::FieldKind;
use crate::ime_widget::ime_tracker;
use crate::protocol::{
    is_unencrypted_remote, normalize_base_url, ApiError, GroupSummary, Token, WebApi,
};
use crate::sse::StreamUpdate;
use crate::storage::{BrowserStore, KEY_HOST, KEY_LANG, KEY_THEME, KEY_TOKEN};

/// Width threshold below which the app uses single-pane mobile layout + 44px touch targets.
pub const NARROW_BREAKPOINT: f32 = 480.0;

/// Sidebar width on wide screens, matching the desktop list.
const SIDEBAR_WIDTH: f32 = 300.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Connect,
    Chat,
    /// Web settings page with the 「通知」 section.
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NarrowPane {
    List,
    Conversation,
}

/// A status line kept as a key so it follows a language switch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    Key(Key),
    WithDetail(Key, String),
    /// Host-provided text (already in the host's language).
    Raw(String),
}

impl Note {
    fn text(&self) -> String {
        match self {
            Note::Key(k) => k.as_str().to_owned(),
            Note::WithDetail(k, d) => k.fill(&[d]),
            Note::Raw(s) => s.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    HostChanged(String),
    TokenChanged(String),
    OptionBoardAnswered(String, Result<String, ApiError>),
    ComponentImageFetched(String, Result<Vec<u8>, ApiError>),
    ConnectPressed,
    DemoPressed,
    DisconnectPressed,
    ToggleTheme,
    ToggleLanguage,
    ToggleListMenu,
    CloseListMenu,
    ComposerChanged(String),
    SendTask,
    UiAction(Action),
    WindowResized(f32, f32),
    GroupsLoaded(Result<(Option<String>, Vec<GroupSummary>), ApiError>),
    BrosLoaded(Result<Vec<robroz_contract::Bro>, ApiError>),
    OptionBoardRefetched(
        String,
        Result<Vec<robroz_ui::cards::v0414::ComponentCard>, ApiError>,
    ),
    EventsLoaded(String, Result<Vec<Event>, ApiError>),
    SayFinished(String, Result<(), ApiError>),
    ApprovalFinished(String, bool, Result<(), ApiError>),
    StreamEvent(StreamUpdate),
    /// Notification click: open this group (and optional event).
    DeepLink(crate::push::DeepLink),
    OpenSettings,
    CloseSettings,
    PushToggle,
    PushRemove(String),
    PushEnvChecked(crate::push_browser::BrowserEnv, Option<String>),
    PushListLoaded(
        Result<Vec<robroz_contract::v0415::PushSubscriptionInfo>, crate::push::PushFailure>,
    ),
    PushEnableFinished(Result<crate::push_browser::Enabled, crate::push::PushFailure>),
    PushDisableFinished(Result<(), crate::push::PushFailure>),
    PushRemoveFinished(String, Result<(), crate::push::PushFailure>),
    PushResync,
    PushResyncFinished(Result<Option<crate::push_browser::Enabled>, crate::push::PushFailure>),
    PushNoop,
    ThreadLoaded(
        String,
        String,
        Result<crate::protocol::WebThreadPage, ApiError>,
    ),
    ThreadReplied(String, String, Result<(), ApiError>),
    DeepLinkEvents(String, String, Result<Vec<Event>, ApiError>),
    ThreadFocusReady(u64, String),
    ThreadHighlightExpired(u64),
    Ime(ImeBridgeEvent),
}

pub struct App {
    screen: Screen,
    narrow_pane: NarrowPane,
    pub(crate) demo_mode: bool,
    board_ui: std::collections::HashMap<String, robroz_ui::cards::v0414::BoardUi>,
    component_images: robroz_ui::cards::v0414::ImageStates,
    component_images_requested: std::collections::HashSet<String>,
    mode: Mode,
    pub(crate) locale: Locale,
    width: f32,
    /// Bottom inset (CSS px) when mobile visualViewport shrinks for the soft keyboard.
    keyboard_inset: f32,
    /// Extra gap under the composer while the soft keyboard is open.
    keyboard_gap: f32,
    /// Bridged field that currently owns the DOM overlay.
    ime_focus: Option<FieldKind>,
    /// True while the DOM overlay is composing (preedit not committed).
    ime_composing: bool,
    ime_preedit: String,
    host_input: String,
    token_input: String,
    connecting: bool,
    conn_error: Option<Note>,
    live_connected: bool,
    me_id: Option<String>,
    /// Bros from GET /api/bros, fetched once after connecting.
    bros: Vec<robroz_contract::Bro>,
    groups: Vec<GroupSummary>,
    conversations: Conversations,
    active_group: Option<String>,
    feeds: HashMap<String, Vec<FeedItem>>,
    composer: String,
    /// Sidebar search text (shared search capsule).
    query: String,
    /// Narrow list: the right-side more menu is open.
    list_menu_open: bool,
    sending: bool,
    status_banner: Option<Note>,
    next_demo_seq: u32,
    /// Deep link from the URL or a notification click, applied once groups load.
    pending_link: Option<crate::push::DeepLink>,
    /// Event to reveal after the linked group's events load.
    pending_event: Option<String>,
    /// Distinguishes timers for successive thread deep links.
    thread_focus_seq: u64,
    pub(crate) push: crate::push_ui::PushSettings,
    /// Open web thread panel.
    pub(crate) thread: Option<robroz_ui::cards::threads::ThreadDrawer>,
    /// Root message id -> (reply count, last reply time) for thread entries.
    thread_roots: HashMap<String, (u32, Option<String>)>,
    /// Reply ids already counted or loaded, so repeated stream events don't add to the count.
    seen_thread_replies: HashSet<String>,
    /// Loaded group events, used to route a deep-linked event.
    group_events: HashMap<String, Vec<Event>>,
    card_ui: CardUi,
    local_store: BrowserStore,
    session_store: BrowserStore,
}

/// Language choice: `?lang=` (screenshots, links) > stored `robroz.lang`
/// > browser `navigator.language` > Chinese.
pub fn choose_locale(url: Option<&str>, stored: Option<&str>, browser: Option<&str>) -> Locale {
    url.and_then(Locale::parse)
        .or_else(|| stored.and_then(Locale::parse))
        .or_else(|| browser.and_then(Locale::parse))
        .unwrap_or(Locale::Zh)
}

fn connect_field_style(focused: bool) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |theme, status| {
        let mut style = text_input::default(theme, status);
        if focused {
            style.border.color = Color::from_rgb8(0xb8, 0x4d, 0x1b);
            style.border.width = 1.0;
        }
        style
    }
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

        let locale = choose_locale(
            params.get("lang").map(String::as_str),
            local_store.get(KEY_LANG).as_deref(),
            browser_language().as_deref(),
        );
        i18n::set_locale(locale);

        let mut app = Self {
            screen: Screen::Connect,
            narrow_pane: NarrowPane::Conversation,
            demo_mode: false,
            board_ui: std::collections::HashMap::new(),
            component_images: std::collections::HashMap::new(),
            component_images_requested: std::collections::HashSet::new(),
            mode,
            locale,
            width,
            keyboard_inset: 0.0,
            keyboard_gap: 0.0,
            ime_focus: None,
            ime_composing: false,
            ime_preedit: String::new(),
            host_input: saved_host,
            token_input: saved_token,
            connecting: false,
            conn_error: None,
            live_connected: false,
            me_id: None,
            bros: Vec::new(),
            groups: Vec::new(),
            conversations: Conversations::default(),
            active_group: None,
            feeds: HashMap::new(),
            composer: String::new(),
            query: String::new(),
            list_menu_open: false,
            sending: false,
            status_banner: None,
            next_demo_seq: 10,
            pending_link: None,
            pending_event: None,
            thread_focus_seq: 0,
            push: crate::push_ui::PushSettings::default(),
            thread: None,
            thread_roots: HashMap::new(),
            seen_thread_replies: HashSet::new(),
            group_events: HashMap::new(),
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
                    app.composer = fake::demo_composer(locale);
                }
                "sent" => {
                    app.enter_demo();
                    app.composer = fake::demo_composer(locale);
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

        app.pending_link = current_deep_link();
        app.sync_ime_all();
        (app, Task::none())
    }

    fn enter_demo(&mut self) {
        self.demo_mode = true;
        self.screen = Screen::Chat;
        self.conn_error = None;
        self.connecting = false;
        self.live_connected = true;
        self.me_id = Some(String::from("u-me"));
        self.groups = fake::demo_groups(self.locale);
        self.feeds.clear();
        for g in &self.groups {
            self.feeds
                .insert(g.id.clone(), fake::demo_feed(&g.id, self.locale));
        }
        self.active_group = self.groups.first().map(|g| g.id.clone());
        self.sync_conversations();
    }

    /// Mirror `groups` into the shared conversation model used by
    /// `view::conversation_list`.
    fn sync_conversations(&mut self) {
        let mut list = Conversations::default();
        for g in &self.groups {
            list.upsert(&g.id, &g.name, g.dm);
            list.apply_unread(&g.id, u64::from(g.unread), None);
            if let Some(preview) = self.feeds.get(&g.id).and_then(|f| f.last()).map(preview_of) {
                list.set_preview(&g.id, preview);
            }
        }
        self.conversations = list;
    }

    fn set_locale(&mut self, locale: Locale) {
        self.locale = locale;
        i18n::set_locale(locale);
        if self.demo_mode {
            // Demo content is written in the UI language; keep read state.
            let unread: HashMap<String, u32> = self
                .groups
                .iter()
                .map(|g| (g.id.clone(), g.unread))
                .collect();
            self.groups = fake::demo_groups(locale);
            for g in &mut self.groups {
                g.unread = unread.get(&g.id).copied().unwrap_or(g.unread);
            }
            self.feeds.clear();
            for g in &self.groups {
                self.feeds
                    .insert(g.id.clone(), fake::demo_feed(&g.id, locale));
            }
            self.sync_conversations();
        }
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

    fn group_of_component(&self, id: &str) -> Option<String> {
        self.feeds.iter().find_map(|(g, feed)| {
            feed.iter()
                .any(|item| matches!(item, FeedItem::Component(c) if c.id == id))
                .then(|| g.clone())
        })
    }

    /// Marks option boards posted by a bro the signed-in user does not own,
    /// so they show read-only from the start.
    fn sync_board_owners(&mut self) {
        use robroz_ui::cards::v0414::{ownership, ComponentBody, Ownership};
        let me = self.me_id.clone();
        let cards: Vec<(String, String)> = self
            .feeds
            .values()
            .flatten()
            .filter_map(|item| match item {
                FeedItem::Component(c) if matches!(c.body, ComponentBody::OptionBoard { .. }) => {
                    Some((c.id.clone(), c.bot_id.clone()))
                }
                _ => None,
            })
            .chain(
                self.thread
                    .iter()
                    .flat_map(|d| d.components.iter())
                    .filter_map(|c| {
                        if matches!(c.body, ComponentBody::OptionBoard { .. }) {
                            Some((c.id.clone(), c.bot_id.clone()))
                        } else {
                            None
                        }
                    }),
            )
            .collect();
        for (id, bot_id) in cards {
            let owner = self
                .bros
                .iter()
                .find(|b| b.id == bot_id)
                .and_then(|b| b.owner_user_id.as_deref());
            match ownership(me.as_deref(), owner) {
                Ownership::NotOwner => self.board_ui.entry(id).or_default().not_owner = true,
                Ownership::Owner => self.board_ui.entry(id).or_default().not_owner = false,
                Ownership::Unknown => {}
            }
        }
    }

    fn api(&self) -> WebApi {
        WebApi::new(
            self.host_input.clone(),
            Token::new(self.token_input.clone()),
        )
    }

    fn sync_ime_visual(&self) {
        view::set_web_ime_visual(view::WebImeVisual {
            composer_focused: self.ime_focus == Some(FieldKind::Composer),
            search_focused: self.ime_focus == Some(FieldKind::Search),
            composing: self.ime_composing,
            preedit: self.ime_preedit.clone(),
        });
    }

    fn sync_ime_all(&self) {
        ime::sync_field_value(FieldKind::Host, &self.host_input);
        ime::sync_field_value(FieldKind::Token, &self.token_input);
        ime::sync_field_value(FieldKind::Search, &self.query);
        ime::sync_field_value(FieldKind::Composer, &self.composer);
        ime::set_caret_color(if self.mode == Mode::Dark {
            "#f2996b"
        } else {
            "#b84d1b"
        });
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

        let ime_sub = ime::subscription().map(Message::Ime);
        Subscription::batch([resize, sse, ime_sub, sw_messages()])
    }

    fn store_push_device_id(&mut self, id: &str) {
        let _ = self.local_store.set(crate::push_browser::KEY_PUSH_ID, id);
        self.push.current_id = Some(id.to_owned());
    }

    fn clear_push_device_id(&mut self) {
        let _ = self.local_store.remove(crate::push_browser::KEY_PUSH_ID);
        self.push.current_id = None;
    }

    fn load_push_list(&mut self) -> Task<Message> {
        if self.demo_mode {
            return Task::none();
        }
        self.push.loading = true;
        let api = self.api();
        Task::perform(
            async move { crate::push_browser::list_subscriptions(&api).await },
            Message::PushListLoaded,
        )
    }

    fn refresh_push(&mut self) -> Task<Message> {
        self.push.current_id = self.local_store.get(crate::push_browser::KEY_PUSH_ID);
        let env = Task::perform(
            async {
                let env = crate::push_browser::browser_env();
                let endpoint = crate::push_browser::current_endpoint().await;
                (env, endpoint)
            },
            |(env, endpoint)| Message::PushEnvChecked(env, endpoint),
        );
        Task::batch([env, self.load_push_list()])
    }

    /// When push was enabled on this device, register the current browser
    /// subscription again if it changed (or appeared after a resubscribe).
    fn resync_push(&mut self) -> Task<Message> {
        if self.demo_mode || self.screen == Screen::Connect {
            return Task::none();
        }
        let Some(_) = self.local_store.get(crate::push_browser::KEY_PUSH_ID) else {
            return Task::none();
        };
        self.push.current_id = self.local_store.get(crate::push_browser::KEY_PUSH_ID);
        let api = self.api();
        Task::perform(
            async move { crate::push_browser::register_current(&api).await },
            Message::PushResyncFinished,
        )
    }

    fn open_thread(&mut self, root: String) -> Task<Message> {
        let Some(group_id) = self.active_group.clone() else {
            return Task::none();
        };
        if self.demo_mode {
            return Task::none();
        }
        self.thread = Some(robroz_ui::cards::threads::ThreadDrawer::open(
            group_id, root,
        ));
        self.thread_focus_seq += 1;
        self.reload_thread()
    }

    fn open_linked_thread(&mut self, target: crate::thread::DeepLinkTarget) -> Task<Message> {
        let task = self.open_thread(target.root);
        if let Some(drawer) = self.thread.as_mut() {
            drawer.pending_focus = target.reply;
        }
        task
    }

    fn reload_thread(&mut self) -> Task<Message> {
        let Some(drawer) = self.thread.as_ref() else {
            return Task::none();
        };
        let gid = drawer.group_id.clone();
        let root = drawer.root_message_id.clone();
        let api = self.api();
        let g = gid.clone();
        let r = root.clone();
        Task::perform(
            async move { api.get_thread_page(&g, &r).await },
            move |res| Message::ThreadLoaded(gid.clone(), root.clone(), res),
        )
    }

    fn record_thread_roots(&mut self, events: &[Event]) {
        for event in events {
            if let Some((id, count, last)) = crate::thread::reply_count(event) {
                self.thread_roots.insert(id, (count, last));
            }
        }
    }

    fn thread_action(&mut self, action: &Action) -> Option<Task<Message>> {
        match action {
            Action::ThreadOpen { root_message_id } => {
                Some(self.open_thread(root_message_id.clone()))
            }
            Action::ThreadClose => {
                self.thread = None;
                Some(Task::none())
            }
            Action::ThreadRetry => {
                if let Some(d) = self.thread.as_mut() {
                    d.loading = true;
                    d.error = None;
                }
                Some(self.reload_thread())
            }
            Action::ThreadToggleRootExpand => {
                if let Some(d) = self.thread.as_mut() {
                    d.root_expanded = !d.root_expanded;
                }
                Some(Task::none())
            }
            Action::ThreadDraftChanged(text) => {
                if let Some(d) = self.thread.as_mut() {
                    d.draft = text.clone();
                }
                Some(Task::none())
            }
            Action::ThreadSend => {
                let Some(d) = self.thread.as_mut() else {
                    return Some(Task::none());
                };
                let Some(body) = d.take_draft() else {
                    return Some(Task::none());
                };
                let gid = d.group_id.clone();
                let root = d.root_message_id.clone();
                let api = self.api();
                let g = gid.clone();
                let r = root.clone();
                Some(Task::perform(
                    async move { api.say_in_thread(&g, &r, &body).await.map(|_| ()) },
                    move |res| Message::ThreadReplied(gid.clone(), root.clone(), res),
                ))
            }
            _ => None,
        }
    }

    fn with_thread_entry<'a>(
        &'a self,
        t: &Skin,
        id: &'a str,
        bubble: Element<'a, Message>,
        own: bool,
    ) -> Element<'a, Message> {
        if self.demo_mode || !self.thread_roots.contains_key(id) {
            return bubble;
        }
        let (count, last) = self
            .thread_roots
            .get(id)
            .map(|(c, l)| (*c, l.as_deref()))
            .unwrap_or((0, None));
        let entry = view::thread_entry(t, id, count, last, false).map(Message::UiAction);
        column![bubble, entry]
            .spacing(4)
            .align_x(if own {
                Alignment::End
            } else {
                Alignment::Start
            })
            .width(Fill)
            .into()
    }

    fn view_thread_panel<'a>(
        &'a self,
        t: &Skin,
        narrow: bool,
        width: f32,
    ) -> Option<Element<'a, Message>> {
        let drawer = self.thread.as_ref()?;
        if self.active_group.as_deref() != Some(drawer.group_id.as_str()) {
            return None;
        }
        Some(
            view::thread_drawer(
                t,
                drawer,
                narrow,
                &self.board_ui,
                &self.component_images,
                width,
            )
            .map(Message::UiAction),
        )
    }

    fn select_group(&mut self, gid: String) -> Task<Message> {
        if self.active_group.as_deref() != Some(gid.as_str()) {
            self.thread = None;
        }
        self.active_group = Some(gid.clone());
        self.narrow_pane = NarrowPane::Conversation;
        if let Some(g) = self.groups.iter_mut().find(|g| g.id == gid) {
            g.unread = 0;
        }
        self.conversations.mark_read(&gid);
        self.sync_conversations();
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

    fn send_task(&mut self) -> Task<Message> {
        let text = self.composer.trim().to_owned();
        if text.is_empty() {
            return Task::none();
        }
        let Some(gid) = self.active_group.clone() else {
            return Task::none();
        };
        self.composer.clear();
        ime::sync_field_value(FieldKind::Composer, "");
        if self.demo_mode {
            self.next_demo_seq += 1;
            let seq = self.next_demo_seq;
            let me = fake::me_name(self.locale);
            let detail = Key::WebDemoTaskDetail.fill(&[&"Ada"]);
            let now = Key::RoutineRunJustNow.as_str().to_owned();
            let feed = self.feeds.entry(gid).or_default();
            feed.push(FeedItem::UserMessage {
                id: format!("m-demo-{seq}"),
                sender: me,
                text: text.clone(),
                time: now,
            });
            feed.push(FeedItem::TaskCard {
                id: format!("t-demo-{seq}"),
                bot: String::from("Ada"),
                title: text,
                status: TaskStatus::Running,
                detail,
                elapsed: String::from("1s"),
            });
            self.status_banner = None;
            self.sync_conversations();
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

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.update_message(message);
        self.sync_board_owners();
        task
    }

    fn update_message(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::HostChanged(v) => {
                self.host_input = v;
                self.conn_error = None;
                ime::sync_field_value(FieldKind::Host, &self.host_input);
                Task::none()
            }
            Message::TokenChanged(v) => {
                self.token_input = v;
                self.conn_error = None;
                ime::sync_field_value(FieldKind::Token, &self.token_input);
                Task::none()
            }
            Message::ToggleTheme => {
                self.list_menu_open = false;
                self.mode = self.mode.toggled();
                let val = if self.mode == Mode::Dark {
                    "dark"
                } else {
                    "light"
                };
                let _ = self.local_store.set(KEY_THEME, val);
                self.sync_ime_all();
                Task::none()
            }
            Message::ToggleListMenu => {
                self.list_menu_open = !self.list_menu_open;
                Task::none()
            }
            Message::CloseListMenu => {
                self.list_menu_open = false;
                Task::none()
            }
            Message::ToggleLanguage => {
                self.list_menu_open = false;
                let next = match self.locale {
                    Locale::Zh => Locale::En,
                    Locale::En => Locale::Zh,
                };
                let _ = self.local_store.set(KEY_LANG, next.code());
                self.set_locale(next);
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
                self.sync_conversations();
                let resync = self.resync_push();
                let bros_api = self.api();
                let bros_task = Task::perform(
                    async move { bros_api.get_bros().await },
                    Message::BrosLoaded,
                );
                let linked = self
                    .pending_link
                    .take()
                    .filter(|l| self.groups.iter().any(|g| g.id == l.group_id));
                let first = match linked {
                    Some(link) => {
                        self.pending_event = link.event_id;
                        self.narrow_pane = NarrowPane::Conversation;
                        Some(link.group_id)
                    }
                    None => self.groups.first().map(|g| g.id.clone()),
                };
                self.active_group = first.clone();
                if let Some(gid) = first {
                    let api = self.api();
                    let gid_clone = gid.clone();
                    Task::batch([
                        resync,
                        bros_task,
                        Task::perform(
                            async move { api.get_events(&gid_clone).await },
                            move |res| Message::EventsLoaded(gid.clone(), res),
                        ),
                    ])
                } else {
                    Task::batch([resync, bros_task])
                }
            }
            Message::BrosLoaded(result) => {
                if let Ok(bros) = result {
                    self.bros = bros;
                    self.sync_board_owners();
                }
                Task::none()
            }
            Message::OptionBoardRefetched(card, result) => {
                if let Ok(cards) = result {
                    if let Some(fresh) = cards.into_iter().find(|c| c.id == card && c.is_answered())
                    {
                        for feed in self.feeds.values_mut() {
                            if let Some(slot) = feed.iter_mut().find(
                                |item| matches!(item, FeedItem::Component(c) if c.id == fresh.id),
                            ) {
                                *slot = FeedItem::Component(fresh.clone());
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::GroupsLoaded(Err(err)) => {
                self.connecting = false;
                self.conn_error = Some(match err {
                    ApiError::Unauthorized => Note::Key(Key::ClientTokenRejectedTitle),
                    other => Note::WithDetail(Key::WebConnectFailed, other.to_string()),
                });
                Task::none()
            }
            Message::OptionBoardAnswered(card, result) => {
                match result {
                    Ok(raw) => {
                        self.board_ui.entry(card.clone()).or_default().finish_ok();
                        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
                            let card_now = robroz_ui::cards::v0414::remember_raw(&value);
                            if let (Some(drawer), Ok(event)) = (
                                self.thread.as_mut(),
                                serde_json::from_value::<Event>(value.clone()),
                            ) {
                                drawer.apply_delivery(&event, card_now);
                            }
                            if let Ok(event) = serde_json::from_value::<Event>(value) {
                                if let Some(item) = event_to_feed_item(&event) {
                                    for feed in self.feeds.values_mut() {
                                        if feed.iter().any(|existing| {
                                            matches!(existing, FeedItem::Component(c) if c.id == card)
                                        }) {
                                            upsert_feed_item(feed, item.clone());
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Err(err) => {
                        let (status, code) = match &err {
                            ApiError::Unauthorized => (401, None),
                            ApiError::Forbidden { code } => (403, code.clone()),
                            ApiError::Http { status, code } => (*status, code.clone()),
                            _ => (0, None),
                        };
                        self.board_ui
                            .entry(card.clone())
                            .or_default()
                            .finish_err(status, code.as_deref());
                        if status == 409 {
                            let in_thread = self
                                .thread
                                .as_ref()
                                .is_some_and(|d| d.components.iter().any(|c| c.id == card));
                            if in_thread {
                                return self.reload_thread();
                            }
                            if let Some(group) = self.group_of_component(&card) {
                                let api = self.api();
                                return Task::perform(
                                    async move { api.get_cards(&group).await },
                                    move |res| Message::OptionBoardRefetched(card.clone(), res),
                                );
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::ComponentImageFetched(image_id, result) => {
                match result {
                    Ok(bytes) => {
                        self.component_images
                            .insert(image_id, robroz_ui::cards::v0414::gallery_image(bytes));
                    }
                    _ => {
                        self.component_images
                            .insert(image_id, Err(robroz_ui::cards::v0414::GalleryImageError));
                    }
                }
                Task::none()
            }
            Message::EventsLoaded(gid, Ok(events)) => {
                let items = events
                    .iter()
                    .filter_map(event_to_feed_item)
                    .collect::<Vec<_>>();
                self.record_thread_roots(&events);
                self.group_events.insert(gid.clone(), events);
                self.feeds.insert(gid.clone(), items);
                self.sync_conversations();
                let images = self.load_component_images();
                if self.active_group.as_deref() == Some(gid.as_str()) {
                    if let Some(event) = self.pending_event.take() {
                        let events = self.group_events.get(&gid).cloned().unwrap_or_default();
                        if let Some(target) = crate::thread::deep_link_target(&events, &event) {
                            return Task::batch([images, self.open_linked_thread(target)]);
                        }
                        // Thread replies are omitted from the main timeline by default.
                        if !events
                            .iter()
                            .any(|e| crate::thread::event_id(e) == Some(event.as_str()))
                        {
                            let api = self.api();
                            let g = gid.clone();
                            return Task::batch([
                                images,
                                Task::perform(
                                    async move { api.get_events_with_threads(&g).await },
                                    move |res| {
                                        Message::DeepLinkEvents(gid.clone(), event.clone(), res)
                                    },
                                ),
                            ]);
                        }
                    }
                }
                images
            }
            Message::EventsLoaded(_gid, Err(err)) => {
                self.status_banner = Some(Note::WithDetail(Key::WebLoadFailed, err.to_string()));
                Task::none()
            }
            Message::ComposerChanged(v) => {
                self.composer = v;
                ime::sync_field_value(FieldKind::Composer, &self.composer);
                Task::none()
            }
            Message::SendTask => self.send_task(),
            Message::SayFinished(gid, Ok(())) => {
                self.sending = false;
                self.status_banner = None;
                let api = self.api();
                let gid_req = gid.clone();
                Task::perform(async move { api.get_events(&gid_req).await }, move |res| {
                    Message::EventsLoaded(gid.clone(), res)
                })
            }
            Message::SayFinished(_gid, Err(err)) => {
                self.sending = false;
                self.status_banner = Some(Note::WithDetail(Key::WebSendFailed, err.to_string()));
                Task::none()
            }
            Message::DeepLink(link) => {
                if self.screen != Screen::Chat || self.demo_mode {
                    self.pending_link = Some(link);
                    return Task::none();
                }
                if !self.groups.iter().any(|g| g.id == link.group_id) {
                    return Task::none();
                }
                self.pending_event = link.event_id;
                self.select_group(link.group_id)
            }
            Message::OpenSettings => {
                self.list_menu_open = false;
                self.screen = Screen::Settings;
                self.push.error = None;
                self.refresh_push()
            }
            Message::CloseSettings => {
                self.screen = Screen::Chat;
                Task::none()
            }
            Message::PushEnvChecked(env, endpoint) => {
                self.push.support = Some(env.support);
                self.push.permission = env.permission;
                self.push.subscribed = endpoint.is_some();
                if endpoint.is_none() && self.push.current_id.is_some() && !self.push.busy {
                    // Browser subscription is gone; forget the stored id.
                    self.clear_push_device_id();
                }
                Task::none()
            }
            Message::PushListLoaded(result) => {
                self.push.loading = false;
                match result {
                    Ok(list) => {
                        if let Some(id) = self.push.current_id.clone() {
                            if !list.iter().any(|d| d.id == id) {
                                self.clear_push_device_id();
                            }
                        }
                        self.push.devices = list;
                    }
                    Err(f) => self.push.error = Some(f),
                }
                Task::none()
            }
            Message::PushToggle => {
                if self.push.busy
                    || self.demo_mode
                    || self.push.permission == crate::push::Permission::Denied
                {
                    return Task::none();
                }
                self.push.error = None;
                self.push.busy = true;
                let api = self.api();
                if self.push.subscribed {
                    let id = self.push.current_id.clone();
                    Task::perform(
                        async move { crate::push_browser::disable(&api, id.as_deref()).await },
                        Message::PushDisableFinished,
                    )
                } else {
                    Task::perform(
                        async move { crate::push_browser::enable(&api).await },
                        Message::PushEnableFinished,
                    )
                }
            }
            Message::PushEnableFinished(result) => {
                self.push.busy = false;
                match result {
                    Ok(enabled) => {
                        self.push.subscribed = true;
                        self.push.permission = crate::push::Permission::Granted;
                        self.store_push_device_id(&enabled.id);
                        self.load_push_list()
                    }
                    Err(f) => {
                        if crate::push_browser::browser_env().permission
                            == crate::push::Permission::Denied
                        {
                            self.push.permission = crate::push::Permission::Denied;
                        } else {
                            self.push.error = Some(f);
                        }
                        Task::none()
                    }
                }
            }
            Message::PushDisableFinished(result) => {
                self.push.busy = false;
                self.push.subscribed = false;
                self.clear_push_device_id();
                if let Err(f) = result {
                    if f != crate::push::PushFailure::NotFound {
                        self.push.error = Some(f);
                    }
                }
                self.load_push_list()
            }
            Message::PushRemove(id) => {
                if self.push.busy || self.demo_mode {
                    return Task::none();
                }
                self.push.error = None;
                self.push.busy = true;
                let current = self.push.current_id.as_deref() == Some(id.as_str());
                let api = self.api();
                let rid = id.clone();
                Task::perform(
                    async move {
                        if current {
                            crate::push_browser::disable(&api, Some(&rid)).await
                        } else {
                            crate::push_browser::delete_subscription(&api, &rid).await
                        }
                    },
                    move |res| Message::PushRemoveFinished(id.clone(), res),
                )
            }
            Message::PushRemoveFinished(id, result) => {
                self.push.busy = false;
                if self.push.current_id.as_deref() == Some(id.as_str()) {
                    self.push.subscribed = false;
                    self.clear_push_device_id();
                }
                match result {
                    Ok(()) | Err(crate::push::PushFailure::NotFound) => {}
                    Err(f) => self.push.error = Some(f),
                }
                self.load_push_list()
            }
            Message::PushResync => self.resync_push(),
            Message::PushResyncFinished(result) => {
                match result {
                    Ok(Some(enabled)) => {
                        let old = self.push.current_id.clone();
                        self.store_push_device_id(&enabled.id);
                        self.push.subscribed = true;
                        if let Some(old) = old.filter(|o| *o != enabled.id) {
                            let api = self.api();
                            return Task::perform(
                                async move {
                                    let _ =
                                        crate::push_browser::delete_subscription(&api, &old).await;
                                },
                                |_| Message::PushNoop,
                            );
                        }
                    }
                    Ok(None) => {
                        self.push.subscribed = false;
                        self.clear_push_device_id();
                    }
                    Err(_) => {}
                }
                Task::none()
            }
            Message::PushNoop => Task::none(),
            Message::ThreadLoaded(gid, root, result) => {
                let Some(drawer) = self.thread.as_mut() else {
                    return Task::none();
                };
                if drawer.group_id != gid || drawer.root_message_id != root {
                    return Task::none();
                }
                let mut focus = None;
                match result {
                    Ok(page) => {
                        drawer.loaded(page.page, page.components);
                        crate::thread::sync_loaded_count(
                            &mut self.thread_roots,
                            &mut self.seen_thread_replies,
                            drawer,
                        );
                        if let Some(reply) = drawer.pending_focus.take() {
                            if drawer
                                .events
                                .iter()
                                .any(|e| crate::thread::event_id(e) == Some(reply.as_str()))
                            {
                                drawer.highlighted_reply = Some(reply.clone());
                                self.thread_focus_seq += 1;
                                focus = Some((self.thread_focus_seq, reply));
                            }
                        }
                    }
                    Err(_) => drawer.failed(if self.locale == Locale::Zh {
                        "没能加载话题，请重试".to_owned()
                    } else {
                        "Couldn't load the thread. Try again.".to_owned()
                    }),
                }
                self.sync_board_owners();
                let images = self.load_component_images();
                if let Some((seq, reply)) = focus {
                    let ready = reply;
                    Task::batch([
                        images,
                        Task::perform(crate::push_browser::delay(50), move |_| {
                            Message::ThreadFocusReady(seq, ready.clone())
                        }),
                        Task::perform(
                            crate::push_browser::delay(crate::push_browser::THREAD_HIGHLIGHT_MS),
                            move |_| Message::ThreadHighlightExpired(seq),
                        ),
                    ])
                } else {
                    images
                }
            }
            Message::ThreadFocusReady(seq, reply) => {
                if seq == self.thread_focus_seq
                    && self
                        .thread
                        .as_ref()
                        .is_some_and(|d| d.highlighted_reply.as_deref() == Some(reply.as_str()))
                {
                    view::scroll_to_thread_reply(&reply)
                } else {
                    Task::none()
                }
            }
            Message::ThreadHighlightExpired(seq) => {
                if seq == self.thread_focus_seq {
                    if let Some(drawer) = self.thread.as_mut() {
                        drawer.highlighted_reply = None;
                    }
                }
                Task::none()
            }
            Message::DeepLinkEvents(gid, event, result) => {
                if self.active_group.as_deref() == Some(gid.as_str()) {
                    if let Ok(events) = result {
                        if let Some(target) = crate::thread::deep_link_target(&events, &event) {
                            return self.open_linked_thread(target);
                        }
                    }
                }
                Task::none()
            }
            Message::ThreadReplied(gid, root, result) => {
                let Some(drawer) = self.thread.as_mut() else {
                    return Task::none();
                };
                if drawer.group_id != gid || drawer.root_message_id != root {
                    return Task::none();
                }
                match result {
                    Ok(()) => {
                        drawer.sending = false;
                        self.reload_thread()
                    }
                    Err(_) => {
                        drawer.sending = false;
                        drawer.error = Some(if self.locale == Locale::Zh {
                            "回复没发出去，请重试".to_owned()
                        } else {
                            "The reply wasn't sent. Try again.".to_owned()
                        });
                        Task::none()
                    }
                }
            }
            Message::UiAction(action) => self.ui_action(action),
            Message::ApprovalFinished(card, approve, Ok(())) => {
                self.apply_local_approval(&card, approve);
                self.status_banner = None;
                Task::none()
            }
            Message::ApprovalFinished(_card, _approve, Err(err)) => {
                self.status_banner =
                    Some(Note::WithDetail(Key::WebApprovalFailed, err.to_string()));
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
                if let crate::thread::ThreadRoute::Thread(root) = crate::thread::route_event(&ev) {
                    crate::thread::count_streamed_reply(
                        &mut self.thread_roots,
                        &mut self.seen_thread_replies,
                        &root,
                        &ev,
                    );
                    if self.thread.as_ref().is_some_and(|d| {
                        d.root_message_id == root
                            && self.active_group.as_deref() == Some(d.group_id.as_str())
                    }) {
                        return self.reload_thread();
                    }
                    return Task::none();
                }
                if let (Some(gid), Some(item)) =
                    (self.active_group.clone(), event_to_feed_item(&ev))
                {
                    let feed = self.feeds.entry(gid).or_default();
                    upsert_feed_item(feed, item);
                    self.sync_conversations();
                    return self.load_component_images();
                }
                Task::none()
            }
            Message::WindowResized(w, h) => {
                self.width = w;
                let (inset, open, safe) = ime::viewport_keyboard(h);
                self.keyboard_inset = inset;
                self.keyboard_gap = if open { inset + 8.0 + safe } else { 0.0 };
                Task::none()
            }
            Message::Ime(ev) => self.handle_ime(ev),
        }
    }

    fn handle_ime(&mut self, ev: ImeBridgeEvent) -> Task<Message> {
        match ev {
            ImeBridgeEvent::Focused(field) => {
                self.ime_focus = Some(field);
                self.sync_ime_visual();
                iced::widget::operation::focus(iced::widget::Id::from(field.widget_id()))
            }
            ImeBridgeEvent::TextChanged {
                field,
                text,
                preedit,
                composing,
            } => {
                if field == FieldKind::Composer {
                    self.ime_composing = composing;
                    self.ime_preedit = preedit;
                }
                self.sync_ime_visual();
                match field {
                    FieldKind::Host => {
                        self.host_input = text;
                        self.conn_error = None;
                        Task::none()
                    }
                    FieldKind::Token => {
                        self.token_input = text;
                        self.conn_error = None;
                        Task::none()
                    }
                    FieldKind::Search => {
                        self.query = text;
                        self.sync_conversations();
                        Task::none()
                    }
                    FieldKind::Composer => {
                        self.composer = text;
                        Task::none()
                    }
                }
            }
            ImeBridgeEvent::Submit(field) => match field {
                FieldKind::Composer => self.send_task(),
                FieldKind::Token => self.update(Message::ConnectPressed),
                FieldKind::Host | FieldKind::Search => Task::none(),
            },
            ImeBridgeEvent::Blurred(_field) => {
                self.ime_focus = None;
                self.ime_composing = false;
                self.ime_preedit.clear();
                self.sync_ime_visual();
                Task::none()
            }
            ImeBridgeEvent::ViewportChanged {
                keyboard_inset,
                keyboard_open,
                safe_bottom,
            } => {
                self.keyboard_inset = keyboard_inset;
                self.keyboard_gap = if keyboard_open {
                    keyboard_inset + 8.0 + safe_bottom
                } else {
                    0.0
                };
                Task::none()
            }
        }
    }

    /// Actions emitted by the shared `robroz_ui` views.
    fn load_component_images(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        let mut wanted = Vec::new();
        for feed in self.feeds.values() {
            for item in feed {
                if let FeedItem::Component(c) = item {
                    wanted.extend(c.images());
                }
            }
        }
        if let Some(drawer) = &self.thread {
            for c in &drawer.components {
                wanted.extend(c.images());
            }
        }
        for (image_id, url) in wanted {
            if !self.component_images_requested.insert(image_id.clone()) {
                continue;
            }
            let api = self.api();
            let id = image_id.clone();
            tasks.push(Task::perform(
                async move { api.fetch_image_bytes(&url).await },
                move |res| Message::ComponentImageFetched(id.clone(), res),
            ));
        }
        Task::batch(tasks)
    }

    fn ui_action(&mut self, action: Action) -> Task<Message> {
        if let Some(task) = self.thread_action(&action) {
            return task;
        }
        match action {
            Action::OpenChat { group } => self.select_group(group),
            Action::BackToList => {
                self.list_menu_open = false;
                self.narrow_pane = NarrowPane::List;
                Task::none()
            }
            Action::ComposerEdit { text } => {
                self.composer = text;
                ime::sync_field_value(FieldKind::Composer, &self.composer);
                Task::none()
            }
            Action::HomeSearchEdit { text } => {
                self.query = text;
                ime::sync_field_value(FieldKind::Search, &self.query);
                Task::none()
            }
            Action::ComposerSend => self.send_task(),
            Action::OptionBoardToggle { card, option } => {
                self.board_ui.entry(card).or_default().toggle(&option);
                Task::none()
            }
            Action::OptionBoardAnswer { card, options } => {
                if self.demo_mode {
                    return Task::none();
                }
                if !self
                    .board_ui
                    .entry(card.clone())
                    .or_default()
                    .begin(options.clone())
                {
                    return Task::none();
                }
                let api = self.api();
                let id = card.clone();
                Task::perform(
                    async move { api.answer_option_board(&id, &options).await },
                    move |res| Message::OptionBoardAnswered(card.clone(), res),
                )
            }
            Action::Decide { card, approve } => {
                if self.demo_mode {
                    self.apply_local_approval(&card, approve);
                    self.status_banner = None;
                    return Task::none();
                }
                let api = self.api();
                let card_req = card.clone();
                Task::perform(
                    async move { api.decide_approval(&card_req, approve).await },
                    move |res| Message::ApprovalFinished(card.clone(), approve, res),
                )
            }
            // Other shared actions (settings, group menu, tasks page, …) are
            // not wired in the web shell yet.
            _ => Task::none(),
        }
    }

    fn apply_local_approval(&mut self, card_id: &str, approve: bool) {
        let now = chrono::Utc::now().timestamp();
        let me = fake::me_name(self.locale);
        for feed in self.feeds.values_mut() {
            for item in feed.iter_mut() {
                if let FeedItem::Card(Card::Approval(card)) = item {
                    if card.id == card_id {
                        card.state = if approve {
                            ApprovalState::Approved {
                                by: Some(me.clone()),
                                at: now,
                            }
                        } else {
                            ApprovalState::Denied {
                                by: Some(me.clone()),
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
                            Key::WebDemoApprovedDetail.as_str().to_owned()
                        } else {
                            Key::WebDemoDeniedDetail.as_str().to_owned()
                        };
                    }
                }
            }
        }
        self.sync_conversations();
    }

    pub fn view(&self) -> Element<'_, Message> {
        let t = self.skin();
        let root = match self.screen {
            Screen::Connect => self.view_connect(&t),
            Screen::Chat => self.view_workspace(&t),
            Screen::Settings => self.view_settings(&t),
        };
        ime_tracker(root)
    }

    fn small_button<'a>(
        t: &Skin,
        label: &'a str,
        msg: Message,
    ) -> iced::widget::Button<'a, Message> {
        button(text(label).size(12).align_y(Alignment::Center).height(Fill))
            .height(Length::Fixed(t.controls.touch_target.max(32.0)))
            .padding(Padding::from([0, 10]))
            .style(secondary_btn(t))
            .on_press(msg)
    }

    fn theme_label(&self) -> &'static str {
        if self.mode == Mode::Dark {
            Key::ClientThemeLight.as_str()
        } else {
            Key::ClientThemeDark.as_str()
        }
    }

    /// Label of the language switch: the other language's own name.
    fn language_label(&self) -> &'static str {
        match self.locale {
            Locale::Zh => Locale::En.native_name(),
            Locale::En => Locale::Zh.native_name(),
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
                    .font(view::medium_on_web(view::bold()))
                    .color(color(t.palette.text)),
                text(Key::WebConnectSubtitle.as_str())
                    .size(13)
                    .color(color(t.palette.text2)),
            ]
            .spacing(4),
            space::horizontal(),
            Self::small_button(t, self.language_label(), Message::ToggleLanguage),
            Self::small_button(t, self.theme_label(), Message::ToggleTheme),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let host_field = column![
            text(Key::ConnHostLabel.as_str())
                .size(13)
                .font(view::semibold())
                .color(color(t.palette.text)),
            text_input(Key::WebHostPlaceholder.as_str(), &self.host_input)
                .id(FieldKind::Host.widget_id())
                .on_input(Message::HostChanged)
                .padding(10)
                .size(14)
                .style(connect_field_style(self.ime_focus == Some(FieldKind::Host))),
        ]
        .spacing(6);

        let token_field = column![
            text(Key::ConnTokenLabel.as_str())
                .size(13)
                .font(view::semibold())
                .color(color(t.palette.text)),
            text_input("rbzu_...", &self.token_input)
                .id(FieldKind::Token.widget_id())
                .secure(true)
                .on_input(Message::TokenChanged)
                .on_submit(Message::ConnectPressed)
                .padding(10)
                .size(14)
                .style(connect_field_style(
                    self.ime_focus == Some(FieldKind::Token)
                )),
            text(Key::WebTokenStorageHint.as_str())
                .size(12)
                .color(color(t.palette.text2)),
        ]
        .spacing(6);

        let mut card_col = column![header, host_field, token_field].spacing(16);

        if is_unencrypted_remote(&self.host_input) {
            card_col = card_col.push(
                text(Key::ConnUnencryptedHint.as_str())
                    .size(12)
                    .color(color(robroz_ui::theme::DANGER)),
            );
        }

        if let Some(err) = &self.conn_error {
            card_col = card_col.push(
                text(err.text())
                    .size(13)
                    .color(color(robroz_ui::theme::DANGER)),
            );
        }

        let connect_btn = button(
            text(if self.connecting {
                Key::ConnConnecting.as_str()
            } else {
                Key::ConnConnect.as_str()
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
            text(Key::WebOpenDemo.as_str())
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
            if let Some(panel) = self.view_thread_panel(t, true, self.width) {
                return panel;
            }
            match self.narrow_pane {
                NarrowPane::List => self.view_sidebar(t, Fill),
                NarrowPane::Conversation => self.view_chat_pane(t),
            }
        } else {
            let mut panes = row![
                self.view_sidebar(t, Length::Fixed(SIDEBAR_WIDTH)),
                self.view_chat_pane(t),
            ];
            if let Some(panel) = self.view_thread_panel(t, false, 360.0) {
                panes = panes.push(container(panel).width(Length::Fixed(360.0)).height(Fill));
            }
            panes.width(Fill).height(Fill).into()
        }
    }

    fn view_sidebar(&self, t: &Skin, width: Length) -> Element<'_, Message> {
        let list_width = if self.is_narrow() {
            self.width
        } else {
            SIDEBAR_WIDTH
        };
        let tools = row![
            space::horizontal(),
            Self::small_button(t, self.language_label(), Message::ToggleLanguage),
            Self::small_button(t, self.theme_label(), Message::ToggleTheme),
            Self::small_button(
                t,
                crate::push_ui::settings_label(self.locale),
                Message::OpenSettings,
            ),
            Self::small_button(t, Key::WebDisconnect.as_str(), Message::DisconnectPressed),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let list = view::conversation_list(
            t,
            view::HomeList {
                list: &self.conversations,
                selected: if self.is_narrow() {
                    None
                } else {
                    self.active_group.as_deref()
                },
                now: chrono::Utc::now().timestamp(),
                width: list_width,
                query: &self.query,
                me_name: None,
                self_menu: false,
                scale: 1.0,
                active_tasks: 0,
                pinned_groups: HashSet::new(),
                hidden_groups: HashSet::new(),
                paused_groups: HashSet::new(),
                show_hidden: false,
                show_tools: false,
            },
        )
        .map(Message::UiAction);

        let status_line = text(if self.demo_mode {
            Key::WebDemoMode.as_str()
        } else if self.live_connected {
            Key::WebConnectedLive.as_str()
        } else {
            Key::WebConnected.as_str()
        })
        .size(12)
        .color(color(t.palette.text2));

        if self.is_narrow() {
            return self.view_narrow_list(t, width, list, status_line.into());
        }

        let body = column![
            container(tools).padding(Padding::from([8, 12])),
            container(list).height(Fill),
            container(status_line).padding(Padding::from([6, 14])),
        ]
        .height(Fill);

        container(body)
            .width(width)
            .height(Fill)
            .style(sidebar_bg_style(t))
            .into()
    }

    /// Narrow conversation list: bold 「会话」 title on the left, a 「···」
    /// button on the right that opens language, theme and disconnect.
    fn view_narrow_list<'a>(
        &'a self,
        t: &Skin,
        width: Length,
        list: Element<'a, Message>,
        status_line: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let touch = t.controls.touch_target.max(44.0);
        let top = row![
            text(Key::WebListTitle.as_str())
                .size(17)
                .font(view::medium_on_web(view::bold()))
                .color(color(t.palette.text)),
            space::horizontal(),
            self.narrow_menu_button(t),
        ]
        .align_y(Alignment::Center);
        let mut body = column![
            container(top).padding(Padding {
                top: 4.0,
                right: 6.0,
                bottom: 4.0,
                left: 16.0,
            }),
            container(list).height(Fill),
            container(status_line).padding(Padding::from([6, 14])),
        ]
        .height(Fill);
        if self.keyboard_gap > 0.0 {
            body = body.push(space::vertical().height(Length::Fixed(self.keyboard_gap)));
        }
        let base = container(body)
            .width(width)
            .height(Fill)
            .style(sidebar_bg_style(t));
        self.with_narrow_menu(t, width, base.into(), touch + 8.0)
    }

    fn narrow_menu_button(&self, t: &Skin) -> iced::widget::Button<'static, Message> {
        let touch = t.controls.touch_target.max(44.0);
        // The CJK middle dot is full-width; draw three compact centred dots.
        let ink = color(t.palette.text);
        let dot = move || {
            container(space::horizontal())
                .width(Length::Fixed(4.0))
                .height(Length::Fixed(4.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(ink)),
                    border: Border {
                        radius: 2.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
        };
        button(
            container(
                row![dot(), dot(), dot()]
                    .spacing(4)
                    .align_y(Alignment::Center),
            )
            .width(Fill)
            .height(Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .padding(0)
        .width(Length::Fixed(touch))
        .height(Length::Fixed(touch))
        .style(flat_btn_public(t))
        .on_press(Message::ToggleListMenu)
    }

    /// The same language, theme and disconnect menu on both narrow pages.
    fn with_narrow_menu<'a>(
        &'a self,
        t: &Skin,
        width: Length,
        base: Element<'a, Message>,
        offset: f32,
    ) -> Element<'a, Message> {
        if !self.list_menu_open {
            return base;
        }
        let touch = t.controls.touch_target.max(44.0);
        let item = |label: &'a str, msg: Message| {
            button(text(label).size(14).align_y(Alignment::Center).height(Fill))
                .width(Fill)
                .height(Length::Fixed(touch))
                .padding(Padding::from([0, 14]))
                .style(flat_btn_public(t))
                .on_press(msg)
        };
        let menu = container(
            column![
                item(self.language_label(), Message::ToggleLanguage),
                item(self.theme_label(), Message::ToggleTheme),
                item(
                    crate::push_ui::settings_label(self.locale),
                    Message::OpenSettings,
                ),
                item(Key::WebDisconnect.as_str(), Message::DisconnectPressed),
            ]
            .width(Length::Fixed(160.0)),
        )
        .style(menu_style(t));
        let dismiss = iced::widget::mouse_area(space::horizontal().width(Fill).height(Fill))
            .on_press(Message::CloseListMenu);
        let overlay = column![
            space::vertical().height(Length::Fixed(offset)),
            row![
                space::horizontal(),
                menu,
                space::horizontal().width(Length::Fixed(8.0))
            ],
        ];
        stack![base, dismiss, overlay]
            .width(width)
            .height(Fill)
            .into()
    }

    fn view_chat_pane(&self, t: &Skin) -> Element<'_, Message> {
        let active = self
            .active_group
            .as_deref()
            .and_then(|id| self.groups.iter().find(|g| g.id == id));
        let active_name = active.map(|g| g.name.as_str()).unwrap_or("robroz");
        let dm = active.map(|g| g.dm).unwrap_or(false);
        let other_unread = self
            .conversations
            .unread_except(self.active_group.as_deref());

        let trailing: Element<'_, Message> = if self.is_narrow() {
            self.narrow_menu_button(t).into()
        } else {
            let pill_label = if self.demo_mode {
                Key::WebDemoBadge.as_str()
            } else if self.live_connected {
                Key::WebLiveBadge.as_str()
            } else {
                Key::WebOnlineBadge.as_str()
            };

            container(
                text(pill_label)
                    .size(11)
                    .font(view::semibold())
                    .color(color(t.palette.accent)),
            )
            .padding(Padding::from([4, 9]))
            .style(pill_style(t))
            .into()
        };

        let header: Element<'_, Message> = view::chat_header_with_trailing(
            t,
            active_name,
            dm,
            self.is_narrow(),
            other_unread,
            view::HeaderBros {
                hide_menu: true,
                ..view::HeaderBros::default()
            },
            trailing,
            Message::UiAction,
            if self.is_narrow() { 6.0 } else { 20.0 },
        );

        let header_bar = container(header).width(Fill).style(header_bar_style(t));

        let card_width = if self.is_narrow() {
            (self.width - 28.0).max(280.0)
        } else {
            (self.width - SIDEBAR_WIDTH - 48.0).clamp(360.0, 680.0)
        };

        let mut feed_col = column![].spacing(12).width(Fill);
        if let Some(items) = self
            .active_group
            .as_deref()
            .and_then(|id| self.feeds.get(id))
        {
            for item in items {
                feed_col = feed_col.push(self.view_feed_item(t, item, card_width, dm));
            }
        }

        if let Some(banner) = &self.status_banner {
            // Send failures are already shown as the composer note.
            if !matches!(banner, Note::WithDetail(Key::WebSendFailed, _)) {
                feed_col =
                    feed_col.push(text(banner.text()).size(12).color(color(t.palette.text2)));
            }
        }

        let stream = scrollable(
            container(feed_col)
                .width(Fill)
                .padding(Padding::from([14, if self.is_narrow() { 12 } else { 20 }])),
        )
        .height(Fill);

        let hint = conversations::composer_hint(active_name, dm);
        let note = self
            .status_banner
            .as_ref()
            .filter(|n| matches!(n, Note::WithDetail(Key::WebSendFailed, _)))
            .map(Note::text);
        let mut composer_skin = *t;
        if !self.is_narrow() {
            // The wide web shell supplies all four outer margins below.
            composer_skin.chat.composer_bottom = 0.0;
        }
        let mut composer = view::composer(
            &composer_skin,
            &self.composer,
            &hint,
            self.sending || self.ime_composing,
            note.as_deref(),
            None,
        )
        .map(Message::UiAction);
        if !self.is_narrow() {
            composer = container(composer).width(Fill).padding(16).into();
        }

        let mut col = column![header_bar, stream, composer].height(Fill);
        if self.keyboard_gap > 0.0 {
            col = col.push(space::vertical().height(Length::Fixed(self.keyboard_gap)));
        }
        let pane: Element<'_, Message> = container(col)
            .width(Fill)
            .height(Fill)
            .style(window_bg_style(t))
            .into();
        if self.is_narrow() {
            self.with_narrow_menu(t, Fill, pane, view::chat_header_height(t) + 4.0)
        } else {
            pane
        }
    }

    fn view_feed_item<'a>(
        &'a self,
        t: &Skin,
        item: &'a FeedItem,
        card_width: f32,
        in_group: bool,
    ) -> Element<'a, Message> {
        match item {
            FeedItem::UserMessage {
                id,
                text: body,
                time,
                ..
            } => {
                let bubble = container(
                    column![
                        text(body).size(t.type_.body).color(color(t.chat.own_text)),
                        text(time)
                            .size(11)
                            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.8)),
                    ]
                    .spacing(4),
                )
                .max_width(card_width * 0.85)
                .padding(view::bubble_padding(t))
                .style(view::bubble_style(*t, true, true));
                let bubble: Element<'a, Message> =
                    row![space::horizontal(), bubble].width(Fill).into();
                self.with_thread_entry(t, id, bubble, true)
            }
            FeedItem::BotMessage {
                id,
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
                                .font(view::medium_on_web(view::semibold()))
                                .color(color(t.palette.text)),
                            space::horizontal(),
                            text(time).size(11).color(color(t.palette.text2)),
                        ],
                        text(body).size(t.type_.body).color(color(t.palette.text2)),
                    ]
                    .spacing(4),
                )
                .max_width(card_width)
                .padding(view::bubble_padding(t))
                .style(view::bubble_style(*t, false, true));
                let bubble: Element<'a, Message> =
                    row![bubble, space::horizontal()].width(Fill).into();
                self.with_thread_entry(t, id, bubble, false)
            }
            FeedItem::TaskCard {
                bot,
                title,
                status,
                detail,
                elapsed,
                ..
            } => {
                // Status card drawing lives in the desktop binary today; this
                // uses the shared status-card style, dot and i18n status words.
                let (status_label, dot_rgb) = match status {
                    TaskStatus::Queued => (Key::CardQueued.as_str(), t.status.waiting),
                    TaskStatus::Running => (Key::CardRunning.as_str(), t.palette.accent),
                    TaskStatus::AwaitingApproval => {
                        (Key::ClientAwaitingApproval.as_str(), t.status.waiting)
                    }
                    TaskStatus::Done => (Key::CardDone.as_str(), t.status.done),
                    TaskStatus::Failed => (Key::CardBlocked.as_str(), t.status.blocked),
                };
                let card = container(
                    column![
                        row![
                            view::rgb_dot(t, dot_rgb),
                            text(bot)
                                .size(13)
                                .font(view::medium_on_web(view::semibold()))
                                .color(color(t.palette.text)),
                            text(status_label).size(12).color(color(t.palette.text2)),
                            space::horizontal(),
                            text(elapsed).size(12).color(color(t.palette.text2)),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        text(title)
                            .size(14)
                            .font(view::medium_on_web(view::semibold()))
                            .color(color(t.palette.text)),
                        text(detail).size(13).color(color(t.palette.text2)),
                    ]
                    .spacing(6),
                )
                .width(Length::Fixed(card_width))
                .padding(view::card_padding(t))
                .style(view::card_style(*t));
                row![card, space::horizontal()].width(Fill).into()
            }
            FeedItem::Component(c) => robroz_ui::cards::v0414::component_card(
                t,
                c,
                self.board_ui.get(&c.id),
                &self.component_images,
                card_width,
            )
            .map(Message::UiAction),
            FeedItem::Card(card) => view::card(
                t,
                card,
                &self.card_ui,
                view::Caps::HOST,
                card_width,
                in_group,
                false,
                self.me_id.as_deref(),
            )
            .map(Message::UiAction),
        }
    }
}

fn preview_of(item: &FeedItem) -> String {
    match item {
        FeedItem::UserMessage { text, .. } | FeedItem::BotMessage { text, .. } => text.clone(),
        FeedItem::TaskCard { title, .. } => title.clone(),
        FeedItem::Card(Card::Approval(c)) => c.summary.clone(),
        FeedItem::Card(_) => String::new(),
        FeedItem::Component(c) => c.bot_name.clone(),
    }
}

fn event_to_feed_item(event: &Event) -> Option<FeedItem> {
    if let Some(card) = robroz_ui::cards::ApprovalCard::from_event(event) {
        return Some(FeedItem::approval(card));
    }
    if let Some(card) = robroz_ui::cards::ChoiceCard::from_event(event) {
        return Some(FeedItem::Card(Card::Choice(card)));
    }
    if let Some(card) = robroz_ui::cards::confirm::ConfirmCard::from_event(event) {
        return Some(FeedItem::Card(Card::Confirm(card)));
    }
    match event {
        Event::Message {
            id,
            body,
            created_at,
            ..
        } => Some(FeedItem::UserMessage {
            id: id.clone(),
            sender: String::new(),
            text: body.clone(),
            time: short_time(created_at),
        }),
        Event::Delivery { id, .. }
            if robroz_ui::cards::v0414::remembered(id)
                .is_some_and(|c| c.thread_root_id.is_none()) =>
        {
            Some(FeedItem::Component(
                robroz_ui::cards::v0414::remembered(id).expect("checked"),
            ))
        }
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
                .unwrap_or_default();
            Some(FeedItem::TaskCard {
                id: id.clone(),
                bot: bot_name.clone(),
                title: bot_name.clone(),
                status,
                detail,
                elapsed: String::new(),
            })
        }
        _ => None,
    }
}

fn upsert_feed_item(feed: &mut Vec<FeedItem>, item: FeedItem) {
    fn id_of(item: &FeedItem) -> &str {
        match item {
            FeedItem::UserMessage { id, .. }
            | FeedItem::BotMessage { id, .. }
            | FeedItem::TaskCard { id, .. } => id.as_str(),
            FeedItem::Card(c) => c.id(),
            FeedItem::Component(c) => c.id.as_str(),
        }
    }
    let id = id_of(&item);
    if let Some(existing) = feed.iter_mut().find(|existing| id_of(existing) == id) {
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

fn browser_language() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window().and_then(|w| w.navigator().language())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

fn current_deep_link() -> Option<crate::push::DeepLink> {
    #[cfg(target_arch = "wasm32")]
    {
        let search = web_sys::window()
            .and_then(|w| w.location().search().ok())
            .unwrap_or_default();
        crate::push::parse_deep_link(&search)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// Messages posted by the service worker when a notification is clicked.
fn sw_messages() -> Subscription<Message> {
    #[cfg(target_arch = "wasm32")]
    {
        Subscription::run(sw_message_stream)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Subscription::none()
    }
}

#[cfg(target_arch = "wasm32")]
fn sw_message_stream() -> impl futures::Stream<Item = Message> {
    iced::stream::channel(
        8,
        async |mut output: futures::channel::mpsc::Sender<Message>| {
            use futures::{SinkExt, StreamExt};
            use wasm_bindgen::JsCast;
            let Some(container) = web_sys::window()
                .map(|w| w.navigator())
                .and_then(|n| js_sys::Reflect::get(&n, &"serviceWorker".into()).ok())
                .filter(|v| !v.is_undefined() && !v.is_null())
            else {
                return;
            };
            let Ok(target) = container.dyn_into::<web_sys::EventTarget>() else {
                return;
            };
            let (tx, mut rx) = futures::channel::mpsc::unbounded::<Message>();
            let cb = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
                move |ev: web_sys::MessageEvent| {
                    let data = ev.data();
                    let get = |k: &str| {
                        js_sys::Reflect::get(&data, &k.into())
                            .ok()
                            .and_then(|v| v.as_string())
                    };
                    if get("type").as_deref() == Some("robroz-push-resubscribed") {
                        let _ = tx.unbounded_send(Message::PushResync);
                        return;
                    }
                    if get("type").as_deref() != Some("robroz-open") {
                        return;
                    }
                    let Some(group_id) = get("groupId").filter(|g| crate::push::valid_push_id(g))
                    else {
                        return;
                    };
                    let event_id = get("eventId").filter(|e| crate::push::valid_push_id(e));
                    let _ = tx.unbounded_send(Message::DeepLink(crate::push::DeepLink {
                        group_id,
                        event_id,
                    }));
                },
            );
            let _ = target.add_event_listener_with_callback("message", cb.as_ref().unchecked_ref());
            cb.forget();
            while let Some(msg) = rx.next().await {
                let _ = output.send(msg).await;
            }
        },
    )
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

/// One flat bar in the content colour, no divider: it reads as part of
/// the chat area.
fn header_bar_style(t: &Skin) -> impl Fn(&Theme) -> container::Style {
    let bg = color(t.palette.window);
    move |_| container::Style {
        background: Some(Background::Color(bg)),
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

/// Frameless button for the flat header.
pub(crate) fn flat_btn_public(t: &Skin) -> impl Fn(&Theme, button::Status) -> button::Style {
    let hover = color(t.palette.control_hover);
    let fg = color(t.palette.text);
    let radius = t.radii.button;
    move |_, status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Background::Color(hover)),
        text_color: fg,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: radius.into(),
        },
        ..Default::default()
    }
}

fn menu_style(t: &Skin) -> impl Fn(&Theme) -> container::Style {
    let bg = color(t.palette.surface);
    let border = color(t.palette.border);
    let radius = t.radii.card;
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border,
            width: 1.0,
            radius: radius.into(),
        },
        ..Default::default()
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
        let _ = app.update(Message::UiAction(Action::BackToList));
        assert_eq!(app.narrow_pane, NarrowPane::List);
        let _ = app.update(Message::UiAction(Action::OpenChat {
            group: String::from("g-launch"),
        }));
        assert_eq!(app.narrow_pane, NarrowPane::Conversation);

        // Send a task through the shared composer action
        let _ = app.update(Message::UiAction(Action::ComposerEdit {
            text: String::from("@Ada run tests"),
        }));
        let _ = app.update(Message::UiAction(Action::ComposerSend));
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
            FeedItem::Card(Card::Approval(c)) if c.id == "apr-demo-1" && matches!(c.state, ApprovalState::Approved { .. })
        )));
    }

    #[test]
    fn locale_choice_prefers_url_then_stored_then_browser_then_zh() {
        assert_eq!(
            choose_locale(Some("en"), Some("zh"), Some("zh-CN")),
            Locale::En
        );
        assert_eq!(choose_locale(None, Some("en"), Some("zh-CN")), Locale::En);
        assert_eq!(choose_locale(None, None, Some("en-US")), Locale::En);
        assert_eq!(choose_locale(None, None, Some("fr-FR")), Locale::Zh);
        assert_eq!(choose_locale(None, None, None), Locale::Zh);
        assert_eq!(choose_locale(Some("xx"), None, None), Locale::Zh);
    }
}

#[cfg(test)]
mod component_tests {
    use super::*;
    use serde_json::json;

    fn board(id: &str, thread: Option<&str>, answered: bool) -> serde_json::Value {
        let summary = if answered {
            "选哪个？\n已选：甲"
        } else {
            "选哪个？"
        };
        let mut v = json!({"type":"delivery","id":id,"summary":summary,"path":"","briefing":false,
          "createdAt":"2026-12-30T00:00:00.000Z","botId":"bot-a","botName":"A",
          "component":{"kind":"option_board","fallbackText":summary,"botId":"bot-a","botName":"A",
            "question":"选哪个？","multi":false,
            "options":[{"id":"a","label":"甲"},{"id":"b","label":"乙"}],
            "answer": if answered { json!(["a"]) } else { serde_json::Value::Null },
            "answeredAt":null,"answeredBy":null}});
        if let Some(t) = thread {
            v["threadRootId"] = json!(t);
        }
        v
    }

    fn decode(v: serde_json::Value) -> Event {
        let body = json!({"events":[v]}).to_string();
        crate::protocol::decode_events_lenient(&body)
            .unwrap()
            .remove(0)
    }

    #[test]
    fn web_main_timeline_shows_cards_without_thread_root() {
        let item = event_to_feed_item(&decode(board("web-ob-main", None, false)));
        assert!(matches!(item, Some(FeedItem::Component(c)) if c.id == "web-ob-main"));
    }

    #[test]
    fn web_thread_cards_stay_as_plain_delivery() {
        let item = event_to_feed_item(&decode(board("web-ob-thread", Some("m-root"), false)));
        assert!(matches!(item, Some(FeedItem::BotMessage { .. })));
    }

    #[test]
    fn web_repush_replaces_card_in_place() {
        let mut feed = vec![
            event_to_feed_item(&decode(board("web-ob-rep", None, false))).unwrap(),
            FeedItem::BotMessage {
                id: "later".into(),
                bot: "A".into(),
                text: "x".into(),
                time: "".into(),
            },
        ];
        upsert_feed_item(
            &mut feed,
            event_to_feed_item(&decode(board("web-ob-rep", None, true))).unwrap(),
        );
        assert_eq!(feed.len(), 2);
        assert!(matches!(&feed[0], FeedItem::Component(c) if c.is_answered()));
    }
}

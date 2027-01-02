#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! robroz desktop client: an IM for bros.
//!
//! Left: the conversation list (groups and bro DMs, newest first, unread
//! badges, 「＋ 新 bro」) and 例行任务. Right: the open chat's message stream
//! or the routines panel. At ≤480 wide the list and the chat each take the
//! whole window (tap in, 「‹ 聊天」 back).
//!
//! Events: the open chat streams live over SSE ([`source::stream`]); every
//! chat is also polled incrementally with `?since=` — every tick while the
//! stream is down, as a slow safety net while it is up. Unread counts come
//! from `GET /api/unread`; opening a chat marks it read. `--fake` /
//! `ROBROZ_FAKE=1` runs offline on a script. Card clicks go through
//! [`api::CardApi`]. `--gallery` shows every card state for design review.
//! Visuals come from the `robroz-ui` skin; the Settings page picks System,
//! Light or Dark (see [`prefs`]; `ROBROZ_THEME=light|dark` in fake runs).

mod api;
mod cli;
mod conn;
mod event_decode;
mod gallery;
mod host_state;
mod jump;
#[cfg(any(windows, test))]
mod logfile;
mod model;
mod prefs;
mod source;
mod status_header;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::widget::{button, column, container, mouse_area, row, scrollable, space, text};
use iced::{
    window, Alignment, Border, Element, Fill, Font, Length, Padding, Size, Subscription, Task,
};
use robroz_contract::BroAvatar;
use robroz_contract::{
    ApprovalDecision, Bro, ConfirmSubject, Event, McpServer, McpTestResult, McpTool, Me, Memory,
    Said, ScheduleEntry, Skill, Unread,
};
use robroz_ui::avatar;
use robroz_ui::cards::confirm::{self, ConfirmState, Fold};
use robroz_ui::cards::images::{self, ComposerImages, DraftImage, ImageLightbox};
use robroz_ui::cards::interact::{CardUi, Note};
use robroz_ui::cards::mcp::{self, Book as McpBook};
use robroz_ui::cards::memories::Book;
use robroz_ui::cards::threads::ThreadDrawer;

use robroz_ui::cards::model::{self as model_page, Current as ModelCurrent, Page as ModelPage};
use robroz_ui::cards::review_rules::{self, Page as ReviewRulesPage, Rule as ReviewRule};

use robroz_ui::cards::routines::{RoutineRow, Routines};
use robroz_ui::cards::search::{self as search_page, Current as SearchCurrent, Page as SearchPage};
use robroz_ui::cards::skills::Book as SkillBook;
use robroz_ui::cards::tasks::TasksBook;
use robroz_ui::cards::{ApprovalCard, ApprovalExtras};
use robroz_ui::cards::{ApprovalState, Card, ChoiceState, DraftState};
use robroz_ui::conversations::Conversations;
use robroz_ui::i18n::{self, Key as Text, Locale};
use robroz_ui::view::{self, color, Action, Caps};
use robroz_ui::{Mode, Skin};

use api::{ApiError, CardApi, FakeApi, HttpApi};
use conn::form::{self as conn_form, ConnForm};
use conn::Conn;
use gallery::Gallery;
use host_state::HostState;
use model::{attachment_label, change_time, DeliveryCard, Feed, Row, StatusCard};
use prefs::ThemePref;
use source::stream::{self, StreamItem};
use source::{
    approvals_chats, approvals_source, codes_chats, codes_source, fake_active_schedule_runs,
    fake_bro_runtimes, fake_chats, fake_draft_cards, fake_group_settings, fake_rerunnable_tasks,
    fake_routine_proposals, fake_schedule_runs, fake_schedules, fake_triggers, EventSource,
    FakeSource, GroupCard, GroupDelegation, GroupEvent, GroupTab, HttpSource, SourceError,
};

/// How often the conversation list refreshes unread counts.
const UNREAD_EVERY: Duration = Duration::from_secs(3);

pub fn main() -> iced::Result {
    cli::exit_if_requested();
    #[cfg(windows)]
    logfile::install();
    let size = env_size().unwrap_or((1040.0, 680.0));
    iced::application(App::boot, App::update, App::view)
        .title("robroz")
        .subscription(App::subscription)
        .theme(App::theme)
        .default_font(view::regular())
        .scale_factor(App::scale_factor)
        .window(window_settings(size))
        .run()
}

fn window_settings(size: (f32, f32)) -> window::Settings {
    window::Settings {
        size: Size::new(size.0, size.1),
        icon: window_icon(),
        // Matches StartupWMClass=robroz in client/packaging/robroz.desktop so
        // the Linux taskbar uses the app icon instead of the default.
        // `PlatformSpecific` only has `application_id` on Linux.
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: String::from("robroz"),
            ..window::settings::PlatformSpecific::default()
        },
        ..window::Settings::default()
    }
}

/// Edge length of the window icon passed to iced/winit.
///
/// The brand asset is 512×512, but a 512px `_NET_WM_ICON` is about 1 MiB.
/// xprop's default 500_000-byte cap then reads width and height without
/// enough pixels and prints an empty property; some window managers do the
/// same and show a generic icon. 128×128 is 64 KiB, fits the default X11
/// 256 KiB request, and is the size Linux WMs expect.
const WINDOW_ICON_SIZE: u32 = 128;

/// The brand icon, decoded from the embedded 512px PNG and scaled to
/// [`WINDOW_ICON_SIZE`]. `None` (default icon) if it cannot be decoded,
/// which must never stop the client from starting.
fn window_icon() -> Option<window::Icon> {
    let (rgba, width, height) = decode_window_icon()?;
    window::icon::from_rgba(rgba, width, height).ok()
}

/// RGBA bytes and size of the window icon.
fn decode_window_icon() -> Option<(Vec<u8>, u32, u32)> {
    static ICON_PNG: &[u8] = include_bytes!("../../assets/brand/icon-512.png");
    let mut reader = png::Decoder::new(std::io::Cursor::new(ICON_PNG))
        .read_info()
        .ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    buf.truncate(info.buffer_size());
    if info.width == WINDOW_ICON_SIZE && info.height == WINDOW_ICON_SIZE {
        return Some((buf, info.width, info.height));
    }
    let rgba = downscale_rgba(
        &buf,
        info.width,
        info.height,
        WINDOW_ICON_SIZE,
        WINDOW_ICON_SIZE,
    )?;
    Some((rgba, WINDOW_ICON_SIZE, WINDOW_ICON_SIZE))
}

/// Integer-ratio box filter with premultiplied averaging, so transparent
/// edges stay clean. `src_w` and `src_h` must be exact multiples of `dst_w`
/// and `dst_h`.
fn downscale_rgba(src: &[u8], src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Option<Vec<u8>> {
    if src_w == 0
        || src_h == 0
        || dst_w == 0
        || dst_h == 0
        || src_w % dst_w != 0
        || src_h % dst_h != 0
        || src.len() != (src_w * src_h * 4) as usize
    {
        return None;
    }
    let nx = (src_w / dst_w) as usize;
    let ny = (src_h / dst_h) as usize;
    let src_w = src_w as usize;
    let mut out = vec![0u8; (dst_w * dst_h * 4) as usize];
    for y in 0..dst_h as usize {
        for x in 0..dst_w as usize {
            let mut r = 0u32;
            let mut g = 0u32;
            let mut b = 0u32;
            let mut a = 0u32;
            for iy in 0..ny {
                for ix in 0..nx {
                    let i = ((y * ny + iy) * src_w + (x * nx + ix)) * 4;
                    let pa = src[i + 3] as u32;
                    r += src[i] as u32 * pa;
                    g += src[i + 1] as u32 * pa;
                    b += src[i + 2] as u32 * pa;
                    a += pa;
                }
            }
            let o = (y * dst_w as usize + x) * 4;
            if a != 0 {
                out[o] = (r / a) as u8;
                out[o + 1] = (g / a) as u8;
                out[o + 2] = (b / a) as u8;
                out[o + 3] = (a / (nx * ny) as u32) as u8;
            }
        }
    }
    Some(out)
}

fn has_flag(flag: &str) -> bool {
    std::env::args().any(|a| a == flag)
}

fn wants_fake() -> bool {
    has_flag("--fake") || std::env::var("ROBROZ_FAKE").is_ok_and(|v| v == "1")
}

/// Id of the open chat's scrollable feed (the reminder row jumps in it).
const FEED_ID: &str = "chat-feed";

/// How long a card's stroke stays accent after a jump: 300 ms. Fake runs
/// can hold it longer with `ROBROZ_FLASH_MS` for a screenshot.
fn flash_ms(fake: bool) -> u64 {
    fake.then(|| std::env::var("ROBROZ_FLASH_MS").ok())
        .flatten()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300)
}

/// `ROBROZ_WINDOW=WxH` (logical px), mainly for gallery screenshots.
fn env_size() -> Option<(f32, f32)> {
    let v = std::env::var("ROBROZ_WINDOW").ok()?;
    let (w, h) = v.split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

/// This client's name: sent as `answeredBy` when it answers a card, and
/// shown as 「我」 when a card comes back with it. `ROBROZ_USER_NAME`, else
/// the computer's hostname, else `robroz`. Two devices must not share it, or
/// each shows the other's answers as 「我」.
fn user_name() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| pick_name(std::env::var("ROBROZ_USER_NAME").ok(), hostname()))
}

/// First usable of `env` and `host`, cut to what the host stores
/// (one line, at most `ANSWERED_BY_MAX` characters); else `robroz`.
fn pick_name(env: Option<String>, host: Option<String>) -> String {
    [env, host]
        .into_iter()
        .flatten()
        .filter_map(|raw| {
            let line = raw.lines().map(str::trim).find(|l| !l.is_empty())?;
            Some(
                line.chars()
                    .take(robroz_contract::ANSWERED_BY_MAX)
                    .collect::<String>(),
            )
        })
        .find_map(|n| robroz_contract::clean_answered_by(Some(&n)).ok().flatten())
        .unwrap_or_else(|| "robroz".into())
}

/// The computer's hostname, if it can be read (`hostname` exists on
/// Linux, macOS and Windows).
fn hostname() -> Option<String> {
    let out = std::process::Command::new("hostname").output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|h| !h.is_empty())
}

type Shared = Arc<Mutex<Box<dyn EventSource>>>;

#[derive(Debug, Clone)]
struct Polled {
    events: Vec<GroupEvent>,
    cards: Vec<GroupCard>,
    delegations: Vec<GroupDelegation>,
    has_more: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Group,
    Routines,
    Tasks,
    Memories,
    /// 关于我: profile and what every bro remembers (v0.3).
    About,
    Skills,
    Mcp,
    Search,

    Model,
    ReviewRules,
    /// 「引入一个 bro」: name, shape and colour, then 引入.
    NewBro,
    /// Your own bro's avatar (`…` in its DM).
    BroAvatar,
    /// A bro's profile: avatar entry and runtime isolation.
    BroProfile,
    /// Group profile (from the chat `…` menu).
    GroupProfile,
    /// Find in this chat.
    FindInChat,
    /// Members of the open group.
    Members,
    /// Settings landing (self-row): grouped cards (PR5).
    Settings,
    /// Settings → Language: English / 中文.
    SettingsLanguage,
    /// Settings → Appearance: System / Light / Dark.
    SettingsAppearance,
    /// Settings → Connection: host address and token.
    SettingsConnection,
    /// Settings → Users & Tokens (admin only, Wave 6 contract-v0.4.9).
    SettingsUsersTokens,
    /// Settings → 我的令牌 (every signed-in user, contract-v0.4.10).
    SettingsMyTokens,
}

/// Wrapper around `CreatedUserToken` whose `Debug` impl redacts the
/// plaintext token so it can never appear in logs or debug output.
#[derive(Clone)]
struct RedactedCreatedToken(robroz_contract::CreatedUserToken);

impl std::fmt::Debug for RedactedCreatedToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RedactedCreatedToken")
            .field("id", &self.0.meta.id)
            .field("user_id", &self.0.meta.user_id)
            .field("last4", &self.0.meta.last4)
            .field("token", &"<redacted>")
            .finish()
    }
}

#[derive(Clone)]
struct TriggerCreatedResult(Result<robroz_contract::CreateTriggerResponse, ApiError>);

impl std::fmt::Debug for TriggerCreatedResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TriggerCreatedResult(<redacted>)")
    }
}

#[derive(Debug, Clone)]
enum Message {
    OpenRoutines,
    OpenTasks,
    /// Wave 2 P1-2: image upload finished for composer draft strip.
    ImageUploaded {
        group_id: String,
        name: String,
        preview_bytes: Vec<u8>,
        result: Result<robroz_contract::ImageAttachment, ApiError>,
    },
    /// Wave 2 P1-2: image bytes fetched for timeline/lightbox display.
    OptionBoardAnswered {
        card: String,
        result: Result<String, api::ApiError>,
    },
    ComponentImageFetched {
        image_id: String,
        result: Result<Vec<u8>, String>,
    },
    /// v0.4.14: cards fetched again after an option board answered 409.
    OptionBoardRefetched {
        card: String,
        result: Result<Vec<robroz_ui::cards::v0414::ComponentCard>, api::ApiError>,
    },
    ImageFetched {
        attachment_id: String,
        result: Result<Vec<u8>, ApiError>,
    },
    /// Wave 3 P2-1: group secret request cards loaded.
    SecretRequestsLoaded {
        group_id: String,
        result: Result<robroz_contract::SecretRequests, ApiError>,
    },
    /// Wave 3 P2-1: secret request card submitted or cancelled.
    SecretRequestUpdated {
        group_id: String,
        id: String,
        result: Result<robroz_contract::SecretRequestCard, ApiError>,
    },
    /// Wave 3 P2-1: group custom MCP proposal cards loaded.
    McpProposalsLoaded {
        group_id: String,
        result: Result<robroz_contract::McpProposals, ApiError>,
    },
    /// Wave 3 P2-1: custom MCP proposal accepted.
    McpProposalAccepted {
        group_id: String,
        id: String,
        result: Result<robroz_contract::AcceptMcpProposalResponse, ApiError>,
    },
    /// Wave 3 P2-1: custom MCP proposal dismissed.
    McpProposalDismissed {
        group_id: String,
        id: String,
        result: Result<robroz_contract::McpProposalCard, ApiError>,
    },
    /// Wave 3 P2-2: voice clip transcription finished.
    VoiceTranscribed {
        group_id: String,
        result: Result<robroz_contract::VoiceTranscript, ApiError>,
    },
    /// Wave 4 P3-1: routine run history page loaded.
    ScheduleRunsLoaded {
        id: String,
        append: bool,
        result: Result<robroz_contract::ScheduleRuns, ApiError>,
    },
    /// Wave 4 P3-1: manual run-now finished.
    ScheduleRunNowDone {
        id: String,
        result: Result<robroz_contract::RunScheduleNowResponse, ApiError>,
    },
    /// Wave 4 P3-1: schedule edit saved.
    SchedulePatched {
        id: String,
        result: Result<ScheduleEntry, ApiError>,
    },
    /// Wave 4 P3-1: manual rerun of an interrupted task.
    RerunTask(String),
    TaskRerunDone {
        task_id: String,
        result: Result<robroz_contract::RerunTaskResponse, ApiError>,
    },
    /// Wave 4 P3-1: routine proposal cards loaded/mutated.
    RoutineProposalsLoaded {
        group_id: String,
        result: Result<robroz_contract::RoutineProposals, ApiError>,
    },
    RoutineProposalEdited {
        group_id: String,
        id: String,
        result: Result<robroz_contract::RoutineProposalCard, ApiError>,
    },
    RoutineProposalAccepted {
        group_id: String,
        id: String,
        result: Result<robroz_contract::AcceptRoutineProposalResponse, ApiError>,
    },
    RoutineProposalDismissed {
        group_id: String,
        id: String,
        result: Result<robroz_contract::RoutineProposalCard, ApiError>,
    },
    /// Wave 4 P3-2: triggers loaded/mutated + 2s copy-button reset timer.
    TriggersLoaded(Result<robroz_contract::Triggers, ApiError>),
    TriggerCreated(TriggerCreatedResult),
    TriggerPatched {
        id: String,
        result: Result<robroz_contract::Trigger, ApiError>,
    },
    TriggerDeleted {
        id: String,
        result: Result<(), ApiError>,
    },
    TriggerSecretCopyReset(u64),
    /// Wave 5 P4-1: channel / group settings loaded or saved.
    GroupSettingsLoaded {
        group_id: String,
        result: Result<robroz_contract::GroupSettings, ApiError>,
    },
    GroupSettingsSaved {
        group_id: String,
        result: Result<robroz_contract::GroupSettings, ApiError>,
    },
    /// Wave 5 P4-2: draft cards loaded, edited, sent, or discarded.
    DraftsLoaded {
        group_id: String,
        result: Result<robroz_contract::DraftCards, ApiError>,
    },
    DraftUpdated {
        group_id: String,
        id: String,
        result: Result<robroz_contract::DraftCard, ApiError>,
    },
    DraftSent {
        group_id: String,
        id: String,
        result: Result<robroz_contract::DraftCard, ApiError>,
    },
    DraftDiscarded {
        group_id: String,
        id: String,
        result: Result<robroz_contract::DraftCard, ApiError>,
    },
    /// Wave 5 P4-3 / v0.4.13: bro runtime isolation & delegation settings loaded or updated.
    BroRuntimeLoaded {
        bot_id: String,
        result: Result<robroz_contract::BroRuntimeSettings, ApiError>,
    },
    BroRuntimeSaved {
        bot_id: String,
        result: Result<robroz_contract::BroRuntime, ApiError>,
    },
    /// `contract-v0.4.13`: cross-owner delegation switch saved.
    BroDelegationSaved {
        bot_id: String,
        result: Result<robroz_contract::BroDelegationSettings, ApiError>,
    },
    /// Wave 6 (`contract-v0.4.9`): admin users & tokens management.
    AdminUsersLoaded(Result<robroz_contract::Users, ApiError>),
    AdminUserCreated(Result<robroz_contract::User, ApiError>),
    AdminTokensLoaded {
        user_id: String,
        result: Result<robroz_contract::UserTokens, ApiError>,
    },
    AdminTokenCreated(Result<RedactedCreatedToken, ApiError>),
    AdminTokenRevoked {
        user_id: String,
        result: Result<(), ApiError>,
    },
    AdminPlaintextCopyReset(u64),
    /// `contract-v0.4.10`: own tokens loaded.
    MyTokensLoaded(Result<robroz_contract::UserTokens, ApiError>),
    /// `contract-v0.4.10`: own token created (plaintext redacted in Debug).
    MyTokenCreated(Result<RedactedCreatedToken, ApiError>),
    /// `contract-v0.4.10`: own token revoked; `current` if it was the one in use.
    MyTokenRevoked {
        current: bool,
        result: Result<(), ApiError>,
    },
    MyPlaintextCopyReset(u64),
    /// Wave 6 (contract-v0.4.11): bro contacts management.
    BrosPrefsLoaded(Result<robroz_contract::BroPrefsList, ApiError>),
    BroDetailLoaded {
        bot_id: String,
        result: Result<robroz_contract::BroDetail, ApiError>,
    },
    BroDescriptionSaved {
        bot_id: String,
        result: Result<robroz_contract::BroDetail, ApiError>,
    },
    BroPrefsPatched {
        bot_id: String,
        result: Result<robroz_contract::BroPrefs, ApiError>,
    },
    BroPausedResult {
        bot_id: String,
        paused: bool,
        result: Result<(), ApiError>,
    },
    BroPauseAllResult {
        paused: bool,
        result: Result<(), ApiError>,
    },
    BroCopied(Result<robroz_contract::BroDetail, ApiError>),
    BroDeleted {
        bot_id: String,
        result: Result<(), ApiError>,
    },
    PausedPromptResumed {
        group_id: String,
        bot_id: String,
        result: Result<(), ApiError>,
    },
    /// Wave 2 P1-1: thread root + replies loaded.
    ThreadLoaded {
        group_id: String,
        root_message_id: String,
        result: Result<api::ThreadPage, ApiError>,
    },
    /// Wave 2 P1-1: reply sent inside the open thread.
    ThreadReplied {
        group_id: String,
        root_message_id: String,
        result: Result<robroz_contract::Said, ApiError>,
    },
    TasksLoaded(Result<robroz_contract::CrossSessionTasks, ApiError>),
    OpenMemories,
    OpenAbout,
    OpenSkills,
    /// 联网搜索 page (sidebar, or 「去设置」 on a delivery).
    OpenSearch,
    SearchLoaded(Result<SearchCurrent, ApiError>),
    SearchSaved(Result<SearchCurrent, ApiError>),
    SearchTested(Result<(bool, Option<String>), ApiError>),

    OpenReviewRules,
    ReviewRulesLoaded(Result<(Vec<ReviewRule>, Vec<Event>), ApiError>),
    ReviewRuleProposed(Result<Event, ApiError>),
    /// 模型 page (sidebar, or 「去设置」 on a delivery).
    OpenModel,
    ModelLoaded(Result<ModelCurrent, ApiError>),
    ModelSaved(Result<ModelCurrent, ApiError>),
    ModelTested(Result<(bool, Option<String>), ApiError>),

    MemoriesLoaded(Result<Vec<Memory>, ApiError>),
    SkillsLoaded(Result<Vec<Skill>, ApiError>),
    /// PATCH (edit) or POST (new) answered.
    MemorySaved {
        /// `None` for 记一条, the memory id for 改.
        id: Option<String>,
        result: Result<Memory, ApiError>,
    },
    MemoryForgot {
        id: String,
        result: Result<(), ApiError>,
    },
    /// 记下 / 不用 from the 记忆 page, answered on the entry's confirm card.
    MemoryDecided {
        id: String,
        keep: bool,
        result: Result<Option<(Event, Option<ApprovalExtras>)>, ApiError>,
    },
    /// PATCH (edit) or POST (new) answered on the 技能 page.
    SkillSaved {
        /// `None` for 加一项, the slug for 改.
        slug: Option<String>,
        result: Result<Skill, ApiError>,
    },
    SkillForgot {
        slug: String,
        result: Result<(), ApiError>,
    },
    SkillScriptSaved {
        slug: String,
        result: Result<robroz_contract::SkillScript, ApiError>,
    },
    SkillScriptDeleted {
        slug: String,
        name: String,
        result: Result<(), ApiError>,
    },
    /// 保存 / 不用 from the 技能 page, answered on the entry's confirm card.
    SkillDecided {
        slug: String,
        keep: bool,
        result: Result<Option<(Event, Option<ApprovalExtras>)>, ApiError>,
    },
    SkillToggled {
        slug: String,
        group: String,
        on: bool,
        result: Result<(), ApiError>,
    },
    GroupSkillsLoaded {
        group: String,
        result: Result<Vec<Skill>, ApiError>,
    },
    OpenMcp,
    McpLoaded(Result<Vec<McpServer>, ApiError>),
    McpSaved {
        result: Result<McpServer, ApiError>,
    },
    McpDeleted {
        id: String,
        result: Result<(), ApiError>,
    },
    McpToolsLoaded {
        id: String,
        result: Result<Vec<McpTool>, ApiError>,
    },
    McpTested {
        id: String,
        result: Result<McpTestResult, ApiError>,
    },
    McpEnabled {
        id: String,
        result: Result<McpServer, ApiError>,
        /// Sent by Connect: test the connection once it is on.
        connect: bool,
    },
    McpGroupToggled {
        id: String,
        group: String,
        on: bool,
        result: Result<(), ApiError>,
    },
    GroupMcpLoaded {
        group: String,
        result: Result<Vec<McpServer>, ApiError>,
    },
    McpCommandApproved {
        id: String,
        result: Result<McpServer, ApiError>,
    },
    Tick,
    /// Ask the host for the groups again after the first listing failed.
    RetryLoad,
    Loaded(Result<Vec<GroupTab>, SourceError>),
    Polled(Result<Polled, SourceError>),
    TakeOver(String),
    ToggleProcess(String),
    /// 1s tick for process timers and the reconnect banner.
    Clock,
    /// Open or close the host `failureDetail` on a failed card.
    /// The read-only failure detail line was typed into; ignored.
    DetailLineEdited,
    Ui(Action),
    Answered {
        card: String,
        sent: Vec<String>,
        result: Result<Option<Event>, ApiError>,
    },
    Acted {
        card: String,
        result: Result<(), ApiError>,
    },
    /// Approval answered (or refused) by the host.
    Decided {
        card: String,
        approve: bool,
        result: Result<Option<(Event, Option<ApprovalExtras>)>, ApiError>,
    },
    RoutinesLoaded(Result<Vec<ScheduleEntry>, ApiError>),
    Paused {
        id: String,
        wanted: bool,
        result: Result<ScheduleEntry, ApiError>,
    },
    ClearPauseNote(String),
    UnreadTick,
    UnreadLoaded(Result<Vec<Unread>, ApiError>),
    MarkedRead(String, Result<Unread, ApiError>),
    BrosLoaded(Result<Vec<Bro>, ApiError>),
    /// `GET /api/me`: who this client is (an older host has no such route).
    MeLoaded(Result<Me, ApiError>),
    GroupRenamed(Result<robroz_contract::Group, ApiError>),
    GroupDeleted {
        id: String,
        result: Result<(), ApiError>,
    },
    GroupMembersLoaded {
        id: String,
        result: Result<robroz_contract::GroupMembers, ApiError>,
    },
    GroupProtocolStatusLoaded {
        id: String,
        result: Result<robroz_ui::protocol_status::GroupProtocolStatusView, ApiError>,
    },
    GroupLeaderUpdated {
        id: String,
        result: Result<robroz_ui::protocol_status::GroupProtocolStatusView, ApiError>,
    },
    GroupSearchLoaded(Result<robroz_contract::GroupSearch, ApiError>),
    GroupSchedulesLoaded {
        id: String,
        result: Result<Vec<robroz_contract::ScheduleEntry>, ApiError>,
    },
    CopiedExpired,
    /// The reminder row's jump: the group is open, scroll to the card.
    JumpTo(String),
    /// Scroll to a task status card and highlight it for 1.5 s.
    JumpToTask(String),
    TaskFlashOff(String),
    /// The card's 300 ms accent stroke is over.
    FlashOff(String),
    BroCreated(Result<Bro, ApiError>),
    /// robroz#194 avatar save; `seq` tells the latest save from older
    /// ones still in flight.
    AvatarSaved {
        bro: String,
        seq: u64,
        result: Result<Bro, ApiError>,
    },
    GroupsReloaded(Result<Vec<GroupTab>, SourceError>),
    Live(stream::Live),
    /// Rename result for the bro behind DM `group`.
    Renamed {
        group: String,
        result: Result<Bro, ApiError>,
    },
    /// Composer result from `/say`: the stored message (+ task, if any).
    Sent {
        group: String,
        result: Result<Said, ApiError>,
    },
    /// `POST /api/queue/{id}/remove` result.
    QueueRemoved {
        group: String,
        queue_id: String,
        result: Result<Option<Event>, ApiError>,
    },
    /// Narrow screens: back from a chat to the list.
    Back,
    /// Appearance row on the Settings page: System / Light / Dark.
    SetTheme(ThemePref),
    /// The operating system's colour scheme, at start and when it changes.
    SystemTheme(iced::theme::Mode),
    /// Language row on the Settings (模型) page: English / 中文.
    SetLocale(Locale),
    /// Connection form (offline pane and Settings).
    Conn(conn_form::Event),
    ConnFinished(Result<Vec<GroupTab>, conn_form::FormError>),
    Resized(Size),
    TouchSeen,
    Shoot(Option<window::Id>),
    Shot(window::Screenshot),
}

/// The create-bro page's draft.
#[derive(Debug, Clone)]
struct NewBroDraft {
    name: String,
    avatar: BroAvatar,
    busy: bool,
    /// Last create error, shown under the preview.
    note: Option<String>,
}

impl Default for NewBroDraft {
    fn default() -> Self {
        Self {
            name: String::new(),
            avatar: avatar::default_for(""),
            busy: false,
            note: None,
        }
    }
}

/// Avatar of bro `id` from a bro list: stored, else the id default.
/// The bro's owner for a status event, used by the list preview.
fn status_owner_id<'a>(bros: &'a [Bro], event: &Event) -> Option<&'a str> {
    let Event::Status { bot_id, .. } = event else {
        return None;
    };
    bros.iter()
        .find(|b| b.id == *bot_id)
        .and_then(|b| b.owner_user_id.as_deref())
}

fn avatar_for(bros: &[Bro], id: &str) -> BroAvatar {
    avatar::resolve(bros.iter().find(|b| b.id == id).and_then(|b| b.avatar), id)
}

/// In-flight `resync` snapshot for one group. Old cards stay on screen
/// until [`App::finish_resync`] swaps them all at once.
struct ResyncCollect {
    group_id: String,
    started: Instant,
    last_event: Instant,
    buf: Vec<(
        robroz_contract::Event,
        Option<robroz_ui::cards::ApprovalExtras>,
    )>,
    seen_data: bool,
}

struct App {
    source: Shared,
    api: Arc<dyn CardApi>,
    /// Which card buttons the backend can serve (drafts: fake only).
    caps: Caps,
    /// Live host connection for the SSE stream; `None` in fake mode.
    conn: Option<Conn>,
    convs: Conversations,
    /// The open chat's stream is connected (polling slows down).
    stream_up: bool,
    /// Start of a continuous failed-reconnect stretch, Unix seconds.
    stream_fail_since: Option<i64>,
    /// 503 `too_many_streams`: header status until the stream is up again.
    too_many_streams: bool,
    /// `--fake` gallery: force the Syncing header status.
    force_syncing: bool,
    /// Collecting a resync snapshot for a group.
    resync: Option<ResyncCollect>,
    /// Narrow screens: a chat (or routines) is open over the list.
    narrow_open: bool,
    /// Known bros (DM owners, the rename box) and their avatars.
    bros: Vec<Bro>,
    /// The create-bro page.
    new_bro: NewBroDraft,
    /// The bro whose avatar page is open.
    avatar_bro: Option<String>,
    /// The avatar page was opened from the bro profile and returns there.
    avatar_from_profile: bool,
    /// Last avatar save error, shown under the preview.
    avatar_note: Option<String>,
    /// Latest avatar save sent; only its failure reverts the preview.
    avatar_seq: u64,
    /// The bro last opened on the avatar page and the avatar the host last
    /// confirmed for it; a failed save puts this back, even after the page
    /// is closed.
    avatar_confirmed: Option<(String, Option<BroAvatar>)>,
    /// The signed-in person (`GET /api/me`); decides who sees the approval
    /// buttons. `None` until the host answers, and on an older host.
    me: Option<Me>,
    /// A bro page was opened from Settings: on a phone its back bar
    /// returns to Settings instead of the chat list.
    settings_return: bool,
    /// Composer text per chat.
    drafts: HashMap<String, String>,
    sending: bool,
    /// Last composer problem, per chat.
    send_note: HashMap<String, String>,
    /// Active `appendToTaskId` target per chat: `(task_id, bot_name)`.
    append_target: HashMap<String, (String, String)>,
    /// Queue item IDs currently being removed via `POST /api/queue/{id}/remove`.
    removing_queue_ids: std::collections::HashSet<String>,
    /// `--fake` / gallery: canned data, test-only env knobs allowed.
    fake: bool,
    /// Bro rename in progress: `(dm group, draft)`.
    rename: Option<(String, String)>,
    renaming: bool,
    /// Last rename error: `(dm group, note)`.
    rename_note: Option<(String, String)>,
    /// Home list search capsule.
    home_query: String,
    group_menu: bool,
    self_menu: bool,
    /// Group being confirmed for deletion.
    group_delete: Option<String>,
    /// Draft name while editing a group on the profile page.
    group_edit: Option<String>,
    group_edit_saving: bool,
    group_note: Option<String>,
    copied_until: Option<i64>,
    find_query: String,
    find_hits: Vec<robroz_contract::GroupSearchHit>,
    find_busy: bool,
    members: Option<robroz_contract::GroupMembers>,
    protocol_status: HashMap<String, robroz_ui::protocol_status::GroupProtocolStatusView>,
    protocol_error: HashMap<String, String>,
    protocol_busy: bool,
    leader_busy: bool,
    leader_note: Option<String>,
    routines_on: HashMap<String, u64>,
    member_count: HashMap<String, u64>,
    /// Local sign-out: connection form, no auto-retry.
    signed_out: bool,
    origin: String,
    interval: Duration,
    groups: Vec<GroupTab>,
    feeds: HashMap<String, Feed>,
    /// The event behind each chat's list preview (see `model::Previews`).
    previews: model::Previews,
    selected: Option<String>,
    page: Page,
    ui: HashMap<String, CardUi>,
    /// Tasks whose folded confirm cards were opened (「还有 N 条待确认」).
    unfolded: HashSet<String>,
    /// Failed cards whose host `failureDetail` is expanded.
    routines: Routines,
    /// 记忆 page (robroz#62).
    memories: Book,
    /// About page: the multi-line draft box of the open add form or edit.
    /// The text is mirrored into the book (adding text / editing draft),
    /// which the save paths read.
    about_draft: iced::widget::text_editor::Content,
    /// 技能 page (robroz#71).
    skills: SkillBook,
    /// Wave 2 P1-2: staged composer image drafts per conversation.
    composer_images: HashMap<String, ComposerImages>,
    /// Wave 2 P1-2: cached decoded images (or error message) keyed by attachment id.
    image_cache: HashMap<String, Result<iced::widget::image::Handle, String>>,
    /// v0.4.14 gallery images by image id.
    component_images: robroz_ui::cards::v0414::ImageStates,
    component_images_requested: std::collections::HashSet<String>,
    /// v0.4.14 local option board answer state by card id.
    board_ui: HashMap<String, robroz_ui::cards::v0414::BoardUi>,
    /// Wave 2 P1-2: currently open Lightbox preview modal.
    lightbox: Option<ImageLightbox>,
    /// Wave 3 P2-1: active secret request cards per group.
    secret_requests: HashMap<String, Vec<robroz_contract::SecretRequestCard>>,
    /// Wave 3 P2-1: per-card local form state (never persisted; cleared on submit).
    secret_forms: HashMap<String, robroz_ui::cards::v046::SecretRequestFormState>,
    /// Wave 3 P2-1: active custom MCP proposal cards per group.
    mcp_proposals: HashMap<String, Vec<robroz_contract::McpProposalCard>>,
    /// Wave 3 P2-1: per-proposal form state.
    mcp_proposal_forms: HashMap<String, robroz_ui::cards::v046::McpProposalFormState>,
    /// Wave 3 P2-2: composer voice recorder state.
    voice_recorder: robroz_ui::cards::v046::VoiceRecorderState,
    /// Wave 3 P2-2: mobile compact approval card density overrides.
    approval_density: robroz_ui::cards::v046::ApprovalDensityState,
    /// Wave 4 P3-1: routines run history, run-now, and inline edit state.
    routines_w4: robroz_ui::cards::v047::RoutinesWave4State,
    /// Wave 4 P3-2: triggers list, create form, and one-time secret card.
    triggers: robroz_ui::cards::v047::TriggersState,
    /// Wave 4 P3-1: routine proposal cards per group.
    routine_proposals: HashMap<String, Vec<robroz_contract::RoutineProposalCard>>,
    /// Wave 5 P4-1: per-group channel settings state.
    group_settings: HashMap<String, robroz_ui::cards::v048::GroupSettingsState>,
    /// Wave 5 P4-1: fake-only override to render group settings as non-creator read-only.
    fake_readonly_group: Option<String>,
    /// Wave 5 P4-2: per-group draft cards and per-card form state.
    draft_cards: HashMap<String, Vec<robroz_contract::DraftCard>>,
    draft_forms: HashMap<String, robroz_ui::cards::v048::DraftCardFormState>,
    /// Wave 5 P4-3: per-bot runtime isolation state.
    bro_runtimes: HashMap<String, robroz_ui::cards::v048::BroRuntimeState>,
    /// `contract-v0.4.13`: live bro-to-bro task delegations.
    delegations: robroz_ui::cards::v0413::DelegationBook,
    /// Task card whose stroke is highlighted after a delegation jump.
    task_flash: Option<String>,
    /// Wave 4 P3-1: per-card form & stale state for routine proposals.
    routine_proposal_forms: HashMap<String, robroz_ui::cards::v047::RoutineProposalFormState>,
    /// Wave 4 P3-1: tasks with a rerun request in flight.
    rerunning_tasks: std::collections::HashSet<String>,
    /// Wave 4 P3-1: inline error copy for failed task rerun attempts.
    rerun_errors: HashMap<String, String>,
    /// Wave 2 P1-1: currently open group-chat topic thread drawer.
    thread: Option<ThreadDrawer>,
    tasks: TasksBook,
    pending_task_jump: Option<(String, String)>,
    /// MCP page (robroz#81).
    mcp: McpBook,
    /// 联网搜索 page (robroz#76).
    search: SearchPage,

    /// 放行规则 page.
    review_rules: ReviewRulesPage,
    /// 模型 page (robroz#102).
    model_settings: ModelPage,
    /// Host and token form (offline pane and Settings).
    conn_form: ConnForm,
    /// Wave 6 (`contract-v0.4.9`): admin Users & Tokens page state.
    admin_tokens: robroz_ui::cards::v049::AdminTokensPageState,
    /// `contract-v0.4.10`: 「我的令牌」 self-service page state.
    my_tokens: robroz_ui::cards::v0410::MyTokensPageState,
    /// Wave 6 (contract-v0.4.11): bro contacts state.
    bro_contacts: robroz_ui::cards::v0411::BroContactsState,

    /// The appearance chosen in Settings (or `ROBROZ_THEME` in fake runs).
    theme_pref: ThemePref,
    /// Active desktop skin (`--skin`, `ROBROZ_SKIN`, or platform default).
    skin_id: robroz_ui::SkinId,
    /// The operating system's scheme; used while `theme_pref` is System.
    system_mode: Mode,
    width: f32,
    loaded: bool,
    /// The latest attempt at the first group listing failed.
    load_failed: bool,
    in_flight: bool,
    has_more: bool,
    error: Option<String>,
    gallery: Option<Gallery>,
    scale: f32,
    /// Touch input seen (or `ROBROZ_TOUCH=1`): raises hit areas to the floor.
    touch: bool,
    /// Phone target (`ROBROZ_PHONE=1`): MCP is list and status only.
    phone: bool,
}

/// Run a blocking source call off the UI thread.
fn blocking<T: Send + 'static>(
    source: &Shared,
    f: impl FnOnce(&mut dyn EventSource) -> T + Send + 'static,
) -> impl std::future::Future<Output = T> {
    let source = source.clone();
    async move {
        tokio::task::spawn_blocking(move || {
            let mut guard = source.lock().expect("event source lock poisoned");
            f(guard.as_mut())
        })
        .await
        .expect("event source task panicked")
    }
}

/// Run a blocking API call off the UI thread.
/// A 401: the token was revoked or rejected.
fn is_unauthorized(e: &ApiError) -> bool {
    matches!(e, ApiError::TokenRejected | ApiError::Status(401, _))
}

fn call<T: Send + 'static>(
    api: &Arc<dyn CardApi>,
    f: impl FnOnce(&dyn CardApi) -> T + Send + 'static,
) -> impl std::future::Future<Output = T> {
    let api = api.clone();
    async move {
        tokio::task::spawn_blocking(move || f(api.as_ref()))
            .await
            .expect("api task panicked")
    }
}

/// Persist the form (unless an env var blocks the write) and list groups
/// with a fresh [`Conn::from_env`]. Runs off the UI thread.
fn connect_blocking(
    host: String,
    token: conn::TokenEdit,
) -> Result<Vec<GroupTab>, conn_form::FormError> {
    if let Err(err) = conn::save(&host, token) {
        match err {
            conn::SaveError::EnvOverride { .. } => {}
            conn::SaveError::Io(_) => {
                return Err(conn_form::FormError::Save(err.to_string()));
            }
        }
    }
    HttpSource::from_env()
        .groups()
        .map_err(|err| conn_form::FormError::Conn(err.as_conn_error()))
}

impl App {
    fn boot() -> (Self, Task<Message>) {
        let gallery = has_flag("--gallery").then(Gallery::new);
        let fake = wants_fake() || gallery.is_some();
        if fake {
            // Stable process timers and working-row screenshots.
            if let Some(unix) = robroz_ui::process::parse_unix(crate::source::FAKE_NOW) {
                robroz_ui::process::freeze_clock(unix);
            } else {
                robroz_ui::process::freeze_clock(chrono::Utc::now().timestamp());
            }
        }
        // Before anything builds text: fake and gallery runs ignore the
        // saved choice so their screenshots are reproducible.
        i18n::set_locale(prefs::initial_locale(!fake));
        type Parts = (Box<dyn EventSource>, Arc<dyn CardApi>, String, Option<Conn>);
        let (source, api, origin, conn): Parts = if fake {
            // `ROBROZ_FAKE_SCENE=approvals` or `status-codes`.
            let scene = std::env::var("ROBROZ_FAKE_SCENE").unwrap_or_default();
            let (unread, mut bros) = match scene.as_str() {
                "approvals" => approvals_chats(),
                "status-codes" => codes_chats(),
                _ => fake_chats(),
            };
            if std::env::var("ROBROZ_PAGE").as_deref() == Ok("delegation-rejected")
                && !bros.iter().any(|b| b.id == "bot-cy")
            {
                bros.push(robroz_contract::Bro {
                    avatar: None,
                    id: "bot-cy".into(),
                    name: "Cy".into(),
                    dm_group_id: None,
                    owner_user_id: Some("user-fake-other-owner".into()),
                });
            }
            let source: Box<dyn EventSource> = match scene.as_str() {
                "approvals" => Box::new(approvals_source()),
                "status-codes" => Box::new(codes_source()),
                _ => Box::new(FakeSource::new()),
            };
            (
                source,
                Arc::new(
                    FakeApi::new(fake_schedules())
                        .with_chats(unread, bros)
                        .with_schedule_runs(fake_schedule_runs())
                        .with_active_schedule_runs(fake_active_schedule_runs())
                        .with_rerunnable_tasks(fake_rerunnable_tasks())
                        .with_routine_proposals(fake_routine_proposals())
                        .with_triggers(fake_triggers())
                        .with_group_settings(fake_group_settings())
                        .with_drafts(fake_draft_cards())
                        .with_bro_runtimes(fake_bro_runtimes()),
                ),
                Text::ClientFakeOrigin.into(),
                None,
            )
        } else {
            let http = HttpSource::from_env();
            let conn = http.conn().clone();
            let origin = http.base().to_string();
            let api = Arc::new(HttpApi::new(conn.clone()).answering_as(user_name()));
            (Box::new(http), api, origin, Some(conn))
        };
        let interval = source.interval();
        let theme_pref = prefs::initial_theme(fake);
        let scale = std::env::var("ROBROZ_SCALE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1.0);
        let app = Self {
            source: Arc::new(Mutex::new(source)),
            api,
            caps: if fake { Caps::FAKE } else { Caps::HOST },
            conn,
            convs: Conversations::default(),
            stream_up: false,
            stream_fail_since: if fake
                && std::env::var("ROBROZ_FAKE_RECONNECTING").as_deref() == Ok("1")
            {
                Some(
                    robroz_ui::process::now_unix()
                        - (robroz_ui::process::SSE_BANNER_SECS as i64 + 1),
                )
            } else {
                None
            },
            too_many_streams: fake
                && std::env::var("ROBROZ_FAKE_TOO_MANY_STREAMS").as_deref() == Ok("1"),
            force_syncing: fake && std::env::var("ROBROZ_FAKE_SYNCING").as_deref() == Ok("1"),
            resync: None,
            narrow_open: false,
            bros: Vec::new(),
            new_bro: NewBroDraft::default(),
            avatar_bro: None,
            avatar_from_profile: false,
            avatar_note: None,
            avatar_seq: 0,
            avatar_confirmed: None,
            me: None,
            settings_return: false,
            drafts: HashMap::new(),
            sending: false,
            send_note: HashMap::new(),
            append_target: HashMap::new(),
            removing_queue_ids: std::collections::HashSet::new(),
            fake,
            rename: None,
            renaming: false,
            rename_note: None,
            home_query: String::new(),
            group_menu: false,
            self_menu: false,
            group_delete: None,
            group_edit: None,
            group_edit_saving: false,
            group_note: None,
            copied_until: None,
            find_query: String::new(),
            find_hits: Vec::new(),
            find_busy: false,
            members: None,
            protocol_status: HashMap::new(),
            protocol_error: HashMap::new(),
            protocol_busy: false,
            leader_busy: false,
            leader_note: None,
            routines_on: HashMap::new(),
            member_count: HashMap::new(),
            signed_out: false,
            origin,
            interval,
            groups: Vec::new(),
            feeds: HashMap::new(),
            previews: model::Previews::default(),
            selected: None,
            page: Page::Group,
            ui: HashMap::new(),
            unfolded: HashSet::new(),
            routines: Routines::default(),
            memories: Book::default(),
            about_draft: iced::widget::text_editor::Content::new(),
            skills: SkillBook::default(),
            composer_images: HashMap::new(),
            image_cache: HashMap::new(),
            component_images: HashMap::new(),
            component_images_requested: std::collections::HashSet::new(),
            board_ui: HashMap::new(),
            lightbox: None,
            secret_requests: HashMap::new(),
            secret_forms: HashMap::new(),
            mcp_proposals: HashMap::new(),
            mcp_proposal_forms: HashMap::new(),
            voice_recorder: robroz_ui::cards::v046::VoiceRecorderState::default(),
            approval_density: robroz_ui::cards::v046::ApprovalDensityState::default(),
            routines_w4: robroz_ui::cards::v047::RoutinesWave4State::default(),
            triggers: robroz_ui::cards::v047::TriggersState::default(),
            routine_proposals: HashMap::new(),
            group_settings: HashMap::new(),
            fake_readonly_group: None,
            draft_cards: HashMap::new(),
            draft_forms: HashMap::new(),
            bro_runtimes: HashMap::new(),
            delegations: robroz_ui::cards::v0413::DelegationBook::default(),
            task_flash: None,
            routine_proposal_forms: HashMap::new(),
            rerunning_tasks: std::collections::HashSet::new(),
            rerun_errors: HashMap::new(),
            thread: None,
            tasks: TasksBook::default(),
            pending_task_jump: None,
            mcp: McpBook::default(),
            search: SearchPage::default(),

            review_rules: ReviewRulesPage::default(),
            model_settings: ModelPage::default(),
            conn_form: ConnForm::from_config(conn::load()),
            admin_tokens: robroz_ui::cards::v049::AdminTokensPageState::default(),
            my_tokens: robroz_ui::cards::v0410::MyTokensPageState::default(),
            bro_contacts: robroz_ui::cards::v0411::BroContactsState::default(),

            theme_pref,
            skin_id: robroz_ui::SkinId::resolve(
                cli::skin_arg().as_deref(),
                std::env::var("ROBROZ_SKIN").ok().as_deref(),
            ),
            system_mode: Mode::Light,
            width: env_size().map_or(1040.0, |s| s.0),
            loaded: false,
            load_failed: false,
            in_flight: gallery.is_none(),
            has_more: gallery.is_none(),
            error: None,
            gallery,
            scale,
            touch: std::env::var("ROBROZ_TOUCH").is_ok_and(|v| v == "1"),
            phone: std::env::var("ROBROZ_PHONE").is_ok_and(|v| v == "1"),
        };
        // `ROBROZ_SHOT=<file>` (gallery or fake): write the window's RGBA
        // after `ROBROZ_SHOT_DELAY` ms (default 2500), then exit. Used for
        // review screenshots.
        let shot = if std::env::var("ROBROZ_SHOT").is_ok() && fake {
            let ms = std::env::var("ROBROZ_SHOT_DELAY")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(2500);
            Task::perform(tokio_sleep(Duration::from_millis(ms)), |_| ())
                .then(|_| window::latest())
                .map(Message::Shoot)
        } else {
            Task::none()
        };
        if app.gallery.is_some() {
            return (app, shot);
        }
        let load = blocking(&app.source, |s| s.groups());
        (
            app,
            Task::batch([
                Task::perform(load, Message::Loaded),
                shot,
                iced::system::theme().map(Message::SystemTheme),
            ]),
        )
    }

    /// Whether the host has answered the first group listing.
    fn host_state(&self) -> HostState {
        HostState::of_session(self.loaded, self.load_failed, self.signed_out)
    }

    /// The scheme to draw with: the chosen one, or the system's.
    fn mode(&self) -> Mode {
        self.theme_pref.resolve(self.system_mode)
    }

    fn skin(&self) -> Skin {
        let base = match self.skin_id {
            robroz_ui::SkinId::Solid => Skin::for_mode(self.mode()),
            robroz_ui::SkinId::Macos => robroz_skin_macos::skin(self.mode()),
            robroz_ui::SkinId::Fluent => robroz_skin_fluent::skin(self.mode()),
            robroz_ui::SkinId::Adwaita => robroz_skin_adwaita::skin(self.mode()),
            robroz_ui::SkinId::Web => robroz_skin_web::skin(self.mode()),
        };
        base.for_input(self.touch, self.width)
            .with_phone(self.phone)
    }

    /// One pane at a time: the sidebar is hidden below
    /// [`robroz_ui::CHAT_COMPACT_WIDTH`] and the chat list and a chat take
    /// turns. (The skin's own `narrow` stays the phone-sized 480px rule.)
    fn narrow(&self) -> bool {
        self.width < robroz_ui::CHAT_COMPACT_WIDTH
    }

    fn load_unread(&self) -> Task<Message> {
        Task::perform(call(&self.api, |api| api.unread()), Message::UnreadLoaded)
    }

    fn load_me(&self) -> Task<Message> {
        Task::perform(call(&self.api, |api| api.me()), Message::MeLoaded)
    }

    fn load_bros(&self) -> Task<Message> {
        Task::perform(call(&self.api, |api| api.bros()), Message::BrosLoaded)
    }

    fn load_tasks(&mut self) -> Task<Message> {
        self.tasks.loading = true;
        let job = call(&self.api, |api| api.list_tasks(None, Some(100), None));
        Task::perform(job, Message::TasksLoaded)
    }

    /// Open a chat: select it, drop its badge, tell the host it is read.
    fn open_chat(&mut self, group: String) -> Task<Message> {
        if self.thread.as_ref().is_some_and(|d| d.group_id != group) {
            self.thread = None;
        }
        self.settings_return = false;
        if self.selected.as_deref() != Some(group.as_str()) {
            // A new subscription starts for this chat; poll fast until it is up.
            self.stream_up = false;
        }
        self.selected = Some(group.clone());
        self.page = Page::Group;
        self.narrow_open = true;
        self.mark_read(group)
    }

    fn mark_read(&mut self, group: String) -> Task<Message> {
        self.convs.mark_read(&group);
        let id = group.clone();
        Task::perform(call(&self.api, move |api| api.mark_read(&id)), move |r| {
            Message::MarkedRead(group.clone(), r)
        })
    }

    /// Make a group known everywhere: list, conversation rows, source.
    fn learn_group(&mut self, tab: GroupTab, dm: bool) -> Task<Message> {
        self.convs.upsert(&tab.id, &tab.name, dm || tab.dm);
        self.convs
            .set_flags(&tab.id, dm || tab.dm, tab.created_by.clone());
        match self.groups.iter_mut().find(|g| g.id == tab.id) {
            Some(g) => {
                g.name = tab.name;
                g.dm = g.dm || dm || tab.dm;
                if tab.created_by.is_some() {
                    g.created_by = tab.created_by;
                }
                Task::none()
            }
            None => {
                self.groups.push(tab.clone());
                self.has_more = true;
                Task::perform(blocking(&self.source, move |s| s.add_group(tab)), |_| {
                    Message::Tick
                })
            }
        }
    }

    /// The bro whose DM is `group`.
    /// The avatar to draw for bro `id`: stored, else the id default.
    fn avatar_of(&self, id: &str) -> BroAvatar {
        avatar_for(&self.bros, id)
    }

    fn can_manage(&self, group_id: &str) -> bool {
        if self.fake && self.fake_readonly_group.as_deref() == Some(group_id) {
            return false;
        }
        let tab = self.groups.iter().find(|g| g.id == group_id);
        let conv = self.convs.get(group_id);
        let dm = tab
            .map(|g| g.dm)
            .or_else(|| conv.map(|c| c.dm))
            .unwrap_or(false);
        let created = tab
            .and_then(|g| g.created_by.as_deref())
            .or_else(|| conv.and_then(|c| c.created_by.as_deref()));
        robroz_ui::home::can_manage(
            dm,
            created,
            self.me.as_ref().map(|m| m.id.as_str()),
            self.me.as_ref().map(|m| m.role),
        )
    }

    fn close_menus(&mut self) {
        self.group_menu = false;
        self.self_menu = false;
    }

    fn load_group_members(&self, id: String) -> Task<Message> {
        let gid = id.clone();
        Task::perform(
            call(&self.api, move |api| api.group_members(&id)),
            move |result| Message::GroupMembersLoaded { id: gid, result },
        )
    }

    fn is_dm_group(&self, id: &str) -> bool {
        self.convs.get(id).map(|c| c.dm).unwrap_or(false)
    }

    fn load_group_protocol_status(&mut self, id: String) -> Task<Message> {
        if self.is_dm_group(&id) {
            return Task::none();
        }
        self.protocol_busy = true;
        let gid = id.clone();
        Task::perform(
            call(&self.api, move |api| api.group_protocol_status(&id)),
            move |result| Message::GroupProtocolStatusLoaded { id: gid, result },
        )
    }

    fn load_group_schedules(&self, id: String) -> Task<Message> {
        let gid = id.clone();
        Task::perform(
            call(&self.api, move |api| api.schedules(&id)),
            move |result| Message::GroupSchedulesLoaded { id: gid, result },
        )
    }

    fn load_group_secret_requests(&self, id: String) -> Task<Message> {
        let gid = id.clone();
        Task::perform(
            call(&self.api, move |api| api.list_secret_requests(&id)),
            move |result| Message::SecretRequestsLoaded {
                group_id: gid,
                result,
            },
        )
    }

    fn load_group_mcp_proposals(&self, id: String) -> Task<Message> {
        let gid = id.clone();
        Task::perform(
            call(&self.api, move |api| api.list_mcp_proposals(&id)),
            move |result| Message::McpProposalsLoaded {
                group_id: gid,
                result,
            },
        )
    }

    fn load_group_routine_proposals(&self, id: String) -> Task<Message> {
        let gid = id.clone();
        Task::perform(
            call(&self.api, move |api| api.list_routine_proposals(&id, true)),
            move |result| Message::RoutineProposalsLoaded {
                group_id: gid,
                result,
            },
        )
    }

    fn load_triggers(&self) -> Task<Message> {
        Task::perform(
            call(&self.api, |api| api.list_triggers(None)),
            Message::TriggersLoaded,
        )
    }

    fn load_group_settings(&self, id: String) -> Task<Message> {
        let gid = id.clone();
        Task::perform(
            call(&self.api, move |api| api.get_group_settings(&id)),
            move |result| Message::GroupSettingsLoaded {
                group_id: gid,
                result,
            },
        )
    }

    fn load_group_drafts(&self, id: String) -> Task<Message> {
        let gid = id.clone();
        Task::perform(
            call(&self.api, move |api| api.list_draft_cards(&id, None)),
            move |result| Message::DraftsLoaded {
                group_id: gid,
                result,
            },
        )
    }

    fn load_bro_runtime(&self, bot_id: String) -> Task<Message> {
        let bid = bot_id.clone();
        Task::perform(
            call(&self.api, move |api| api.get_bro_runtime(&bot_id)),
            move |result| Message::BroRuntimeLoaded {
                bot_id: bid,
                result,
            },
        )
    }

    fn owns_draft(&self, card: &robroz_contract::DraftCard) -> bool {
        if let Some(me) = self.me.as_ref() {
            if let Some(owner_id) = card.owner_user_id.as_deref() {
                return owner_id == me.id;
            }
        }
        self.bros
            .iter()
            .find(|b| b.id == card.bot_id)
            .is_some_and(|b| self.owns(b))
    }

    fn sign_out_local(&mut self) -> Task<Message> {
        self.triggers.dismiss_secret();
        let host = self.conn_form.host_for_save();
        // Env tokens cannot be deleted; the session still ends.
        let _ = crate::conn::save(&host, crate::conn::TokenEdit::Clear);
        self.signed_out = true;
        self.loaded = false;
        self.load_failed = false;
        self.error = None;
        self.conn = None;
        self.stream_up = false;
        self.stream_fail_since = None;
        self.too_many_streams = false;
        self.resync = None;
        self.me = None;
        self.admin_tokens.reset_for_session();
        self.my_tokens.reset_for_session();
        self.bro_contacts.reset_for_session();
        self.delegations.clear();
        self.groups.clear();
        self.convs = Conversations::default();
        self.feeds.clear();
        self.selected = None;
        self.bros.clear();
        self.page = Page::Group;
        self.narrow_open = false;
        self.close_menus();
        self.group_delete = None;
        self.group_edit = None;
        self.members = None;
        self.conn_form.reload();
        Task::none()
    }

    fn apply_members(&mut self, id: &str, members: robroz_contract::GroupMembers) {
        self.member_count
            .insert(id.to_string(), members.bros.len() as u64);
        let mut avatars: Vec<BroAvatar> = Vec::new();
        for b in &members.bros {
            avatars.push(self.avatar_of(&b.bot_id));
        }
        let more = avatars.len().saturating_sub(4);
        avatars.truncate(4);
        self.convs.set_group_avatars(id, avatars, more);
        if members.created_by.is_some() {
            self.convs.set_flags(id, false, members.created_by.clone());
            if let Some(g) = self.groups.iter_mut().find(|g| g.id == id) {
                if members.created_by.is_some() {
                    g.created_by = members.created_by.clone();
                }
            }
        }
        if self.page == Page::Members && self.selected.as_deref() == Some(id) {
            self.members = Some(members);
        } else if self.page == Page::GroupProfile && self.selected.as_deref() == Some(id) {
            self.members = Some(members);
        }
    }

    /// You own this bro (`ownerUserId` == `GET /api/me` id). Unknown
    /// either side means no: the edit entry stays hidden. An admin is not
    /// an exception (robroz `docs/api.md`, bro owners).
    fn owns(&self, bro: &Bro) -> bool {
        match (&self.me, &bro.owner_user_id) {
            (Some(me), Some(owner)) => &me.id == owner,
            _ => false,
        }
    }

    /// Give every known DM row its bro's avatar.
    fn sync_conv_avatars(&mut self) {
        let pairs: Vec<(String, BroAvatar)> = self
            .bros
            .iter()
            .filter_map(|b| {
                b.dm_group_id
                    .clone()
                    .map(|g| (g, avatar::resolve(b.avatar, &b.id)))
            })
            .collect();
        for (g, a) in pairs {
            self.convs.set_avatar(&g, a);
            self.convs.set_group_avatars(&g, vec![a], 0);
        }
    }

    /// Open the create-bro page with a fresh draft. The starting avatar
    /// is a default from a random seed (a fixed one in fake runs), so the
    /// preview shows exactly what 引入 will store.
    fn open_new_bro(&mut self) -> Task<Message> {
        let seed = if self.fake {
            "new-bro".to_string()
        } else {
            format!(
                "{:?}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
            )
        };
        self.new_bro = NewBroDraft {
            avatar: avatar::default_for(&seed),
            ..NewBroDraft::default()
        };
        self.page = Page::NewBro;
        self.narrow_open = true;
        iced::widget::operation::focus(robroz_ui::avatar_view::NEW_BRO_NAME)
    }

    /// Optimistic avatar save: the preview, feed and list change at once;
    /// a failed save puts the previous avatar back.
    fn save_avatar(&mut self, next: Option<BroAvatar>) -> Task<Message> {
        let Some(id) = self.avatar_bro.clone() else {
            return Task::none();
        };
        let Some(entry) = self.bros.iter_mut().find(|b| b.id == id) else {
            return Task::none();
        };
        if entry.avatar == next {
            return Task::none();
        }
        entry.avatar = next;
        self.avatar_note = None;
        self.avatar_seq += 1;
        let seq = self.avatar_seq;
        self.sync_conv_avatars();
        let bro = id.clone();
        Task::perform(
            call(&self.api, move |api| api.set_avatar(&bro, next)),
            move |result| Message::AvatarSaved {
                bro: id.clone(),
                seq,
                result,
            },
        )
    }

    /// `--fake` + `ROBROZ_PAGE=new-bro` (with `ROBROZ_NEW_BRO_NAME`) or
    /// `ROBROZ_PAGE=avatar` (the selected DM's bro; `ROBROZ_AVATAR_NOTE=
    /// owner|failed` shows that inline note): open the page for
    /// screenshots. Runs after bros and after `me` load; once.
    fn page_knob(&mut self) -> Task<Message> {
        if !self.fake || self.page != Page::Group {
            return Task::none();
        }
        match std::env::var("ROBROZ_PAGE").ok().as_deref() {
            Some("new-bro") => {
                let task = self.open_new_bro();
                self.new_bro.name = std::env::var("ROBROZ_NEW_BRO_NAME").unwrap_or_default();
                task
            }
            Some("avatar") => {
                let task = self.on_action(Action::AvatarPageOpen);
                if self.page == Page::BroAvatar {
                    if let Ok(note) = std::env::var("ROBROZ_AVATAR_NOTE") {
                        self.avatar_note = Some(match note.as_str() {
                            "owner" => Text::AvatarNotOwner.into(),
                            _ => Text::AvatarSaveFailed.into(),
                        });
                    }
                }
                task
            }
            Some("admin-tokens")
            | Some("admin-tokens-empty")
            | Some("admin-tokens-revoke")
            | Some("admin-tokens-dialog")
            | Some("admin-tokens-create-user") => {
                let variant = std::env::var("ROBROZ_PAGE").unwrap_or_default();
                self.page = Page::SettingsUsersTokens;
                self.narrow_open = true;
                self.settings_return = true;
                if let Ok(users) = self.api.list_users() {
                    self.admin_tokens.on_users_loaded(users.users);
                    if variant == "admin-tokens-empty" {
                        self.admin_tokens.selected_user_id = Some("u-ops".into());
                    }
                    if let Some(uid) = self.admin_tokens.selected_user_id.clone() {
                        if let Ok(toks) = self.api.list_user_tokens(&uid) {
                            self.admin_tokens.on_tokens_loaded(&uid, toks.tokens);
                        }
                    }
                    if variant == "admin-tokens-revoke" {
                        self.admin_tokens.ask_revoke("tok-admin-1");
                    } else if variant == "admin-tokens-dialog" {
                        self.admin_tokens.plaintext_dialog =
                            Some(robroz_ui::cards::v049::PlaintextTokenDialog::new(
                                "tok-demo".into(),
                                Some("办公电脑".into()),
                                "rbzu_FAKE_DO_NOT_USE_DEMO_SCREENSHOT_0001".into(),
                            ));
                    } else if variant == "admin-tokens-create-user" {
                        self.admin_tokens.create_user.open_fresh();
                        if std::env::var("ROBROZ_FAKE_DUP_USER").as_deref() == Ok("1") {
                            self.admin_tokens.create_user.name = "alice".into();
                            self.admin_tokens.create_user.set_name_taken();
                        }
                    }
                }
                Task::none()
            }
            Some("my-tokens")
            | Some("my-tokens-empty")
            | Some("my-tokens-limit")
            | Some("my-tokens-limit-list")
            | Some("my-tokens-revoke-current")
            | Some("my-tokens-dialog")
            | Some("my-tokens-unavailable") => {
                let variant = std::env::var("ROBROZ_PAGE").unwrap_or_default();
                self.page = Page::SettingsMyTokens;
                self.narrow_open = true;
                self.settings_return = true;
                self.my_tokens.current.last4 = self.api.configured_token_last4();
                match self.api.list_my_tokens() {
                    Ok(toks) => self.my_tokens.on_loaded(toks.tokens),
                    Err(ApiError::NotTokenOwner) => self.my_tokens.on_unavailable(),
                    Err(_) => {}
                }
                if variant == "my-tokens-empty" {
                    self.my_tokens.tokens.clear();
                } else if variant == "my-tokens-limit" || variant == "my-tokens-limit-list" {
                    let now = chrono::Utc::now();
                    let mut i = 0;
                    while self.my_tokens.active_count(now) < robroz_contract::SELF_TOKEN_ACTIVE_MAX
                    {
                        i += 1;
                        let body = robroz_contract::CreateMyToken {
                            label: Some(format!("测试设备 {i}")),
                            expires_at: None,
                        };
                        match self.api.create_my_token(&body) {
                            Ok(mut created) => {
                                robroz_ui::cards::v049::zeroize_string(&mut created.token);
                                self.my_tokens.tokens.push(created.meta);
                            }
                            Err(_) => break,
                        }
                    }
                    if variant == "my-tokens-limit" {
                        self.my_tokens.create.open_fresh();
                        self.my_tokens.on_limit_reached();
                    }
                } else if variant == "my-tokens-revoke-current" {
                    self.my_tokens.ask_revoke("tok-admin-1");
                } else if variant == "my-tokens-dialog" {
                    self.my_tokens.plaintext_dialog =
                        Some(robroz_ui::cards::v049::PlaintextTokenDialog::new(
                            "tok-demo".into(),
                            Some("手机".into()),
                            "rbzu_FAKE_DO_NOT_USE_DEMO_SCREENSHOT_0002".into(),
                        ));
                }
                Task::none()
            }
            Some("bro-detail")
            | Some("bro-detail-owner")
            | Some("bro-detail-owner-delegation-on")
            | Some("bro-copy")
            | Some("bro-delete") => {
                let variant = std::env::var("ROBROZ_PAGE").unwrap_or_default();
                let bot_id = "bot-ada".to_string();
                self.avatar_bro = Some(bot_id.clone());
                self.page = Page::BroProfile;
                self.narrow_open = true;
                let mut d = robroz_ui::cards::v0411::BroDetailState::loading(bot_id.clone());
                if let Ok(det) = self.api.bro_detail(&bot_id) {
                    d.on_loaded(det);
                }
                if variant == "bro-detail-owner" || variant == "bro-detail-owner-delegation-on" {
                    d.screenshot_bottom = true;
                } else if variant == "bro-copy" {
                    d.open_copy_confirm(true);
                } else if variant == "bro-delete" {
                    d.open_delete_confirm(true);
                }
                self.bro_contacts.detail = Some(d);
                self.bro_runtimes.insert(
                    bot_id,
                    robroz_ui::cards::v048::BroRuntimeState {
                        isolation: robroz_contract::RuntimeIsolation::GroupShared,
                        accept_delegations_from_others: variant == "bro-detail-owner-delegation-on",
                        ..Default::default()
                    },
                );
                Task::none()
            }
            Some("bro-paused") => {
                let dm_id = self
                    .bros
                    .iter()
                    .find(|b| b.id == "bot-ada")
                    .and_then(|b| b.dm_group_id.clone())
                    .or_else(|| self.selected.clone())
                    .unwrap_or_else(|| "dm-bot-ada".into());
                self.selected = Some(dm_id.clone());
                self.page = Page::Group;
                self.narrow_open = true;
                self.bro_contacts
                    .on_bro_paused_409(dm_id, Some("bot-ada".into()), true);
                Task::none()
            }
            Some("bro-sidebar") => {
                self.setup_sidebar_screenshot();
                Task::none()
            }
            Some("delegation") => {
                self.selected = Some("g-site".into());
                self.page = Page::Group;
                self.narrow_open = true;
                Task::none()
            }
            Some("delegation-rejected") => {
                self.selected = Some("g-site".into());
                self.page = Page::Group;
                self.narrow_open = true;
                self.delegations
                    .upsert(robroz_ui::cards::v0413::DelegationItem {
                        id: "delegation:rejected-cy".into(),
                        parent_task_id: "t-hero".into(),
                        from_bot_id: "bot-ada".into(),
                        to_bot_id: "bot-cy".into(),
                        task_id: "t-rejected-cy".into(),
                        state: robroz_contract::TaskState::Queued,
                        brief: "整理首页移动端适配问题清单".into(),
                        rejected: true,
                    });
                Task::none()
            }
            Some("bro-canceled-task") => {
                self.page = Page::Tasks;
                self.narrow_open = true;
                let mut tasks = self
                    .api
                    .list_tasks(None, Some(50), None)
                    .map(|p| p.tasks)
                    .unwrap_or_default();
                tasks.insert(
                    0,
                    robroz_contract::CrossSessionTask {
                        id: "task-canceled-demo".into(),
                        group_id: "g-demo".into(),
                        group_name: "进度".into(),
                        is_dm: false,
                        assignee_bot_id: "bot-old".into(),
                        assignee_bot_name: "旧助手".into(),
                        prompt: "汇总上周接口变更记录".into(),
                        state: robroz_contract::TaskState::Done,
                        created_at: "2026-12-29T10:00:00Z".into(),
                        updated_at: "2026-12-29T10:05:00Z".into(),
                        deep_link: robroz_contract::task_deep_link("task-canceled-demo"),
                        canceled_reason: Some(robroz_contract::TASK_CANCELED_BRO_DELETED.into()),
                    },
                );
                self.tasks.tasks = tasks;
                self.tasks.loading = false;
                self.tasks.error = None;
                Task::none()
            }
            _ => Task::none(),
        }
    }

    /// Initialize or restore the sidebar screenshot fixture. Loading `me` and
    /// `bros` may both call this, and a stale `bros` response can replace the
    /// local list after the fake host has created the hidden bot.
    fn setup_sidebar_screenshot(&mut self) {
        self.page = Page::Group;
        self.narrow_open = false;
        // Store the preset in the fake host so async preference loads
        // return the same pin/hide settings.
        let mut presets = vec![robroz_contract::BroPrefs {
            bot_id: "bot-ada".into(),
            pinned: true,
            hidden: false,
        }];
        // Reuse the bot already stored in the fake host instead of creating
        // another one when an asynchronous load dropped it locally.
        if let Ok(host_bros) = self.api.bros() {
            for b in host_bros {
                if b.name == "隐藏助手"
                    && b.id.starts_with("fake-bro-")
                    && !self.bros.iter().any(|local| local.id == b.id)
                {
                    self.bros.push(b);
                }
            }
        }
        let existing = self.bros.iter().find(|b| {
            b.id != "bot-ada"
                && b.dm_group_id
                    .as_deref()
                    .is_some_and(|dm| self.convs.get(dm).is_some())
        });
        let hidden_id = if let Some(other) = existing {
            Some(other.id.clone())
        } else if let Ok(created) = self.api.create_bro(Some("隐藏助手"), None) {
            if let Some(dm) = created.dm_group_id.clone() {
                self.convs.upsert(&dm, &created.name, true);
                self.convs.set_flags(&dm, true, None);
            }
            let id = created.id.clone();
            self.bros.push(created);
            Some(id)
        } else {
            None
        };
        if let Some(oid) = hidden_id {
            presets.push(robroz_contract::BroPrefs {
                bot_id: oid,
                pinned: false,
                hidden: true,
            });
        }
        for p in presets {
            let body = robroz_contract::PatchBroPrefs {
                pinned: Some(p.pinned),
                hidden: Some(p.hidden),
            };
            let _ = self.api.patch_bro_prefs(&p.bot_id, &body);
            self.bro_contacts.apply_prefs(p);
        }
        let _ = self.api.pause_bro("bot-ada");
        self.bro_contacts.set_paused("bot-ada", true);
    }

    fn dm_bro(&self, group: &str) -> Option<&Bro> {
        self.bros
            .iter()
            .find(|b| b.dm_group_id.as_deref() == Some(group))
    }

    /// Click on a bro DM's name: edit it in place.
    fn start_rename(&mut self) -> Task<Message> {
        let Some(group) = self.selected.clone() else {
            return Task::none();
        };
        let Some(bro) = self.dm_bro(&group) else {
            return Task::none();
        };
        self.rename = Some((group, bro.name.clone()));
        self.rename_note = None;
        iced::widget::operation::focus(view::RENAME_INPUT)
    }

    fn save_rename(&mut self) -> Task<Message> {
        if self.renaming {
            return Task::none();
        }
        let Some((group, draft)) = self.rename.clone() else {
            return Task::none();
        };
        let Some(bro) = self.dm_bro(&group).cloned() else {
            self.rename = None;
            return Task::none();
        };
        if draft.trim() == bro.name {
            self.rename = None;
            return Task::none();
        }
        self.renaming = true;
        Task::perform(
            call(&self.api, move |api| api.rename_bro(&bro.id, &draft)),
            move |result| Message::Renamed {
                group: group.clone(),
                result,
            },
        )
    }

    /// Composer: one `/say`; the host stores it and picks the bro, if any.
    fn send(&mut self) -> Task<Message> {
        if self.sending {
            return Task::none();
        }
        let Some(group) = self.selected.clone() else {
            return Task::none();
        };
        let draft = self.drafts.get(&group).cloned().unwrap_or_default();
        let body = draft.trim().to_string();
        if body.is_empty() {
            return Task::none();
        }
        self.sending = true;
        let g = group.clone();
        let append_task_id = self
            .append_target
            .get(&group)
            .map(|(task_id, _)| task_id.clone());
        let image_ids = self
            .composer_images
            .get(&group)
            .map(ComposerImages::ids)
            .unwrap_or_default();
        if let Some(strip) = self.composer_images.get_mut(&group) {
            strip.clear();
        }
        let job = call(&self.api, move |api| {
            if !image_ids.is_empty() {
                api.say_with_images(&g, &body, &image_ids, append_task_id.as_deref())
            } else {
                api.say_append(&g, &body, append_task_id.as_deref())
            }
        });
        Task::perform(job, move |result| Message::Sent {
            group: group.clone(),
            result,
        })
    }

    fn apply_event(&mut self, group: String, event: &Event) {
        self.apply_event_with(group, event, None);
    }

    fn apply_event_with(&mut self, group: String, event: &Event, extras: Option<&ApprovalExtras>) {
        // Settings-page rule cards never belong in a chat, stream or unread.
        if event_decode::is_settings_approval(event) {
            self.sync_review_pending(event, extras);
            return;
        }
        // v0.4 `queue` / `handoff`: no card yet, and the list must not move.
        if event_decode::is_ignored_v04_event(event) {
            return;
        }
        if let Event::Status { task_id, state, .. } = event {
            self.delegations.sync_task_state(task_id, *state);
        }
        // A confirm card answered anywhere (chat, page, another device, or a
        // forgotten pending memory) moves its entry on the 记忆 page too.
        if let Event::Confirm {
            memory_id: Some(memory),
            decision: Some(d),
            ..
        } = event
        {
            self.memories
                .answered(memory, *d == ApprovalDecision::Approved);
        }
        if let Event::Confirm {
            subject: ConfirmSubject::Skill,
            slug: Some(slug),
            decision: Some(d),
            ..
        } = event
        {
            self.skills.answered(slug, *d == ApprovalDecision::Approved);
        }
        // Newest change time wins the list preview; a tie goes to the
        // outcome (see `model::preview_wins`), not to arrival order.
        let at = change_time(event);
        let shown = self.previews.offer(
            &group,
            event,
            self.me.as_ref().map(|m| m.id.as_str()),
            status_owner_id(&self.bros, event),
        );
        self.convs.touch(&group, shown, Some(at));
        self.feeds
            .entry(group)
            .or_default()
            .apply_with(event, extras);
        // A 409 note ("refreshing") goes once the answered card arrives.
        let answered = match event {
            Event::Choice {
                id,
                answered_at: Some(_),
                ..
            }
            | Event::Approval {
                id,
                decision: Some(_),
                ..
            }
            | Event::Confirm {
                id,
                decision: Some(_),
                ..
            } => Some(id),
            _ => None,
        };
        if let Some(ui) = answered.and_then(|id| self.ui.get_mut(id)) {
            if matches!(
                ui.note,
                Some(
                    Note::AlreadyAnswered
                        | Note::AlreadyDecided
                        | Note::Settled
                        | Note::OnlyOwner(_)
                )
            ) {
                ui.note = None;
            }
        }
        self.sync_review_pending(event, extras);
    }

    /// Keep the settings-page confirm card in sync if this event is for it.
    fn sync_review_pending(&mut self, event: &Event, extras: Option<&ApprovalExtras>) {
        let Some(card) = ApprovalCard::from_event_with(event, extras) else {
            return;
        };
        if !self.review_rules.has_pending(&card.id) {
            return;
        }
        match card.state {
            ApprovalState::Expired { at } => self.review_rules.expire_pending_id(&card.id, at),
            ApprovalState::Approved { .. } | ApprovalState::Denied { .. } => {
                self.review_rules.finish_pending_id(&card.id);
            }
            ApprovalState::Pending | ApprovalState::NeedsOwner => {
                self.review_rules.set_pending_state(&card.id, card.state);
            }
        }
    }

    fn refresh_review_rules(&self) -> Task<Message> {
        Task::perform(
            call(&self.api, |api| {
                let rules = api.review_rules()?;
                let pending = api.pending_review_rules()?;
                Ok((rules, pending))
            }),
            Message::ReviewRulesLoaded,
        )
    }

    fn poll(&mut self) -> Task<Message> {
        if self.in_flight || !self.loaded || !self.has_more {
            return Task::none();
        }
        self.in_flight = true;
        let poll = blocking(&self.source, |s| {
            s.poll().map(|events| Polled {
                events,
                cards: s.poll_cards(),
                delegations: s.poll_delegations(),
                has_more: s.has_more(),
            })
        });
        Task::perform(poll, Message::Polled)
    }

    /// The card with this id and the group it is in.
    fn load_component_images(&mut self) -> Task<Message> {
        let mut wanted = Vec::new();
        for feed in self.feeds.values() {
            for (row, _) in feed.items() {
                if let model::Row::Component(card) = row {
                    wanted.extend(card.images());
                }
            }
        }
        if let Some(drawer) = &self.thread {
            for card in &drawer.components {
                wanted.extend(card.images());
            }
        }
        let mut tasks = Vec::new();
        for (image_id, url) in wanted {
            if !self.component_images_requested.insert(image_id.clone()) {
                continue;
            }
            let parts: Vec<&str> = url.trim_start_matches('/').split('/').collect();
            let group_id = parts.get(2).copied().unwrap_or("").to_string();
            let attachment = parts
                .last()
                .copied()
                .unwrap_or(image_id.as_str())
                .to_string();
            let job = call(&self.api, move |api| {
                api.fetch_group_image(&group_id, &attachment)
                    .map_err(|e| e.reason())
            });
            let id = image_id.clone();
            tasks.push(Task::perform(job, move |result| {
                Message::ComponentImageFetched {
                    image_id: id.clone(),
                    result,
                }
            }));
        }
        Task::batch(tasks)
    }

    fn group_of_component(&self, id: &str) -> Option<String> {
        self.feeds.iter().find_map(|(g, f)| {
            f.items()
                .any(|(row, _)| matches!(row, model::Row::Component(c) if c.id == id))
                .then(|| g.clone())
        })
    }

    fn find_card(&self, id: &str) -> Option<(String, Card)> {
        self.feeds
            .iter()
            .find_map(|(g, f)| f.card(id).map(|c| (g.clone(), c.clone())))
    }

    fn set_card(&mut self, group: &str, card: Card) {
        self.feeds
            .entry(group.to_string())
            .or_default()
            .apply_card(card);
    }

    fn load_routines(&self) -> Task<Message> {
        let groups: Vec<String> = self.groups.iter().map(|g| g.id.clone()).collect();
        let job = call(&self.api, move |api| {
            let mut all = Vec::new();
            for g in groups {
                all.extend(api.schedules(&g)?);
            }
            Ok(all)
        });
        Task::perform(job, Message::RoutinesLoaded)
    }

    fn load_memories(&mut self) -> Task<Message> {
        self.sync_memory_bros();
        Task::batch([
            Task::perform(
                call(&self.api, |api| api.memories()),
                Message::MemoriesLoaded,
            ),
            self.load_bros(),
        ])
    }

    /// Bro names for 「只给 …」 and the new-memory scope choices.
    fn sync_memory_bros(&mut self) {
        self.memories.bros = self
            .bros
            .iter()
            .map(|b| (b.id.clone(), b.name.clone()))
            .collect();
    }

    fn load_skills(&mut self) -> Task<Message> {
        self.sync_skill_context();
        let groups = self.skills.begin_enable_loads();
        let mut tasks = vec![
            Task::perform(call(&self.api, |api| api.skills()), Message::SkillsLoaded),
            self.load_bros(),
        ];
        tasks.extend(groups.into_iter().map(|g| self.fetch_group_skills(g)));
        Task::batch(tasks)
    }

    fn fetch_group_skills(&self, group: String) -> Task<Message> {
        let key = group.clone();
        let job = call(&self.api, move |api| api.group_skills(&key));
        Task::perform(job, move |result| Message::GroupSkillsLoaded {
            group,
            result,
        })
    }

    /// Fetch enable lists for chats that have not been asked yet.
    fn ensure_group_skill_fetches(&mut self) -> Task<Message> {
        self.sync_skill_context();
        let groups = self.skills.take_groups_to_load();
        Task::batch(groups.into_iter().map(|g| self.fetch_group_skills(g)))
    }

    /// Bro names and chats for the 技能 page (scope labels and toggles).
    fn sync_skill_context(&mut self) {
        self.skills.bros = self
            .bros
            .iter()
            .map(|b| (b.id.clone(), b.name.clone()))
            .collect();
        self.skills.chats = self
            .convs
            .rows()
            .iter()
            .map(|c| (c.group_id.clone(), c.name.clone()))
            .collect();
    }

    fn load_mcp(&mut self) -> Task<Message> {
        self.sync_mcp_context();
        let groups = self.mcp.begin_enable_loads();
        let mut tasks = vec![Task::perform(
            call(&self.api, |api| api.mcp_servers()),
            Message::McpLoaded,
        )];
        tasks.extend(groups.into_iter().map(|g| self.fetch_group_mcp(g)));
        Task::batch(tasks)
    }

    fn fetch_group_mcp(&self, group: String) -> Task<Message> {
        let key = group.clone();
        let job = call(&self.api, move |api| api.group_mcp(&key));
        Task::perform(job, move |result| Message::GroupMcpLoaded { group, result })
    }

    fn ensure_group_mcp_fetches(&mut self) -> Task<Message> {
        self.sync_mcp_context();
        let groups = self.mcp.take_groups_to_load();
        Task::batch(groups.into_iter().map(|g| self.fetch_group_mcp(g)))
    }

    fn sync_mcp_context(&mut self) {
        self.mcp.chats = self
            .convs
            .rows()
            .iter()
            .map(|c| (c.group_id.clone(), c.name.clone()))
            .collect();
    }

    fn fetch_mcp_tools(&self, id: String) -> Task<Message> {
        let key = id.clone();
        let job = call(&self.api, move |api| api.mcp_tools(&key));
        Task::perform(job, move |result| Message::McpToolsLoaded { id, result })
    }

    fn test_mcp(&self, id: String) -> Task<Message> {
        let key = id.clone();
        let job = call(&self.api, move |api| api.test_mcp_server(&key));
        Task::perform(job, move |result| Message::McpTested { id, result })
    }

    fn on_mcp_action(&mut self, action: Action) -> Task<Message> {
        let book = &mut self.mcp;
        match action {
            Action::McpAddOpen => book.open_add(),
            Action::McpFormClose => book.close_form(),
            Action::McpFormName { text } => {
                if let Some(f) = book.form_mut() {
                    f.name = text;
                }
            }
            Action::McpFormTransport { http } => {
                if let Some(f) = book.form_mut() {
                    f.transport = if http {
                        mcp::Transport::Http
                    } else {
                        mcp::Transport::Stdio
                    };
                }
            }
            Action::McpFormCommand { text } => {
                if let Some(f) = book.form_mut() {
                    f.command = text;
                }
            }
            Action::McpFormArgs { text } => {
                if let Some(f) = book.form_mut() {
                    f.args = text;
                }
            }
            Action::McpFormUrl { text } => {
                if let Some(f) = book.form_mut() {
                    f.url = text;
                }
            }
            Action::McpSecretName { index, text } => {
                if let Some(f) = book.form_mut() {
                    if let Some(s) = f.secrets.get_mut(index) {
                        s.name = text;
                    }
                }
            }
            Action::McpSecretPlacement { index, header } => {
                if let Some(f) = book.form_mut() {
                    if let Some(s) = f.secrets.get_mut(index) {
                        s.placement = if header {
                            robroz_contract::McpSecretIn::Header
                        } else {
                            robroz_contract::McpSecretIn::Env
                        };
                    }
                }
            }
            Action::McpSecretKey { index, text } => {
                if let Some(f) = book.form_mut() {
                    if let Some(s) = f.secrets.get_mut(index) {
                        s.key.draft = text;
                    }
                }
            }
            Action::McpSecretClear { index } => {
                if let Some(f) = book.form_mut() {
                    if let Some(s) = f.secrets.get_mut(index) {
                        s.key.clear();
                    }
                }
            }
            Action::McpSecretCancel { index } => {
                if let Some(f) = book.form_mut() {
                    if let Some(s) = f.secrets.get_mut(index) {
                        s.key.cancel();
                    }
                }
            }
            Action::McpSecretAdd => book.add_secret(),
            Action::McpSecretRemove { index } => {
                if let Some(f) = book.form_mut() {
                    if index < f.secrets.len() {
                        f.secrets.remove(index);
                    }
                }
            }
            Action::McpSave => {
                let Some(save) = book.save_to_send() else {
                    return Task::none();
                };
                let job = call(&self.api, move |api| {
                    if save.id.is_some() {
                        api.update_mcp_server(&save)
                    } else {
                        api.create_mcp_server(&save)
                    }
                });
                return Task::perform(job, move |result| Message::McpSaved { result });
            }
            Action::McpEdit { id } => book.start_edit(&id),
            Action::McpOpen { id } => {
                if book.open_server(&id) {
                    return self.fetch_mcp_tools(id);
                }
            }
            Action::McpDeleteAsk { id } => book.ask_delete(&id),
            Action::McpDeleteCancel => book.cancel_delete(),
            Action::McpDeleteConfirm => {
                let Some(id) = book.delete_to_send() else {
                    return Task::none();
                };
                let key = id.clone();
                let job = call(&self.api, move |api| api.delete_mcp_server(&key));
                return Task::perform(job, move |result| Message::McpDeleted {
                    id: id.clone(),
                    result,
                });
            }
            Action::McpToggleEnabled { id } => {
                let Some(on) = book.toggle_enabled_to_send(&id) else {
                    return Task::none();
                };
                let key = id.clone();
                let job = call(&self.api, move |api| api.set_mcp_enabled(&key, on));
                return Task::perform(job, move |result| Message::McpEnabled {
                    id: id.clone(),
                    result,
                    connect: false,
                });
            }
            Action::McpConnect { id } => match book.connect_to_send(&id) {
                Some(mcp::ConnectStep::Enable) => {
                    let key = id.clone();
                    let job = call(&self.api, move |api| api.set_mcp_enabled(&key, true));
                    return Task::perform(job, move |result| Message::McpEnabled {
                        id: id.clone(),
                        result,
                        connect: true,
                    });
                }
                Some(mcp::ConnectStep::Test) => return self.test_mcp(id),
                None => {}
            },
            Action::McpFilter { filter } => book.set_filter(filter),
            Action::McpToggleGroup { id, group } => {
                let Some(on) = book.toggle_group_to_send(&id, &group) else {
                    return Task::none();
                };
                let (sid, gid) = (id.clone(), group.clone());
                let job = call(&self.api, move |api| api.set_group_mcp(&gid, &sid, on));
                return Task::perform(job, move |result| Message::McpGroupToggled {
                    id: id.clone(),
                    group: group.clone(),
                    on,
                    result,
                });
            }
            Action::McpApproveCommand { id } => {
                let Some(key) = book.approve_command_to_send(&id) else {
                    return Task::none();
                };
                let job = call(&self.api, move |api| api.approve_mcp_command(&key));
                return Task::perform(job, move |result| Message::McpCommandApproved {
                    id: id.clone(),
                    result,
                });
            }
            Action::McpCancelCommand { id } => book.cancel_command_prompt(&id),
            _ => {}
        }
        Task::none()
    }

    /// Copy the about-page draft box from the open add form or edit.
    fn load_about_draft(&mut self) {
        let text = if let Some((_, draft)) = &self.memories.editing {
            draft.clone()
        } else if let Some(new) = &self.memories.adding {
            new.text.clone()
        } else {
            String::new()
        };
        self.about_draft = iced::widget::text_editor::Content::with_text(&text);
    }

    fn on_memory_action(&mut self, action: Action) -> Task<Message> {
        let book = &mut self.memories;
        match action {
            Action::MemoryScopeFilterSet { filter } => book.set_scope_filter(filter),
            Action::MemoryAddOpen => book.open_add(),
            Action::AboutAddOpen { shared } => {
                book.open_add_about(shared);
                self.load_about_draft();
                return Task::none();
            }
            Action::AboutEditor(edit) => {
                self.about_draft.perform(edit);
                let text = self.about_draft.text();
                let book = &mut self.memories;
                if let Some((_, draft)) = &mut book.editing {
                    *draft = text;
                } else if let Some(new) = &mut book.adding {
                    new.text = text;
                }
                return Task::none();
            }
            Action::MemoryAddClose => {
                book.close_add();
                self.about_draft = iced::widget::text_editor::Content::new();
                return Task::none();
            }
            Action::MemoryAddText { text } => {
                if let Some(new) = &mut book.adding {
                    new.text = text;
                }
            }
            Action::MemoryAddScope { scope } => {
                if let Some(new) = &mut book.adding {
                    new.scope = Some(scope);
                }
            }
            Action::MemoryAddKind { kind } => {
                if let Some(new) = &mut book.adding {
                    new.kind = kind;
                }
            }
            Action::MemoryAddSave => {
                if book.busy {
                    return Task::none();
                }
                let Some(new) = book.add_to_send() else {
                    return Task::none();
                };
                book.busy = true;
                let scope = new.scope.clone().unwrap_or_default();
                let job = call(&self.api, move |api| {
                    api.create_memory(&scope, new.kind, &new.text)
                });
                return Task::perform(job, |result| Message::MemorySaved { id: None, result });
            }
            Action::MemoryEdit { id } => {
                book.start_edit(&id);
                self.load_about_draft();
                return Task::none();
            }
            Action::MemoryEditText { text } => book.edit_text(text),
            Action::MemoryEditCancel => {
                book.cancel_edit();
                self.about_draft = iced::widget::text_editor::Content::new();
                return Task::none();
            }
            Action::MemoryEditSave => {
                if book.busy {
                    return Task::none();
                }
                let Some((id, text)) = book.edit_to_save() else {
                    return Task::none();
                };
                book.busy = true;
                let mid = id.clone();
                let job = call(&self.api, move |api| api.update_memory(&mid, &text));
                return Task::perform(job, move |result| Message::MemorySaved {
                    id: Some(id.clone()),
                    result,
                });
            }
            Action::MemoryDecide { id, keep } => {
                let Some(card) = book.decide_to_send(&id) else {
                    return Task::none();
                };
                let job = call(&self.api, move |api| api.decide(&card, keep));
                return Task::perform(job, move |result| Message::MemoryDecided {
                    id: id.clone(),
                    keep,
                    result,
                });
            }
            Action::MemoryForgetAsk { id } => book.ask_forget(&id),
            Action::MemoryForgetCancel => book.cancel_forget(),
            Action::MemoryForgetConfirm => {
                if book.busy {
                    return Task::none();
                }
                let Some(id) = book.forget_to_send() else {
                    return Task::none();
                };
                book.busy = true;
                let rid = id.clone();
                let job = call(&self.api, move |api| api.forget_memory(&rid));
                return Task::perform(job, move |result| Message::MemoryForgot {
                    id: id.clone(),
                    result,
                });
            }
            _ => {}
        }
        Task::none()
    }

    fn on_skill_action(&mut self, action: Action) -> Task<Message> {
        let book = &mut self.skills;
        match action {
            Action::SkillAddOpen => book.open_add(),
            Action::SkillAddClose => book.close_add(),
            Action::SkillAddSlug { text } => {
                if let Some(new) = &mut book.adding {
                    new.slug = text;
                }
            }
            Action::SkillAddTitle { text } => {
                if let Some(new) = &mut book.adding {
                    new.title = text;
                }
            }
            Action::SkillAddInstruction { text } => {
                if let Some(new) = &mut book.adding {
                    new.instruction = text;
                }
            }
            Action::SkillAddScope { scope } => {
                if let Some(new) = &mut book.adding {
                    new.scope = Some(scope);
                }
            }
            Action::SkillAddSave => {
                if book.busy {
                    return Task::none();
                }
                let Some(new) = book.add_to_send() else {
                    return Task::none();
                };
                book.busy = true;
                let scope = new.scope.clone().unwrap_or_default();
                let job = call(&self.api, move |api| {
                    api.create_skill(&scope, &new.slug, &new.title, &new.instruction)
                });
                return Task::perform(job, |result| Message::SkillSaved { slug: None, result });
            }
            Action::SkillEdit { slug } => book.start_edit(&slug),
            Action::SkillEditTitle { text } => book.edit_title(text),
            Action::SkillEditInstruction { text } => book.edit_instruction(text),
            Action::SkillEditCancel => book.cancel_edit(),
            Action::SkillEditSave => {
                if book.busy {
                    return Task::none();
                }
                let Some((slug, title, instruction)) = book.edit_to_save() else {
                    return Task::none();
                };
                book.busy = true;
                let key = slug.clone();
                let job = call(&self.api, move |api| {
                    api.update_skill(&key, &title, &instruction)
                });
                return Task::perform(job, move |result| Message::SkillSaved {
                    slug: Some(slug.clone()),
                    result,
                });
            }
            Action::SkillDecide { slug, keep } => {
                let Some(card) = book.decide_to_send(&slug) else {
                    return Task::none();
                };
                let job = call(&self.api, move |api| api.decide(&card, keep));
                return Task::perform(job, move |result| Message::SkillDecided {
                    slug: slug.clone(),
                    keep,
                    result,
                });
            }
            Action::SkillDeleteAsk { slug } => book.ask_delete(&slug),
            Action::SkillDeleteCancel => book.cancel_delete(),
            Action::SkillDeleteConfirm => {
                if book.busy {
                    return Task::none();
                }
                let Some(slug) = book.delete_to_send() else {
                    return Task::none();
                };
                book.busy = true;
                let key = slug.clone();
                let job = call(&self.api, move |api| api.forget_skill(&key));
                return Task::perform(job, move |result| Message::SkillForgot {
                    slug: slug.clone(),
                    result,
                });
            }
            Action::SkillToggleInstruction { slug } => book.toggle_instruction(&slug),
            Action::SkillScriptAddOpen { slug } => book.open_add_script(&slug),
            Action::SkillScriptAddClose => book.close_add_script(),
            Action::SkillScriptAddName { text } => {
                if let Some(d) = book.adding_script.as_mut() {
                    d.name = text;
                }
            }
            Action::SkillScriptAddRuntime { runtime } => {
                if let Some(d) = book.adding_script.as_mut() {
                    d.runtime = runtime;
                }
            }
            Action::SkillScriptAddContent { text } => {
                if let Some(d) = book.adding_script.as_mut() {
                    d.content = text;
                }
            }
            Action::SkillScriptAddSave => {
                let Some(draft) = book.script_to_send() else {
                    return Task::none();
                };
                book.busy = true;
                let slug = draft.skill_slug.clone();
                let name = draft.name.clone();
                let body = robroz_contract::UpsertSkillScript {
                    runtime: draft.runtime,
                    content: draft.content,
                };
                let s = slug.clone();
                let job = call(&self.api, move |api| {
                    api.upsert_skill_script(&s, &name, &body)
                });
                return Task::perform(job, move |result| Message::SkillScriptSaved {
                    slug: slug.clone(),
                    result,
                });
            }
            Action::SkillScriptCopySha { slug, name, sha256 } => {
                book.mark_sha_copied(&slug, &name);
                return iced::clipboard::write(sha256);
            }
            Action::SkillScriptDeleteAsk { slug, name } => book.ask_delete_script(&slug, &name),
            Action::SkillScriptDeleteCancel => book.cancel_delete_script(),
            Action::SkillScriptDeleteConfirm => {
                let Some((slug, name)) = book.confirm_delete_script.clone() else {
                    return Task::none();
                };
                book.busy = true;
                let (s, n) = (slug.clone(), name.clone());
                let job = call(&self.api, move |api| api.delete_skill_script(&s, &n));
                return Task::perform(job, move |result| Message::SkillScriptDeleted {
                    slug: slug.clone(),
                    name: name.clone(),
                    result,
                });
            }
            Action::SkillToggleGroup { slug, group } => {
                let Some(on) = book.toggle_to_send(&slug, &group) else {
                    return Task::none();
                };
                let (s, g) = (slug.clone(), group.clone());
                let job = call(&self.api, move |api| api.set_skill_enabled(&g, &s, on));
                return Task::perform(job, move |result| Message::SkillToggled {
                    slug: slug.clone(),
                    group: group.clone(),
                    on,
                    result,
                });
            }
            _ => {}
        }
        Task::none()
    }

    fn on_search_action(&mut self, action: Action) -> Task<Message> {
        let page = &mut self.search;
        match action {
            Action::SearchPick { provider } => page.pick(provider),
            Action::SearchUrl { text } => page.url = text,
            Action::SearchKey { text } => page.key.draft = text,
            Action::SearchClearKey => page.clear_key(),
            Action::SearchCancelKey => page.cancel_key(),
            Action::SearchSave => {
                if page.busy {
                    return Task::none();
                }
                let Some(put) = page.to_send() else {
                    return Task::none();
                };
                page.busy = true;
                page.test = None;
                return Task::perform(
                    call(&self.api, move |api| api.put_search(&put)),
                    Message::SearchSaved,
                );
            }
            _ => {}
        }
        Task::none()
    }

    fn on_review_action(&mut self, action: Action) -> Task<Message> {
        let page = &mut self.review_rules;
        match action {
            Action::ReviewDraft { text } => page.set_draft(text),
            Action::ReviewAdd => {
                if page.locked() {
                    return Task::none();
                }
                let Some(text) = page.to_add() else {
                    return Task::none();
                };
                page.begin_add(text.clone());
                return Task::perform(
                    call(&self.api, move |api| {
                        let id = api.propose_review_rule(&text)?;
                        api.approval(&id)
                    }),
                    Message::ReviewRuleProposed,
                );
            }
            Action::ReviewDelete { id } => {
                if page.locked() {
                    return Task::none();
                }
                let Some(text) = page
                    .rules
                    .as_ref()
                    .and_then(|rules| rules.iter().find(|r| r.id == id))
                    .map(|r| r.text.clone())
                else {
                    return Task::none();
                };
                page.begin_delete(id.clone(), text);
                return Task::perform(
                    call(&self.api, move |api| {
                        let id = api.propose_delete_review_rule(&id)?;
                        api.approval(&id)
                    }),
                    Message::ReviewRuleProposed,
                );
            }
            _ => {}
        }
        Task::none()
    }

    fn on_model_action(&mut self, action: Action) -> Task<Message> {
        let page = &mut self.model_settings;
        match action {
            Action::ModelPick { preset } => {
                if page.busy {
                    return Task::none();
                }
                page.pick(preset);
            }
            Action::ModelUrl { text } => page.set_url(text),
            Action::ModelName { text } => page.set_model(text),
            Action::ModelKey { text } => page.key.draft = text,
            Action::ModelClearKey => {
                if !page.busy {
                    page.clear_key();
                }
            }
            Action::ModelCancelKey => page.cancel_key(),
            Action::ModelSave => {
                if page.busy {
                    return Task::none();
                }
                let Some(put) = page.to_send() else {
                    return Task::none();
                };
                page.busy = true;
                page.test = None;
                return Task::perform(
                    call(&self.api, move |api| api.put_model(&put)),
                    Message::ModelSaved,
                );
            }
            _ => {}
        }
        Task::none()
    }

    fn on_action(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::MemoryScopeFilterSet { .. }
            | Action::MemoryAddOpen
            | Action::MemoryAddClose
            | Action::MemoryAddText { .. }
            | Action::MemoryAddScope { .. }
            | Action::MemoryAddKind { .. }
            | Action::MemoryAddSave
            | Action::MemoryEdit { .. }
            | Action::MemoryEditText { .. }
            | Action::MemoryEditSave
            | Action::MemoryEditCancel
            | Action::MemoryForgetAsk { .. }
            | Action::MemoryForgetConfirm
            | Action::MemoryForgetCancel
            | Action::AboutAddOpen { .. }
            | Action::AboutEditor(..)
            | Action::MemoryDecide { .. } => self.on_memory_action(action),
            Action::SkillAddOpen
            | Action::SkillAddClose
            | Action::SkillAddSlug { .. }
            | Action::SkillAddTitle { .. }
            | Action::SkillAddInstruction { .. }
            | Action::SkillAddScope { .. }
            | Action::SkillAddSave
            | Action::SkillEdit { .. }
            | Action::SkillEditTitle { .. }
            | Action::SkillEditInstruction { .. }
            | Action::SkillEditSave
            | Action::SkillEditCancel
            | Action::SkillDeleteAsk { .. }
            | Action::SkillDeleteConfirm
            | Action::SkillDeleteCancel
            | Action::SkillDecide { .. }
            | Action::SkillToggleInstruction { .. }
            | Action::SkillToggleGroup { .. }
            | Action::SkillScriptAddOpen { .. }
            | Action::SkillScriptAddClose
            | Action::SkillScriptAddName { .. }
            | Action::SkillScriptAddRuntime { .. }
            | Action::SkillScriptAddContent { .. }
            | Action::SkillScriptAddSave
            | Action::SkillScriptCopySha { .. }
            | Action::SkillScriptDeleteAsk { .. }
            | Action::SkillScriptDeleteCancel
            | Action::SkillScriptDeleteConfirm => self.on_skill_action(action),
            Action::McpAddOpen
            | Action::McpFormClose
            | Action::McpFormName { .. }
            | Action::McpFormTransport { .. }
            | Action::McpFormCommand { .. }
            | Action::McpFormArgs { .. }
            | Action::McpFormUrl { .. }
            | Action::McpSecretName { .. }
            | Action::McpSecretPlacement { .. }
            | Action::McpSecretKey { .. }
            | Action::McpSecretClear { .. }
            | Action::McpSecretCancel { .. }
            | Action::McpSecretAdd
            | Action::McpSecretRemove { .. }
            | Action::McpSave
            | Action::McpEdit { .. }
            | Action::McpOpen { .. }
            | Action::McpDeleteAsk { .. }
            | Action::McpDeleteConfirm
            | Action::McpDeleteCancel
            | Action::McpToggleEnabled { .. }
            | Action::McpToggleGroup { .. }
            | Action::McpApproveCommand { .. }
            | Action::McpCancelCommand { .. }
            | Action::McpConnect { .. }
            | Action::McpFilter { .. } => self.on_mcp_action(action),
            Action::SearchPick { .. }
            | Action::SearchUrl { .. }
            | Action::SearchKey { .. }
            | Action::SearchClearKey
            | Action::SearchCancelKey
            | Action::SearchSave => self.on_search_action(action),

            Action::ReviewDraft { .. } | Action::ReviewAdd | Action::ReviewDelete { .. } => {
                self.on_review_action(action)
            }
            Action::ModelPick { .. }
            | Action::ModelUrl { .. }
            | Action::ModelName { .. }
            | Action::ModelKey { .. }
            | Action::ModelClearKey
            | Action::ModelCancelKey
            | Action::ModelSave => self.on_model_action(action),

            Action::ToggleInstruction { card } => {
                let ui = self.ui.entry(card).or_default();
                ui.more_open = !ui.more_open;
                Task::none()
            }
            Action::UnfoldConfirms { task } => {
                self.unfolded.insert(task);
                Task::none()
            }
            Action::Choose { card, option } => {
                let Some((_, Card::Choice(c))) = self.find_card(&card) else {
                    return Task::none();
                };
                let ui = self.ui.entry(card.clone()).or_default();
                let Some(ids) = ui.begin_choice(&c, Some(&option)) else {
                    return Task::none();
                };
                self.send_choice(card, ids)
            }
            Action::TogglePick { card, option } => {
                if let Some((_, Card::Choice(c))) = self.find_card(&card) {
                    self.ui.entry(card).or_default().toggle_pick(&c, &option);
                }
                Task::none()
            }
            Action::ConfirmChoice { card } => {
                let Some((_, Card::Choice(c))) = self.find_card(&card) else {
                    return Task::none();
                };
                let ui = self.ui.entry(card.clone()).or_default();
                let Some(ids) = ui.begin_choice(&c, None) else {
                    return Task::none();
                };
                self.send_choice(card, ids)
            }
            Action::OpenApproval { group, card } => {
                // Open the group, then (once it is on screen) scroll to the
                // card and flash its stroke.
                let open = self.open_chat(group);
                let jump = Task::perform(tokio_sleep(Duration::from_millis(80)), move |_| {
                    Message::JumpTo(card.clone())
                });
                Task::batch([open, jump])
            }
            Action::Decide { card, approve } => {
                if !self.ui.entry(card.clone()).or_default().begin_action() {
                    return Task::none();
                }
                if self.review_rules.has_pending(&card) {
                    self.review_rules.busy = true;
                }
                let id = card.clone();
                let job = call(&self.api, move |api| api.decide(&id, approve));
                Task::perform(job, move |result| Message::Decided {
                    card: card.clone(),
                    approve,
                    result,
                })
            }
            // Drafts are phase 2: the button is not drawn against a real host,
            // and a stray action is dropped rather than sent to a 404.
            Action::SendDraft { .. } | Action::EditDraftInDm { .. } if !self.caps.draft_actions => {
                Task::none()
            }
            Action::SendDraft { card } => {
                if !self.ui.entry(card.clone()).or_default().begin_action() {
                    return Task::none();
                }
                let id = card.clone();
                let job = call(&self.api, move |api| api.send_draft(&id));
                Task::perform(job, move |result| Message::Acted {
                    card: format!(">{card}"),
                    result,
                })
            }
            // Opening a bot's DM is not wired yet; this only logs.
            Action::EditDraftInDm { card } => {
                eprintln!("修改: open DM with draft {card} (not wired yet)");
                Task::none()
            }
            Action::TakeOver { card } => {
                eprintln!("去私聊接管: card {card} (not wired yet)");
                Task::none()
            }
            Action::ToggleBotName { card } => {
                if let Some(g) = &mut self.gallery {
                    g.toggle_name(&card);
                }
                let ui = self.ui.entry(card).or_default();
                ui.name_expanded = !ui.name_expanded;
                Task::none()
            }
            Action::OpenChat { group } => self.open_chat(group),
            Action::ImagePick => {
                let Some(group_id) = self.selected.clone() else {
                    return Task::none();
                };
                let paths = pick_image_files();
                if !paths.is_empty() {
                    let mut tasks = Vec::new();
                    let strip = self.composer_images.entry(group_id.clone()).or_default();
                    for path in paths {
                        let ext = path
                            .extension()
                            .and_then(|e| e.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        let mime = match ext.as_str() {
                            "png" => "image/png",
                            "jpg" | "jpeg" => "image/jpeg",
                            "webp" => "image/webp",
                            "gif" => "image/gif",
                            _ => "application/octet-stream",
                        };
                        let Ok(bytes) = std::fs::read(&path) else {
                            continue;
                        };
                        if strip.validate_candidate(mime, bytes.len()).is_err() {
                            break;
                        }
                        strip.uploading = true;
                        let name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("image")
                            .to_string();
                        let gid = group_id.clone();
                        let gid2 = group_id.clone();
                        let preview = bytes.clone();
                        let mime_s = mime.to_string();
                        let job = call(&self.api, move |api| {
                            api.upload_group_image(&gid, &mime_s, bytes)
                        });
                        tasks.push(Task::perform(job, move |result| Message::ImageUploaded {
                            group_id: gid2,
                            name,
                            preview_bytes: preview,
                            result,
                        }));
                    }
                    return Task::batch(tasks);
                }
                return Task::none();
            }
            Action::ImageRemove(id) => {
                if let Some(group_id) = self.selected.as_deref() {
                    if let Some(strip) = self.composer_images.get_mut(group_id) {
                        strip.remove(&id);
                    }
                }
                return Task::none();
            }
            Action::ImageLightboxOpen { images, index } => {
                self.lightbox = ImageLightbox::open(images, index);
                return Task::none();
            }
            Action::ImageLightboxPrev => {
                if let Some(lb) = self.lightbox.as_mut() {
                    lb.prev();
                }
                return Task::none();
            }
            Action::ImageLightboxNext => {
                if let Some(lb) = self.lightbox.as_mut() {
                    lb.next();
                }
                return Task::none();
            }
            Action::ImageLightboxClose => {
                self.lightbox = None;
                return Task::none();
            }
            Action::SecretDraftChanged(id, val) => {
                let form = self.secret_forms.entry(id).or_default();
                form.draft = val;
                form.error = None;
                return Task::none();
            }
            Action::SecretToggleReveal(id) => {
                let form = self.secret_forms.entry(id).or_default();
                form.revealed = !form.revealed;
                return Task::none();
            }
            Action::SecretSubmit(id) => {
                let Some(group_id) = self.selected.clone() else {
                    return Task::none();
                };
                let form = self.secret_forms.entry(id.clone()).or_default();
                if !form.can_submit() {
                    return Task::none();
                }
                let value = form.draft.trim().to_string();
                form.submitting = true;
                form.error = None;
                let cid = id.clone();
                return Task::perform(
                    call(&self.api, move |api| api.submit_secret_request(&id, &value)),
                    move |result| Message::SecretRequestUpdated {
                        group_id,
                        id: cid,
                        result,
                    },
                );
            }
            Action::SecretCancel(id) => {
                let Some(group_id) = self.selected.clone() else {
                    return Task::none();
                };
                let form = self.secret_forms.entry(id.clone()).or_default();
                form.submitting = true;
                form.error = None;
                let cid = id.clone();
                return Task::perform(
                    call(&self.api, move |api| api.cancel_secret_request(&id)),
                    move |result| Message::SecretRequestUpdated {
                        group_id,
                        id: cid,
                        result,
                    },
                );
            }
            Action::McpProposalSecretChanged(id, name, val) => {
                let form = self.mcp_proposal_forms.entry(id).or_default();
                form.secrets.insert(name, val);
                form.error = None;
                return Task::none();
            }
            Action::McpProposalToggleStdio(id, approved) => {
                let form = self.mcp_proposal_forms.entry(id).or_default();
                form.approve_stdio_command = approved;
                form.error = None;
                return Task::none();
            }
            Action::McpProposalAccept(id) => {
                let Some(group_id) = self.selected.clone() else {
                    return Task::none();
                };
                let card_opt = self
                    .mcp_proposals
                    .get(&group_id)
                    .and_then(|list| list.iter().find(|c| c.id == id))
                    .cloned();
                let Some(card) = card_opt else {
                    return Task::none();
                };
                let form = self.mcp_proposal_forms.entry(id.clone()).or_default();
                if !form.can_accept(&card) {
                    return Task::none();
                }
                let secrets: Vec<robroz_contract::McpSecretInput> = card
                    .secret_specs
                    .iter()
                    .filter_map(|spec| {
                        let v = form.secrets.get(&spec.name).map(|s| s.trim()).unwrap_or("");
                        if v.is_empty() {
                            None
                        } else {
                            Some(robroz_contract::McpSecretInput {
                                name: spec.name.clone(),
                                placement: Some(spec.placement),
                                key: Some(Some(v.to_string())),
                            })
                        }
                    })
                    .collect();
                let is_stdio = card.transport.eq_ignore_ascii_case("stdio");
                let body = robroz_contract::AcceptMcpProposalBody {
                    secrets: (!secrets.is_empty()).then_some(secrets),
                    attach_to_group: Some(true),
                    approve_stdio_command: is_stdio.then_some(form.approve_stdio_command),
                };
                form.submitting = true;
                form.error = None;
                let cid = id.clone();
                return Task::perform(
                    call(&self.api, move |api| api.accept_mcp_proposal(&id, &body)),
                    move |result| Message::McpProposalAccepted {
                        group_id,
                        id: cid,
                        result,
                    },
                );
            }
            Action::McpProposalDismiss(id) => {
                let Some(group_id) = self.selected.clone() else {
                    return Task::none();
                };
                let form = self.mcp_proposal_forms.entry(id.clone()).or_default();
                form.submitting = true;
                form.error = None;
                let cid = id.clone();
                return Task::perform(
                    call(&self.api, move |api| api.dismiss_mcp_proposal(&id)),
                    move |result| Message::McpProposalDismissed {
                        group_id,
                        id: cid,
                        result,
                    },
                );
            }
            Action::VoiceStartRecord => {
                self.voice_recorder.phase =
                    robroz_ui::cards::v046::VoicePhase::Recording { elapsed_ms: 0 };
                self.voice_recorder.error = None;
                return Task::none();
            }
            Action::VoiceCancelRecord => {
                self.voice_recorder.phase = robroz_ui::cards::v046::VoicePhase::Idle;
                self.voice_recorder.error = None;
                return Task::none();
            }
            Action::VoiceStopAndTranscribe => {
                let Some(group_id) = self.selected.clone() else {
                    self.voice_recorder.phase = robroz_ui::cards::v046::VoicePhase::Idle;
                    return Task::none();
                };
                let Some(path) = pick_voice_file() else {
                    self.voice_recorder.phase = robroz_ui::cards::v046::VoicePhase::Idle;
                    return Task::none();
                };
                let mime = voice_mime_for_path(&path).to_string();
                let bytes = match std::fs::read(&path) {
                    Ok(b) => b,
                    Err(e) => {
                        self.voice_recorder.phase = robroz_ui::cards::v046::VoicePhase::Idle;
                        self.voice_recorder.error = Some(e.to_string());
                        return Task::none();
                    }
                };
                if let Err(code) =
                    robroz_ui::cards::v046::validate_voice_clip(&mime, bytes.len(), None)
                {
                    self.voice_recorder.phase = robroz_ui::cards::v046::VoicePhase::Idle;
                    self.voice_recorder.error =
                        Some(robroz_ui::i18n::host_text(code.code()).into_owned());
                    return Task::none();
                }
                self.voice_recorder.phase = robroz_ui::cards::v046::VoicePhase::Transcribing;
                self.voice_recorder.error = None;
                let gid = group_id.clone();
                return Task::perform(
                    call(&self.api, move |api| {
                        api.transcribe_voice(&gid, &mime, None, bytes)
                    }),
                    move |result| Message::VoiceTranscribed { group_id, result },
                );
            }
            Action::ApprovalToggleDensity(card_id) => {
                self.approval_density.toggle(&card_id, self.width);
                return Task::none();
            }
            Action::RoutinesSwitchTab(tab) => {
                self.routines_w4.tab = tab;
                if tab == robroz_ui::cards::v047::RoutinesTab::Triggers {
                    return self.load_triggers();
                }
                Task::none()
            }
            Action::RoutineRunNow(id) => {
                self.routines_w4
                    .run_now
                    .entry(id.clone())
                    .or_default()
                    .begin();
                let rid = id.clone();
                Task::perform(
                    call(&self.api, move |api| api.run_schedule_now(&rid)),
                    move |result| Message::ScheduleRunNowDone { id, result },
                )
            }
            Action::RoutineToggleHistory(id) => {
                let h = self.routines_w4.histories.entry(id.clone()).or_default();
                h.expanded = !h.expanded;
                if h.expanded && h.runs.is_empty() && !h.loading {
                    h.loading = true;
                    h.error = None;
                    let rid = id.clone();
                    let limit = if self.fake {
                        3
                    } else {
                        robroz_contract::SCHEDULE_RUNS_DEFAULT_LIMIT
                    };
                    return Task::perform(
                        call(&self.api, move |api| api.schedule_runs(&rid, limit, None)),
                        move |result| Message::ScheduleRunsLoaded {
                            id,
                            append: false,
                            result,
                        },
                    );
                }
                Task::none()
            }
            Action::RoutineLoadMoreRuns(id) => {
                let h = self.routines_w4.histories.entry(id.clone()).or_default();
                let Some(cursor) = h.next_cursor.clone() else {
                    return Task::none();
                };
                if h.loading {
                    return Task::none();
                }
                h.loading = true;
                let rid = id.clone();
                let limit = if self.fake {
                    3
                } else {
                    robroz_contract::SCHEDULE_RUNS_DEFAULT_LIMIT
                };
                Task::perform(
                    call(&self.api, move |api| {
                        api.schedule_runs(&rid, limit, Some(&cursor))
                    }),
                    move |result| Message::ScheduleRunsLoaded {
                        id,
                        append: true,
                        result,
                    },
                )
            }
            Action::RoutineStartEdit(id) => {
                if let Some(row) = self.routines.rows.iter().find(|r| r.id == id) {
                    self.routines_w4
                        .editing
                        .insert(id, robroz_ui::cards::v047::ScheduleEditForm::from_row(row));
                }
                Task::none()
            }
            Action::RoutineCancelEdit(id) => {
                self.routines_w4.editing.remove(&id);
                Task::none()
            }
            Action::RoutineEditCron { id, value } => {
                if let Some(f) = self.routines_w4.editing.get_mut(&id) {
                    f.cron = value;
                    f.error = None;
                }
                Task::none()
            }
            Action::RoutineEditPrompt { id, value } => {
                if let Some(f) = self.routines_w4.editing.get_mut(&id) {
                    f.prompt = value;
                    f.error = None;
                }
                Task::none()
            }
            Action::RoutineEditAssignee { id, bot_id } => {
                if let Some(f) = self.routines_w4.editing.get_mut(&id) {
                    f.assignee_bot_id = bot_id;
                    f.error = None;
                }
                Task::none()
            }
            Action::RoutineSaveEdit(id) => {
                let Some(row) = self.routines.rows.iter().find(|r| r.id == id) else {
                    return Task::none();
                };
                let Some(form) = self.routines_w4.editing.get_mut(&id) else {
                    return Task::none();
                };
                let Some(patch) = form.build_patch(row) else {
                    return Task::none();
                };
                form.saving = true;
                form.error = None;
                let rid = id.clone();
                Task::perform(
                    call(&self.api, move |api| api.patch_schedule(&rid, &patch)),
                    move |result| Message::SchedulePatched { id, result },
                )
            }
            Action::RoutineProposalStartEdit(id) => {
                if let Some(gid) = self.selected.clone() {
                    if let Some(card) = self
                        .routine_proposals
                        .get(&gid)
                        .and_then(|list| list.iter().find(|c| c.id == id))
                        .cloned()
                    {
                        self.routine_proposal_forms
                            .entry(id)
                            .or_default()
                            .start_edit(&card);
                    }
                }
                Task::none()
            }
            Action::RoutineProposalCancelEdit(id) => {
                if let Some(f) = self.routine_proposal_forms.get_mut(&id) {
                    f.cancel_edit();
                }
                Task::none()
            }
            Action::RoutineProposalEditCron { id, value } => {
                if let Some(f) = self.routine_proposal_forms.get_mut(&id) {
                    f.cron = value;
                    f.error = None;
                }
                Task::none()
            }
            Action::RoutineProposalEditPrompt { id, value } => {
                if let Some(f) = self.routine_proposal_forms.get_mut(&id) {
                    f.prompt = value;
                    f.error = None;
                }
                Task::none()
            }
            Action::RoutineProposalSaveEdit(id) => {
                let Some(group_id) = self.selected.clone() else {
                    return Task::none();
                };
                let Some(card) = self
                    .routine_proposals
                    .get(&group_id)
                    .and_then(|list| list.iter().find(|c| c.id == id))
                    .cloned()
                else {
                    return Task::none();
                };
                let form = self.routine_proposal_forms.entry(id.clone()).or_default();
                let Some(body) = form.build_edit(&card) else {
                    return Task::none();
                };
                form.submitting = true;
                form.error = None;
                let cid = id.clone();
                Task::perform(
                    call(&self.api, move |api| api.edit_routine_proposal(&id, &body)),
                    move |result| Message::RoutineProposalEdited {
                        group_id,
                        id: cid,
                        result,
                    },
                )
            }
            Action::RoutineProposalAccept(id) => {
                let Some(group_id) = self.selected.clone() else {
                    return Task::none();
                };
                let rev = self
                    .routine_proposals
                    .get(&group_id)
                    .and_then(|list| list.iter().find(|c| c.id == id))
                    .map(|c| c.revision);
                let form = self.routine_proposal_forms.entry(id.clone()).or_default();
                form.submitting = true;
                form.error = None;
                let body = robroz_contract::AcceptRoutineProposalBody { revision: rev };
                let cid = id.clone();
                Task::perform(
                    call(&self.api, move |api| {
                        api.accept_routine_proposal(&id, &body)
                    }),
                    move |result| Message::RoutineProposalAccepted {
                        group_id,
                        id: cid,
                        result,
                    },
                )
            }
            Action::RoutineProposalDismiss(id) => {
                let Some(group_id) = self.selected.clone() else {
                    return Task::none();
                };
                let form = self.routine_proposal_forms.entry(id.clone()).or_default();
                form.submitting = true;
                form.error = None;
                let cid = id.clone();
                Task::perform(
                    call(&self.api, move |api| api.dismiss_routine_proposal(&id)),
                    move |result| Message::RoutineProposalDismissed {
                        group_id,
                        id: cid,
                        result,
                    },
                )
            }
            Action::RoutineProposalJump(target_id) => jump::to_card(
                iced::widget::Id::new(FEED_ID),
                iced::widget::Id::from(format!("routine-proposal-{target_id}")),
            ),
            Action::TriggerOpenCreate => {
                let default_group = self
                    .selected
                    .clone()
                    .or_else(|| self.convs.rows().first().map(|c| c.group_id.clone()))
                    .unwrap_or_default();
                let default_bot = self
                    .bros
                    .iter()
                    .find(|b| self.owns(b))
                    .map(|b| b.id.clone())
                    .unwrap_or_default();
                self.triggers.form = robroz_ui::cards::v047::CreateTriggerForm::with_defaults(
                    default_group,
                    default_bot,
                );
                self.triggers.creating = true;
                Task::none()
            }
            Action::TriggerCancelCreate => {
                self.triggers.creating = false;
                self.triggers.form.error = None;
                Task::none()
            }
            Action::TriggerDraftName(v) => {
                self.triggers.form.name = v;
                Task::none()
            }
            Action::TriggerDraftPrompt(v) => {
                self.triggers.form.prompt = v;
                Task::none()
            }
            Action::TriggerDraftBot(v) => {
                self.triggers.form.assignee_bot_id = v;
                Task::none()
            }
            Action::TriggerDraftQuietStart(v) => {
                self.triggers.form.quiet_start = v;
                Task::none()
            }
            Action::TriggerDraftQuietEnd(v) => {
                self.triggers.form.quiet_end = v;
                Task::none()
            }
            Action::TriggerDraftQuietTz(v) => {
                self.triggers.form.quiet_timezone = v;
                Task::none()
            }
            Action::TriggerSubmitCreate => {
                if !self.triggers.form.can_submit() {
                    return Task::none();
                }
                self.triggers.form.submitting = true;
                self.triggers.form.error = None;
                let req = self.triggers.form.build_request();
                Task::perform(
                    call(&self.api, move |api| api.create_trigger(&req)),
                    |result| Message::TriggerCreated(TriggerCreatedResult(result)),
                )
            }
            Action::TriggerToggle { id, enabled } => {
                self.triggers.toggling.insert(id.clone());
                self.triggers.error = None;
                let tid = id.clone();
                let body = robroz_contract::PatchTrigger { enabled };
                Task::perform(
                    call(&self.api, move |api| api.patch_trigger(&tid, &body)),
                    move |result| Message::TriggerPatched { id, result },
                )
            }
            Action::TriggerDelete(id) => {
                self.triggers.deleting.insert(id.clone());
                self.triggers.error = None;
                let tid = id.clone();
                Task::perform(
                    call(&self.api, move |api| api.delete_trigger(&tid)),
                    move |result| Message::TriggerDeleted { id, result },
                )
            }
            Action::TriggerSecretCopy => {
                if let Some(card) = self.triggers.one_time_secret.as_mut() {
                    let secret = card.secret.clone();
                    let gen = card.mark_copied();
                    return Task::batch([
                        iced::clipboard::write(secret),
                        Task::perform(tokio_sleep(Duration::from_secs(2)), move |_| {
                            Message::TriggerSecretCopyReset(gen)
                        }),
                    ]);
                }
                Task::none()
            }
            Action::TriggerSecretDismiss => {
                self.triggers.dismiss_secret();
                Task::none()
            }
            Action::GroupSettingsInstructionsChanged(val) => {
                if let Some(gid) = self.selected.clone() {
                    let st = self.group_settings.entry(gid).or_default();
                    st.instructions_draft = val;
                    st.saved = false;
                    st.error = None;
                }
                Task::none()
            }
            Action::GroupSettingsWorkdirChanged(val) => {
                if let Some(gid) = self.selected.clone() {
                    let st = self.group_settings.entry(gid).or_default();
                    st.workdir_draft = val;
                    st.saved = false;
                    st.error = None;
                }
                Task::none()
            }
            Action::GroupSettingsReplyPolicySelected(policy) => {
                if let Some(gid) = self.selected.clone() {
                    let st = self.group_settings.entry(gid).or_default();
                    st.reply_policy_draft = policy;
                    st.saved = false;
                    st.error = None;
                }
                Task::none()
            }
            Action::GroupSettingsSave => {
                let Some(gid) = self.selected.clone() else {
                    return Task::none();
                };
                if !self.can_manage(&gid) {
                    return Task::none();
                }
                let patch = {
                    let st = self.group_settings.entry(gid.clone()).or_default();
                    if st.saving || st.instructions_over_limit() || !st.workdir_valid() {
                        return Task::none();
                    }
                    let Some(p) = st.build_patch() else {
                        return Task::none();
                    };
                    st.saving = true;
                    st.saved = false;
                    st.error = None;
                    p
                };
                let id_for_call = gid.clone();
                Task::perform(
                    call(&self.api, move |api| {
                        api.patch_group_settings(&id_for_call, &patch)
                    }),
                    move |result| Message::GroupSettingsSaved {
                        group_id: gid,
                        result,
                    },
                )
            }
            Action::DraftStartEdit(id) => {
                let card = self
                    .draft_cards
                    .values()
                    .flatten()
                    .find(|d| d.id == id)
                    .cloned();
                if let Some(card) = card {
                    if self.owns_draft(&card) {
                        self.draft_forms.entry(id).or_default().start_edit(&card);
                    }
                }
                Task::none()
            }
            Action::DraftCancelEdit(id) => {
                if let Some(f) = self.draft_forms.get_mut(&id) {
                    f.cancel_edit();
                }
                Task::none()
            }
            Action::DraftEditRecipients { id, value } => {
                let f = self.draft_forms.entry(id).or_default();
                f.recipients_input = value;
                f.error = None;
                Task::none()
            }
            Action::DraftEditSubject { id, value } => {
                let f = self.draft_forms.entry(id).or_default();
                f.subject_input = value;
                f.error = None;
                Task::none()
            }
            Action::DraftEditBody { id, value } => {
                let f = self.draft_forms.entry(id).or_default();
                f.body_input = value;
                f.error = None;
                Task::none()
            }
            Action::DraftSaveEdit(id) => {
                let card = self
                    .draft_cards
                    .values()
                    .flatten()
                    .find(|d| d.id == id)
                    .cloned();
                let Some(card) = card else {
                    return Task::none();
                };
                let patch = {
                    let f = self.draft_forms.entry(id.clone()).or_default();
                    if !f.can_send_or_edit(&card) {
                        return Task::none();
                    }
                    let Some(p) = f.build_patch(&card) else {
                        return Task::none();
                    };
                    f.saving = true;
                    f.error = None;
                    p
                };
                let gid = card.group_id.clone();
                let cid = id.clone();
                Task::perform(
                    call(&self.api, move |api| api.patch_draft_card(&cid, &patch)),
                    move |result| Message::DraftUpdated {
                        group_id: gid,
                        id,
                        result,
                    },
                )
            }
            Action::DraftConfirmSend(id) => {
                // One-shot send: disable immediately on click; never auto-retry.
                let card = self
                    .draft_cards
                    .values()
                    .flatten()
                    .find(|d| d.id == id)
                    .cloned();
                let Some(card) = card else {
                    return Task::none();
                };
                if card.status.is_final() {
                    return Task::none();
                }
                {
                    let f = self.draft_forms.entry(id.clone()).or_default();
                    if !f.can_send_or_edit(&card) {
                        return Task::none();
                    }
                    f.sending = true;
                    f.error = None;
                }
                let gid = card.group_id.clone();
                let body = robroz_contract::SendDraftBody {
                    revision: Some(card.revision),
                };
                let cid = id.clone();
                Task::perform(
                    call(&self.api, move |api| api.send_draft_card(&cid, &body)),
                    move |result| Message::DraftSent {
                        group_id: gid,
                        id,
                        result,
                    },
                )
            }
            Action::DraftDiscard(id) => {
                let card = self
                    .draft_cards
                    .values()
                    .flatten()
                    .find(|d| d.id == id)
                    .cloned();
                let Some(card) = card else {
                    return Task::none();
                };
                if card.status.is_final() {
                    return Task::none();
                }
                {
                    let f = self.draft_forms.entry(id.clone()).or_default();
                    if f.is_busy() {
                        return Task::none();
                    }
                    f.discarding = true;
                    f.error = None;
                }
                let gid = card.group_id.clone();
                // A stale draft can still be discarded; the contract allows
                // omitting the revision, while an outdated one would fail again.
                let stale = self.draft_forms.get(&id).is_some_and(|f| f.stale);
                let body = robroz_contract::DiscardDraftBody {
                    revision: (!stale).then_some(card.revision),
                };
                let cid = id.clone();
                Task::perform(
                    call(&self.api, move |api| api.discard_draft_card(&cid, &body)),
                    move |result| Message::DraftDiscarded {
                        group_id: gid,
                        id,
                        result,
                    },
                )
            }
            Action::DraftRefresh(id) => {
                if let Some(f) = self.draft_forms.get_mut(&id) {
                    if f.refreshing {
                        return Task::none();
                    }
                    f.request_refresh();
                }
                let gid = self
                    .draft_cards
                    .values()
                    .flatten()
                    .find(|d| d.id == id)
                    .map(|d| d.group_id.clone())
                    .or_else(|| self.selected.clone());
                match gid {
                    Some(g) => self.load_group_drafts(g),
                    None => Task::none(),
                }
            }
            Action::BroRuntimeSelect { bot_id, isolation } => {
                let is_owner = self
                    .bros
                    .iter()
                    .find(|b| b.id == bot_id)
                    .is_some_and(|b| self.owns(b));
                if !is_owner {
                    return Task::none();
                }
                {
                    let st = self.bro_runtimes.entry(bot_id.clone()).or_default();
                    if st.saving {
                        return Task::none();
                    }
                    st.saving = true;
                    st.saved = false;
                    st.error = None;
                }
                let bid = bot_id.clone();
                let body = robroz_ui::cards::v048::BroRuntimeState::patch_body(isolation);
                Task::perform(
                    call(&self.api, move |api| api.patch_bro_runtime(&bid, &body)),
                    move |result| Message::BroRuntimeSaved { bot_id, result },
                )
            }
            Action::BroDelegationToggle { bot_id, accept } => {
                let is_owner = self
                    .bros
                    .iter()
                    .find(|b| b.id == bot_id)
                    .is_some_and(|b| self.owns(b));
                if !is_owner {
                    return Task::none();
                }
                {
                    let st = self.bro_runtimes.entry(bot_id.clone()).or_default();
                    if st.delegation_saving {
                        return Task::none();
                    }
                    st.delegation_saving = true;
                    st.delegation_saved = false;
                    st.delegation_error = None;
                }
                let bid = bot_id.clone();
                let body = robroz_ui::cards::v048::BroRuntimeState::delegation_patch_body(accept);
                Task::perform(
                    call(&self.api, move |api| {
                        api.patch_bro_delegation_settings(&bid, &body)
                    }),
                    move |result| Message::BroDelegationSaved { bot_id, result },
                )
            }
            Action::AdminSelectUser(user_id) => {
                self.admin_tokens.select_user(user_id.clone());
                let uid = user_id.clone();
                Task::perform(
                    call(&self.api, move |api| api.list_user_tokens(&uid)),
                    move |result| Message::AdminTokensLoaded { user_id, result },
                )
            }
            Action::AdminOpenCreateUser => {
                if self.admin_tokens.create_user.can_open() {
                    self.admin_tokens.create_user.open_fresh();
                }
                Task::none()
            }
            Action::AdminCloseCreateUser => {
                self.admin_tokens.create_user.close();
                Task::none()
            }
            Action::AdminCreateUserName(name) => {
                self.admin_tokens.create_user.edit_name(name);
                Task::none()
            }
            Action::AdminCreateUserRole(role) => {
                self.admin_tokens.create_user.role = role;
                Task::none()
            }
            Action::AdminSubmitCreateUser => {
                if self.admin_tokens.create_user.submitting {
                    return Task::none();
                }
                match self.admin_tokens.create_user.validate_and_build() {
                    Ok(body) => {
                        self.admin_tokens.create_user.begin_submit(&body.name);
                        Task::perform(
                            call(&self.api, move |api| api.create_user(&body)),
                            Message::AdminUserCreated,
                        )
                    }
                    Err(key) => {
                        self.admin_tokens.create_user.error = Some(i18n::t(key).to_string());
                        Task::none()
                    }
                }
            }
            Action::AdminOpenCreateToken => {
                self.admin_tokens.create_token.open_fresh();
                Task::none()
            }
            Action::AdminCloseCreateToken => {
                self.admin_tokens.create_token.close();
                Task::none()
            }
            Action::AdminCreateTokenLabel(label) => {
                self.admin_tokens.create_token.label = label;
                self.admin_tokens.create_token.error = None;
                Task::none()
            }
            Action::AdminCreateTokenExpiry(preset) => {
                self.admin_tokens.create_token.expiry = preset;
                self.admin_tokens.create_token.error = None;
                Task::none()
            }
            Action::AdminCreateTokenCustomExpiry(val) => {
                self.admin_tokens.create_token.custom_expires_at = val;
                self.admin_tokens.create_token.error = None;
                Task::none()
            }
            Action::AdminSubmitCreateToken => {
                if self.admin_tokens.create_token.submitting {
                    return Task::none();
                }
                let Some(uid) = self.admin_tokens.selected_user_id.clone() else {
                    return Task::none();
                };
                match self
                    .admin_tokens
                    .create_token
                    .validate_and_build(chrono::Utc::now())
                {
                    Ok(body) => {
                        self.admin_tokens.create_token.submitting = true;
                        self.admin_tokens.create_token.error = None;
                        Task::perform(
                            call(&self.api, move |api| {
                                api.create_user_token(&uid, &body).map(RedactedCreatedToken)
                            }),
                            Message::AdminTokenCreated,
                        )
                    }
                    Err(key) => {
                        self.admin_tokens.create_token.error = Some(i18n::t(key).to_string());
                        Task::none()
                    }
                }
            }
            Action::AdminAskRevokeToken(token_id) => {
                self.admin_tokens.ask_revoke(&token_id);
                Task::none()
            }
            Action::AdminCancelRevokeToken => {
                self.admin_tokens.cancel_revoke();
                Task::none()
            }
            Action::AdminConfirmRevokeToken => {
                let Some(dlg) = self.admin_tokens.revoke_confirm.as_mut() else {
                    return Task::none();
                };
                if dlg.revoking {
                    return Task::none();
                }
                dlg.revoking = true;
                dlg.error = None;
                let token_id = dlg.token_id.clone();
                let user_id = self
                    .admin_tokens
                    .selected_user_id
                    .clone()
                    .unwrap_or_default();
                Task::perform(
                    call(&self.api, move |api| api.revoke_token(&token_id)),
                    move |result| Message::AdminTokenRevoked { user_id, result },
                )
            }
            Action::AdminCopyPlaintextToken => {
                if let Some(dlg) = self.admin_tokens.plaintext_dialog.as_mut() {
                    let tok = dlg.plaintext().to_string();
                    let gen = dlg.mark_copied();
                    return Task::batch([
                        iced::clipboard::write(tok),
                        Task::perform(
                            tokio_sleep(Duration::from_millis(
                                robroz_ui::cards::v049::COPY_FEEDBACK_MS,
                            )),
                            move |_| Message::AdminPlaintextCopyReset(gen),
                        ),
                    ]);
                }
                Task::none()
            }
            Action::AdminDismissPlaintextToken => {
                self.admin_tokens.dismiss_plaintext();
                Task::none()
            }
            Action::MyOpenCreateToken => {
                self.my_tokens.open_create(chrono::Utc::now());
                Task::none()
            }
            Action::MyCloseCreateToken => {
                self.my_tokens.create.close();
                Task::none()
            }
            Action::MyCreateTokenLabel(label) => {
                self.my_tokens.create.label = label;
                self.my_tokens.clear_validation_error();
                Task::none()
            }
            Action::MyCreateTokenExpiry(preset) => {
                self.my_tokens.create.expiry = preset;
                self.my_tokens.clear_validation_error();
                Task::none()
            }
            Action::MyCreateTokenCustomExpiry(val) => {
                self.my_tokens.create.custom_expires_at = val;
                self.my_tokens.clear_validation_error();
                Task::none()
            }
            Action::MySubmitCreateToken => {
                if !self.my_tokens.can_submit_create(chrono::Utc::now()) {
                    return Task::none();
                }
                match self.my_tokens.create.validate_and_build(chrono::Utc::now()) {
                    Ok(body) => {
                        self.my_tokens.create.submitting = true;
                        self.my_tokens.create.error = None;
                        let body = robroz_contract::CreateMyToken {
                            label: body.label,
                            expires_at: body.expires_at,
                        };
                        Task::perform(
                            call(&self.api, move |api| {
                                api.create_my_token(&body).map(RedactedCreatedToken)
                            }),
                            Message::MyTokenCreated,
                        )
                    }
                    Err(key) => {
                        self.my_tokens.create.error = Some(i18n::t(key).to_string());
                        Task::none()
                    }
                }
            }
            Action::MyAskRevokeToken(token_id) => {
                self.my_tokens.ask_revoke(&token_id);
                Task::none()
            }
            Action::MyCancelRevokeToken => {
                self.my_tokens.cancel_revoke();
                Task::none()
            }
            Action::MyConfirmRevokeToken => {
                let current = self.my_tokens.revoke_targets_current();
                let Some(dlg) = self.my_tokens.revoke_confirm.as_mut() else {
                    return Task::none();
                };
                if dlg.revoking {
                    return Task::none();
                }
                dlg.revoking = true;
                dlg.error = None;
                let token_id = dlg.token_id.clone();
                Task::perform(
                    call(&self.api, move |api| api.revoke_token(&token_id)),
                    move |result| Message::MyTokenRevoked { current, result },
                )
            }
            Action::MyCopyPlaintextToken => {
                if let Some(dlg) = self.my_tokens.plaintext_dialog.as_mut() {
                    let tok = dlg.plaintext().to_string();
                    let gen = dlg.mark_copied();
                    return Task::batch([
                        iced::clipboard::write(tok),
                        Task::perform(
                            tokio_sleep(Duration::from_millis(
                                robroz_ui::cards::v049::COPY_FEEDBACK_MS,
                            )),
                            move |_| Message::MyPlaintextCopyReset(gen),
                        ),
                    ]);
                }
                Task::none()
            }
            Action::MyDismissPlaintextToken => {
                self.my_tokens.dismiss_plaintext();
                Task::none()
            }
            Action::BroDescEditStart => {
                let is_owner = self
                    .avatar_bro
                    .as_deref()
                    .and_then(|id| self.bros.iter().find(|b| b.id == id))
                    .is_some_and(|b| self.owns(b));
                if let Some(d) = self.bro_contacts.detail.as_mut() {
                    d.start_edit_description(is_owner);
                }
                Task::none()
            }
            Action::BroDescDraft(text) => {
                if let Some(d) = self.bro_contacts.detail.as_mut() {
                    d.edit_description(text);
                }
                Task::none()
            }
            Action::BroDescCancel => {
                if let Some(d) = self.bro_contacts.detail.as_mut() {
                    d.cancel_edit_description();
                }
                Task::none()
            }
            Action::BroDescSave => {
                let Some(d) = self.bro_contacts.detail.as_mut() else {
                    return Task::none();
                };
                if d.desc_saving {
                    return Task::none();
                }
                match d.validate_description() {
                    Ok(desc) => {
                        d.desc_saving = true;
                        d.desc_error = None;
                        let bot_id = d.bot_id.clone();
                        let bid = bot_id.clone();
                        let body = robroz_contract::PatchBroProfile {
                            name: None,
                            avatar: None,
                            description: Some(desc),
                        };
                        Task::perform(
                            call(&self.api, move |api| api.patch_bro_profile(&bid, &body)),
                            move |result| Message::BroDescriptionSaved { bot_id, result },
                        )
                    }
                    Err(key) => {
                        d.desc_error = Some(i18n::t(key).to_string());
                        Task::none()
                    }
                }
            }
            Action::BroTogglePin(bot_id) => {
                let next = !self.bro_contacts.is_pinned(&bot_id);
                if let Some(d) = self.bro_contacts.detail.as_mut() {
                    if d.bot_id == bot_id {
                        d.busy = Some(robroz_ui::cards::v0411::BroActionBusy::Prefs);
                    }
                }
                let bid = bot_id.clone();
                let body = robroz_contract::PatchBroPrefs {
                    pinned: Some(next),
                    hidden: None,
                };
                Task::perform(
                    call(&self.api, move |api| api.patch_bro_prefs(&bid, &body)),
                    move |result| Message::BroPrefsPatched { bot_id, result },
                )
            }
            Action::BroToggleHide(bot_id) => {
                let next = !self.bro_contacts.is_hidden(&bot_id);
                if let Some(d) = self.bro_contacts.detail.as_mut() {
                    if d.bot_id == bot_id {
                        d.busy = Some(robroz_ui::cards::v0411::BroActionBusy::Prefs);
                    }
                }
                let bid = bot_id.clone();
                let body = robroz_contract::PatchBroPrefs {
                    pinned: None,
                    hidden: Some(next),
                };
                Task::perform(
                    call(&self.api, move |api| api.patch_bro_prefs(&bid, &body)),
                    move |result| Message::BroPrefsPatched { bot_id, result },
                )
            }
            Action::SidebarToggleHidden => {
                self.bro_contacts.show_hidden = !self.bro_contacts.show_hidden;
                Task::none()
            }
            Action::BroPause(bot_id) => {
                if let Some(d) = self.bro_contacts.detail.as_mut() {
                    d.busy = Some(robroz_ui::cards::v0411::BroActionBusy::Pause);
                    d.action_error = None;
                }
                let bid = bot_id.clone();
                Task::perform(
                    call(&self.api, move |api| api.pause_bro(&bid)),
                    move |result| Message::BroPausedResult {
                        bot_id,
                        paused: true,
                        result,
                    },
                )
            }
            Action::BroResume(bot_id) => {
                if let Some(d) = self.bro_contacts.detail.as_mut() {
                    d.busy = Some(robroz_ui::cards::v0411::BroActionBusy::Resume);
                    d.action_error = None;
                }
                let bid = bot_id.clone();
                Task::perform(
                    call(&self.api, move |api| api.resume_bro(&bid)),
                    move |result| Message::BroPausedResult {
                        bot_id,
                        paused: false,
                        result,
                    },
                )
            }
            Action::BroPauseAll => {
                if let Some(d) = self.bro_contacts.detail.as_mut() {
                    d.busy = Some(robroz_ui::cards::v0411::BroActionBusy::PauseAll);
                    d.action_error = None;
                }
                Task::perform(call(&self.api, |api| api.pause_all_bros()), |result| {
                    Message::BroPauseAllResult {
                        paused: true,
                        result,
                    }
                })
            }
            Action::BroResumeAll => {
                if let Some(d) = self.bro_contacts.detail.as_mut() {
                    d.busy = Some(robroz_ui::cards::v0411::BroActionBusy::ResumeAll);
                    d.action_error = None;
                }
                Task::perform(call(&self.api, |api| api.resume_all_bros()), |result| {
                    Message::BroPauseAllResult {
                        paused: false,
                        result,
                    }
                })
            }
            Action::BroCopyAsk => {
                let is_owner = self
                    .avatar_bro
                    .as_deref()
                    .and_then(|id| self.bros.iter().find(|b| b.id == id))
                    .is_some_and(|b| self.owns(b));
                if let Some(d) = self.bro_contacts.detail.as_mut() {
                    d.open_copy_confirm(is_owner);
                }
                Task::none()
            }
            Action::BroCopyCancel => {
                if let Some(d) = self.bro_contacts.detail.as_mut() {
                    d.copy_confirm = false;
                }
                Task::none()
            }
            Action::BroCopyConfirm => {
                let Some(d) = self.bro_contacts.detail.as_mut() else {
                    return Task::none();
                };
                d.busy = Some(robroz_ui::cards::v0411::BroActionBusy::Copy);
                d.action_error = None;
                let bid = d.bot_id.clone();
                Task::perform(
                    call(&self.api, move |api| api.copy_bro(&bid)),
                    Message::BroCopied,
                )
            }
            Action::BroDeleteAsk => {
                let is_owner = self
                    .avatar_bro
                    .as_deref()
                    .and_then(|id| self.bros.iter().find(|b| b.id == id))
                    .is_some_and(|b| self.owns(b));
                if let Some(d) = self.bro_contacts.detail.as_mut() {
                    d.open_delete_confirm(is_owner);
                }
                Task::none()
            }
            Action::BroDeleteCancel => {
                if let Some(d) = self.bro_contacts.detail.as_mut() {
                    d.delete_confirm = false;
                    d.delete_error = None;
                }
                Task::none()
            }
            Action::BroDeleteConfirm => {
                let Some(d) = self.bro_contacts.detail.as_mut() else {
                    return Task::none();
                };
                d.busy = Some(robroz_ui::cards::v0411::BroActionBusy::Delete);
                d.delete_error = None;
                let bot_id = d.bot_id.clone();
                let bid = bot_id.clone();
                Task::perform(
                    call(&self.api, move |api| api.delete_bro(&bid)),
                    move |result| Message::BroDeleted { bot_id, result },
                )
            }
            Action::PausedPromptResume { group_id, bot_id } => {
                if !self
                    .bros
                    .iter()
                    .find(|b| b.id == bot_id)
                    .is_some_and(|b| self.owns(b))
                {
                    return Task::none();
                }
                if let Some(p) = self.bro_contacts.paused_prompts.get_mut(&group_id) {
                    p.resuming = true;
                    p.error = None;
                }
                let bid = bot_id.clone();
                Task::perform(
                    call(&self.api, move |api| api.resume_bro(&bid)),
                    move |result| Message::PausedPromptResumed {
                        group_id,
                        bot_id,
                        result,
                    },
                )
            }
            Action::OptionBoardToggle { card, option } => {
                self.board_ui.entry(card).or_default().toggle(&option);
                Task::none()
            }
            Action::OptionBoardAnswer { card, options } => self.answer_option_board(card, options),
            Action::PausedPromptDismiss(group_id) => {
                self.bro_contacts.paused_prompts.remove(&group_id);
                Task::none()
            }
            Action::ImageRetryLoad(attachment_id) => {
                let Some(group_id) = self.selected.clone() else {
                    return Task::none();
                };
                self.image_cache.remove(&attachment_id);
                let gid = group_id;
                let aid = attachment_id.clone();
                let job = call(&self.api, move |api| api.fetch_group_image(&gid, &aid));
                return Task::perform(job, move |result| Message::ImageFetched {
                    attachment_id,
                    result,
                });
            }
            Action::ThreadOpen { root_message_id } => {
                let Some(group_id) = self.selected.clone() else {
                    return Task::none();
                };
                self.thread = Some(ThreadDrawer::open(
                    group_id.clone(),
                    root_message_id.clone(),
                ));
                let gid = group_id.clone();
                let rid = root_message_id.clone();
                let job = call(&self.api, move |api| {
                    api.get_thread_page(
                        &gid,
                        &rid,
                        Some(robroz_contract::THREAD_EVENTS_DEFAULT_LIMIT),
                        None,
                    )
                });
                return Task::perform(job, move |result| Message::ThreadLoaded {
                    group_id,
                    root_message_id,
                    result,
                });
            }
            Action::ThreadClose => {
                self.thread = None;
                return Task::none();
            }
            Action::ThreadToggleRootExpand => {
                if let Some(d) = self.thread.as_mut() {
                    d.root_expanded = !d.root_expanded;
                }
                return Task::none();
            }
            Action::ThreadDraftChanged(s) => {
                if let Some(d) = self.thread.as_mut() {
                    d.draft = s;
                }
                return Task::none();
            }
            Action::ThreadRetry => {
                let Some(d) = self.thread.as_mut() else {
                    return Task::none();
                };
                d.loading = true;
                d.error = None;
                let group_id = d.group_id.clone();
                let root_message_id = d.root_message_id.clone();
                let gid = group_id.clone();
                let rid = root_message_id.clone();
                let job = call(&self.api, move |api| {
                    api.get_thread_page(
                        &gid,
                        &rid,
                        Some(robroz_contract::THREAD_EVENTS_DEFAULT_LIMIT),
                        None,
                    )
                });
                return Task::perform(job, move |result| Message::ThreadLoaded {
                    group_id,
                    root_message_id,
                    result,
                });
            }
            Action::ThreadSend => {
                let Some(d) = self.thread.as_mut() else {
                    return Task::none();
                };
                if !d.can_send() {
                    return Task::none();
                }
                let text = d.draft.trim().to_string();
                d.sending = true;
                d.error = None;
                let group_id = d.group_id.clone();
                let root_message_id = d.root_message_id.clone();
                let gid = group_id.clone();
                let rid = root_message_id.clone();
                let job = call(&self.api, move |api| api.say_in_thread(&gid, &rid, &text));
                return Task::perform(job, move |result| Message::ThreadReplied {
                    group_id,
                    root_message_id,
                    result,
                });
            }
            Action::TasksOpen => return Task::done(Message::OpenTasks),
            Action::TasksFilter(filter) => {
                self.tasks.filter = filter;
                return Task::none();
            }
            Action::TasksRefresh => return self.load_tasks(),
            Action::TaskOpenDeepLink { deep_link } => {
                if let Some(task_id) = robroz_contract::parse_task_deep_link(&deep_link) {
                    let task_id = task_id.to_string();
                    if let Some(group_id) =
                        self.tasks.find_by_id(&task_id).map(|t| t.group_id.clone())
                    {
                        let open = self.open_chat(group_id.clone());
                        let already_loaded = self.feeds.contains_key(&group_id);
                        if already_loaded {
                            return Task::batch([open, Task::done(Message::JumpTo(task_id))]);
                        }
                        self.pending_task_jump = Some((group_id, task_id));
                        return open;
                    }
                }
                return Task::none();
            }
            Action::BackToList => {
                self.narrow_open = false;
                self.settings_return = false;
                self.close_menus();
                if matches!(
                    self.page,
                    Page::GroupProfile
                        | Page::BroProfile
                        | Page::BroAvatar
                        | Page::FindInChat
                        | Page::Members
                        | Page::Settings
                        | Page::SettingsLanguage
                        | Page::SettingsAppearance
                        | Page::SettingsConnection
                        | Page::SettingsUsersTokens
                        | Page::SettingsMyTokens
                        | Page::Model
                        | Page::Search
                        | Page::Mcp
                        | Page::Tasks
                        | Page::Skills
                        | Page::Memories
                        | Page::About
                        | Page::Routines
                        | Page::ReviewRules
                ) {
                    self.page = Page::Group;
                }
                Task::none()
            }
            Action::ComposerEdit { text } => {
                if let Some(g) = self.selected.clone() {
                    self.send_note.remove(&g);
                    self.drafts.insert(g, text);
                }
                Task::none()
            }
            Action::ComposerSend => self.send(),
            Action::AppendToTask { task_id, bot_name } => {
                if let Some(g) = self.selected.clone() {
                    self.send_note.remove(&g);
                    self.append_target.insert(g, (task_id, bot_name));
                }
                Task::none()
            }
            Action::AppendClear => {
                if let Some(g) = self.selected.clone() {
                    self.append_target.remove(&g);
                }
                Task::none()
            }
            Action::QueueRemove { id: queue_id } => {
                let Some(group) = self.selected.clone() else {
                    return Task::none();
                };
                if !self.removing_queue_ids.insert(queue_id.clone()) {
                    return Task::none();
                }
                let qid = queue_id.clone();
                let job = call(&self.api, move |api| api.queue_remove(&qid));
                Task::perform(job, move |result| Message::QueueRemoved {
                    group,
                    queue_id,
                    result,
                })
            }
            Action::QueueJumpToTask { task_id } => {
                if let Some(id) = self.selected.clone() {
                    if let Some(feed) = self.feeds.get_mut(&id) {
                        feed.toggle_process(&task_id);
                    }
                }
                Task::none()
            }
            Action::RenameStart => self.start_rename(),
            Action::RenameEdit { text } => {
                if let Some((_, draft)) = &mut self.rename {
                    *draft = text;
                }
                self.rename_note = None;
                Task::none()
            }
            Action::RenameCancel => {
                if !self.renaming {
                    self.rename = None;
                    self.rename_note = None;
                }
                Task::none()
            }
            Action::RenameSave => self.save_rename(),
            Action::NewBro => self.open_new_bro(),
            Action::NewBroName { text } => {
                if !self.new_bro.busy {
                    self.new_bro.name = text;
                }
                Task::none()
            }
            Action::NewBroCreate => {
                let name = self.new_bro.name.trim().to_string();
                if self.new_bro.busy || name.is_empty() {
                    return Task::none();
                }
                self.new_bro.busy = true;
                self.new_bro.note = None;
                let a = self.new_bro.avatar;
                Task::perform(
                    call(&self.api, move |api| api.create_bro(Some(&name), Some(a))),
                    Message::BroCreated,
                )
            }
            Action::AvatarPageClose => {
                if self.page == Page::BroAvatar && self.avatar_from_profile {
                    self.avatar_from_profile = false;
                    self.avatar_note = None;
                    self.page = Page::BroProfile;
                    return Task::none();
                }
                self.page = Page::Group;
                self.avatar_bro = None;
                self.avatar_note = None;
                if self.selected.is_none() {
                    self.narrow_open = false;
                }
                Task::none()
            }
            Action::BroProfileClose => {
                self.page = Page::Group;
                self.avatar_from_profile = false;
                self.avatar_bro = None;
                self.avatar_note = None;
                if self.selected.is_none() {
                    self.narrow_open = false;
                }
                Task::none()
            }
            Action::AvatarPageOpen => {
                if self.page == Page::BroProfile {
                    let Some(bro) = self
                        .avatar_bro
                        .as_deref()
                        .and_then(|id| self.bros.iter().find(|b| b.id == id))
                        .cloned()
                    else {
                        return Task::none();
                    };
                    if !self.owns(&bro) {
                        return Task::none();
                    }
                    self.avatar_confirmed = Some((bro.id.clone(), bro.avatar));
                    self.avatar_note = None;
                    self.avatar_from_profile = true;
                    self.page = Page::BroAvatar;
                    return Task::none();
                }
                let Some(group) = self.selected.clone() else {
                    return Task::none();
                };
                let Some(bro) = self.dm_bro(&group).cloned() else {
                    return Task::none();
                };
                if !self.owns(&bro) {
                    return Task::none();
                }
                self.avatar_bro = Some(bro.id.clone());
                self.avatar_confirmed = Some((bro.id.clone(), bro.avatar));
                self.avatar_note = None;
                self.avatar_from_profile = false;
                self.page = Page::BroAvatar;
                self.narrow_open = true;
                Task::none()
            }
            Action::AvatarShape(shape) => {
                if self.page == Page::NewBro {
                    if !self.new_bro.busy {
                        self.new_bro.avatar.shape = shape;
                    }
                    return Task::none();
                }
                let Some(id) = self.avatar_bro.clone() else {
                    return Task::none();
                };
                let cur = self.avatar_of(&id);
                self.save_avatar(Some(BroAvatar {
                    shape,
                    color: cur.color,
                }))
            }
            Action::AvatarColor(c) => {
                if self.page == Page::NewBro {
                    if !self.new_bro.busy {
                        self.new_bro.avatar.color = c;
                    }
                    return Task::none();
                }
                let Some(id) = self.avatar_bro.clone() else {
                    return Task::none();
                };
                let cur = self.avatar_of(&id);
                self.save_avatar(Some(BroAvatar {
                    shape: cur.shape,
                    color: c,
                }))
            }
            Action::AvatarReset => self.save_avatar(None),
            Action::GroupMenuOpen => {
                self.group_menu = true;
                self.self_menu = false;
                Task::none()
            }
            Action::GroupMenuClose => {
                self.group_menu = false;
                Task::none()
            }
            Action::GroupProfileOpen => {
                self.group_menu = false;
                let Some(id) = self.selected.clone() else {
                    return Task::none();
                };
                if let Some(bro) = self.dm_bro(&id) {
                    let bot_id = bro.id.clone();
                    self.avatar_bro = Some(bot_id.clone());
                    self.avatar_from_profile = false;
                    self.avatar_note = None;
                    self.page = Page::BroProfile;
                    self.narrow_open = true;
                    self.bro_runtimes.entry(bot_id.clone()).or_default().loading = true;
                    self.bro_contacts.detail = Some(
                        robroz_ui::cards::v0411::BroDetailState::loading(bot_id.clone()),
                    );
                    let bid = bot_id.clone();
                    let bid2 = bot_id.clone();
                    return Task::batch([
                        self.load_bro_runtime(bot_id),
                        Task::perform(
                            call(&self.api, move |api| api.bro_detail(&bid)),
                            move |result| Message::BroDetailLoaded {
                                bot_id: bid2,
                                result,
                            },
                        ),
                    ]);
                }
                self.page = Page::GroupProfile;
                self.narrow_open = true;
                self.group_edit = None;
                self.group_note = None;
                self.group_settings.entry(id.clone()).or_default().loading = true;
                Task::batch([
                    self.load_group_members(id.clone()),
                    self.load_group_schedules(id.clone()),
                    self.load_group_settings(id),
                ])
            }
            Action::GroupRenameOpen => {
                let open = self.on_action(Action::GroupProfileOpen);
                if self.page == Page::GroupProfile {
                    let _ = self.on_action(Action::GroupEditStart);
                }
                open
            }
            Action::GroupMembersOpen => {
                let open = self.on_action(Action::GroupProfileOpen);
                if self.page == Page::GroupProfile {
                    return Task::batch([open, self.on_action(Action::MembersOpen)]);
                }
                open
            }
            Action::GroupProfileClose => {
                self.page = Page::Group;
                self.group_menu = false;
                self.group_edit = None;
                Task::none()
            }
            Action::FindInChatOpen => {
                self.group_menu = false;
                self.page = Page::FindInChat;
                self.narrow_open = true;
                self.find_query.clear();
                self.find_hits.clear();
                self.find_busy = false;
                Task::none()
            }
            Action::FindInChatClose => {
                self.page = Page::Group;
                self.find_hits.clear();
                Task::none()
            }
            Action::FindInChatEdit { text } => {
                self.find_query = text;
                Task::none()
            }
            Action::FindInChatSubmit => {
                let Some(id) = self.selected.clone() else {
                    return Task::none();
                };
                let q = self.find_query.trim().to_string();
                if q.is_empty() {
                    return Task::none();
                }
                self.find_busy = true;
                Task::perform(
                    call(&self.api, move |api| {
                        api.search_group(&id, &q, robroz_contract::GROUP_SEARCH_DEFAULT_LIMIT)
                    }),
                    Message::GroupSearchLoaded,
                )
            }
            Action::GroupEditStart => {
                if let Some(id) = self.selected.as_deref() {
                    let name = self
                        .convs
                        .get(id)
                        .map(|c| c.name.clone())
                        .unwrap_or_else(|| id.to_string());
                    self.group_edit = Some(name);
                    self.group_note = None;
                }
                Task::none()
            }
            Action::GroupEdit { text } => {
                if !self.group_edit_saving {
                    self.group_edit = Some(text);
                    self.group_note = None;
                }
                Task::none()
            }
            Action::GroupEditCancel => {
                if !self.group_edit_saving {
                    self.group_edit = None;
                    self.group_note = None;
                }
                Task::none()
            }
            Action::GroupEditSave => {
                let Some(id) = self.selected.clone() else {
                    return Task::none();
                };
                let Some(name) = self
                    .group_edit
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                else {
                    return Task::none();
                };
                self.group_edit_saving = true;
                Task::perform(
                    call(&self.api, move |api| api.rename_group(&id, &name)),
                    Message::GroupRenamed,
                )
            }
            Action::GroupDeleteAsk => {
                self.group_menu = false;
                self.group_delete = self.selected.clone();
                Task::none()
            }
            Action::GroupDeleteCancel => {
                self.group_delete = None;
                Task::none()
            }
            Action::GroupDeleteConfirm => {
                let Some(id) = self.group_delete.clone() else {
                    return Task::none();
                };
                let delete_id = id.clone();
                Task::perform(
                    call(&self.api, move |api| api.delete_group(&delete_id)),
                    move |result| Message::GroupDeleted { id, result },
                )
            }
            Action::GroupCopyId => {
                let Some(id) = self.selected.clone() else {
                    return Task::none();
                };
                self.copied_until = Some(now_unix() + 2);
                iced::clipboard::write(id)
            }
            Action::MembersOpen => {
                let Some(id) = self.selected.clone() else {
                    return Task::none();
                };
                self.page = Page::Members;
                self.narrow_open = true;
                self.leader_note = None;
                let members_task = self.load_group_members(id.clone());
                let proto_task = self.load_group_protocol_status(id);
                Task::batch([members_task, proto_task])
            }
            Action::MembersClose => {
                self.page = Page::GroupProfile;
                self.leader_note = None;
                Task::none()
            }
            Action::ProtocolStatusRefresh => {
                let Some(id) = self.selected.clone() else {
                    return Task::none();
                };
                self.leader_note = None;
                self.load_group_protocol_status(id)
            }
            Action::GroupLeaderSet { bot_id } => {
                let Some(id) = self.selected.clone() else {
                    return Task::none();
                };
                if self.is_dm_group(&id) || self.leader_busy {
                    return Task::none();
                }
                self.leader_busy = true;
                self.leader_note = None;
                let gid = id.clone();
                Task::perform(
                    call(&self.api, move |api| {
                        api.set_group_leader(&id, bot_id.as_deref())
                    }),
                    move |result| Message::GroupLeaderUpdated { id: gid, result },
                )
            }
            Action::SelfMenuOpen => {
                self.self_menu = true;
                self.group_menu = false;
                Task::none()
            }
            Action::SelfMenuClose => {
                self.self_menu = false;
                Task::none()
            }
            Action::OpenSettings => {
                self.self_menu = false;
                self.settings_return = false;
                self.page = Page::Settings;
                self.narrow_open = true;
                Task::none()
            }
            Action::SettingsBack => {
                self.admin_tokens.dismiss_plaintext();
                self.admin_tokens.cancel_revoke();
                self.my_tokens.dismiss_plaintext();
                self.my_tokens.cancel_revoke();
                self.page = Page::Settings;
                self.narrow_open = true;
                Task::none()
            }
            Action::SettingsGo { dest } => {
                use robroz_ui::settings::Dest;
                self.settings_return =
                    !matches!(dest, Dest::Language | Dest::Appearance | Dest::Connection);
                let page = match dest {
                    Dest::Language => Page::SettingsLanguage,
                    Dest::Appearance => Page::SettingsAppearance,
                    Dest::Connection => Page::SettingsConnection,
                    Dest::UsersTokens => {
                        if !self
                            .admin_tokens
                            .can_access(self.me.as_ref().map(|m| m.role))
                        {
                            return Task::none();
                        }
                        self.page = Page::SettingsUsersTokens;
                        self.narrow_open = true;
                        self.admin_tokens.users_loading = true;
                        self.admin_tokens.users_error = None;
                        return Task::perform(
                            call(&self.api, |api| api.list_users()),
                            Message::AdminUsersLoaded,
                        );
                    }
                    Dest::MyTokens => {
                        self.page = Page::SettingsMyTokens;
                        self.narrow_open = true;
                        self.my_tokens.loading = true;
                        self.my_tokens.error = None;
                        self.my_tokens.current.last4 = self.api.configured_token_last4();
                        return Task::perform(
                            call(&self.api, |api| api.list_my_tokens()),
                            Message::MyTokensLoaded,
                        );
                    }
                    Dest::Model => return Task::done(Message::OpenModel),
                    Dest::Search => return Task::done(Message::OpenSearch),
                    Dest::Mcp => return Task::done(Message::OpenMcp),
                    Dest::Skills => return Task::done(Message::OpenSkills),
                    Dest::About => return Task::done(Message::OpenAbout),
                    Dest::Memories => return Task::done(Message::OpenMemories),
                    Dest::Routines => return Task::done(Message::OpenRoutines),
                    Dest::ReviewRules => return Task::done(Message::OpenReviewRules),
                };
                self.page = page;
                self.narrow_open = true;
                Task::none()
            }
            Action::SettingsChoose { index } => match self.page {
                Page::SettingsLanguage => match Locale::ALL.get(index) {
                    Some(l) => Task::done(Message::SetLocale(*l)),
                    None => Task::none(),
                },
                Page::SettingsAppearance => match ThemePref::ALL.get(index) {
                    Some(p) => Task::done(Message::SetTheme(*p)),
                    None => Task::none(),
                },
                _ => Task::none(),
            },
            Action::OpenRoutines => {
                self.group_menu = false;
                self.settings_return = false;
                self.page = Page::Routines;
                self.narrow_open = true;
                Task::batch([self.load_routines(), self.load_triggers()])
            }
            Action::SignOut => {
                self.self_menu = false;
                self.sign_out_local()
            }
            Action::HomeSearchEdit { text } => {
                self.home_query = text;
                Task::none()
            }
            Action::TogglePause { id } => {
                let Some(wanted) = self.routines.toggle(&id) else {
                    return Task::none();
                };
                let rid = id.clone();
                let job = call(&self.api, move |api| api.set_paused(&rid, wanted));
                Task::perform(job, move |result| Message::Paused {
                    id: id.clone(),
                    wanted,
                    result,
                })
            }
        }
    }

    /// Marks option boards posted by a bro the signed-in user does not own,
    /// so they show read-only from the start. Unknown ownership changes nothing.
    fn sync_board_owners(&mut self) {
        use robroz_ui::cards::v0414::{ownership, ComponentBody, Ownership};
        let me = self.me.as_ref().map(|m| m.id.clone());
        let mut cards: Vec<(String, String)> = Vec::new();
        for feed in self.feeds.values() {
            for (row, _) in feed.items() {
                if let model::Row::Component(c) = row {
                    if matches!(c.body, ComponentBody::OptionBoard { .. }) {
                        cards.push((c.id.clone(), c.bot_id.clone()));
                    }
                }
            }
        }
        if let Some(d) = &self.thread {
            for c in &d.components {
                if matches!(c.body, ComponentBody::OptionBoard { .. }) {
                    cards.push((c.id.clone(), c.bot_id.clone()));
                }
            }
        }
        for (id, bot_id) in cards {
            let owner = self
                .bros
                .iter()
                .find(|b| b.id == bot_id)
                .and_then(|b| b.owner_user_id.as_deref());
            let not_owner = ownership(me.as_deref(), owner) == Ownership::NotOwner;
            let ui = self.board_ui.entry(id).or_default();
            if ui.not_owner != not_owner && (not_owner || owner.is_some()) {
                ui.not_owner = not_owner;
            }
        }
    }

    /// After a 409, fetch the answered copy of the board from the thread
    /// endpoint (thread cards) or the group event list.
    fn refetch_option_board(&self, card: String) -> Task<Message> {
        let thread = self.thread.as_ref().and_then(|d| {
            d.components
                .iter()
                .any(|c| c.id == card)
                .then(|| (d.group_id.clone(), d.root_message_id.clone()))
        });
        let group = self.group_of_component(&card);
        if thread.is_none() && group.is_none() {
            return Task::none();
        }
        let job = call(&self.api, move |api| match thread {
            Some((group, root)) => api
                .get_thread_page(&group, &root, None, None)
                .map(|page| page.components),
            None => api.group_cards(&group.unwrap_or_default()),
        });
        Task::perform(job, move |result| Message::OptionBoardRefetched {
            card: card.clone(),
            result,
        })
    }

    /// Puts a re-read card in place of the one with the same id, in the
    /// main feeds and in the open thread drawer.
    fn replace_component(&mut self, fresh: robroz_ui::cards::v0414::ComponentCard) {
        for feed in self.feeds.values_mut() {
            feed.replace_component(fresh.clone());
        }
        if let Some(d) = self.thread.as_mut() {
            if let Some(slot) = d.components.iter_mut().find(|c| c.id == fresh.id) {
                *slot = fresh;
            }
        }
    }

    fn answer_option_board(&mut self, card: String, options: Vec<String>) -> Task<Message> {
        if !self
            .board_ui
            .entry(card.clone())
            .or_default()
            .begin(options.clone())
        {
            return Task::none();
        }
        let (id, body) = (card.clone(), options);
        let job = call(&self.api, move |api| api.answer_option_board(&id, &body));
        Task::perform(job, move |result| Message::OptionBoardAnswered {
            card: card.clone(),
            result,
        })
    }

    fn send_choice(&self, card: String, ids: Vec<String>) -> Task<Message> {
        let (id, body) = (card.clone(), ids.clone());
        let job = call(&self.api, move |api| api.answer_choice(&id, &body));
        Task::perform(job, move |result| Message::Answered {
            card: card.clone(),
            sent: ids.clone(),
            result,
        })
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.update_message(message);
        self.sync_board_owners();
        Task::batch([task, self.load_component_images()])
    }

    fn update_message(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::OpenTasks => {
                self.page = Page::Tasks;
                self.narrow_open = true;
                return self.load_tasks();
            }
            Message::SecretRequestsLoaded { group_id, result } => {
                if let Ok(list) = result {
                    self.secret_requests.insert(group_id, list.requests);
                }
            }
            Message::SecretRequestUpdated {
                group_id,
                id,
                result,
            } => {
                let form = self.secret_forms.entry(id.clone()).or_default();
                form.submitting = false;
                match result {
                    Ok(updated) => {
                        form.clear_secret();
                        let list = self.secret_requests.entry(group_id).or_default();
                        if let Some(slot) = list.iter_mut().find(|c| c.id == updated.id) {
                            *slot = updated;
                        } else {
                            list.push(updated);
                        }
                    }
                    Err(e) => {
                        form.error = Some(e.reason());
                    }
                }
            }
            Message::McpProposalsLoaded { group_id, result } => {
                if let Ok(list) = result {
                    self.mcp_proposals.insert(group_id, list.proposals);
                }
            }
            Message::McpProposalAccepted {
                group_id,
                id,
                result,
            } => {
                let form = self.mcp_proposal_forms.entry(id.clone()).or_default();
                form.submitting = false;
                match result {
                    Ok(resp) => {
                        form.clear_secrets();
                        let list = self.mcp_proposals.entry(group_id).or_default();
                        if let Some(slot) = list.iter_mut().find(|c| c.id == resp.proposal.id) {
                            *slot = resp.proposal;
                        } else {
                            list.push(resp.proposal);
                        }
                    }
                    Err(e) => {
                        form.error = Some(e.reason());
                    }
                }
            }
            Message::McpProposalDismissed {
                group_id,
                id,
                result,
            } => {
                let form = self.mcp_proposal_forms.entry(id.clone()).or_default();
                form.submitting = false;
                match result {
                    Ok(updated) => {
                        form.clear_secrets();
                        let list = self.mcp_proposals.entry(group_id).or_default();
                        if let Some(slot) = list.iter_mut().find(|c| c.id == updated.id) {
                            *slot = updated;
                        } else {
                            list.push(updated);
                        }
                    }
                    Err(e) => {
                        form.error = Some(e.reason());
                    }
                }
            }
            Message::ScheduleRunsLoaded { id, append, result } => {
                let h = self.routines_w4.histories.entry(id).or_default();
                match result {
                    Ok(page) => {
                        if append {
                            h.append_page(page.runs, page.next_cursor);
                        } else {
                            h.set_first_page(page.runs, page.next_cursor);
                        }
                    }
                    Err(e) => {
                        h.loading = false;
                        h.error = Some(e.reason());
                    }
                }
            }
            Message::ScheduleRunNowDone { id, result } => {
                let rn = self.routines_w4.run_now.entry(id.clone()).or_default();
                match result {
                    Ok(resp) => {
                        rn.succeeded();
                        let h = self.routines_w4.histories.entry(id).or_default();
                        h.prepend_run(resp.run);
                    }
                    Err(ApiError::ScheduleRunInProgress) => {
                        rn.conflict_in_progress();
                    }
                    Err(e) => {
                        rn.failed(e.reason());
                    }
                }
            }
            Message::SchedulePatched { id, result } => match result {
                Ok(entry) => {
                    self.routines.confirm(RoutineRow::from_entry(&entry));
                    self.routines_w4.editing.remove(&id);
                }
                Err(e) => {
                    if let Some(f) = self.routines_w4.editing.get_mut(&id) {
                        f.saving = false;
                        f.error = Some(e.reason());
                    }
                }
            },
            Message::RerunTask(task_id) => {
                if self.rerunning_tasks.contains(&task_id) {
                    return Task::none();
                }
                self.rerunning_tasks.insert(task_id.clone());
                self.rerun_errors.remove(&task_id);
                let tid = task_id.clone();
                return Task::perform(
                    call(&self.api, move |api| api.rerun_task(&tid)),
                    move |result| Message::TaskRerunDone { task_id, result },
                );
            }
            Message::TaskRerunDone { task_id, result } => {
                self.rerunning_tasks.remove(&task_id);
                match result {
                    Ok(_) => {
                        self.rerun_errors.remove(&task_id);
                        for feed in self.feeds.values_mut() {
                            feed.mark_task_queued(&task_id);
                        }
                    }
                    Err(e) => {
                        self.rerun_errors.insert(task_id, e.reason());
                    }
                }
            }
            Message::RoutineProposalsLoaded { group_id, result } => {
                if let Ok(list) = result {
                    self.routine_proposals.insert(group_id, list.proposals);
                }
            }
            Message::RoutineProposalEdited {
                group_id,
                id,
                result,
            } => {
                let form = self.routine_proposal_forms.entry(id.clone()).or_default();
                form.submitting = false;
                match result {
                    Ok(updated) => {
                        form.editing = false;
                        form.stale = false;
                        form.error = None;
                        let list = self.routine_proposals.entry(group_id).or_default();
                        if let Some(slot) = list.iter_mut().find(|c| c.id == updated.id) {
                            *slot = updated;
                        } else {
                            list.push(updated);
                        }
                    }
                    Err(ApiError::RoutineProposalStale) => {
                        form.mark_stale();
                        return self.load_group_routine_proposals(group_id);
                    }
                    Err(e) => {
                        form.error = Some(e.reason());
                    }
                }
            }
            Message::RoutineProposalAccepted {
                group_id,
                id,
                result,
            } => {
                let form = self.routine_proposal_forms.entry(id.clone()).or_default();
                form.submitting = false;
                match result {
                    Ok(resp) => {
                        form.editing = false;
                        form.stale = false;
                        form.error = None;
                        if self
                            .routines
                            .rows
                            .iter()
                            .any(|r| r.id == resp.schedule.schedule.id)
                        {
                            self.routines
                                .confirm(RoutineRow::from_entry(&resp.schedule));
                        } else {
                            self.routines
                                .rows
                                .push(RoutineRow::from_entry(&resp.schedule));
                        }
                        let list = self.routine_proposals.entry(group_id).or_default();
                        if let Some(slot) = list.iter_mut().find(|c| c.id == resp.proposal.id) {
                            *slot = resp.proposal;
                        } else {
                            list.push(resp.proposal);
                        }
                    }
                    Err(ApiError::RoutineProposalStale) => {
                        form.mark_stale();
                        return self.load_group_routine_proposals(group_id);
                    }
                    Err(e) => {
                        form.error = Some(e.reason());
                    }
                }
            }
            Message::RoutineProposalDismissed {
                group_id,
                id,
                result,
            } => {
                let form = self.routine_proposal_forms.entry(id.clone()).or_default();
                form.submitting = false;
                match result {
                    Ok(updated) => {
                        form.editing = false;
                        form.stale = false;
                        form.error = None;
                        let list = self.routine_proposals.entry(group_id).or_default();
                        if let Some(slot) = list.iter_mut().find(|c| c.id == updated.id) {
                            *slot = updated;
                        } else {
                            list.push(updated);
                        }
                    }
                    Err(ApiError::RoutineProposalStale) => {
                        form.mark_stale();
                        return self.load_group_routine_proposals(group_id);
                    }
                    Err(e) => {
                        form.error = Some(e.reason());
                    }
                }
            }
            Message::TriggersLoaded(result) => {
                self.triggers.base_url = Some(
                    self.conn
                        .as_ref()
                        .map(|c| c.base().to_string())
                        .unwrap_or_else(|| "https://host.example".to_string()),
                );
                self.triggers.loading = false;
                match result {
                    Ok(list) => {
                        self.triggers.triggers = list.triggers;
                        self.triggers.error = None;
                    }
                    Err(e) => {
                        self.triggers.error = Some(e.reason());
                    }
                }
            }
            Message::TriggerCreated(TriggerCreatedResult(result)) => {
                self.triggers.form.submitting = false;
                match result {
                    Ok(resp) => {
                        self.triggers.creating = false;
                        self.triggers.form.error = None;
                        let trigger_id = resp.trigger.id.clone();
                        let webhook_path = resp
                            .trigger
                            .webhook_path
                            .clone()
                            .unwrap_or_else(|| format!("/api/hooks/{trigger_id}"));
                        self.triggers.base_url = Some(
                            self.conn
                                .as_ref()
                                .map(|c| c.base().to_string())
                                .unwrap_or_else(|| "https://host.example".to_string()),
                        );
                        let webhook_path = self.triggers.webhook_url(&webhook_path);
                        self.triggers.upsert(resp.trigger);
                        if let Some(secret) = resp.secret {
                            self.triggers.one_time_secret =
                                Some(robroz_ui::cards::v047::OneTimeSecretCard::new(
                                    trigger_id,
                                    webhook_path,
                                    secret,
                                ));
                        }
                    }
                    Err(e) => {
                        self.triggers.form.error = Some(e.reason());
                    }
                }
            }
            Message::TriggerPatched { id, result } => {
                self.triggers.toggling.remove(&id);
                match result {
                    Ok(trg) => {
                        self.triggers.upsert(trg);
                        self.triggers.error = None;
                    }
                    Err(e) => {
                        if matches!(e, ApiError::NotBroOwner { .. }) {
                            if let Some(trg) = self.triggers.triggers.iter().find(|t| t.id == id) {
                                self.triggers
                                    .denied_bots
                                    .insert(trg.assignee_bot_id.clone());
                            }
                        }
                        self.triggers.error = Some(e.reason());
                    }
                }
            }
            Message::TriggerDeleted { id, result } => {
                self.triggers.deleting.remove(&id);
                match result {
                    Ok(()) => {
                        self.triggers.remove(&id);
                        self.triggers.error = None;
                    }
                    Err(e) => {
                        if matches!(e, ApiError::NotBroOwner { .. }) {
                            if let Some(trg) = self.triggers.triggers.iter().find(|t| t.id == id) {
                                self.triggers
                                    .denied_bots
                                    .insert(trg.assignee_bot_id.clone());
                            }
                        }
                        self.triggers.error = Some(e.reason());
                    }
                }
            }
            Message::TriggerSecretCopyReset(gen) => {
                if let Some(card) = self.triggers.one_time_secret.as_mut() {
                    card.clear_copied_if(gen);
                }
            }
            Message::GroupSettingsLoaded { group_id, result } => {
                let st = self.group_settings.entry(group_id).or_default();
                st.loading = false;
                match result {
                    Ok(settings) => st.apply_loaded(settings),
                    Err(e) => st.error = Some(e.reason()),
                }
            }
            Message::GroupSettingsSaved { group_id, result } => {
                let st = self.group_settings.entry(group_id).or_default();
                st.saving = false;
                match result {
                    Ok(settings) => {
                        st.apply_loaded(settings);
                        st.saved = true;
                    }
                    Err(e) => {
                        st.saved = false;
                        st.error = Some(e.reason());
                    }
                }
            }
            Message::DraftsLoaded { group_id, result } => {
                let previous = self.draft_cards.get(&group_id).cloned().unwrap_or_default();
                match result {
                    Ok(list) => {
                        for old in &previous {
                            if let Some(f) = self.draft_forms.get_mut(&old.id) {
                                f.finish_refresh();
                            }
                        }
                        self.draft_cards.insert(group_id, list.drafts);
                    }
                    Err(e) => {
                        for old in &previous {
                            if let Some(f) = self.draft_forms.get_mut(&old.id) {
                                if f.refreshing {
                                    f.refreshing = false;
                                    f.error = Some(e.reason());
                                }
                            }
                        }
                    }
                }
            }
            Message::DraftUpdated {
                group_id,
                id,
                result,
            } => {
                let f = self.draft_forms.entry(id.clone()).or_default();
                f.saving = false;
                match result {
                    Ok(updated) => {
                        f.editing = false;
                        f.stale = false;
                        f.error = None;
                        let list = self.draft_cards.entry(group_id).or_default();
                        if let Some(slot) = list.iter_mut().find(|d| d.id == updated.id) {
                            *slot = updated;
                        } else {
                            list.insert(0, updated);
                        }
                    }
                    Err(ApiError::DraftStale) => {
                        f.mark_stale();
                    }
                    Err(ApiError::DraftAlreadyFinalized) => {
                        f.editing = false;
                        f.stale = false;
                        f.error = None;
                        return self.load_group_drafts(group_id);
                    }
                    Err(ApiError::DraftNotFound) => {
                        f.editing = false;
                        f.error = Some(ApiError::DraftNotFound.reason());
                        return self.load_group_drafts(group_id);
                    }
                    Err(e) => {
                        f.error = Some(e.reason());
                    }
                }
            }
            Message::DraftSent {
                group_id,
                id,
                result,
            } => {
                let f = self.draft_forms.entry(id.clone()).or_default();
                f.sending = false;
                match result {
                    Ok(updated) => {
                        f.editing = false;
                        f.stale = false;
                        f.error = None;
                        let list = self.draft_cards.entry(group_id).or_default();
                        if let Some(slot) = list.iter_mut().find(|d| d.id == updated.id) {
                            *slot = updated;
                        }
                    }
                    Err(ApiError::DraftStale) => {
                        f.mark_stale();
                    }
                    Err(ApiError::DraftAlreadyFinalized) => {
                        f.editing = false;
                        f.stale = false;
                        f.error = None;
                        return self.load_group_drafts(group_id);
                    }
                    Err(ApiError::DraftNotFound) => {
                        f.error = Some(ApiError::DraftNotFound.reason());
                        return self.load_group_drafts(group_id);
                    }
                    Err(e) => {
                        f.error = Some(e.reason());
                    }
                }
            }
            Message::DraftDiscarded {
                group_id,
                id,
                result,
            } => {
                let f = self.draft_forms.entry(id.clone()).or_default();
                f.discarding = false;
                match result {
                    Ok(updated) => {
                        f.editing = false;
                        f.stale = false;
                        f.error = None;
                        let list = self.draft_cards.entry(group_id).or_default();
                        if let Some(slot) = list.iter_mut().find(|d| d.id == updated.id) {
                            *slot = updated;
                        }
                    }
                    Err(ApiError::DraftStale) => {
                        f.mark_stale();
                    }
                    Err(ApiError::DraftAlreadyFinalized) => {
                        f.editing = false;
                        f.stale = false;
                        f.error = None;
                        return self.load_group_drafts(group_id);
                    }
                    Err(ApiError::DraftNotFound) => {
                        f.error = Some(ApiError::DraftNotFound.reason());
                        return self.load_group_drafts(group_id);
                    }
                    Err(e) => {
                        f.error = Some(e.reason());
                    }
                }
            }
            Message::BroRuntimeLoaded { bot_id, result } => {
                let st = self.bro_runtimes.entry(bot_id).or_default();
                st.loading = false;
                match result {
                    Ok(rt) => st.apply_loaded_settings(&rt),
                    Err(e) => st.error = Some(e.reason()),
                }
            }
            Message::BroRuntimeSaved { bot_id, result } => {
                let st = self.bro_runtimes.entry(bot_id).or_default();
                st.saving = false;
                match result {
                    Ok(rt) => {
                        st.apply_loaded(&rt);
                        st.saved = true;
                    }
                    Err(e) => {
                        st.saved = false;
                        st.error = Some(e.reason());
                    }
                }
            }
            Message::BroDelegationSaved { bot_id, result } => {
                let st = self.bro_runtimes.entry(bot_id).or_default();
                st.delegation_saving = false;
                match result {
                    Ok(saved) => st.apply_delegation_saved(&saved),
                    Err(e) => {
                        st.delegation_saved = false;
                        st.delegation_error = Some(e.reason());
                    }
                }
            }
            Message::AdminUsersLoaded(result) => match result {
                Ok(res) => {
                    self.admin_tokens.on_users_loaded(res.users);
                    if let Some(uid) = self.admin_tokens.selected_user_id.clone() {
                        self.admin_tokens.tokens_loading = true;
                        self.admin_tokens.tokens_error = None;
                        let u = uid.clone();
                        return Task::perform(
                            call(&self.api, move |api| api.list_user_tokens(&u)),
                            move |result| Message::AdminTokensLoaded {
                                user_id: uid,
                                result,
                            },
                        );
                    }
                }
                Err(ApiError::NotAdmin) => {
                    self.admin_tokens.on_forbidden();
                    self.page = Page::Settings;
                }
                Err(e) => {
                    self.admin_tokens.users_loading = false;
                    self.admin_tokens.users_error = Some(e.reason());
                }
            },
            Message::AdminUserCreated(result) => match result {
                Ok(user) => {
                    let uid = user.id.clone();
                    self.admin_tokens.on_user_created(user);
                    self.admin_tokens.tokens_loading = true;
                    let u = uid.clone();
                    return Task::perform(
                        call(&self.api, move |api| api.list_user_tokens(&u)),
                        move |result| Message::AdminTokensLoaded {
                            user_id: uid,
                            result,
                        },
                    );
                }
                Err(ApiError::NotAdmin) => {
                    self.admin_tokens.on_forbidden();
                    self.page = Page::Settings;
                }
                Err(ApiError::UserNameTaken) => {
                    self.admin_tokens.create_user.set_name_taken();
                }
                Err(e) => {
                    self.admin_tokens.create_user.submitting = false;
                    self.admin_tokens.create_user.error = Some(e.reason());
                }
            },
            Message::AdminTokensLoaded { user_id, result } => match result {
                Ok(res) => {
                    self.admin_tokens.on_tokens_loaded(&user_id, res.tokens);
                }
                Err(ApiError::NotAdmin) => {
                    self.admin_tokens.on_forbidden();
                    self.page = Page::Settings;
                }
                Err(e) => {
                    if self.admin_tokens.selected_user_id.as_deref() == Some(user_id.as_str()) {
                        self.admin_tokens.tokens_loading = false;
                        self.admin_tokens.tokens_error = Some(e.reason());
                    }
                }
            },
            Message::AdminTokenCreated(result) => match result {
                Ok(RedactedCreatedToken(created)) => {
                    self.admin_tokens.on_token_created(created);
                }
                Err(ApiError::NotAdmin) => {
                    self.admin_tokens.on_forbidden();
                    self.page = Page::Settings;
                }
                Err(e) => {
                    self.admin_tokens.create_token.submitting = false;
                    self.admin_tokens.create_token.error = Some(e.reason());
                }
            },
            Message::AdminTokenRevoked { user_id, result } => match result {
                Ok(()) => {
                    self.admin_tokens.cancel_revoke();
                    if !user_id.is_empty() {
                        let u = user_id.clone();
                        return Task::perform(
                            call(&self.api, move |api| api.list_user_tokens(&u)),
                            move |result| Message::AdminTokensLoaded { user_id, result },
                        );
                    }
                }
                Err(ApiError::NotAdmin) => {
                    self.admin_tokens.on_forbidden();
                    self.page = Page::Settings;
                }
                Err(e) => {
                    if let Some(dlg) = self.admin_tokens.revoke_confirm.as_mut() {
                        dlg.revoking = false;
                        dlg.error = Some(e.reason());
                    }
                }
            },
            Message::AdminPlaintextCopyReset(gen) => {
                if let Some(dlg) = self.admin_tokens.plaintext_dialog.as_mut() {
                    dlg.clear_copied_if(gen);
                }
            }
            Message::MyTokensLoaded(result) => match result {
                Ok(res) => self.my_tokens.on_loaded(res.tokens),
                Err(ApiError::NotTokenOwner) => self.my_tokens.on_unavailable(),
                Err(e) if is_unauthorized(&e) => return self.sign_out_local(),
                Err(e) => {
                    self.my_tokens.loading = false;
                    self.my_tokens.loaded = true;
                    self.my_tokens.error = Some(e.reason());
                }
            },
            Message::MyTokenCreated(result) => match result {
                Ok(RedactedCreatedToken(created)) => {
                    // Stronger local check: if the new plaintext is the token
                    // this client is signed in with, remember its id.
                    if self.api.configured_token_equals(&created.token) {
                        self.my_tokens
                            .note_created_is_current(created.meta.id.clone());
                    }
                    self.my_tokens.on_created(created);
                }
                Err(ApiError::TokenLimitReached) => {
                    self.my_tokens.on_limit_reached();
                    // Refresh the count shown in the header.
                    return Task::perform(
                        call(&self.api, |api| api.list_my_tokens()),
                        Message::MyTokensLoaded,
                    );
                }
                Err(ApiError::NotTokenOwner) => self.my_tokens.on_unavailable(),
                Err(e) if is_unauthorized(&e) => return self.sign_out_local(),
                Err(e) => {
                    self.my_tokens.create.submitting = false;
                    self.my_tokens.create.error = Some(e.reason());
                }
            },
            Message::MyTokenRevoked { current, result } => match result {
                Ok(()) => {
                    self.my_tokens.cancel_revoke();
                    self.my_tokens.on_revoked_other();
                    if current {
                        // The token in use is gone: every later request is a
                        // 401. Go straight to the signed-out connection form.
                        return self.sign_out_local();
                    }
                    self.my_tokens.loading = true;
                    return Task::perform(
                        call(&self.api, |api| api.list_my_tokens()),
                        Message::MyTokensLoaded,
                    );
                }
                Err(e) if is_unauthorized(&e) => return self.sign_out_local(),
                Err(ApiError::NotTokenOwner) => {
                    if let Some(dlg) = self.my_tokens.revoke_confirm.as_mut() {
                        dlg.revoking = false;
                        dlg.error = Some(i18n::t(Text::HostNotTokenOwner).to_string());
                    }
                }
                Err(e) => {
                    if let Some(dlg) = self.my_tokens.revoke_confirm.as_mut() {
                        dlg.revoking = false;
                        dlg.error = Some(e.reason());
                    }
                }
            },
            Message::MyPlaintextCopyReset(gen) => {
                if let Some(dlg) = self.my_tokens.plaintext_dialog.as_mut() {
                    dlg.clear_copied_if(gen);
                }
            }
            Message::BrosPrefsLoaded(result) => {
                if let Ok(mut list) = result {
                    // A screenshot fixture may have stored its presets after
                    // this request read the fake host. Use the current presets.
                    if self.fake && std::env::var("ROBROZ_PAGE").as_deref() == Ok("bro-sidebar") {
                        if let Ok(current) = self.api.bros_prefs() {
                            list = current;
                        }
                    }
                    self.bro_contacts.apply_prefs_list(list);
                }
            }
            Message::BroDetailLoaded { bot_id, result } => {
                if let Some(d) = self
                    .bro_contacts
                    .detail
                    .as_mut()
                    .filter(|d| d.bot_id == bot_id)
                {
                    match result {
                        Ok(det) => {
                            self.bro_contacts.set_paused(&det.bro.id, det.paused);
                            self.bro_contacts.apply_prefs(robroz_contract::BroPrefs {
                                bot_id: det.bro.id.clone(),
                                pinned: det.pinned,
                                hidden: det.hidden,
                            });
                            if let Some(d) = self.bro_contacts.detail.as_mut() {
                                d.on_loaded(det);
                            }
                        }
                        Err(e) => {
                            d.loading = false;
                            d.error = Some(e.reason());
                        }
                    }
                }
            }
            Message::BroDescriptionSaved { bot_id, result } => {
                if let Some(d) = self
                    .bro_contacts
                    .detail
                    .as_mut()
                    .filter(|d| d.bot_id == bot_id)
                {
                    match result {
                        Ok(det) => d.on_description_saved(det),
                        Err(ApiError::BroDescriptionTooLong) => d.on_description_too_long(),
                        Err(e) => {
                            d.desc_saving = false;
                            d.desc_error = Some(e.reason());
                        }
                    }
                }
            }
            Message::BroPrefsPatched { bot_id, result } => match result {
                Ok(p) => self.bro_contacts.apply_prefs(p),
                Err(e) => {
                    if let Some(d) = self
                        .bro_contacts
                        .detail
                        .as_mut()
                        .filter(|d| d.bot_id == bot_id)
                    {
                        d.busy = None;
                        d.action_error = Some(e.reason());
                    }
                }
            },
            Message::BroPausedResult {
                bot_id,
                paused,
                result,
            } => {
                if let Some(d) = self
                    .bro_contacts
                    .detail
                    .as_mut()
                    .filter(|d| d.bot_id == bot_id)
                {
                    d.busy = None;
                }
                match result {
                    Ok(()) => self.bro_contacts.set_paused(&bot_id, paused),
                    Err(e) => {
                        if let Some(d) = self
                            .bro_contacts
                            .detail
                            .as_mut()
                            .filter(|d| d.bot_id == bot_id)
                        {
                            d.action_error = Some(e.reason());
                        }
                    }
                }
            }
            Message::BroPauseAllResult { paused, result } => {
                if let Some(d) = self.bro_contacts.detail.as_mut() {
                    d.busy = None;
                }
                match result {
                    Ok(()) => {
                        let owned: Vec<String> = self
                            .bros
                            .iter()
                            .filter(|b| self.owns(b))
                            .map(|b| b.id.clone())
                            .collect();
                        for bid in owned {
                            self.bro_contacts.set_paused(&bid, paused);
                        }
                    }
                    Err(e) => {
                        if let Some(d) = self.bro_contacts.detail.as_mut() {
                            d.action_error = Some(e.reason());
                        }
                    }
                }
            }
            Message::BroCopied(result) => match result {
                Ok(det) => {
                    let new_bro = det.bro.clone();
                    let new_id = new_bro.id.clone();
                    let dm_id = new_bro.dm_group_id.clone();
                    self.bros.push(new_bro.clone());
                    if let Some(dm) = dm_id.clone() {
                        self.convs.upsert(&dm, &new_bro.name, true);
                        self.selected = Some(dm);
                    }
                    self.avatar_bro = Some(new_id.clone());
                    let mut d = robroz_ui::cards::v0411::BroDetailState::loading(new_id.clone());
                    d.on_loaded(det);
                    self.bro_contacts.detail = Some(d);
                    self.page = Page::BroProfile;
                    return self.load_bros();
                }
                Err(e) => {
                    if let Some(d) = self.bro_contacts.detail.as_mut() {
                        d.busy = None;
                        d.copy_confirm = false;
                        d.action_error = Some(e.reason());
                    }
                }
            },
            Message::BroDeleted { bot_id, result } => match result {
                Ok(()) => {
                    let dm = self
                        .bros
                        .iter()
                        .find(|b| b.id == bot_id)
                        .and_then(|b| b.dm_group_id.clone());
                    self.bros.retain(|b| b.id != bot_id);
                    if let Some(dm_id) = dm {
                        self.convs.remove(&dm_id);
                        if self.selected.as_deref() == Some(dm_id.as_str()) {
                            self.selected = None;
                        }
                    }
                    self.bro_contacts.remove_bro(&bot_id);
                    self.avatar_bro = None;
                    self.page = Page::Group;
                    self.narrow_open = false;
                    return self.load_bros();
                }
                Err(ApiError::BroHasActiveTasks) => {
                    if let Some(d) = self
                        .bro_contacts
                        .detail
                        .as_mut()
                        .filter(|d| d.bot_id == bot_id)
                    {
                        d.on_delete_active_tasks();
                    }
                }
                Err(e) => {
                    if let Some(d) = self
                        .bro_contacts
                        .detail
                        .as_mut()
                        .filter(|d| d.bot_id == bot_id)
                    {
                        d.busy = None;
                        d.delete_error = Some(e.reason());
                    }
                }
            },
            Message::PausedPromptResumed {
                group_id,
                bot_id,
                result,
            } => match result {
                Ok(()) => {
                    self.bro_contacts.set_paused(&bot_id, false);
                    self.bro_contacts.paused_prompts.remove(&group_id);
                    self.send_note.remove(&group_id);
                }
                Err(e) => {
                    if let Some(p) = self.bro_contacts.paused_prompts.get_mut(&group_id) {
                        p.resuming = false;
                        p.error = Some(e.reason());
                    }
                }
            },
            Message::VoiceTranscribed { group_id, result } => {
                self.voice_recorder.phase = robroz_ui::cards::v046::VoicePhase::Idle;
                match result {
                    Ok(tr) => {
                        self.voice_recorder.error = None;
                        let existing = self.drafts.get(&group_id).map(|d| d.as_str()).unwrap_or("");
                        let merged =
                            robroz_ui::cards::v046::append_transcript_to_draft(existing, &tr.text);
                        self.drafts.insert(group_id, merged);
                    }
                    Err(e) => {
                        // Preserve existing composer draft on voice error.
                        self.voice_recorder.error = Some(e.reason());
                    }
                }
            }
            Message::ImageUploaded {
                group_id,
                name,
                preview_bytes,
                result,
            } => {
                let strip = self.composer_images.entry(group_id).or_default();
                strip.uploading = false;
                match result {
                    Ok(att) => {
                        let _ = strip.push(DraftImage {
                            id: att.id,
                            name,
                            mime: att.mime,
                            size_bytes: att.size_bytes as usize,
                            preview_bytes: Some(preview_bytes),
                        });
                    }
                    Err(e) => {
                        strip.error = Some(e.reason());
                    }
                }
            }
            Message::OptionBoardAnswered { card, result } => match result {
                Ok(raw) => {
                    self.board_ui.entry(card.clone()).or_default().finish_ok();
                    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
                        event_decode::remember_component(&value);
                        if let Ok((event, extras)) = event_decode::parse_event(value) {
                            if let Some(group) = self.group_of_component(&card) {
                                self.apply_event_with(group, &event, extras.as_ref());
                            }
                            if let Some(d) = self.thread.as_mut() {
                                let card = match &event {
                                    Event::Delivery { id, .. } => event_decode::component_for(id),
                                    _ => None,
                                };
                                d.apply_delivery(&event, card);
                            }
                        }
                    }
                }
                Err(e) => {
                    let (status, code) = option_board_error(&e);
                    self.board_ui
                        .entry(card.clone())
                        .or_default()
                        .finish_err(status, code);
                    if status == 409 {
                        return self.refetch_option_board(card);
                    }
                }
            },
            Message::OptionBoardRefetched { card, result } => {
                if let Ok(cards) = result {
                    if let Some(fresh) = cards.into_iter().find(|c| c.id == card && c.is_answered())
                    {
                        self.replace_component(fresh);
                    }
                }
            }
            Message::ComponentImageFetched { image_id, result } => match result {
                Ok(bytes) => {
                    self.component_images
                        .insert(image_id, robroz_ui::cards::v0414::gallery_image(bytes));
                }
                _ => {
                    self.component_images
                        .insert(image_id, Err(robroz_ui::cards::v0414::GalleryImageError));
                }
            },
            Message::ImageFetched {
                attachment_id,
                result,
            } => match result {
                Ok(bytes) if !bytes.is_empty() => {
                    self.image_cache.insert(
                        attachment_id,
                        Ok(iced::widget::image::Handle::from_bytes(bytes)),
                    );
                }
                Ok(_) => {
                    self.image_cache
                        .insert(attachment_id, Err(images::load_failed().to_string()));
                }
                Err(e) => {
                    self.image_cache.insert(attachment_id, Err(e.reason()));
                }
            },
            Message::ThreadLoaded {
                group_id,
                root_message_id,
                result,
            } => {
                if let Some(d) = self.thread.as_mut() {
                    if d.group_id == group_id && d.root_message_id == root_message_id {
                        match result {
                            Ok(data) => {
                                d.loaded(data.page, data.components);
                                if let Some(feed) = self.feeds.get_mut(&group_id) {
                                    feed.sync_thread(d);
                                }
                            }
                            Err(e) => d.failed(e.reason()),
                        }
                    }
                }
            }
            Message::ThreadReplied {
                group_id,
                root_message_id,
                result,
            } => {
                if let Some(d) = self.thread.as_mut() {
                    if d.group_id == group_id && d.root_message_id == root_message_id {
                        match result {
                            Ok(said) => {
                                d.sent(said.message);
                                if let Some(feed) = self.feeds.get_mut(&group_id) {
                                    feed.sync_thread(d);
                                }
                            }
                            Err(e) => d.failed(e.reason()),
                        }
                    }
                }
            }
            Message::TasksLoaded(result) => match result {
                Ok(page) => self.tasks.loaded(page),
                Err(err) => self.tasks.failed(err.reason()),
            },
            Message::OpenRoutines => {
                self.page = Page::Routines;
                self.narrow_open = true;
                return self.load_routines();
            }
            Message::OpenMemories => {
                self.memories.set_active_group(self.selected.clone());
                self.page = Page::Memories;
                self.narrow_open = true;
                self.memories.reset_ui(false);
                return self.load_memories();
            }
            Message::OpenAbout => {
                self.page = Page::About;
                self.narrow_open = true;
                self.memories.reset_ui(true);
                return self.load_memories();
            }
            Message::OpenSearch => {
                self.page = Page::Search;
                self.narrow_open = true;
                self.search.test = None;
                self.search.note = None;
                return Task::perform(
                    call(&self.api, |api| api.search_settings()),
                    Message::SearchLoaded,
                );
            }
            Message::SearchLoaded(result) => match result {
                Ok(cur) => self.search.load(cur),
                Err(err) => self.search.note = Some(err.reason()),
            },
            Message::SearchSaved(result) => match result {
                Ok(cur) => {
                    self.search.saved(cur);
                    return Task::perform(
                        call(&self.api, |api| api.test_search()),
                        Message::SearchTested,
                    );
                }
                Err(err) => self.search.save_failed(&err.reason()),
            },
            Message::SearchTested(result) => match result {
                Ok((ok, error)) => self.search.tested(ok, error),
                Err(err) => self.search.tested(false, Some(err.reason())),
            },
            Message::OpenModel => {
                self.page = Page::Model;
                self.narrow_open = true;
                self.model_settings.test = None;
                self.model_settings.note = None;
                return Task::perform(
                    call(&self.api, |api| api.model_settings()),
                    Message::ModelLoaded,
                );
            }
            Message::ModelLoaded(result) => match result {
                Ok(cur) => self.model_settings.load(cur),
                Err(err) => self.model_settings.note = Some(err.reason()),
            },
            Message::ModelSaved(result) => match result {
                Ok(cur) => {
                    self.model_settings.saved(cur);
                    return Task::perform(
                        call(&self.api, |api| api.test_model()),
                        Message::ModelTested,
                    );
                }
                Err(err) => self.model_settings.save_failed(&err.reason()),
            },
            Message::ModelTested(result) => match result {
                Ok((ok, error)) => self.model_settings.tested(ok, error),
                Err(err) => self.model_settings.tested(false, Some(err.reason())),
            },
            Message::OpenSkills => {
                self.page = Page::Skills;
                self.narrow_open = true;
                return self.load_skills();
            }
            Message::OpenMcp => {
                self.page = Page::Mcp;
                self.narrow_open = true;
                return self.load_mcp();
            }
            Message::OpenReviewRules => {
                self.page = Page::ReviewRules;
                self.narrow_open = true;
                self.review_rules.reset_for_open();
                return self.refresh_review_rules();
            }
            Message::ReviewRulesLoaded(result) => match result {
                Ok((rules, pending)) => self.review_rules.load_with_pending(rules, pending),
                Err(err) => self.review_rules.load_failed(&err.reason()),
            },
            Message::ReviewRuleProposed(result) => match result {
                Ok(event) => self.review_rules.proposed_event(&event),
                Err(err) => self.review_rules.propose_failed(&err.reason()),
            },
            Message::MemoriesLoaded(result) => match result {
                Ok(list) => {
                    self.memories.load(list);
                    self.memories.note = None;
                }
                Err(err) => self.memories.note = Some(err.reason()),
            },
            Message::MemorySaved { id, result } => match (id, result) {
                (None, Ok(m)) => {
                    self.memories.added(m);
                    self.about_draft = iced::widget::text_editor::Content::new();
                }
                (Some(_), Ok(m)) => {
                    self.memories.saved(m);
                    self.about_draft = iced::widget::text_editor::Content::new();
                }
                (None, Err(ApiError::MemoryRefused(why))) => self.memories.add_refused(why),
                (Some(id), Err(ApiError::MemoryRefused(why))) => {
                    self.memories.entry_refused(&id, why)
                }
                (None, Err(err)) => self.memories.add_failed(&err.reason()),
                (Some(id), Err(err)) => self.memories.entry_failed(&id, &err.reason()),
            },
            Message::MemoryDecided { id, keep, result } => match result {
                Ok(reply) => {
                    self.memories.decided(&id, keep);
                    // The chat card shows the answer at once; the stream
                    // brings the same snapshot again later.
                    if let Some((event @ Event::Confirm { .. }, extras)) = reply {
                        let card = robroz_ui::cards::confirm::ConfirmCard::from_event(&event);
                        let group = card.and_then(|c| self.find_card(&c.id)).map(|(g, _)| g);
                        if let Some(group) = group {
                            self.apply_event_with(group, &event, extras.as_ref());
                        }
                    }
                }
                Err(ApiError::Conflict(_)) => {
                    // Answered elsewhere: say so here and fetch the real state.
                    self.memories
                        .decide_failed(&id, confirm::ALREADY_ANSWERED.as_str());
                    return Task::perform(
                        call(&self.api, |api| api.memories()),
                        Message::MemoriesLoaded,
                    );
                }
                Err(err) => self
                    .memories
                    .decide_failed(&id, &confirm::decide_failed(&err.reason())),
            },
            Message::MemoryForgot { id, result } => match result {
                Ok(()) | Err(ApiError::NotFound(_)) => self.memories.forgotten(&id),
                Err(err) => self.memories.entry_failed(&id, &err.reason()),
            },
            Message::SkillsLoaded(result) => {
                self.sync_skill_context();
                match result {
                    Ok(list) => {
                        self.skills.load(list);
                        self.skills.note = None;
                    }
                    Err(err) => self.skills.note = Some(err.reason()),
                }
                return self.ensure_group_skill_fetches();
            }
            Message::SkillSaved { slug, result } => match (slug, result) {
                (None, Ok(s)) => self.skills.added(s),
                (Some(_), Ok(s)) => self.skills.saved(s),
                (None, Err(err)) => self.skills.add_failed(&err.reason()),
                (Some(slug), Err(err)) => self.skills.entry_failed(&slug, &err.reason()),
            },
            Message::SkillDecided { slug, keep, result } => match result {
                Ok(reply) => {
                    self.skills.decided(&slug, keep);
                    if let Some((event @ Event::Confirm { .. }, extras)) = reply {
                        let card = robroz_ui::cards::confirm::ConfirmCard::from_event(&event);
                        let group = card.and_then(|c| self.find_card(&c.id)).map(|(g, _)| g);
                        if let Some(group) = group {
                            self.apply_event_with(group, &event, extras.as_ref());
                        }
                    }
                }
                Err(ApiError::Conflict(_)) => {
                    self.skills
                        .decide_failed(&slug, confirm::ALREADY_ANSWERED.as_str());
                    return Task::perform(
                        call(&self.api, |api| api.skills()),
                        Message::SkillsLoaded,
                    );
                }
                Err(err) => self
                    .skills
                    .decide_failed(&slug, &confirm::decide_failed(&err.reason())),
            },
            Message::SkillForgot { slug, result } => match result {
                Ok(()) | Err(ApiError::NotFound(_)) => self.skills.deleted(&slug),
                Err(err) => self.skills.entry_failed(&slug, &err.reason()),
            },
            Message::SkillScriptSaved { slug, result } => match result {
                Ok(script) => self.skills.script_saved(&slug, script.meta),
                Err(err) => self.skills.entry_failed(&slug, &err.reason()),
            },
            Message::SkillScriptDeleted { slug, name, result } => match result {
                Ok(()) | Err(ApiError::NotFound(_)) => self.skills.script_deleted(&slug, &name),
                Err(err) => self.skills.entry_failed(&slug, &err.reason()),
            },
            Message::SkillToggled {
                slug,
                group,
                on,
                result,
            } => match result {
                Ok(()) => self.skills.toggled(&slug, &group, on),
                Err(err) => self.skills.entry_failed(&slug, &err.reason()),
            },
            Message::GroupSkillsLoaded { group, result } => match result {
                Ok(list) => self.skills.apply_group_skills(&group, &list),
                Err(_) => self.skills.group_skills_failed(&group),
            },
            Message::McpLoaded(result) => {
                self.sync_mcp_context();
                match result {
                    Ok(list) => {
                        self.mcp.load(list);
                        self.mcp.note = None;
                    }
                    Err(err) => self.mcp.note = Some(err.reason()),
                }
                let mut tasks = vec![self.ensure_group_mcp_fetches()];
                if let Some(id) = self.mcp.open.clone() {
                    if !self.mcp.tools.contains_key(&id) {
                        tasks.push(self.fetch_mcp_tools(id));
                    }
                }
                return Task::batch(tasks);
            }
            Message::McpSaved { result } => match result {
                Ok(server) => {
                    let id = server.id.clone();
                    self.mcp.saved(server);
                    return Task::batch([self.test_mcp(id.clone()), self.fetch_mcp_tools(id)]);
                }
                Err(err) => self.mcp.save_failed(&err.reason()),
            },
            Message::McpDeleted { id, result } => match result {
                Ok(()) | Err(ApiError::NotFound(_)) => self.mcp.deleted(&id),
                Err(err) => self.mcp.delete_failed(&id, &err.reason()),
            },
            Message::McpToolsLoaded { id, result } => match result {
                Ok(tools) => self.mcp.tools_loaded(&id, tools),
                Err(err) => {
                    if let Some(denied) = err.command_not_approved() {
                        self.mcp.show_command_prompt(
                            &id,
                            denied.command.clone(),
                            denied.args.clone(),
                        );
                    } else {
                        self.mcp.tools_failed(&id, &err.reason());
                    }
                }
            },
            Message::McpTested { id, result } => match result {
                Ok(test) => self.mcp.tested(&id, &test),
                Err(err) => {
                    if let Some(denied) = err.command_not_approved() {
                        self.mcp.show_command_prompt(
                            &id,
                            denied.command.clone(),
                            denied.args.clone(),
                        );
                    } else {
                        self.mcp.test_failed(&id, &err.reason());
                    }
                }
            },
            Message::McpCommandApproved { id, result } => match result {
                Ok(server) => {
                    let sid = server.id.clone();
                    self.mcp.command_approved(server);
                    return Task::batch([self.test_mcp(sid.clone()), self.fetch_mcp_tools(sid)]);
                }
                Err(err) => self.mcp.approve_command_failed(&id, &err.reason()),
            },
            Message::McpEnabled {
                id,
                result,
                connect,
            } => match result {
                Ok(server) if connect && server.enabled => {
                    self.mcp.connect_enabled(&server);
                    return self.test_mcp(server.id);
                }
                Ok(server) => self.mcp.set_enabled(&server.id, server.enabled),
                Err(err) => self.mcp.entry_failed(&id, &err.reason()),
            },
            Message::McpGroupToggled {
                id,
                group,
                on,
                result,
            } => match result {
                Ok(()) => self.mcp.group_toggled(&id, &group, on),
                Err(err) => self.mcp.entry_failed(&id, &err.reason()),
            },
            Message::GroupMcpLoaded { group, result } => match result {
                Ok(list) => self.mcp.apply_group_mcp(&group, &list),
                Err(_) => self.mcp.group_mcp_failed(&group),
            },
            Message::Back => {
                self.narrow_open = false;
                self.settings_return = false;
            }
            Message::UnreadTick => return self.load_unread(),
            Message::UnreadLoaded(result) => match result {
                Ok(list) => {
                    let mut unknown = false;
                    let mut read_open = None;
                    for u in &list {
                        unknown |= !self.groups.iter().any(|g| g.id == u.group_id);
                        self.convs.apply_unread(
                            &u.group_id,
                            u.unread,
                            u.last_activity_at.as_deref(),
                        );
                        // New things in the chat you are looking at are read.
                        let looking = self.page == Page::Group
                            && self.selected.as_deref() == Some(u.group_id.as_str())
                            && (!self.narrow() || self.narrow_open);
                        if looking && u.unread > 0 {
                            read_open = Some(u.group_id.clone());
                        }
                    }
                    let mut tasks = Vec::new();
                    if let Some(g) = read_open {
                        tasks.push(self.mark_read(g));
                    }
                    if unknown {
                        // A group or DM made elsewhere: fetch names, start polling it.
                        tasks.push(Task::perform(
                            blocking(&self.source, |s| s.groups()),
                            Message::GroupsReloaded,
                        ));
                        tasks.push(self.load_bros());
                    }
                    if self.page == Page::Skills {
                        tasks.push(self.ensure_group_skill_fetches());
                    }
                    if self.page == Page::Mcp {
                        tasks.push(self.ensure_group_mcp_fetches());
                    }
                    return Task::batch(tasks);
                }
                // The list keeps its last state; the footer shows why.
                Err(err) => self.error = Some(err.note().text()),
            },
            Message::MarkedRead(group, result) => {
                if let Ok(u) = result {
                    self.convs
                        .apply_unread(&group, u.unread, u.last_activity_at.as_deref());
                }
            }
            Message::MeLoaded(result) => {
                // An error leaves it unknown: the group card then shows no
                // buttons (a click would only be refused).
                self.me = result.ok();
                return self.page_knob();
            }
            Message::GroupRenamed(result) => {
                self.group_edit_saving = false;
                match result {
                    Ok(g) => {
                        self.group_edit = None;
                        self.group_note = None;
                        return self.learn_group(
                            GroupTab {
                                id: g.id,
                                name: g.name,
                                dm: g.dm,
                                created_by: g.created_by,
                            },
                            g.dm,
                        );
                    }
                    Err(err) => self.group_note = Some(err.reason()),
                }
            }
            Message::GroupDeleted { id, result } => {
                self.group_delete = None;
                match result {
                    Ok(()) => {
                        self.convs.remove(&id);
                        self.groups.retain(|g| g.id != id);
                        self.feeds.remove(&id);
                        if self.selected.as_deref() == Some(id.as_str()) {
                            self.selected = None;
                            self.page = Page::Group;
                            self.narrow_open = false;
                        }
                    }
                    Err(err) => self.group_note = Some(err.reason()),
                }
            }
            Message::GroupMembersLoaded { id, result } => {
                if let Ok(members) = result {
                    self.apply_members(&id, members);
                }
            }
            Message::GroupProtocolStatusLoaded { id, result } => {
                self.protocol_busy = false;
                match result {
                    Ok(view) => {
                        self.protocol_error.remove(&id);
                        self.protocol_status.insert(id, view);
                    }
                    Err(err) => {
                        self.protocol_error.insert(id, err.reason());
                    }
                }
            }
            Message::GroupLeaderUpdated { id, result } => {
                self.leader_busy = false;
                match result {
                    Ok(view) => {
                        self.leader_note = None;
                        self.protocol_error.remove(&id);
                        self.protocol_status.insert(id, view);
                    }
                    Err(err) => {
                        self.leader_note = Some(err.reason());
                    }
                }
            }
            Message::GroupSearchLoaded(result) => {
                self.find_busy = false;
                match result {
                    Ok(s) => self.find_hits = s.results,
                    Err(err) => self.group_note = Some(err.reason()),
                }
            }
            Message::GroupSchedulesLoaded { id, result } => {
                if let Ok(list) = result {
                    let on = list.iter().filter(|s| !s.paused).count() as u64;
                    self.routines_on.insert(id, on);
                }
            }
            Message::CopiedExpired => {
                self.copied_until = None;
            }
            Message::JumpTo(card) => {
                self.ui.entry(card.clone()).or_default().flash = true;
                let off = card.clone();
                return Task::batch([
                    jump::to_card(iced::widget::Id::new(FEED_ID), view::card_anchor(&card)),
                    Task::perform(
                        tokio_sleep(Duration::from_millis(flash_ms(self.fake))),
                        move |_| Message::FlashOff(off.clone()),
                    ),
                ]);
            }
            Message::JumpToTask(task_id) => {
                self.task_flash = Some(task_id.clone());
                let off = task_id.clone();
                return Task::batch([
                    jump::to_card(iced::widget::Id::new(FEED_ID), view::card_anchor(&task_id)),
                    Task::perform(tokio_sleep(Duration::from_millis(1500)), move |_| {
                        Message::TaskFlashOff(off.clone())
                    }),
                ]);
            }
            Message::TaskFlashOff(task_id) => {
                if self.task_flash.as_deref() == Some(task_id.as_str()) {
                    self.task_flash = None;
                }
            }
            Message::FlashOff(card) => {
                if let Some(ui) = self.ui.get_mut(&card) {
                    ui.flash = false;
                }
            }
            Message::BrosLoaded(result) => {
                if let Ok(bros) = result {
                    self.bros = bros.clone();
                    self.sync_memory_bros();
                    self.sync_conv_avatars();
                    // `--fake` + `ROBROZ_RENAME=<draft>`: open the rename box
                    // on the selected DM (screenshots).
                    let mut tasks: Vec<_> = bros
                        .into_iter()
                        .filter_map(|b| {
                            b.dm_group_id.map(|id| GroupTab {
                                id,
                                name: b.name,
                                dm: true,
                                created_by: None,
                            })
                        })
                        .map(|tab| self.learn_group(tab, true))
                        .collect();
                    if let Some(draft) = std::env::var("ROBROZ_RENAME").ok().filter(|_| self.fake) {
                        if let Some(g) = self.selected.clone().filter(|g| self.dm_bro(g).is_some())
                        {
                            self.rename = Some((g, draft));
                            // `ROBROZ_RENAME_SAVE=1`: also press 保存.
                            if std::env::var("ROBROZ_RENAME_SAVE").is_ok_and(|v| v == "1") {
                                tasks.push(self.save_rename());
                            }
                        }
                    }
                    tasks.push(Task::perform(
                        call(&self.api, |api| api.bros_prefs()),
                        Message::BrosPrefsLoaded,
                    ));
                    tasks.push(self.page_knob());
                    return Task::batch(tasks);
                }
            }
            Message::BroCreated(result) => {
                self.new_bro.busy = false;
                match result {
                    Ok(bro) => {
                        if !self.bros.iter().any(|b| b.id == bro.id) {
                            self.bros.push(bro.clone());
                        }
                        self.new_bro = NewBroDraft::default();
                        self.page = Page::Group;
                        let Some(dm) = bro.dm_group_id.clone() else {
                            return Task::none();
                        };
                        let learn = self.learn_group(
                            GroupTab {
                                id: dm.clone(),
                                name: bro.name.clone(),
                                dm: true,
                                created_by: None,
                            },
                            true,
                        );
                        let now = chrono::Utc::now().to_rfc3339();
                        self.convs.touch(&dm, None, Some(&now));
                        self.sync_conv_avatars();
                        let open = self.open_chat(dm);
                        return Task::batch([learn, open]);
                    }
                    Err(err) => {
                        self.new_bro.note = Some(Text::ClientNewBroFailed.fill(&[&err.reason()]))
                    }
                }
            }
            Message::AvatarSaved { bro, seq, result } => {
                let mine = self
                    .avatar_confirmed
                    .as_ref()
                    .is_some_and(|(id, _)| *id == bro);
                let latest = mine && seq == self.avatar_seq;
                match result {
                    Ok(entry) => {
                        if mine {
                            self.avatar_confirmed = Some((bro.clone(), entry.avatar));
                        }
                        if !latest {
                            return Task::none();
                        }
                        if let Some(b) = self.bros.iter_mut().find(|b| b.id == entry.id) {
                            *b = entry;
                        }
                        self.avatar_note = None;
                    }
                    Err(_) if !latest => return Task::none(),
                    Err(err) => {
                        let back = self.avatar_confirmed.as_ref().and_then(|(_, a)| *a);
                        if let Some(b) = self.bros.iter_mut().find(|b| b.id == bro) {
                            b.avatar = back;
                        }
                        self.avatar_note = Some(match err {
                            ApiError::NotBroOwner { .. } => Text::AvatarNotOwner.into(),
                            _ => Text::AvatarSaveFailed.into(),
                        });
                    }
                }
                self.sync_conv_avatars();
            }
            Message::GroupsReloaded(result) => {
                if let Ok(groups) = result {
                    let tasks: Vec<_> = groups
                        .into_iter()
                        .map(|g| self.learn_group(g, false))
                        .collect();
                    return Task::batch(tasks);
                }
            }
            Message::Renamed { group, result } => {
                self.renaming = false;
                match result {
                    Ok(bro) => {
                        self.rename = None;
                        self.rename_note = None;
                        if let Some(b) = self.bros.iter_mut().find(|b| b.id == bro.id) {
                            b.name = bro.name.clone();
                            b.avatar = bro.avatar;
                        }
                        return self.learn_group(
                            GroupTab {
                                id: bro.dm_group_id.unwrap_or(group),
                                name: bro.name,
                                dm: true,
                                created_by: None,
                            },
                            true,
                        );
                    }
                    Err(err) => {
                        self.rename_note =
                            Some((group, Text::ClientRenameFailed.fill(&[&err.reason()])));
                    }
                }
            }
            Message::Sent { group, result } => {
                self.sending = false;
                match result {
                    Ok(Said {
                        message: m, task, ..
                    }) => {
                        self.drafts.remove(&group);
                        self.send_note.remove(&group);
                        self.append_target.remove(&group);
                        if task.is_none() {
                            if let Some(bot) = self.dm_bro(&group).cloned() {
                                if self.bro_contacts.is_paused(&bot.id) {
                                    let is_owner = self.owns(&bot);
                                    self.bro_contacts.on_bro_paused_409(
                                        group.clone(),
                                        Some(bot.id),
                                        is_owner,
                                    );
                                }
                            }
                        }
                        let event = Event::Message {
                            id: m.id,
                            kind: m.kind,
                            body: m.body,
                            created_at: m.created_at,
                            author_name: None,
                            author_user_id: None,
                            thread_root_id: None,
                            thread_reply_count: None,
                            thread_last_reply_at: None,
                            images: None,
                        };
                        self.apply_event(group.clone(), &event);
                        // Pick up the new status card without waiting a tick.
                        return self.poll();
                    }
                    Err(ApiError::AppendTargetClosed) => {
                        // Preserve draft, clear stale append target, show exact notice.
                        self.append_target.remove(&group);
                        self.send_note.insert(
                            group,
                            robroz_ui::cards::queue::APPEND_CLOSED_NOTICE.to_string(),
                        );
                    }
                    Err(ApiError::BroPaused) => {
                        let bot = self.dm_bro(&group).cloned();
                        let bot_id = bot.as_ref().map(|b| b.id.clone());
                        let is_owner = bot.as_ref().is_some_and(|b| self.owns(b));
                        self.bro_contacts.on_bro_paused_409(group, bot_id, is_owner);
                    }
                    Err(err) => {
                        self.send_note
                            .insert(group, Text::ClientSendFailed.fill(&[&err.reason()]));
                    }
                }
            }
            Message::QueueRemoved {
                group,
                queue_id,
                result,
            } => {
                self.removing_queue_ids.remove(&queue_id);
                match result {
                    Ok(Some(event)) => {
                        self.apply_event(group, &event);
                    }
                    Ok(None) | Err(ApiError::QueueItemNotQueued) => {
                        // 409 queue_item_not_queued: silent refresh without error toast.
                        return self.poll();
                    }
                    Err(err) => {
                        self.send_note.insert(group, err.reason());
                    }
                }
            }
            Message::Live((group, item)) => match item {
                StreamItem::Connected => {
                    if self.selected.as_deref() == Some(group.as_str()) {
                        self.stream_up = true;
                        self.stream_fail_since = None;
                        self.too_many_streams = false;
                    }
                }
                StreamItem::Resync => {
                    let now = Instant::now();
                    self.resync = Some(ResyncCollect {
                        group_id: group,
                        started: now,
                        last_event: now,
                        buf: Vec::new(),
                        seen_data: false,
                    });
                }
                StreamItem::Event { event, extras } => {
                    if let Some(r) = self.resync.as_mut().filter(|r| r.group_id == group) {
                        r.buf.push((event, extras));
                        r.seen_data = true;
                        r.last_event = Instant::now();
                    } else {
                        self.apply_event_with(group.clone(), &event, extras.as_ref());
                        if let Some(feed) = self.feeds.get_mut(&group) {
                            feed.count_streamed_thread_reply(&event);
                        }
                        if let Some(d) = self.thread.as_mut() {
                            let card = match &event {
                                Event::Delivery { id, .. } => event_decode::component_for(id),
                                _ => None,
                            };
                            d.apply_delivery(&event, card);
                        }
                    }
                }
                StreamItem::Delegation(del) => {
                    self.delegations.apply_event(&del);
                }
                StreamItem::BatchEnd => {
                    if self.resync.as_ref().is_some_and(|r| r.group_id == group) {
                        self.finish_resync();
                    }
                }
                StreamItem::Ping => {}
                // Silent reconnect until >30s of continuous failed attempts.
                // `too_many_streams` shows its own header status immediately
                // and retries after Retry-After (default 5s).
                StreamItem::Down(down) => {
                    self.stream_up = false;
                    if down.is_too_many_streams() {
                        self.too_many_streams = true;
                    }
                    if down.counts_as_failure() {
                        if self.stream_fail_since.is_none() {
                            self.stream_fail_since = Some(robroz_ui::process::now_unix());
                        }
                    }
                    // Drop a partial snapshot; keep the cards already on screen.
                    if self.resync.as_ref().is_some_and(|r| r.group_id == group) {
                        self.resync = None;
                    }
                }
            },
            Message::Tick => return self.poll(),
            Message::Clock => {
                if self.copied_until.is_some_and(|u| now_unix() >= u) {
                    self.copied_until = None;
                }
                self.resync_tick();
            }
            Message::ToggleProcess(task_id) => {
                if let Some(id) = self.selected.clone() {
                    if let Some(feed) = self.feeds.get_mut(&id) {
                        feed.toggle_process(&task_id);
                    }
                }
            }
            Message::Loaded(result) => {
                self.in_flight = false;
                // `--fake` + `ROBROZ_PAGE=nohost`: treat the demo load as failed and
                // show the "can't reach the host" page (platform
                // screenshots, see `.github/workflows/shots.yml`).
                let result =
                    if self.fake && std::env::var("ROBROZ_PAGE").is_ok_and(|v| v == "nohost") {
                        Err(SourceError(Text::ClientConnectFailed.fill(&[
                            &"http://127.0.0.1:8790",
                            &"io: Connection refused (os error 111)",
                        ])))
                    } else {
                        result
                    };
                match result {
                    Ok(groups) => {
                        let load = self.apply_loaded_groups(groups);
                        let mut extra = vec![load];
                        if !self.tasks.loading
                            && self.tasks.tasks.is_empty()
                            && self.tasks.error.is_none()
                        {
                            extra.push(self.load_tasks());
                        }
                        if let Some((gid, tid)) = self.pending_task_jump.clone() {
                            if self.selected.as_deref() == Some(gid.as_str())
                                && self.feeds.contains_key(&gid)
                            {
                                self.pending_task_jump = None;
                                extra.push(Task::done(Message::JumpTo(tid)));
                            }
                        }
                        let load = Task::batch(extra);
                        // `--fake` + `ROBROZ_PAGE=model`: then switch to the
                        // Model settings page (platform screenshots, see
                        // `.github/workflows/shots.yml`).
                        if self.fake {
                            match std::env::var("ROBROZ_PAGE").ok().as_deref() {
                                Some("model") => {
                                    return Task::batch([load, Task::done(Message::OpenModel)]);
                                }
                                Some("routines-history") => {
                                    self.page = Page::Routines;
                                    self.narrow_open = true;
                                    self.routines_w4.tab =
                                        robroz_ui::cards::v047::RoutinesTab::Routines;

                                    return Task::batch([
                                        load,
                                        self.load_routines(),
                                        self.load_triggers(),
                                        Task::done(Message::Ui(Action::RoutineToggleHistory(
                                            "s-brief".into(),
                                        ))),
                                        Task::done(Message::Ui(Action::RoutineRunNow(
                                            "s-deps".into(),
                                        ))),
                                    ]);
                                }
                                Some("triggers") => {
                                    self.page = Page::Routines;
                                    self.narrow_open = true;
                                    self.routines_w4.tab =
                                        robroz_ui::cards::v047::RoutinesTab::Triggers;
                                    return Task::batch([
                                        load,
                                        self.load_routines(),
                                        self.load_triggers(),
                                    ]);
                                }
                                Some("triggers-secret") => {
                                    self.page = Page::Routines;
                                    self.narrow_open = true;
                                    self.routines_w4.tab =
                                        robroz_ui::cards::v047::RoutinesTab::Triggers;
                                    self.triggers.form =
                                        robroz_ui::cards::v047::CreateTriggerForm::with_defaults(
                                            "g-ops".into(),
                                            "bot-ada".into(),
                                        );
                                    self.triggers.form.name = "Demo webhook".into();
                                    self.triggers.form.prompt =
                                        "Summarize the incoming event".into();
                                    return Task::batch([
                                        load,
                                        self.load_routines(),
                                        self.load_triggers(),
                                        Task::done(Message::Ui(Action::TriggerSubmitCreate)),
                                    ]);
                                }
                                Some("routine-edit") => {
                                    self.page = Page::Routines;
                                    self.narrow_open = true;
                                    self.routines_w4.tab =
                                        robroz_ui::cards::v047::RoutinesTab::Routines;
                                    if let Some(entry) = fake_schedules()
                                        .into_iter()
                                        .find(|s| s.schedule.id == "s-brief")
                                    {
                                        let row = RoutineRow::from_entry(&entry);
                                        self.routines_w4.editing.insert(
                                            row.id.clone(),
                                            robroz_ui::cards::v047::ScheduleEditForm::from_row(
                                                &row,
                                            ),
                                        );
                                    }
                                    return Task::batch([load, self.load_routines()]);
                                }
                                Some("proposal-stale") => {
                                    // Submit the superseded card so the host returns 409
                                    // routine_proposal_stale for that card.
                                    if let Some(old) = fake_routine_proposals().into_iter().find(|p| {
                                        p.status == robroz_contract::RoutineProposalStatus::Superseded
                                    }) {
                                        let id = old.id.clone();
                                        let body = robroz_contract::AcceptRoutineProposalBody {
                                            revision: Some(old.revision),
                                };
                                        let accept = Task::perform(
                                            call(&self.api, move |api| {
                                                api.accept_routine_proposal(&id, &body)
                                            }),
                                            move |result| Message::RoutineProposalAccepted {
                                                group_id: old.group_id,
                                                id: old.id,
                                                result,
                                            },
                                        );
                                        return Task::batch([load, accept]);
                                    }
                                }
                                Some("proposal-edit") => {
                                    let f = self
                                        .routine_proposal_forms
                                        .entry("rp-2".into())
                                        .or_default();
                                    f.editing = true;
                                    f.cron = "30 9 * * 1,4".into();
                                    f.prompt = "每周一、四汇总发布变更与依赖告警".into();
                                    f.assignee_bot_id = "bot-ada".into();
                                }
                                Some("group-settings-owner") => {
                                    self.selected = Some("g-site".into());
                                    self.page = Page::GroupProfile;
                                    self.narrow_open = true;
                                    self.fake_readonly_group = None;
                                    return Task::batch([
                                        load,
                                        self.load_group_members("g-site".into()),
                                        self.load_group_schedules("g-site".into()),
                                        self.load_group_settings("g-site".into()),
                                    ]);
                                }
                                Some("group-settings-readonly") => {
                                    self.selected = Some("g-ops".into());
                                    self.page = Page::GroupProfile;
                                    self.narrow_open = true;
                                    self.fake_readonly_group = Some("g-ops".into());
                                    return Task::batch([
                                        load,
                                        self.load_group_members("g-ops".into()),
                                        self.load_group_schedules("g-ops".into()),
                                        self.load_group_settings("g-ops".into()),
                                    ]);
                                }
                                Some("drafts") => {
                                    self.selected = Some("g-ops".into());
                                    self.page = Page::Group;
                                    self.narrow_open = true;
                                    return Task::batch([
                                        load,
                                        self.load_group_drafts("g-ops".into()),
                                    ]);
                                }
                                Some("draft-stale") => {
                                    self.selected = Some("g-ops".into());
                                    self.page = Page::Group;
                                    self.narrow_open = true;
                                    self.draft_forms
                                        .entry("dr-1".into())
                                        .or_default()
                                        .mark_stale();
                                    return Task::batch([
                                        load,
                                        self.load_group_drafts("g-ops".into()),
                                    ]);
                                }
                                Some("runtime-owner") => {
                                    self.avatar_bro = Some("bot-ada".into());
                                    self.page = Page::BroProfile;
                                    self.narrow_open = true;
                                    return Task::batch([
                                        load,
                                        self.load_bro_runtime("bot-ada".into()),
                                    ]);
                                }
                                Some("runtime-readonly") => {
                                    self.avatar_bro = Some("bot-bea".into());
                                    self.page = Page::BroProfile;
                                    self.narrow_open = true;
                                    return Task::batch([
                                        load,
                                        self.load_bro_runtime("bot-bea".into()),
                                    ]);
                                }
                                _ => {}
                            }
                        }
                        return load;
                    }
                    Err(err) => {
                        self.load_failed = !self.loaded;
                        self.error = Some(err.0.clone());
                        self.conn_form.error =
                            Some(conn_form::FormError::Conn(err.as_conn_error()));
                    }
                }
            }
            Message::RetryLoad => {
                if !self.in_flight && self.host_state().retries() {
                    self.in_flight = true;
                    let load = blocking(&self.source, |s| s.groups());
                    return Task::perform(load, Message::Loaded);
                }
            }
            Message::Polled(result) => {
                self.in_flight = false;
                match result {
                    Ok(polled) => {
                        for ge in polled.events {
                            self.apply_event_with(
                                ge.group_id,
                                &ge.event,
                                ge.approval_extras.as_ref(),
                            );
                            if let Some(d) = self.thread.as_mut() {
                                let card = match &ge.event {
                                    Event::Delivery { id, .. } => event_decode::component_for(id),
                                    _ => None,
                                };
                                d.apply_delivery(&ge.event, card);
                            }
                        }
                        for gc in polled.cards {
                            self.set_card(&gc.group_id, gc.card);
                        }
                        for gd in polled.delegations {
                            self.delegations.apply_event(&gd.event);
                        }
                        self.has_more = polled.has_more;
                        self.error = None;
                    }
                    // Keep what is on screen and try again next tick.
                    Err(err) => self.error = Some(err.0),
                }
            }
            // Opening the private chat is not wired yet; this only logs.
            Message::TakeOver(task_id) => eprintln!("去私聊接管: task {task_id} (not wired yet)"),
            Message::DetailLineEdited => {}
            Message::Ui(action) => return self.on_action(action),
            Message::Answered { card, sent, result } => {
                let found = self.find_card(&card);
                let ui = self.ui.entry(card.clone()).or_default();
                match result {
                    Ok(reply) => {
                        ui.choice_sent();
                        match (reply, found) {
                            (Some(event), Some((group, _))) => {
                                self.feeds.entry(group).or_default().apply(&event);
                            }
                            // No echo (fake API): show it answered now; the
                            // next event for this id replaces it anyway.
                            (None, Some((group, Card::Choice(mut c)))) => {
                                c.state = ChoiceState::Answered {
                                    selected: sent,
                                    at: Some(chrono::Utc::now().to_rfc3339()),
                                    by: Some(robroz_ui::cards::ME_MARK.into()),
                                };
                                self.set_card(&group, Card::Choice(c));
                            }
                            _ => {}
                        }
                    }
                    Err(err) => {
                        let conflict = matches!(err, ApiError::Conflict(_));
                        ui.choice_failed(err.note());
                        if conflict {
                            // Someone answered first: fetch the real state.
                            self.has_more = true;
                            return self.poll();
                        }
                    }
                }
            }
            Message::Decided {
                card,
                approve,
                result,
            } => {
                let found = self.find_card(&card);
                let ui = self.ui.entry(card.clone()).or_default();
                match result {
                    Ok(reply) => {
                        ui.action_done(None);
                        let in_page = self.review_rules.has_pending(&card);
                        if in_page {
                            match &reply {
                                Some((event, extras)) => {
                                    self.sync_review_pending(event, extras.as_ref());
                                }
                                None => self.review_rules.finish_pending_id(&card),
                            }
                            if self.review_rules.has_expired(&card) {
                                return Task::none();
                            }
                            return self.refresh_review_rules();
                        }
                        match (reply, found) {
                            // The host's answered card replaces the pending one.
                            (Some((event, extras)), Some((group, _))) => {
                                self.apply_event_with(group, &event, extras.as_ref());
                            }
                            // No echo (fake API): show the answer locally.
                            (None, Some((group, Card::Approval(mut c)))) => {
                                let at = now_unix();
                                c.state = if approve {
                                    ApprovalState::Approved {
                                        by: Some(robroz_ui::cards::ME_MARK.into()),
                                        at,
                                    }
                                } else {
                                    ApprovalState::Denied {
                                        by: Some(robroz_ui::cards::ME_MARK.into()),
                                        at,
                                    }
                                };
                                self.set_card(&group, Card::Approval(c));
                            }
                            (None, Some((group, Card::Confirm(mut c)))) => {
                                let (by, at) = (Some(robroz_ui::cards::ME_MARK.into()), now_unix());
                                c.state = if approve {
                                    ConfirmState::Kept { by, at }
                                } else {
                                    ConfirmState::Dropped { by, at }
                                };
                                if let Some(m) = &c.memory_id {
                                    self.memories.answered(m, approve);
                                }
                                if let Some(slug) = &c.slug {
                                    self.skills.answered(slug, approve);
                                }
                                self.set_card(&group, Card::Confirm(c));
                            }
                            _ => {}
                        }
                    }
                    Err(err @ (ApiError::Conflict(_) | ApiError::ApprovalSettled)) => {
                        if self.review_rules.has_pending(&card) {
                            self.review_rules.answered_elsewhere_id(&card);
                            return self.refresh_review_rules();
                        }
                        // Answered already (elsewhere), or expired: fetch the
                        // real state; the card that lands clears this note.
                        // A v0.2 403 `decided` / `expired` is no error to
                        // show, so its note has no text.
                        ui.action_done(Some(match err {
                            ApiError::ApprovalSettled => Note::Settled,
                            _ => Note::AlreadyDecided,
                        }));
                        self.has_more = true;
                        return self.poll();
                    }
                    Err(err @ ApiError::NotApprovalOwner { .. }) => {
                        // Not the owner: no buttons, "Only {owner} can
                        // approve this."; fetch the card again as well.
                        let owner = found.as_ref().and_then(|(_, c)| match c {
                            Card::Approval(a) => a.owner_name.clone(),
                            _ => None,
                        });
                        let note = match err.note() {
                            Note::OnlyOwner(None) => Note::OnlyOwner(owner),
                            other => other,
                        };
                        ui.action_done(Some(note));
                        self.has_more = true;
                        return self.poll();
                    }
                    Err(err) => {
                        if self.review_rules.has_pending(&card) {
                            self.review_rules.busy = false;
                            self.review_rules.note = Some(err.reason());
                        }
                        ui.action_done(Some(err.note()));
                    }
                }
            }
            Message::Acted { card, result } => {
                let (tag, id) = card.split_at(1);
                let id = id.to_string();
                let ui = self.ui.entry(id.clone()).or_default();
                match result {
                    Ok(()) => {
                        ui.action_done(None);
                        let (by, at) = (user_name().to_string(), now_unix());
                        match self.find_card(&id) {
                            Some((group, Card::Draft(mut c))) if tag == ">" => {
                                c.state = DraftState::Sent { by, at };
                                self.set_card(&group, Card::Draft(c));
                            }
                            _ => {}
                        }
                    }
                    Err(err) => ui.action_done(Some(err.note())),
                }
            }
            Message::RoutinesLoaded(result) => match result {
                Ok(entries) => {
                    self.routines
                        .load(entries.iter().map(RoutineRow::from_entry).collect());
                    self.error = None;
                }
                Err(err) => self.error = Some(err.note().text()),
            },
            Message::Paused { id, wanted, result } => match result {
                Ok(entry) => self.routines.confirm(RoutineRow::from_entry(&entry)),
                Err(_) => {
                    self.routines.revert(&id, wanted);
                    let ms = self.skin().motion.note_visible_ms;
                    return Task::perform(
                        tokio_sleep(Duration::from_millis(ms.into())),
                        move |_| Message::ClearPauseNote(id.clone()),
                    );
                }
            },
            Message::ClearPauseNote(id) => self.routines.clear_failed(&id),
            Message::SetTheme(pref) => {
                self.theme_pref = pref;
                if !self.fake {
                    prefs::save_theme(pref);
                }
            }
            Message::SystemTheme(mode) => {
                // `None` means the system gave no preference: light.
                self.system_mode = match mode {
                    iced::theme::Mode::Dark => Mode::Dark,
                    _ => Mode::Light,
                };
            }
            Message::SetLocale(locale) => {
                if locale != i18n::locale() {
                    i18n::set_locale(locale);
                    // Stored text was drawn in the old language. Cards and
                    // statuses render on the fly; previews are cached.
                    for (group, line) in self
                        .previews
                        .redraw(self.me.as_ref().map(|m| m.id.as_str()))
                    {
                        self.convs.set_preview(group, line);
                    }
                    if !self.fake {
                        prefs::save(locale);
                    }
                }
            }
            Message::Conn(event) => match event {
                conn_form::Event::Host(host) => self.conn_form.set_host(host),
                conn_form::Event::Token(token) => self.conn_form.set_token(token),
                conn_form::Event::ToggleShow => self.conn_form.toggle_show(),
                conn_form::Event::Clear => self.conn_form.request_clear(),
                conn_form::Event::Connect => {
                    if self.conn_form.connecting {
                        return Task::none();
                    }
                    return self.start_connect();
                }
            },
            Message::ConnFinished(result) => return self.finish_connect(result),
            Message::Resized(size) => self.width = size.width,
            Message::TouchSeen => self.touch = true,
            Message::Shoot(Some(id)) => return window::screenshot(id).map(Message::Shot),
            Message::Shoot(None) => return iced::exit(),
            Message::Shot(shot) => {
                if let Ok(path) = std::env::var("ROBROZ_SHOT") {
                    // Raw RGBA; a script turns it into PNG.
                    let _ = std::fs::write(&path, &shot.rgba);
                    println!("shot {}x{} -> {path}", shot.size.width, shot.size.height);
                }
                return iced::exit();
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        let resize = window::resize_events().map(|(_, size)| Message::Resized(size));
        let touch = iced::event::listen_with(|event, _, _| match event {
            iced::Event::Touch(_) => Some(Message::TouchSeen),
            _ => None,
        });
        let system = iced::system::theme_changes().map(Message::SystemTheme);
        let mut subs = vec![resize, system];
        if !self.touch {
            subs.push(touch);
        }
        if self.loaded && self.has_more {
            let every = stream::poll_interval(self.stream_up, self.interval);
            subs.push(iced::time::every(every).map(|_| Message::Tick));
        }
        if self.resync.is_some() {
            // 50ms so the 300ms empty-snapshot / Syncing rule can fire on time.
            subs.push(iced::time::every(Duration::from_millis(50)).map(|_| Message::Clock));
        } else if self.needs_clock() {
            subs.push(iced::time::every(Duration::from_secs(1)).map(|_| Message::Clock));
        }
        if self.host_state().retries() && self.gallery.is_none() {
            subs.push(iced::time::every(self.interval).map(|_| Message::RetryLoad));
        }
        if self.loaded && self.gallery.is_none() {
            subs.push(iced::time::every(UNREAD_EVERY).map(|_| Message::UnreadTick));
        }
        if self.rename.is_some() {
            // The rename box captures Esc, so listen to captured keys too.
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                }) => Some(Message::Ui(Action::RenameCancel)),
                _ => None,
            }));
        }
        if let (Some(conn), Some(group), Page::Group) = (&self.conn, &self.selected, self.page) {
            let key = stream::Key {
                conn: conn.clone(),
                group_id: group.clone(),
            };
            subs.push(Subscription::run_with(key, stream::subscribe).map(Message::Live));
        }
        Subscription::batch(subs)
    }

    /// `None` while following the system, so the window frame follows the
    /// OS as well; an explicit choice pins both.
    fn theme(&self) -> Option<iced::Theme> {
        match self.theme_pref {
            ThemePref::System => None,
            ThemePref::Light => Some(iced::Theme::Light),
            ThemePref::Dark => Some(iced::Theme::Dark),
        }
    }

    fn scale_factor(&self) -> f32 {
        self.scale
    }

    fn view(&self) -> Element<'_, Message> {
        let base = self.view_inner();
        if let Some(lb) = &self.lightbox {
            let t = self.skin();
            return iced::widget::stack![
                base,
                view::image_lightbox(&t, lb, &self.image_cache).map(Message::Ui),
            ]
            .width(Fill)
            .height(Fill)
            .into();
        }
        base
    }

    fn view_inner(&self) -> Element<'_, Message> {
        let t = self.skin();
        if let Some(g) = &self.gallery {
            return self.gallery_view(&t, g);
        }
        fn layer<'a>(t: Skin, page: Element<'a, Message>) -> Element<'a, Message> {
            match t.chrome.and_then(|c| c.content_card) {
                Some((margin, radius)) => {
                    container(container(page).width(Fill).height(Fill).clip(true).style(
                        move |_| iced::widget::container::Style {
                            background: Some(color(t.palette.window).into()),
                            border: iced::Border {
                                color: color(t.palette.divider),
                                width: 1.0,
                                radius: radius.into(),
                            },
                            ..Default::default()
                        },
                    ))
                    .width(Fill)
                    .height(Fill)
                    .padding(margin)
                    .style(move |_| iced::widget::container::Style {
                        background: Some(color(t.palette.sidebar).into()),
                        ..Default::default()
                    })
                    .into()
                }
                None => page,
            }
        }
        let layered = t.chrome.is_some_and(|c| c.content_card.is_some());
        let main: Element<'_, Message> = if self.narrow() {
            // Phone: one screen at a time.
            // Pages with their own round ‹ do not also get the "‹ Chats" bar.
            let own_back = matches!(
                self.page,
                Page::Group
                    | Page::GroupProfile
                    | Page::FindInChat
                    | Page::Members
                    | Page::BroAvatar
                    | Page::BroProfile
                    | Page::Settings
                    | Page::SettingsLanguage
                    | Page::SettingsAppearance
                    | Page::SettingsConnection
                    | Page::SettingsUsersTokens
                    | Page::SettingsMyTokens
                    | Page::Model
                    | Page::Search
                    | Page::Mcp
                    | Page::Skills
                    | Page::Memories
                    | Page::About
                    | Page::Routines
                    | Page::ReviewRules
                    | Page::Tasks
            );
            if !self.host_state().shows_sidebar() || (self.narrow_open && own_back) {
                layer(t, self.page_view(&t))
            } else if self.narrow_open {
                let back = button(text(Text::ViewBackToChats).size(t.type_.row_name))
                    .height(Length::Fixed(
                        t.controls.touch_target.max(t.controls.button_h),
                    ))
                    .style(view::nav_button_style(t, false))
                    .on_press(Message::Back);
                layer(
                    t,
                    column![
                        container(back).padding(Padding::from([4.0, 8.0])),
                        self.page_view(&t)
                    ]
                    .height(Fill)
                    .into(),
                )
            } else {
                self.group_list(&t, Length::Fill)
            }
        } else {
            row![
                self.group_list(&t, Length::Fixed(t.controls.sidebar_w)),
                layer(t, self.page_view(&t))
            ]
            .height(Fill)
            .into()
        };
        let live = match (&self.conn, self.stream_up, self.show_reconnect_banner()) {
            (None, _, _) => "",
            (Some(_), true, _) => Text::ClientLive.as_str(),
            // Silent reconnect: no "· polling". The banner is the notice
            // after more than 30s of failed attempts.
            (Some(_), false, true) => "",
            (Some(_), false, false) => "",
        };
        // While the host has never answered, the main pane already shows
        // why, so the footer drops the raw "Can't reach the host … io: …
        // (os error …)" line and disappears.
        let main = if let Some(id) = self.group_delete.as_deref() {
            let name = self.convs.get(id).map(|c| c.name.as_str()).unwrap_or(id);
            let dialog = view::delete_group_dialog(&t, name).map(Message::Ui);
            Element::from(iced::widget::stack![main, dialog].width(Fill).height(Fill))
        } else {
            main
        };
        if matches!(
            self.host_state(),
            HostState::Unreachable | HostState::SignedOut
        ) {
            return container(main).style(view::page_style(t)).into();
        }
        let status = match &self.error {
            Some(err) => err.clone(),
            None => format!("{}{live}", self.origin),
        };
        let footer = row![text(status)
            .size(t.type_.foot)
            .color(color(t.palette.text3))]
        .align_y(Alignment::Center);
        container(column![
            main,
            container(footer).padding(Padding::from([4.0, 10.0]))
        ])
        .style(move |_| {
            let mut style = view::page_style(t)(&iced::Theme::Light);
            if layered {
                style.background = Some(color(t.palette.sidebar).into());
            }
            style
        })
        .into()
    }

    fn show_reconnect_banner(&self) -> bool {
        robroz_ui::process::show_reconnect_banner(
            self.stream_fail_since,
            robroz_ui::process::now_unix(),
        )
    }

    /// Top-bar status copy in the same capsule as Reconnecting, or `None`.
    fn header_notice(&self) -> Option<String> {
        if self.too_many_streams {
            return Some(robroz_ui::process::too_many_streams_banner());
        }
        if self.force_syncing
            || self.resync.as_ref().is_some_and(|r| {
                robroz_ui::process::resync_show_status(false, r.started.elapsed().as_millis())
            })
        {
            return Some(robroz_ui::process::syncing_banner());
        }
        if self.show_reconnect_banner() {
            return Some(robroz_ui::process::reconnect_banner());
        }
        None
    }

    fn resync_tick(&mut self) {
        let Some(r) = &self.resync else {
            return;
        };
        let elapsed = r.started.elapsed().as_millis();
        let silence = r.last_event.elapsed().as_millis();
        if robroz_ui::process::resync_should_complete(false, r.seen_data, elapsed, silence) {
            self.finish_resync();
        }
    }

    fn finish_resync(&mut self) {
        let Some(r) = self.resync.take() else {
            return;
        };
        self.feeds
            .entry(r.group_id)
            .or_default()
            .replace_from_snapshot(&r.buf);
    }

    fn needs_clock(&self) -> bool {
        if self.resync.is_some() {
            return true;
        }
        if self.copied_until.is_some() {
            return true;
        }
        if self.stream_fail_since.is_some() {
            return true;
        }
        let Some(id) = self.selected.as_deref() else {
            return false;
        };
        self.feeds.get(id).is_some_and(|f| f.any_live_timer())
    }

    /// Back from a Settings sub-page: to Settings when we opened it from
    /// there, otherwise back to the chat.
    fn settings_sub_back(&self) -> Action {
        if self.settings_return {
            Action::SettingsBack
        } else {
            Action::BackToList
        }
    }

    /// Settings pages (PR5), or `None` when another page is open.
    fn settings_view(&self, t: &Skin) -> Option<Element<'_, Message>> {
        use robroz_ui::settings::{self as st, Dest};
        let el = match self.page {
            Page::Settings => {
                let label = |d: Dest| -> String {
                    match d {
                        Dest::Language => Text::SettingsLanguage.into(),
                        Dest::Appearance => Text::SettingsAppearance.into(),
                        Dest::Model => model_page::TITLE.into(),
                        Dest::Search => search_page::TITLE.into(),
                        Dest::Mcp => robroz_ui::cards::mcp::TITLE.into(),
                        Dest::Skills => robroz_ui::cards::skills::TITLE.into(),
                        Dest::About => robroz_ui::cards::about::TITLE.into(),
                        Dest::Memories => robroz_ui::cards::memories::TITLE.into(),
                        Dest::Routines => robroz_ui::cards::routines::TITLE.into(),
                        Dest::ReviewRules => review_rules::TITLE.into(),
                        Dest::UsersTokens => Text::AdminUsersTokensTitle.into(),
                        Dest::MyTokens => Text::MyTokensTitle.into(),
                        Dest::Connection => Text::ConnHostLabel.into(),
                    }
                };
                let is_admin = self
                    .admin_tokens
                    .can_access(self.me.as_ref().map(|m| m.role));
                let groups = st::landing_for_role(
                    i18n::locale().native_name().to_string(),
                    theme_label(self.theme_pref).to_string(),
                    st::host_value(&self.origin),
                    is_admin,
                )
                .into_iter()
                .map(|g| view::SettingsGroupView {
                    title: g.title.into(),
                    rows: g
                        .rows
                        .into_iter()
                        .map(|r| view::SettingsRowView {
                            label: label(r.dest),
                            value: r.value,
                            on: Action::SettingsGo { dest: r.dest },
                        })
                        .collect(),
                })
                .collect();
                view::settings_page(
                    t,
                    view::SettingsPage {
                        title: Text::SettingsTitle.into(),
                        back: self.narrow().then_some(Action::BackToList),
                        groups,
                        sign_out: Some((Text::SignOutOnThisDevice.into(), Action::SignOut)),
                        version: Some(cli::version_string()),
                        scale: self.scale,
                    },
                )
                .map(Message::Ui)
            }
            Page::SettingsLanguage => {
                let active = i18n::locale();
                view::settings_choice_page(
                    t,
                    Text::SettingsLanguage.into(),
                    Locale::ALL
                        .iter()
                        .map(|l| (l.native_name().to_string(), *l == active))
                        .collect(),
                    self.scale,
                )
                .map(Message::Ui)
            }
            Page::SettingsAppearance => view::settings_choice_page(
                t,
                Text::SettingsAppearance.into(),
                ThemePref::ALL
                    .iter()
                    .map(|p| (theme_label(*p).to_string(), *p == self.theme_pref))
                    .collect(),
                self.scale,
            )
            .map(Message::Ui),
            Page::SettingsConnection => view::settings_sub_page(
                t,
                Text::ConnSectionTitle.into(),
                Action::SettingsBack,
                self.connection_form(t, false),
                Message::Ui,
            ),
            Page::SettingsUsersTokens => {
                view::admin_tokens_page(t, &self.admin_tokens, self.narrow()).map(Message::Ui)
            }
            Page::SettingsMyTokens => {
                view::my_tokens_page(t, &self.my_tokens, self.narrow()).map(Message::Ui)
            }
            _ => return None,
        };
        Some(el)
    }

    /// The Language row and, directly under it, the Appearance row.
    fn language_row(&self, t: &Skin) -> Element<'_, Message> {
        column![self.language_card(t), self.appearance_card(t)]
            .spacing(t.metrics.row_pad_h)
            .into()
    }

    /// The Appearance row: label on the left, System / Light / Dark on the
    /// right, the active one highlighted, same shape as the Language row.
    fn appearance_card(&self, t: &Skin) -> Element<'_, Message> {
        let mut choices = row![]
            .spacing(t.controls.button_gap)
            .align_y(Alignment::Center);
        for pref in ThemePref::ALL {
            let label = match pref {
                ThemePref::System => Text::SettingsThemeSystem,
                ThemePref::Light => Text::ClientThemeLight,
                ThemePref::Dark => Text::ClientThemeDark,
            };
            choices = choices.push(
                button(text(label).size(t.type_.body))
                    .height(Length::Fixed(t.controls.button_h))
                    .style(view::segment_button_style(*t, pref == self.theme_pref))
                    .on_press(Message::SetTheme(pref)),
            );
        }
        let r = row![
            text(Text::SettingsAppearance)
                .size(t.type_.body)
                .color(color(t.palette.text)),
            space::horizontal(),
            choices,
        ]
        .align_y(Alignment::Center);
        container(container(r).padding(Padding::from([
            t.metrics.row_pad_h * 0.75,
            t.metrics.row_pad_h,
        ])))
        .width(Fill)
        .style(view::card_style(*t))
        .into()
    }

    /// The one Settings row for the UI language: label on the left,
    /// English / 中文 (each in its own language) on the right, the active
    /// one highlighted. Sizes follow the text, so longer copy never clips.
    fn language_card(&self, t: &Skin) -> Element<'_, Message> {
        let active = i18n::locale();
        let mut choices = row![]
            .spacing(t.controls.button_gap)
            .align_y(Alignment::Center);
        for locale in Locale::ALL {
            choices = choices.push(
                button(text(locale.native_name()).size(t.type_.body))
                    .height(Length::Fixed(t.controls.button_h))
                    .style(view::segment_button_style(*t, locale == active))
                    .on_press(Message::SetLocale(locale)),
            );
        }
        let r = row![
            text(Text::SettingsLanguage)
                .size(t.type_.body)
                .color(color(t.palette.text)),
            space::horizontal(),
            choices,
        ]
        .align_y(Alignment::Center);
        container(container(r).padding(Padding::from([
            t.metrics.row_pad_h * 0.75,
            t.metrics.row_pad_h,
        ])))
        .width(Fill)
        .style(view::card_style(*t))
        .into()
    }

    /// Same connection form as the offline pane, as wide as the Language row.
    /// `titled` is Settings only: a heading matching the Model card.
    fn connection_form(&self, t: &Skin, titled: bool) -> Element<'_, Message> {
        conn_form::view(t, &self.conn_form, titled).map(Message::Conn)
    }

    /// Save (when the fields are not env-locked) and probe the host off the
    /// UI thread, then rebuild [`Conn`] with [`Conn::from_env`].
    fn start_connect(&mut self) -> Task<Message> {
        if !self.conn_form.connect_enabled() {
            return Task::none();
        }
        self.conn_form.connecting = true;
        self.conn_form.error = None;
        // Pause the unreachable-pane auto-retry while this attempt is in flight.
        self.in_flight = true;
        let host = self.conn_form.host_for_save();
        let token = self.conn_form.token_edit();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || connect_blocking(host, token))
                    .await
                    .expect("connect task panicked")
            },
            Message::ConnFinished,
        )
    }

    fn finish_connect(
        &mut self,
        result: Result<Vec<GroupTab>, conn_form::FormError>,
    ) -> Task<Message> {
        self.conn_form.connecting = false;
        self.in_flight = false;
        match result {
            Ok(groups) => {
                self.conn_form.error = None;
                self.conn_form.reload();
                if self.fake {
                    return Task::none();
                }
                self.adopt_conn_from_env();
                // Reuse the first-listing success path, then stay on Settings
                // if that's where Connect was pressed.
                let stay = self.page;
                let task = self.apply_loaded_groups(groups);
                if stay != Page::Group {
                    self.page = stay;
                }
                task
            }
            Err(err) => {
                if !self.fake {
                    self.adopt_conn_from_env();
                    self.loaded = false;
                    self.load_failed = true;
                    self.stream_up = false;
                }
                self.conn_form.reload();
                self.conn_form.error = Some(err);
                Task::none()
            }
        }
    }

    /// The host listed groups: record them and start the usual follow-up
    /// loads. `--fake` + `ROBROZ_OPEN` opens that chat; otherwise the
    /// desktop client opens the first one.
    fn apply_loaded_groups(&mut self, groups: Vec<GroupTab>) -> Task<Message> {
        for g in &groups {
            self.convs.upsert(&g.id, &g.name, g.dm);
            self.convs.set_flags(&g.id, g.dm, g.created_by.clone());
        }
        self.groups = groups;
        self.loaded = true;
        self.load_failed = false;
        self.signed_out = false;
        self.error = None;
        let mut tasks = vec![
            self.poll(),
            self.load_unread(),
            self.load_bros(),
            self.load_me(),
        ];
        for g in self.groups.iter().filter(|g| !g.dm) {
            tasks.push(self.load_group_members(g.id.clone()));
            tasks.push(self.load_group_schedules(g.id.clone()));
            tasks.push(self.load_group_secret_requests(g.id.clone()));
            tasks.push(self.load_group_mcp_proposals(g.id.clone()));
            tasks.push(self.load_group_routine_proposals(g.id.clone()));
            tasks.push(self.load_group_drafts(g.id.clone()));
        }
        let wanted = std::env::var("ROBROZ_OPEN")
            .ok()
            .filter(|g| self.fake && self.groups.iter().any(|x| &x.id == g));
        // `--fake` + `ROBROZ_JUMP=<group>:<approval id>`: press the DM
        // reminder row's jump after a moment (screenshots).
        if let Some((group, card)) = std::env::var("ROBROZ_JUMP")
            .ok()
            .filter(|_| self.fake)
            .and_then(|v| {
                v.split_once(':')
                    .map(|(g, c)| (g.to_string(), c.to_string()))
            })
        {
            tasks.push(Task::perform(
                tokio_sleep(Duration::from_millis(600)),
                move |_| {
                    Message::Ui(Action::OpenApproval {
                        group: group.clone(),
                        card: card.clone(),
                    })
                },
            ));
        }
        if let Some(g) = wanted {
            tasks.push(self.open_chat(g));
        } else if let Some(first) = self.groups.first().map(|g| g.id.clone()) {
            // Desktop opens the first chat; narrow starts on the list.
            if !self.narrow() {
                tasks.push(self.open_chat(first));
            }
        }
        Task::batch(tasks)
    }

    /// Point the live source, API and SSE connection at [`Conn::from_env`].
    fn adopt_conn_from_env(&mut self) {
        let http = HttpSource::from_env();
        self.origin = http.base().to_string();
        self.conn = Some(http.conn().clone());
        self.api = Arc::new(HttpApi::new(http.conn().clone()).answering_as(user_name()));
        *self.source.lock().expect("event source lock poisoned") = Box::new(http);
        self.stream_up = false;
    }

    fn group_list(&self, t: &Skin, width: Length) -> Element<'_, Message> {
        if !self.host_state().shows_sidebar() {
            // Nothing to list until the host answers: no empty-account hint.
            return container(space::horizontal())
                .width(width)
                .height(Fill)
                .padding(8)
                .style(view::sidebar_style(*t))
                .into();
        }
        let selected = (self.page == Page::Group)
            .then_some(self.selected.as_deref())
            .flatten();
        let list_w = match width {
            Length::Fixed(w) => w,
            _ => self.width,
        } - 16.0;
        let mut pinned_groups = HashSet::new();
        let mut hidden_groups = HashSet::new();
        let mut paused_groups = HashSet::new();
        for b in &self.bros {
            if let Some(dm) = b.dm_group_id.as_ref() {
                if self.bro_contacts.is_pinned(&b.id) {
                    pinned_groups.insert(dm.clone());
                }
                if self.bro_contacts.is_hidden(&b.id) {
                    hidden_groups.insert(dm.clone());
                }
                if self.bro_contacts.is_paused(&b.id) {
                    paused_groups.insert(dm.clone());
                }
            }
        }
        let list = view::conversation_list(
            t,
            view::HomeList {
                list: &self.convs,
                selected,
                now: now_unix(),
                width: list_w,
                query: &self.home_query,
                me_name: self.me.as_ref().map(|m| m.name.as_str()),
                self_menu: self.self_menu,
                scale: self.scale,
                active_tasks: self.tasks.active_badge_count(),
                pinned_groups,
                hidden_groups,
                paused_groups,
                show_hidden: self.bro_contacts.show_hidden,
                show_tools: true,
            },
        )
        .map(Message::Ui);
        container(list)
            .width(width)
            .height(Fill)
            .padding(if t.chrome.is_some() { 0 } else { 8 })
            .style(view::sidebar_style(*t))
            .into()
    }

    fn content_width(&self, t: &Skin) -> f32 {
        let chrome = if self.gallery.is_some() || self.narrow() {
            0.0
        } else {
            t.controls.sidebar_w
        };
        (self.width - chrome - 2.0 * t.metrics.stream_padding).max(200.0)
    }

    fn page_view(&self, t: &Skin) -> Element<'_, Message> {
        let state = self.host_state();
        if !state.shows_sidebar() {
            // Before the host answers: blank while waiting, or a headline
            // that follows the error (「令牌被拒绝」 / 「连不上宿主」) with
            // only the address on a lighter line below. The reason is
            // shown once, under the connection form. The Language row is
            // the same control as the Model page.
            if state.shows_language_row() {
                // Offline pane: 360px centred Language row and the same-width
                // connection form. Unreachable keeps the headline and address
                // above; SignedOut shows only the form (no error headline, no
                // retry). The Model page still uses the full-width row.
                let mut col = column![];
                if let Some(key) = state.notice(self.error.as_deref()) {
                    col = col.push(
                        column![
                            text(key).size(t.type_.body).color(color(t.palette.text)),
                            text(self.origin.as_str())
                                .size(t.type_.foot)
                                .color(color(t.palette.text3)),
                        ]
                        .spacing(4)
                        .align_x(Alignment::Center),
                    );
                }
                col = col
                    .push(container(self.language_row(t)).width(Length::Fixed(360.0)))
                    .push(container(self.connection_form(t, false)).width(Length::Fixed(360.0)))
                    .spacing(24)
                    .align_x(Alignment::Center);
                return container(col)
                    .padding(t.metrics.stream_padding)
                    .center(Fill)
                    .into();
            }
            return container(space::horizontal())
                .padding(t.metrics.stream_padding)
                .center(Fill)
                .into();
        }
        if self.page == Page::NewBro {
            let d = &self.new_bro;
            return robroz_ui::avatar_view::create_bro_page(
                t,
                &d.name,
                d.avatar,
                d.note.as_deref(),
                d.busy,
            )
            .map(Message::Ui);
        }
        if matches!(self.page, Page::BroAvatar | Page::BroProfile) {
            if let Some(bro) = self
                .avatar_bro
                .as_deref()
                .and_then(|id| self.bros.iter().find(|b| b.id == id))
            {
                let a = avatar::resolve(bro.avatar, &bro.id);
                if self.page == Page::BroProfile {
                    let det = self
                        .bro_contacts
                        .detail
                        .as_ref()
                        .filter(|d| d.bot_id == bro.id);
                    return robroz_ui::avatar_view::bro_profile_page(
                        t,
                        &bro.id,
                        &bro.name,
                        a,
                        self.owns(bro),
                        self.bro_runtimes.get(&bro.id),
                        det,
                        self.bro_contacts.is_paused(&bro.id),
                        self.bro_contacts.is_pinned(&bro.id),
                        self.bro_contacts.is_hidden(&bro.id),
                        self.scale,
                    )
                    .map(Message::Ui);
                }
                return robroz_ui::avatar_view::avatar_page(
                    t,
                    &bro.name,
                    a,
                    bro.avatar.is_some(),
                    self.avatar_note.as_deref(),
                )
                .map(Message::Ui);
            }
        }
        if self.page == Page::GroupProfile {
            let id = self.selected.as_deref().unwrap_or("");
            let name = self.convs.get(id).map(|c| c.name.as_str()).unwrap_or(id);
            let more = self.convs.get(id).map(|c| c.group_avatar_more).unwrap_or(0);
            let faces = self
                .convs
                .get(id)
                .map(|c| c.group_avatars.as_slice())
                .unwrap_or(&[]);
            let copied = self.copied_until.is_some_and(|until| now_unix() < until);
            return view::group_profile_page(
                t,
                view::GroupProfile {
                    name,
                    avatars: faces,
                    more,
                    can_manage: self.can_manage(id),
                    routines_on: Some(*self.routines_on.get(id).unwrap_or(&0)),
                    members: self.member_count.get(id).copied(),
                    edit: self.group_edit.as_deref(),
                    saving: self.group_edit_saving,
                    note: self.group_note.as_deref(),
                    copied,
                    menu_open: self.group_menu,
                    scale: self.scale,
                    settings: self.group_settings.get(id),
                },
            )
            .map(Message::Ui);
        }
        if self.page == Page::FindInChat {
            return view::find_in_chat_page(
                t,
                &self.find_query,
                &self.find_hits,
                self.find_busy,
                now_unix(),
            )
            .map(Message::Ui);
        }
        if self.page == Page::Members {
            let id = self.selected.as_deref().unwrap_or("");
            let is_dm = self.is_dm_group(id);
            return view::members_page(
                t,
                view::MembersPageState {
                    members: self.members.as_ref(),
                    protocol_status: self.protocol_status.get(id),
                    protocol_error: self.protocol_error.get(id).map(String::as_str),
                    protocol_busy: self.protocol_busy,
                    leader_busy: self.leader_busy,
                    leader_note: self.leader_note.as_deref(),
                    can_manage: self.can_manage(id),
                    is_dm,
                },
                |id| self.avatar_of(id),
                self.scale,
            )
            .map(Message::Ui);
        }
        if let Some(el) = self.settings_view(t) {
            return el;
        }
        if self.page == Page::About {
            return view::settings_sub_page(
                t,
                robroz_ui::cards::about::TITLE.into(),
                self.settings_sub_back(),
                view::about_panel(t, &self.memories, &self.about_draft, self.content_width(t))
                    .map(Message::Ui),
                Message::Ui,
            );
        }
        if self.page == Page::Tasks {
            return view::settings_sub_page(
                t,
                robroz_ui::cards::tasks::TITLE.into(),
                Action::BackToList,
                view::tasks_panel(t, &self.tasks, false).map(Message::Ui),
                Message::Ui,
            );
        }
        if self.page == Page::Memories {
            return view::settings_sub_page(
                t,
                robroz_ui::cards::memories::TITLE.into(),
                self.settings_sub_back(),
                view::memories_panel(t, &self.memories, now_unix(), false).map(Message::Ui),
                Message::Ui,
            );
        }
        if self.page == Page::Skills {
            return view::settings_sub_page(
                t,
                robroz_ui::cards::skills::TITLE.into(),
                self.settings_sub_back(),
                view::skills_panel(t, &self.skills, now_unix(), self.content_width(t), false)
                    .map(Message::Ui),
                Message::Ui,
            );
        }
        if self.page == Page::Mcp {
            return view::settings_sub_page_with(
                t,
                robroz_ui::cards::mcp::TITLE.into(),
                self.settings_sub_back(),
                view::mcp_panel(t, &self.mcp, now_unix(), self.content_width(t), false)
                    .map(Message::Ui),
                Some(view::mcp_title_trailing(t, &self.mcp).map(Message::Ui)),
                Message::Ui,
            );
        }
        if self.page == Page::Model {
            return view::settings_sub_page(
                t,
                model_page::TITLE.into(),
                self.settings_sub_back(),
                view::model_panel(t, &self.model_settings, false).map(Message::Ui),
                Message::Ui,
            );
        }
        if self.page == Page::Search {
            return view::settings_sub_page(
                t,
                search_page::TITLE.into(),
                self.settings_sub_back(),
                view::search_panel(t, &self.search, false).map(Message::Ui),
                Message::Ui,
            );
        }
        if self.page == Page::ReviewRules {
            return view::settings_sub_page(
                t,
                review_rules::TITLE.into(),
                self.settings_sub_back(),
                view::review_rules_panel(
                    t,
                    &self.review_rules,
                    review_rules::may_decide(self.me.as_ref().map(|m| m.role)),
                )
                .map(Message::Ui),
                Message::Ui,
            );
        }
        if self.page == Page::Routines {
            let bro_infos: Vec<view::Wave4BroInfo> = self
                .bros
                .iter()
                .map(|b| view::Wave4BroInfo {
                    id: b.id.clone(),
                    name: b.name.clone(),
                    owner_user_id: b.owner_user_id.clone(),
                })
                .collect();
            let me_id = self.me.as_ref().map(|m| m.id.as_str());
            let narrow_vp = self.width < robroz_ui::cards::v046::COMPACT_APPROVAL_BREAKPOINT_PX;
            return view::settings_sub_page(
                t,
                robroz_ui::cards::routines::TITLE.into(),
                self.settings_sub_back(),
                view::routines_wave4_panel(
                    t,
                    &self.routines,
                    &self.routines_w4,
                    &self.triggers,
                    bro_infos,
                    me_id,
                    now_unix(),
                    narrow_vp,
                )
                .map(Message::Ui),
                Message::Ui,
            );
        }
        let Some(id) = &self.selected else {
            return container(text(Text::ClientPickChat).color(color(t.palette.text2)))
                .center(Fill)
                .into();
        };
        let in_group = self.convs.get(id).is_some_and(|c| !c.dm);
        let me = self.me.as_ref().map(|m| m.id.as_str());
        let empty = CardUi::default();
        let rows = self
            .feeds
            .get(id)
            .into_iter()
            .flat_map(Feed::visible_items)
            .collect::<Vec<_>>();
        // More than three pending confirm cards from one task fold away
        // behind 「还有 N 条待确认」.
        let plan = confirm::fold_plan(
            rows.iter().map(|(r, _)| match r {
                Row::Card(Card::Confirm(c)) => c.task_id.as_deref().map(|t| (t, c.is_pending())),
                _ => None,
            }),
            &self.unfolded,
        );
        let items = rows
            .into_iter()
            .zip(plan)
            .filter_map(|((r, meta), fold)| match fold {
                Fold::Show => Some((FeedItem::Row(r), meta.clone())),
                Fold::Hide => None,
                Fold::More { task, n } => Some((FeedItem::More { task, n }, meta.clone())),
            });
        let blocks = model::chat_blocks(
            items,
            t.chat.group_secs,
            &chrono::Local,
            |item| match item {
                FeedItem::Row(r) => r.feed_rank(),
                FeedItem::More { .. } => robroz_ui::runs::RANK_CARD,
            },
        );
        let chrome = if self.gallery.is_some() || self.narrow() {
            0.0
        } else {
            t.controls.sidebar_w
        };
        let area = (self.width - chrome).max(200.0);
        let column_w = t.chat_column_width(area);
        let (bubble_max, card_w) = t.chat_widths(self.width, column_w);
        let now = now_unix();
        let mut feed_col = column![].spacing(0).width(Fill);
        let mut prev_date = false;
        for (i, block) in blocks.into_iter().enumerate() {
            match block {
                robroz_ui::runs::Block::Date(at) => {
                    feed_col = feed_col.push(view::date_separator(
                        t,
                        robroz_ui::runs::date_label(at, now, &chrono::Local),
                    ));
                    prev_date = true;
                }
                robroz_ui::runs::Block::Run(g) => {
                    if i == 0 || !prev_date {
                        feed_col =
                            feed_col.push(iced::widget::Space::new().height(t.chat.gap_between));
                    }
                    feed_col = feed_col.push(group_view(
                        t,
                        g,
                        &self.bros,
                        &self.ui,
                        &empty,
                        self.caps,
                        (bubble_max, card_w),
                        in_group,
                        me,
                        &self.removing_queue_ids,
                        &self.image_cache,
                        self.narrow(),
                        &self.approval_density,
                        self.width < 640.0,
                        &self.delegations,
                        self.task_flash.as_deref(),
                        &self.board_ui,
                        &self.component_images,
                    ));
                    prev_date = false;
                }
            }
        }
        if let Some(rprops) = self.routine_proposals.get(id) {
            static EMPTY_RP_FORM: std::sync::OnceLock<
                robroz_ui::cards::v047::RoutineProposalFormState,
            > = std::sync::OnceLock::new();
            let empty_form = EMPTY_RP_FORM.get_or_init(Default::default);
            let narrow_vp = self.width < robroz_ui::cards::v046::COMPACT_APPROVAL_BREAKPOINT_PX;
            for rp in rprops {
                let form = self
                    .routine_proposal_forms
                    .get(&rp.id)
                    .unwrap_or(empty_form);
                let assignee_name = self
                    .bros
                    .iter()
                    .find(|b| b.id == rp.draft.assignee_bot_id)
                    .map(|b| b.name.as_str())
                    .unwrap_or(rp.draft.assignee_bot_id.as_str());
                feed_col = feed_col.push(
                    container(
                        view::routine_proposal_card(t, rp, form, assignee_name, narrow_vp)
                            .map(Message::Ui),
                    )
                    .id(iced::widget::Id::from(format!(
                        "routine-proposal-{}",
                        rp.id
                    )))
                    .width(Fill)
                    .padding([4.0, 0.0]),
                );
            }
        }

        // Wave 5 P4-2: Draft cards for external sends
        if let Some(drafts) = self.draft_cards.get(id) {
            let narrow_vp = self.width < robroz_ui::cards::v046::COMPACT_APPROVAL_BREAKPOINT_PX;
            static EMPTY_DRAFT_FORM: std::sync::OnceLock<
                robroz_ui::cards::v048::DraftCardFormState,
            > = std::sync::OnceLock::new();
            let empty_draft_form =
                EMPTY_DRAFT_FORM.get_or_init(robroz_ui::cards::v048::DraftCardFormState::default);
            for d in drafts {
                let form = self.draft_forms.get(&d.id).unwrap_or(empty_draft_form);
                let is_owner = self.owns_draft(d);
                feed_col = feed_col.push(
                    container(view::draft_card(t, d, form, is_owner, narrow_vp).map(Message::Ui))
                        .id(iced::widget::Id::from(format!("draft-card-{}", d.id)))
                        .width(Fill)
                        .padding([4.0, 0.0]),
                );
            }
        }

        if let Some(feed) = self.feeds.get(id) {
            for (r, _) in feed.items() {
                if let Row::Status(c) = r {
                    if let Some(err) = self.rerun_errors.get(&c.task_id) {
                        feed_col = feed_col.push(
                            container(text(err.clone()).size(12).color(color(t.status.blocked)))
                                .width(Fill)
                                .padding([4, 8]),
                        );
                    }
                }
            }
        }
        // Bottom padding keeps the last item clear of the in-flow composer
        // (composer height is already reserved below the scrollable) plus
        // a 16px gap. When the composer overlays the feed, this would be
        // composer_height + 16 instead; here the composer sits under the
        // feed, so the extra 16px is the visible gap.
        feed_col = feed_col.push(iced::widget::Space::new().height(16.0));
        let (name, dm) = self
            .convs
            .get(id)
            .map_or((id.as_str(), false), |c| (c.name.as_str(), c.dm));
        let hint = robroz_ui::conversations::composer_hint(name, dm);
        let rename = self.dm_bro(id).map(|_| view::HeaderRename {
            draft: self
                .rename
                .as_ref()
                .filter(|(g, _)| g == id)
                .map(|(_, d)| d.as_str()),
            saving: self.renaming,
            note: self
                .rename_note
                .as_ref()
                .filter(|(g, _)| g == id)
                .map(|(_, n)| n.as_str()),
        });
        // Title capsule: a DM shows its bro; a group shows the bros seen in
        // its feed, newest first (the contract has no member list yet).
        let header_ids: Vec<String> = match self.dm_bro(id) {
            Some(b) => vec![b.id.clone()],
            None => {
                let mut ids: Vec<String> = Vec::new();
                let items: Vec<_> = self
                    .feeds
                    .get(id)
                    .into_iter()
                    .flat_map(Feed::items)
                    .collect();
                for (_, meta) in items.into_iter().rev() {
                    if let model::Sender::Bro { id: bro, .. } = &meta.sender {
                        if !ids.contains(bro) {
                            ids.push(bro.clone());
                        }
                    }
                }
                ids
            }
        };
        let (shown, more) = avatar::stack(&header_ids);
        let header_avatars: Vec<BroAvatar> = shown.iter().map(|b| self.avatar_of(b)).collect();
        let can_edit = self.dm_bro(id).is_some_and(|b| self.owns(b));
        let draft = self.drafts.get(id).map_or("", String::as_str);
        let note = self.send_note.get(id).map(String::as_str);
        let side = ((area - column_w) / 2.0).max(t.chat.column_margin);
        // The scrollable is the full main area so the scrollbar sits against
        // the window edge, not on the 720px column (where it clipped cards
        // and the own-bubble timestamp). The column width is unchanged.
        // The title bar is stacked on top with a solid `window` fill, and
        // the feed is padded by the bar's height so the first card starts
        // below it. Scrolling then tucks messages under the bar, not
        // through it. The status capsule (Reconnecting, Syncing…,
        // too_many_streams) is also stacked, 4px under the bar, and
        // does not reserve feed space — appearing or disappearing
        // must not shift the content.
        let header_h = view::chat_header_height(t)
            + if rename.is_some_and(|r| r.note.is_some()) {
                t.type_.foot + 6.0
            } else {
                0.0
            };
        let notice = self.header_notice();
        let feed_body = container(container(feed_col).width(Length::Fixed(column_w)))
            .width(Fill)
            .center_x(Fill)
            .padding(Padding {
                top: header_h,
                ..Padding::ZERO
            });
        let feed = scrollable(feed_body)
            .id(FEED_ID)
            .height(Fill)
            .width(Fill)
            .anchor_bottom();
        let header = view::chat_header(
            t,
            name,
            dm,
            self.narrow(),
            self.convs.unread_except(Some(id)),
            rename,
            view::HeaderBros {
                avatars: &header_avatars,
                more,
                can_edit,
                paused: self
                    .dm_bro(id)
                    .is_some_and(|b| self.bro_contacts.is_paused(&b.id)),
                hide_menu: false,
            },
        )
        .map(Message::Ui);
        let mut chrome: Element<'_, Message> = if let Some(notice) = notice {
            // Small surface capsule, 12px text, stuck/warning yellow
            // dot on the left (same token as 「卡住」). Brand orange is
            // the "working" dot and must not be reused here.
            // Shared slot: Reconnecting, Syncing…, too_many_streams.
            let pill = container(
                row![
                    view::rgb_dot(t, t.status.blocked),
                    text(notice).size(t.type_.foot).color(color(t.palette.text)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([4.0, 10.0]))
            .style(reconnect_capsule_style(*t));
            let banner = container(pill).width(Fill).center_x(Fill).padding(Padding {
                top: header_h + 4.0,
                ..Padding::ZERO
            });
            iced::widget::stack![feed, header, banner]
                .width(Fill)
                .height(Fill)
                .into()
        } else {
            iced::widget::stack![feed, header]
                .width(Fill)
                .height(Fill)
                .into()
        };
        if self.group_menu && self.page == Page::Group {
            let can = self.can_manage(id);
            let menu = view::group_menu_overlay(t, can, self.scale, t.metrics.stream_padding)
                .map(Message::Ui);
            chrome = iced::widget::stack![chrome, menu]
                .width(Fill)
                .height(Fill)
                .into();
        }
        let mut south = column![];
        if let Some(feed) = self.feeds.get(id) {
            let working = feed.working_bros();
            let names: Vec<&str> = working.iter().map(|(_, n)| n.as_str()).collect();
            if let Some(line) = robroz_ui::process::working_row(&names) {
                let avatars: Vec<BroAvatar> =
                    working.iter().map(|(bid, _)| self.avatar_of(bid)).collect();
                let n = avatars.len().min(3);
                let shown = avatars[..n].to_vec();
                let more = avatars.len().saturating_sub(n);
                let row_el = row![
                    robroz_ui::avatar_view::avatar_stack_at(
                        t,
                        &shown,
                        more,
                        t.palette.window,
                        16.0,
                        16.0 * 8.0 / 24.0
                    ),
                    text(line).size(t.type_.foot).color(color(t.palette.text3)),
                ]
                .spacing(8)
                .align_y(Alignment::End);
                south = south.push(
                    container(container(row_el).width(Length::Fixed(column_w)))
                        .width(Fill)
                        .center_x(Fill)
                        .padding(Padding {
                            top: 8.0,
                            right: side,
                            // Text bottom to composer top is 8px (avatars
                            // bottom-align with the 12px line).
                            bottom: 8.0,
                            left: side,
                        }),
                );
            }
        }
        if let Some(strip) = self.composer_images.get(id) {
            if !strip.is_empty() || strip.error.is_some() {
                south = south.push(
                    container(view::composer_image_strip(t, strip).map(Message::Ui))
                        .width(Fill)
                        .padding(Padding {
                            top: 4.0,
                            right: side,
                            bottom: 4.0,
                            left: side,
                        }),
                );
            }
        }
        if let Some(cards) = self.secret_requests.get(id) {
            static EMPTY_SECRET_FORM: std::sync::OnceLock<
                robroz_ui::cards::v046::SecretRequestFormState,
            > = std::sync::OnceLock::new();
            let empty_form = EMPTY_SECRET_FORM.get_or_init(Default::default);
            for sr in cards {
                let form = self.secret_forms.get(&sr.id).unwrap_or(empty_form);
                south = south.push(
                    container(view::secret_request_card(t, sr, form).map(Message::Ui))
                        .width(Fill)
                        .padding(Padding {
                            top: 4.0,
                            right: side,
                            bottom: 4.0,
                            left: side,
                        }),
                );
            }
        }
        if let Some(props) = self.mcp_proposals.get(id) {
            static EMPTY_MCP_FORM: std::sync::OnceLock<
                robroz_ui::cards::v046::McpProposalFormState,
            > = std::sync::OnceLock::new();
            let empty_form = EMPTY_MCP_FORM.get_or_init(Default::default);
            for mp in props {
                let form = self.mcp_proposal_forms.get(&mp.id).unwrap_or(empty_form);
                south = south.push(
                    container(view::mcp_proposal_card(t, mp, form).map(Message::Ui))
                        .width(Fill)
                        .padding(Padding {
                            top: 4.0,
                            right: side,
                            bottom: 4.0,
                            left: side,
                        }),
                );
            }
        }
        if let Some(prompt) = self.bro_contacts.paused_prompts.get(id) {
            south = south.push(
                container(view::paused_prompt_banner(t, id.to_string(), prompt).map(Message::Ui))
                    .width(Fill)
                    .center_x(Fill)
                    .padding(Padding {
                        top: 0.0,
                        right: side,
                        bottom: 4.0,
                        left: side,
                    }),
            );
        }
        south = south.push(
            container(
                row![
                    button(
                        text(format!("+ {}", images::add_images()))
                            .size(t.type_.foot)
                            .color(color(t.palette.text2)),
                    )
                    .padding([4.0, 8.0])
                    .style(|_: &iced::Theme, _| button::Style::default())
                    .on_press(Message::Ui(Action::ImagePick)),
                    view::voice_composer_controls(t, &self.voice_recorder).map(Message::Ui),
                ]
                .spacing(6.0)
                .align_y(Alignment::Center),
            )
            .width(Fill)
            .padding(Padding {
                top: 2.0,
                right: side,
                bottom: 2.0,
                left: side,
            }),
        );
        south = south.push(
            container(
                view::composer(
                    t,
                    draft,
                    &hint,
                    self.sending,
                    note,
                    self.selected
                        .as_deref()
                        .and_then(|g| self.append_target.get(g))
                        .map(|(_, bot_name)| bot_name.as_str()),
                )
                .map(Message::Ui),
            )
            .width(Fill)
            .center_x(Fill)
            .padding(Padding {
                top: 0.0,
                right: side,
                bottom: 0.0,
                left: side,
            }),
        );
        let main_pane: Element<'_, Message> =
            column![chrome, south].height(Fill).width(Fill).into();
        if let Some(drawer) = self.thread.as_ref().filter(|d| d.group_id == *id) {
            if self.width < 960.0 {
                return view::thread_drawer(
                    t,
                    drawer,
                    true,
                    &self.board_ui,
                    &self.component_images,
                    self.width,
                )
                .map(Message::Ui);
            }
            return row![
                container(main_pane).width(Fill).height(Fill),
                container(
                    view::thread_drawer(
                        t,
                        drawer,
                        false,
                        &self.board_ui,
                        &self.component_images,
                        360.0,
                    )
                    .map(Message::Ui)
                )
                .width(Length::Fixed(360.0))
                .height(Fill),
            ]
            .width(Fill)
            .height(Fill)
            .into();
        }
        main_pane
    }

    fn gallery_view<'a>(&'a self, t: &Skin, g: &'a Gallery) -> Element<'a, Message> {
        let width = self.content_width(t);
        let two_columns = width >= 900.0;
        let col_width = if two_columns {
            (width - t.metrics.stream_padding) / 2.0
        } else {
            width
        };
        let caption = |s: &'static str| -> Element<'a, Message> {
            text(s)
                .font(Font::MONOSPACE)
                .size(t.type_.tag)
                .color(color(t.palette.text3))
                .into()
        };
        let title = |s: &'static str| -> Element<'a, Message> {
            text(s)
                .size(t.type_.list_title)
                .font(view::bold())
                .color(color(t.palette.text))
                .into()
        };
        let section =
            |name: &'static str, samples: &'a [gallery::Sample]| -> Element<'a, Message> {
                let mut c = column![title(name)].spacing(6);
                for s in samples {
                    c = c.push(caption(s.caption)).push(
                        view::card(
                            t,
                            &s.card,
                            &s.ui,
                            Caps::FAKE,
                            col_width,
                            s.group,
                            false,
                            Some(api::FAKE_ME_ID),
                        )
                        .map(Message::Ui),
                    );
                }
                c.into()
            };
        // The frozen status card, to review its dark-mode outline.
        let running = robroz_card::palette(robroz_card::Tone::Ink);
        let status_sample: Element<'a, Message> = container(
            row![text("文档哥"), space::horizontal(), text("进行中")].align_y(Alignment::Center),
        )
        .padding(view::status_card_padding(t))
        .width(Fill)
        .style(view::status_card_style(*t, running.fill, running.text))
        .into();
        let left = column![
            section("选项卡 choice", &g.choice),
            caption("status · running（冻结的状态卡，深色加 1px 描边）"),
            status_sample,
        ]
        .spacing(6)
        .width(Fill);
        let right = column![
            section("审批卡 approval", &g.approval),
            section("草稿卡 draft", &g.draft),
            title("例行任务列表 routines"),
            caption("routines · list"),
            view::routines_panel(t, &g.routines, g.now, true).map(Message::Ui),
            caption("routines · empty"),
            view::routines_panel(t, &g.empty, g.now, true).map(Message::Ui),
        ]
        .spacing(6)
        .width(Fill);
        let body: Element<'a, Message> = if two_columns {
            row![left, right].spacing(t.metrics.stream_padding).into()
        } else {
            column![left, right].spacing(18).into()
        };
        container(scrollable(
            container(body)
                .padding(t.metrics.stream_padding)
                .width(Fill),
        ))
        .width(Fill)
        .height(Fill)
        .style(view::page_style(*t))
        .into()
    }
}

async fn tokio_sleep(d: Duration) {
    tokio::time::sleep(d).await;
}

/// One item of the chat feed: a row, or the fold line for hidden confirm cards.
enum FeedItem<'a> {
    Row(&'a Row),
    More { task: String, n: usize },
}

/// A run of items from one sender. Own items go right in ink bubbles, with
/// no avatar. A bro's go left: the name once above the first item in a
/// group chat, and a small avatar only at the bottom-left of the last
/// item. Cards fill the text column beside the avatar gutter. The time
/// closes the run.
/// Avatar for a run's sender (only bros draw one).
fn sender_avatar(bros: &[Bro], sender: &model::Sender) -> BroAvatar {
    match sender {
        model::Sender::Bro { id, .. } => avatar_for(bros, id),
        _ => avatar::default_for(sender.name()),
    }
}

#[allow(clippy::too_many_arguments)]
fn group_view<'a>(
    t: &Skin,
    group: robroz_ui::runs::Run<FeedItem<'a>, model::Sender>,
    bros: &'a [Bro],
    ui: &HashMap<String, CardUi>,
    empty: &CardUi,
    caps: Caps,
    (bubble_max, card_w): (f32, f32),
    in_group: bool,
    me: Option<&str>,
    removing_queue_ids: &std::collections::HashSet<String>,
    image_cache: &'a HashMap<String, Result<iced::widget::image::Handle, String>>,
    narrow: bool,
    approval_density: &'a robroz_ui::cards::v046::ApprovalDensityState,
    compact_viewport: bool,
    delegations: &'a robroz_ui::cards::v0413::DelegationBook,
    task_flash: Option<&'a str>,
    board_ui: &'a HashMap<String, robroz_ui::cards::v0414::BoardUi>,
    component_images: &'a robroz_ui::cards::v0414::ImageStates,
) -> Element<'a, Message> {
    // A reminder is one full-width row: no avatar, no name, no clock.
    if group.sender.is_reminder() {
        return column(group.items.into_iter().map(|item| match item {
            FeedItem::Row(r) => item_view(
                t,
                r,
                ui,
                empty,
                caps,
                bubble_max,
                card_w,
                true,
                in_group,
                me,
                removing_queue_ids,
                image_cache,
                narrow,
                approval_density,
                compact_viewport,
                delegations,
                bros,
                task_flash,
                board_ui,
                component_images,
            ),
            FeedItem::More { .. } => space::horizontal().into(),
        }))
        .into();
    }
    let own = group.sender.is_own();
    let delivery = group.sender.is_delivery();
    let gutter = t.chat_gutter();
    let n = group.items.len();
    let mut col = column![].spacing(t.chat.gap_in);
    if in_group {
        if let model::Sender::Bro { name, .. } = &group.sender {
            // Names stay `text2` (muted). Colour lives only on the avatar.
            let label = text(name.clone())
                .size(t.type_.foot)
                .color(color(t.palette.text2));
            col = col.push(row![iced::widget::Space::new().width(gutter), label]);
        }
    }
    for (i, item) in group.items.into_iter().enumerate() {
        let first = i == 0;
        let last = i + 1 == n;
        let body = match item {
            FeedItem::Row(r) => item_view(
                t,
                r,
                ui,
                empty,
                caps,
                bubble_max,
                card_w,
                first,
                in_group,
                me,
                removing_queue_ids,
                image_cache,
                narrow,
                approval_density,
                compact_viewport,
                delegations,
                bros,
                task_flash,
                board_ui,
                component_images,
            ),
            FeedItem::More { task, n } => {
                container(view::confirm_more(t, &task, n).map(Message::Ui))
                    .width(Length::Fixed(card_w))
                    .into()
            }
        };
        if own {
            col = col.push(body);
        } else if delivery || !last {
            col = col.push(row![iced::widget::Space::new().width(gutter), body]);
        } else {
            col = col.push(
                row![
                    container(view::chat_avatar(t, sender_avatar(bros, &group.sender)))
                        .width(Length::Fixed(t.chat.avatar))
                        .align_y(Alignment::End),
                    body
                ]
                .spacing(t.chat.avatar_gap)
                .align_y(Alignment::End),
            );
        }
    }
    if let Some(at) = group.last_at {
        let clock = robroz_ui::cards::status::clock_in(at, &chrono::Local);
        if !clock.is_empty() {
            // Only under the last item of the run, 12px text3. Own times
            // are right-aligned to the bubble; bro times start at the
            // left edge of the last bubble or card, after the avatar gutter.
            let clock = text(clock)
                .size(t.chat.time_size)
                .color(color(t.palette.text3));
            if own {
                let clock = container(clock)
                    .width(Length::Fill)
                    .align_x(Alignment::End)
                    .padding(Padding {
                        right: 2.0,
                        ..Padding::ZERO
                    });
                col = col.push(
                    container(clock)
                        .max_width(bubble_max)
                        .width(Length::Shrink)
                        .align_x(Alignment::End),
                );
            } else {
                col = col.push(row![iced::widget::Space::new().width(gutter), clock,]);
            }
        }
    }
    if own {
        row![space::horizontal(), col.align_x(Alignment::End)].into()
    } else {
        col.into()
    }
}

#[allow(clippy::too_many_arguments)]
fn item_view<'a>(
    t: &Skin,
    r: &'a Row,
    ui: &HashMap<String, CardUi>,
    empty: &CardUi,
    caps: Caps,
    bubble_max: f32,
    card_w: f32,
    first: bool,
    in_group: bool,
    me: Option<&str>,
    removing_queue_ids: &std::collections::HashSet<String>,
    image_cache: &'a HashMap<String, Result<iced::widget::image::Handle, String>>,
    narrow: bool,
    approval_density: &'a robroz_ui::cards::v046::ApprovalDensityState,
    compact_viewport: bool,
    delegations: &'a robroz_ui::cards::v0413::DelegationBook,
    bros: &'a [Bro],
    task_flash: Option<&'a str>,
    board_ui: &'a HashMap<String, robroz_ui::cards::v0414::BoardUi>,
    component_images: &'a robroz_ui::cards::v0414::ImageStates,
) -> Element<'a, Message> {
    let own_text = color(t.chat.own_text);
    let bubble = |content: Element<'a, Message>| -> Element<'a, Message> {
        container(content)
            .padding(view::bubble_padding(t))
            .max_width(bubble_max)
            .style(view::bubble_style(*t, true, first))
            .into()
    };
    let card = |e: Element<'a, Message>| -> Element<'a, Message> {
        container(e).width(Length::Fixed(card_w)).into()
    };
    match r {
        Row::Text {
            id,
            body,
            thread_reply_count,
            thread_last_reply_at,
            images,
        } => {
            let b: Element<'a, Message> = if images.is_empty() {
                bubble(text(body).size(t.chat.mine_size).color(own_text).into())
            } else {
                let mut col = column![].spacing(6.0).align_x(Alignment::End);
                col = col.push(
                    view::message_image_grid(t, images, image_cache, narrow).map(Message::Ui),
                );
                if !body.trim().is_empty() {
                    col = col.push(bubble(
                        text(body).size(t.chat.mine_size).color(own_text).into(),
                    ));
                }
                col.into()
            };
            if in_group {
                column![
                    b,
                    view::thread_entry(
                        t,
                        id,
                        *thread_reply_count,
                        thread_last_reply_at.as_deref(),
                        false,
                    )
                    .map(Message::Ui),
                ]
                .spacing(4.0)
                .align_x(Alignment::End)
                .into()
            } else {
                b
            }
        }
        Row::Attachment { kind, name } => bubble(
            row![
                container(
                    text(attachment_label(*kind))
                        .size(t.type_.tag)
                        .color(own_text)
                )
                .padding(Padding::from([2.0, t.metrics.tag_pad_h + 2.0]))
                .style(view::chip_style(*t)),
                text(name).size(t.chat.mine_size).color(own_text),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        ),
        Row::Status(c) => {
            let has_del = delegations.has_any_for(&c.task_id);
            let inner = status_view(t, c, card_w, delegations, bros);
            let flashed = task_flash == Some(c.task_id.as_str());
            let accent = color(t.chat.accent);
            let radius = t.radii.card;
            // Draw the highlight above the card, whose own background would
            // otherwise cover a border drawn by the parent container.
            let highlighted: Element<'a, Message> = if flashed {
                let overlay = container(space::horizontal())
                    .width(Fill)
                    .height(Fill)
                    .style(move |_| container::Style {
                        border: Border {
                            color: accent,
                            width: 2.0,
                            radius: radius.into(),
                        },
                        ..container::Style::default()
                    });
                iced::widget::stack![inner, overlay].into()
            } else {
                inner
            };
            let framed = container(highlighted).id(view::card_anchor(&c.task_id));
            // Status-line-only cards shrink to their content, up to the
            // column width. Cards with a button, expanded steps, or
            // delegations stay full width.
            if status_is_line_only(c) && !has_del {
                row![framed.max_width(card_w)].into()
            } else {
                card(framed.into())
            }
        }
        Row::Delivery(c) => card(delivery_view(t, c, card_w)),
        Row::Component(c) => card(
            robroz_ui::cards::v0414::component_card_without_sender(
                t,
                c,
                board_ui.get(&c.id),
                component_images,
                card_w,
            )
            .map(Message::Ui),
        ),
        Row::Reminder(r) => view::reminder_row(t, r, me).map(Message::Ui),
        Row::Queue(q) => view::queue_row(t, q, removing_queue_ids.contains(&q.id)).map(Message::Ui),
        Row::Card(Card::Approval(a)) if compact_viewport => {
            let density = approval_density.density_for(&a.id, 375.0);
            card(view::approval_card_compact(t, a, density).map(Message::Ui))
        }
        Row::Card(c) => {
            let state = ui.get(c.id()).unwrap_or(empty);
            card(view::card(t, c, state, caps, card_w, in_group, true, me).map(Message::Ui))
        }
    }
}

/// The raw failure detail under a failed card's line: 12px monospace,
/// muted (text3), selectable for copying, never translated. A read-only
/// text input so it can be selected; edits are ignored.
fn fail_detail_line<'a>(t: &Skin, detail: &str) -> Element<'a, Message> {
    let t = *t;
    iced::widget::text_input("", detail)
        .on_input(|_| Message::DetailLineEdited)
        .font(iced::Font::MONOSPACE)
        .size(12.0)
        .padding(0)
        .style(move |_, _| iced::widget::text_input::Style {
            background: iced::Color::TRANSPARENT.into(),
            border: Border::default(),
            icon: color(t.palette.text3),
            placeholder: color(t.palette.text3),
            value: color(t.palette.text3),
            selection: color(t.chat.accent).scale_alpha(0.3),
        })
        .into()
}

/// An appearance choice as shown on Settings.
fn theme_label(pref: ThemePref) -> &'static str {
    match pref {
        ThemePref::System => Text::SettingsThemeSystem.as_str(),
        ThemePref::Light => Text::ClientThemeLight.as_str(),
        ThemePref::Dark => Text::ClientThemeDark.as_str(),
    }
}

/// The status dot: accent for a running card, green done, amber stuck
/// (including a task waiting on approval), grey otherwise (queued, a dead run).
fn status_dot_kind(card: &StatusCard) -> Option<robroz_ui::cards::status::Dot> {
    use robroz_ui::cards::status::Dot;
    match card.tone {
        robroz_card::Tone::Ink => None,
        robroz_card::Tone::Green => Some(Dot::Done),
        robroz_card::Tone::Amber => Some(Dot::Stuck),
        robroz_card::Tone::Gray => Some(Dot::Void),
    }
}

fn status_dot_view<'a>(t: &Skin, card: &StatusCard) -> Element<'a, Message> {
    match status_dot_kind(card) {
        None => view::rgb_dot(t, t.chat.accent),
        Some(d) => view::status_dot(t, d).map(Message::Ui),
    }
}

/// A process card that is only a status line (no action button, not
/// expanded) shrinks to its content. Failed cards, takeover cards and
/// expanded step lists stay full column width.
fn status_is_line_only(card: &StatusCard) -> bool {
    let failed =
        card.detail_line().is_some() || card.failure.is_some() || card.failure_code.is_some();
    let rerunnable = robroz_ui::cards::v047::should_render_rerun(card.state, card.container_up);
    !failed && !rerunnable && card.action.is_none() && !card.expanded
}

/// Process / status line typography: 14px throughout. Digit runs use
/// a monospace (tabular) figure font; words and the spaces around
/// units such as 「38 秒」 stay in the UI font so they are not widened.
fn process_line_texts<'a>(t: &Skin, line: &str) -> Element<'a, Message> {
    use iced::widget::text::Wrapping;
    const SIZE: f32 = 14.0;
    let mut texts = row![].align_y(Alignment::Center);
    for (run, mono) in robroz_ui::process::line_spans(line) {
        let mut word = text(run)
            .size(SIZE)
            .color(color(t.palette.text))
            .wrapping(Wrapping::None);
        if mono {
            word = word.font(Font::MONOSPACE);
        }
        texts = texts.push(word);
    }
    texts.into()
}

/// Surface capsule for the reconnecting banner.
fn reconnect_capsule_style(t: Skin) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color(t.palette.surface).into()),
        text_color: Some(color(t.palette.text)),
        border: Border::default()
            .width(t.stroke.card)
            .color(color(t.palette.border))
            .rounded(12.0),
        ..container::Style::default()
    }
}

fn bro_display_name<'a>(bros: &'a [Bro], bot_id: &'a str) -> &'a str {
    bros.iter()
        .find(|b| b.id == bot_id)
        .map(|b| b.name.as_str())
        .unwrap_or(bot_id)
}

fn delegation_state_dot<'a>(t: &Skin, state: robroz_contract::TaskState) -> Element<'a, Message> {
    use robroz_ui::cards::status::Dot;
    match state {
        robroz_contract::TaskState::Running => view::rgb_dot(t, t.chat.accent),
        robroz_contract::TaskState::Done => view::status_dot(t, Dot::Done).map(Message::Ui),
        robroz_contract::TaskState::Blocked => view::status_dot(t, Dot::Stuck).map(Message::Ui),
        robroz_contract::TaskState::Queued => view::status_dot(t, Dot::Void).map(Message::Ui),
    }
}

fn delegation_section<'a>(
    t: &Skin,
    task_id: &str,
    delegations: &'a robroz_ui::cards::v0413::DelegationBook,
    bros: &'a [Bro],
) -> Option<Element<'a, Message>> {
    use iced::widget::text::Wrapping;
    let parent = delegations.parent_of(task_id);
    let children = delegations.children_of(task_id);
    if parent.is_none() && children.is_empty() {
        return None;
    }
    let t_copy = *t;
    let mut col = column![].spacing(6).width(Fill);

    if let Some(p) = parent {
        let from_name = bro_display_name(bros, &p.from_bot_id);
        let link = mouse_area(
            text(Text::DelegationFrom.fill(&[&from_name]))
                .size(t.type_.foot)
                .color(color(robroz_ui::cards::v0413::parent_link_color(t)))
                .wrapping(Wrapping::Word),
        )
        .on_press(Message::JumpToTask(p.parent_task_id.clone()));
        col = col.push(link);
        if !p.brief.is_empty() {
            col = col.push(
                text(p.brief.as_str())
                    .size(t.type_.foot)
                    .color(color(t.palette.text2))
                    .wrapping(Wrapping::Word),
            );
        }
    }

    if !children.is_empty() {
        let mut list = column![text(robroz_ui::cards::v0413::delegation_count_label(
            delegations.accepted_count(task_id)
        ))
        .size(t.type_.foot)
        .font(view::bold())
        .color(color(t.palette.text2))]
        .spacing(5)
        .width(Fill);

        for child in delegations.display_children_of(task_id) {
            let target_name = bro_display_name(bros, &child.to_bot_id);
            let mut item_row = row![].spacing(8).align_y(Alignment::Center).width(Fill);
            let state_label = if child.rejected {
                String::from(Text::DelegationNotAccepted)
            } else {
                robroz_ui::cards::v0413::delegation_state_label(child.state)
            };
            let state_col = if child.rejected {
                color(t.palette.text2)
            } else {
                match child.state {
                    robroz_contract::TaskState::Done => color(t.status.done),
                    robroz_contract::TaskState::Blocked => color(t.status.blocked),
                    robroz_contract::TaskState::Running => {
                        color(robroz_ui::cards::v0413::parent_link_color(t))
                    }
                    robroz_contract::TaskState::Queued => color(t.palette.text2),
                }
            };
            let dot = if child.rejected {
                view::status_dot(t, robroz_ui::cards::status::Dot::Void).map(Message::Ui)
            } else {
                delegation_state_dot(t, child.state)
            };
            item_row = item_row.push(dot).push(
                text(target_name.to_string())
                    .size(t.type_.foot)
                    .font(view::bold())
                    .color(color(t.palette.text))
                    .wrapping(Wrapping::None),
            );
            if !child.brief.is_empty() {
                item_row = item_row.push(
                    text(child.brief.as_str())
                        .size(t.type_.foot)
                        .color(color(t.palette.text2))
                        .wrapping(Wrapping::Word)
                        .width(Fill),
                );
            } else {
                item_row = item_row.push(space::horizontal());
            }
            item_row = item_row.push(
                text(state_label)
                    .size(t.type_.foot)
                    .font(view::bold())
                    .color(state_col)
                    .wrapping(Wrapping::None),
            );
            if !child.rejected {
                item_row = item_row.push(
                    text("›")
                        .size(t.type_.foot)
                        .color(color(t.palette.text3))
                        .wrapping(Wrapping::None),
                );
            }
            let row_box = container(item_row)
                .width(Fill)
                .padding(Padding::from([6.0, 9.0]))
                .style(move |_| container::Style {
                    background: Some(color(t_copy.palette.sunken).into()),
                    border: Border {
                        color: color(t_copy.palette.border),
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..container::Style::default()
                });
            if child.rejected {
                list = list.push(row_box);
            } else {
                list = list
                    .push(mouse_area(row_box).on_press(Message::JumpToTask(child.task_id.clone())));
            }
        }
        col = col.push(list);
    }

    Some(col.into())
}

/// Status card: a failed card keeps the status word and detail line. A
/// live, blocked or finished run is one collapsed process line (timer
/// when not blocked), expandable to this session's recorded steps.
fn status_view<'a>(
    t: &Skin,
    card: &'a StatusCard,
    width: f32,
    delegations: &'a robroz_ui::cards::v0413::DelegationBook,
    bros: &'a [Bro],
) -> Element<'a, Message> {
    use iced::widget::text::Wrapping;
    let failed =
        card.detail_line().is_some() || card.failure.is_some() || card.failure_code.is_some();
    if failed {
        return failed_status_view(t, card, width, delegations, bros);
    }
    let now = robroz_ui::process::now_unix();
    let line_text = card.process_line(now).unwrap_or_else(|| card.shown_line());
    let mut texts = row![status_dot_view(t, card), process_line_texts(t, &line_text),]
        .spacing(view::STATUS_DOT_TEXT_GAP)
        .align_y(Alignment::Center);
    if card.expandable() {
        let chevron = if card.expanded { "‹" } else { "›" };
        texts = texts.push(
            text(chevron)
                .size(t.type_.foot)
                .color(color(t.palette.text3)),
        );
    }
    let has_del = delegations.has_any_for(&card.task_id);
    let shrink = status_is_line_only(card) && !has_del;
    let mut line = if shrink {
        row![texts]
    } else {
        row![texts, space::horizontal()]
    }
    .spacing(12)
    .align_y(Alignment::Center);
    if card.can_append() {
        let [pad_v, pad_h] = view::TAKE_OVER_PAD;
        line = line.push(
            button(text("追加").size(t.type_.button))
                .padding(Padding::from([pad_v, pad_h]))
                .style(view::takeover_button_style(*t))
                .on_press(Message::Ui(Action::AppendToTask {
                    task_id: card.task_id.clone(),
                    bot_name: card.bot_name.clone(),
                })),
        );
    }
    if robroz_ui::cards::v047::should_render_rerun(card.state, card.container_up) {
        let [pad_v, pad_h] = view::TAKE_OVER_PAD;
        line = line.push(
            button(text(Text::TaskRerun).size(t.type_.button))
                .padding(Padding::from([pad_v, pad_h]))
                .style(view::takeover_button_style(*t))
                .on_press(Message::RerunTask(card.task_id.clone())),
        );
    }
    if let Some(action) = card.action {
        let [pad_v, pad_h] = view::TAKE_OVER_PAD;
        line = line.push(
            button(text(model::display(action).into_owned()).size(t.type_.button))
                .padding(Padding::from([pad_v, pad_h]))
                .style(view::takeover_button_style(*t))
                .on_press(Message::TakeOver(card.task_id.clone())),
        );
    }
    let line = status_header::fit(line.into());
    let header: Element<'a, Message> = if card.expandable() {
        mouse_area(line)
            .on_press(Message::ToggleProcess(card.task_id.clone()))
            .into()
    } else {
        line
    };
    let mut body = column![header];
    if card.expanded {
        for step in &card.steps {
            body = body.push(
                text(step.text())
                    .size(t.type_.foot)
                    .color(color(t.palette.text3))
                    .wrapping(Wrapping::Word),
            );
        }
    }
    if let Some(del_el) = delegation_section(t, &card.task_id, delegations, bros) {
        body = body.push(del_el);
    }
    let card_el = container(body.spacing(t.metrics.dot_gap))
        .padding(view::status_card_padding(t))
        .style(view::card_style(*t));
    if shrink {
        card_el.width(Length::Shrink).max_width(width).into()
    } else {
        card_el.width(Fill).into()
    }
}

/// Failure cards keep the status word, optional router-step, and the
/// raw detail line.
fn failed_status_view<'a>(
    t: &Skin,
    card: &'a StatusCard,
    width: f32,
    delegations: &'a robroz_ui::cards::v0413::DelegationBook,
    bros: &'a [Bro],
) -> Element<'a, Message> {
    use iced::widget::text::Wrapping;
    let status_word = text(card.shown_line()).wrapping(Wrapping::None);
    let texts: Element<'a, Message> = if let Some(step) = visible_step_progress(t, card, width) {
        let rgb = robroz_ui::cards::status::progress_rgb(t.chat.bro_bg, t.palette.text);
        row![
            text(step).color(color(rgb)).wrapping(Wrapping::None),
            status_word,
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
    } else {
        status_word.into()
    };
    let mut line = row![
        row![status_dot_view(t, card), texts]
            .spacing(view::STATUS_DOT_TEXT_GAP)
            .align_y(Alignment::Center),
        space::horizontal(),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    if let Some(action) = card.action {
        let [pad_v, pad_h] = view::TAKE_OVER_PAD;
        line = line.push(
            button(text(model::display(action).into_owned()).size(t.type_.button))
                .padding(Padding::from([pad_v, pad_h]))
                .style(view::takeover_button_style(*t))
                .on_press(Message::TakeOver(card.task_id.clone())),
        );
    }
    let mut body = column![status_header::fit(line.into())];
    if let Some(detail) = card.detail_line() {
        body = body.push(fail_detail_line(t, &detail));
    }
    if let Some(del_el) = delegation_section(t, &card.task_id, delegations, bros) {
        body = body.push(del_el);
    }
    container(body.spacing(t.metrics.dot_gap))
        .padding(view::status_card_padding(t))
        .width(Fill)
        .style(view::card_style(*t))
        .into()
}

/// Router step text left of the status word. Dropped when the card is too
/// narrow so the status word is never wrapped or truncated. The bro name
/// and status word are drawn at iced's default size (16), so the check
/// uses the same size.
fn visible_step_progress(t: &Skin, card: &StatusCard, width: f32) -> Option<String> {
    let raw = card.step_progress.as_ref()?.text();
    let text_w = |s: &str, size: f32| {
        s.chars()
            .map(|c| if c.is_ascii() { 1.0 } else { 2.0 })
            .sum::<f32>()
            * size
            * t.type_.unit_width
    };
    const WORD: f32 = 16.0;
    let inner = width - 2.0 * (t.metrics.status_pad_h + t.stroke.card);
    let mut needed = t.metrics.dot
        + view::STATUS_DOT_TEXT_GAP
        + text_w(&raw, WORD)
        + 12.0
        + text_w(&card.shown_line(), WORD);
    if let Some(action) = card.action {
        needed +=
            text_w(&model::display(action), t.type_.button) + 2.0 * view::TAKE_OVER_PAD[1] + 12.0;
    }
    (needed <= inner).then_some(raw)
}

fn delivery_setup(card: &DeliveryCard) -> Vec<(Message, Text, Text)> {
    let mut out = Vec::new();
    if card.needs_model_setup {
        out.push((
            Message::OpenModel,
            model_page::GO_SETUP,
            model_page::NEEDS_SETUP_HINT,
        ));
    }
    if card.needs_search_setup {
        out.push((
            Message::OpenSearch,
            search_page::GO_SETUP,
            search_page::NEEDS_SETUP_HINT,
        ));
    }
    out
}

fn delivery_view<'a>(t: &Skin, card: &'a DeliveryCard, width: f32) -> Element<'a, Message> {
    // Did not get done: the same grey as 「没写出结果」, no path, no buttons.
    if let Some(failure) = card.shown_failure() {
        // Not done: a plain bro card with a grey dot, no grey fill.
        let line = row![
            view::status_dot(t, robroz_ui::cards::status::Dot::Void).map(Message::Ui),
            text(failure),
        ]
        .spacing(view::STATUS_DOT_TEXT_GAP)
        .align_y(Alignment::Center);
        let setup = delivery_setup(card);
        let mut body: Element<'a, Message> = if setup.is_empty() {
            line.into()
        } else {
            let mut r = row![line, space::horizontal()];
            for (msg, label, _) in setup {
                r = r.push(
                    button(text(label).size(t.type_.button))
                        .style(view::nav_button_style(*t, false))
                        .on_press(msg),
                );
            }
            r.align_y(Alignment::Center).into()
        };
        if let Some(detail) = card.detail_line() {
            body = column![body, fail_detail_line(t, &detail)]
                .spacing(t.metrics.dot_gap)
                .into();
        }
        return container(body)
            .padding(view::status_card_padding(t))
            .width(Fill)
            .style(view::card_style(*t))
            .into();
    }
    let path = view::display_path(
        t,
        &card.path,
        width - 2.0 * (t.controls.card_pad_h + t.stroke.card),
    );
    let mut head = row![
        text(model::display(&card.summary).into_owned()).color(color(t.palette.text)),
        space::horizontal()
    ]
    .align_y(Alignment::Center);
    if let Some(badge) = card.shown_badge() {
        head = head.push(
            container(text(badge).size(t.type_.tag).color(color(t.palette.text2)))
                .padding(Padding::from([2.0, t.metrics.tag_pad_h]))
                .style(view::card_style(*t)),
        );
    }
    for (msg, label, _) in delivery_setup(card) {
        head = head.push(
            button(text(label).size(t.type_.button))
                .style(view::nav_button_style(*t, false))
                .on_press(msg),
        );
    }
    // Display only: plain text, not a link or button.
    let path_line = text(path)
        .wrapping(iced::widget::text::Wrapping::None)
        .font(Font::MONOSPACE)
        .size(t.type_.mono)
        .color(color(t.palette.text2));
    let mut body = column![head, path_line].spacing(6);
    for (_, _, hint) in delivery_setup(card) {
        body = body.push(text(hint).size(t.type_.foot).color(color(t.palette.text2)));
    }
    container(body)
        .padding(view::card_padding(t))
        .width(Fill)
        .style(view::card_style(*t))
        .into()
}

/// Wave 3 P2-2: infer allowed voice MIME type from file extension.
fn voice_mime_for_path(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("webm") => "audio/webm",
        Some("ogg") | Some("oga") | Some("opus") => "audio/ogg",
        Some("mp3") => "audio/mpeg",
        Some("mp4") | Some("m4a") => "audio/mp4",
        Some("wav") => "audio/wav",
        Some("aac") => "audio/aac",
        _ => "application/octet-stream",
    }
}

/// Wave 3 P2-2: zero-dependency native audio clip picker for desktop voice transcription.
fn pick_voice_file() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .args([
                "-e",
                r#"POSIX path of (choose file of type {"public.audio","public.mpeg-4-audio","com.microsoft.waveform-audio","public.mp3"})"#,
            ])
            .output();
        if let Ok(o) = out {
            if o.status.success() {
                let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(std::path::PathBuf::from(s));
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let out = std::process::Command::new("zenity")
            .args([
                "--file-selection",
                "--file-filter=Audio | *.webm *.ogg *.opus *.mp3 *.m4a *.mp4 *.wav *.aac",
            ])
            .output();
        if let Ok(o) = out {
            if o.status.success() {
                let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(std::path::PathBuf::from(s));
                }
            }
        }
    }
    None
}

/// Wave 2 P1-2: zero-dependency native image file picker for desktop platforms.
fn pick_image_files() -> Vec<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .args([
                "-e",
                r#"set fs to choose file of type {"public.png","public.jpeg","public.webp","com.compuserve.gif"} with multiple selections allowed"#,
                "-e",
                r#"set res to """#,
                "-e",
                "repeat with f in fs",
                "-e",
                "set res to res & POSIX path of f & linefeed",
                "-e",
                "end repeat",
                "-e",
                "return res",
            ])
            .output();
        if let Ok(o) = out {
            if o.status.success() {
                return String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(std::path::PathBuf::from)
                    .collect();
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let out = std::process::Command::new("zenity")
            .args([
                "--file-selection",
                "--multiple",
                "--separator=\n",
                "--file-filter=Images | *.png *.jpg *.jpeg *.webp *.gif",
            ])
            .output();
        if let Ok(o) = out {
            if o.status.success() {
                return String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(std::path::PathBuf::from)
                    .collect();
            }
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::{decode_window_icon, pick_name, window_icon, WINDOW_ICON_SIZE};

    #[test]
    fn embedded_window_icon_decodes() {
        let (rgba, width, height) = decode_window_icon().expect("embedded icon should decode");
        assert_eq!((width, height), (WINDOW_ICON_SIZE, WINDOW_ICON_SIZE));
        assert_eq!(
            rgba.len(),
            (WINDOW_ICON_SIZE * WINDOW_ICON_SIZE * 4) as usize
        );
        assert!(
            rgba.iter().any(|&b| b != 0),
            "window icon RGBA should not be all zeros"
        );
        assert!(window_icon().is_some());
    }

    #[test]
    fn user_name_env_then_hostname_then_robroz() {
        let s = |v: &str| Some(v.to_string());
        assert_eq!(pick_name(s(" Panda 的 Mac "), s("mbp")), "Panda 的 Mac");
        assert_eq!(pick_name(s("  "), s("mbp.local\n")), "mbp.local");
        assert_eq!(pick_name(None, s("box")), "box");
        assert_eq!(pick_name(None, None), "robroz");
        assert_eq!(pick_name(s("  "), s("")), "robroz");
        let long = "字".repeat(60);
        assert_eq!(pick_name(Some(long), None).chars().count(), 40);
    }

    fn live_step_card() -> crate::model::StatusCard {
        use robroz_contract::TaskState;
        let look = robroz_card::appearance(TaskState::Running, true);
        crate::model::StatusCard {
            task_id: "t".into(),
            bot_name: "Ada".into(),
            status_line: robroz_card::status_line(TaskState::Running, true).into(),
            tone: look.tone,
            palette: robroz_card::palette(look.tone),
            action: look.action,
            progress: None,
            step_progress: Some(robroz_ui::cards::codes::ProgressLine::Code(
                robroz_contract::ProgressCode::RouterStep,
                robroz_contract::ProgressParams {
                    step: Some(2),
                    steps: Some(3),
                    ..Default::default()
                },
            )),
            status_code: None,
            failure_code: None,
            failure_detail: None,
            failure: None,
            canceled_reason: None,
            bot_id: String::new(),
            state: TaskState::Running,
            container_up: true,
            waiting_for: None,
            created_at: String::new(),
            updated_at: String::new(),
            local_started: None,
            started_at: None,
            steps: Vec::new(),
            expanded: false,
        }
    }

    #[test]
    fn every_status_card_is_a_plain_card_with_a_dot() {
        use robroz_card::Tone;
        use robroz_ui::cards::status::Dot;
        use robroz_ui::{Mode, Skin};
        for mode in [Mode::Light, Mode::Dark] {
            let t = Skin::for_mode(mode);
            let mut card = live_step_card();
            assert_eq!(
                super::status_dot_kind(&card),
                None,
                "running uses the accent"
            );
            assert_eq!(
                t.chat.accent,
                if mode == Mode::Light {
                    [0xc8, 0x57, 0x2a]
                } else {
                    [0xe0, 0x74, 0x3f]
                }
            );
            for (tone, dot) in [
                (Tone::Green, Dot::Done),
                (Tone::Amber, Dot::Stuck),
                (Tone::Gray, Dot::Void),
            ] {
                card.tone = tone;
                assert_eq!(super::status_dot_kind(&card), Some(dot));
            }
        }
    }

    #[test]
    fn take_over_button_padding_is_6_by_12() {
        assert_eq!(robroz_ui::view::TAKE_OVER_PAD, [6.0, 12.0]);
    }

    #[test]
    fn status_dot_sits_8px_before_the_status_word() {
        assert_eq!(robroz_ui::view::STATUS_DOT_TEXT_GAP, 8.0);
    }

    #[test]
    fn router_step_fits_on_a_desktop_card_and_is_dropped_when_narrow() {
        use robroz_ui::i18n::{scoped, Locale};
        use robroz_ui::{Mode, Skin};
        let t = Skin::for_mode(Mode::Light);
        let card = live_step_card();
        let mut no_step = live_step_card();
        no_step.step_progress = None;
        assert_eq!(super::visible_step_progress(&t, &no_step, 800.0), None);

        let _en = scoped(Locale::En);
        assert_eq!(
            super::visible_step_progress(&t, &card, 800.0).as_deref(),
            Some("Step 2 of 3")
        );
        assert_eq!(
            super::visible_step_progress(&t, &card, 200.0),
            None,
            "drop the step rather than wrapping the status word"
        );

        let _zh = scoped(Locale::Zh);
        assert_eq!(
            super::visible_step_progress(&t, &card, 800.0).as_deref(),
            Some("第 2/3 步")
        );
        assert_eq!(super::visible_step_progress(&t, &card, 120.0), None);
    }
}

#[cfg(test)]
mod sidebar_contacts_tests {
    use super::*;
    use iced::advanced::layout::{self, Layout};
    use iced::advanced::renderer::Headless;
    use iced::advanced::widget::{Id, Operation, Tree};
    use iced::{Pixels, Rectangle};
    use std::future::Future;

    #[derive(Default)]
    struct Collected {
        texts: Vec<(String, Rectangle)>,
    }

    impl Operation for Collected {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &str) {
            self.texts.push((text.to_string(), bounds));
        }
    }

    #[test]
    fn hidden_toggle_and_paused_rows_are_consistent_across_skins() {
        let _zh = i18n::scoped(Locale::Zh);
        let future =
            <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"));
        let mut future = std::pin::pin!(future);
        let waker = std::task::Waker::noop();
        let mut cx = std::task::Context::from_waker(waker);
        let renderer = loop {
            if let std::task::Poll::Ready(r) = future.as_mut().poll(&mut cx) {
                break r.expect("headless renderer");
            }
            std::thread::yield_now();
        };

        let mut list = Conversations::default();
        list.upsert("dm-ada", "Ada", true);
        list.touch("dm-ada", Some("Ada preview".into()), None);
        list.upsert("dm-other", "Other", true);
        list.touch("dm-other", Some("Other preview".into()), None);
        list.upsert("dm-hidden", "隐一", true);
        list.upsert("dm-hidden2", "隐二", true);
        list.upsert("next", "下一个", false);

        for mode in [Mode::Light, Mode::Dark] {
            for (name, base) in [
                ("solid", Skin::for_mode(mode)),
                ("macos", robroz_skin_macos::skin(mode)),
                ("fluent", robroz_skin_fluent::skin(mode)),
                ("adwaita", robroz_skin_adwaita::skin(mode)),
            ] {
                for width in [224.0, 374.0] {
                    let t = base.for_input(false, width);
                    let mut state = robroz_ui::cards::v0411::BroContactsState::default();
                    assert!(!state.show_hidden);
                    for step in 0..3 {
                        let expanded = state.show_hidden;
                        let mut panel = view::conversation_list(
                            &t,
                            view::HomeList {
                                list: &list,
                                selected: None,
                                now: 0,
                                width,
                                query: "",
                                me_name: None,
                                self_menu: false,
                                scale: 1.0,
                                active_tasks: 0,
                                pinned_groups: HashSet::new(),
                                hidden_groups: HashSet::from([
                                    "dm-hidden".to_string(),
                                    "dm-hidden2".to_string(),
                                ]),
                                paused_groups: HashSet::from(["dm-ada".to_string()]),
                                show_hidden: state.show_hidden,
                                show_tools: true,
                            },
                        );
                        let mut tree = Tree::new(&panel);
                        let node = panel.as_widget_mut().layout(
                            &mut tree,
                            &renderer,
                            &layout::Limits::new(Size::ZERO, Size::new(width, 780.0)),
                        );
                        let mut out = Collected::default();
                        panel.as_widget_mut().operate(
                            &mut tree,
                            Layout::new(&node),
                            &renderer,
                            &mut out,
                        );
                        let has = |s: &str| out.texts.iter().any(|(text, _)| text == s);
                        let find = |s: &str| {
                            out.texts
                                .iter()
                                .find(|(text, _)| text == s)
                                .unwrap_or_else(|| {
                                    panic!("{name} {width}: missing {s}; {:?}", out.texts)
                                })
                                .1
                        };
                        assert_eq!(expanded, step == 1);
                        for hidden in ["隐一", "隐二"] {
                            assert_eq!(
                                has(hidden),
                                expanded,
                                "{name} {mode:?} width={width} expanded={expanded}: {:?}",
                                out.texts
                            );
                        }
                        assert_eq!(has("收起已隐藏"), expanded, "{name}: {:?}", out.texts);
                        assert_eq!(has("显示已隐藏（2）"), !expanded, "{name}: {:?}", out.texts);
                        assert!(
                            has("Ada") && has("Other") && has("下一个"),
                            "{name} {width}: {:?}",
                            out.texts
                        );

                        let ada = find("Ada");
                        let badge = find("已暂停");
                        let preview = find("Ada preview");
                        let other = find("Other");
                        let other_preview = find("Other preview");
                        assert!(
                            badge.x >= ada.x + ada.width,
                            "{name}: badge must follow the name: {ada:?} {badge:?}"
                        );
                        let badge_center = badge.y + badge.height / 2.0;
                        let name_center = ada.y + ada.height / 2.0;
                        assert!(
                            (badge_center - name_center).abs() < 4.0,
                            "{name}: badge must be on the name line: {ada:?} {badge:?}"
                        );
                        assert!(badge.x + badge.width <= width + 0.5);
                        assert!(preview.y >= ada.y + ada.height - 0.5);
                        assert!(
                            ((preview.y - ada.y) - (other_preview.y - other.y)).abs() < 0.5,
                            "{name}: paused row differs from other rows"
                        );
                        let row_h = t
                            .chrome
                            .map_or(robroz_ui_row_height(), |c| c.conversation_h);
                        assert!(
                            ((other.y - ada.y) - row_h).abs() < 2.0,
                            "{name}: unexpected row spacing: {ada:?} {other:?}, height {row_h}"
                        );
                        state.show_hidden = !state.show_hidden;
                    }
                }
            }
        }
    }

    #[test]
    fn paused_badges_fit_beside_dates_in_desktop_sidebars() {
        let future =
            <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"));
        let mut future = std::pin::pin!(future);
        let waker = std::task::Waker::noop();
        let mut cx = std::task::Context::from_waker(waker);
        let renderer = loop {
            if let std::task::Poll::Ready(r) = future.as_mut().poll(&mut cx) {
                break r.expect("headless renderer");
            }
            std::thread::yield_now();
        };

        for (locale, badge_text) in [(Locale::Zh, "已暂停"), (Locale::En, "Paused")] {
            let _locale = i18n::scoped(locale);
            for (skin_name, base) in [
                ("solid", Skin::for_mode(Mode::Light)),
                ("macos", robroz_skin_macos::skin(Mode::Light)),
                ("fluent", robroz_skin_fluent::skin(Mode::Light)),
                ("adwaita", robroz_skin_adwaita::skin(Mode::Light)),
            ] {
                let width = if matches!(skin_name, "solid" | "adwaita") {
                    base.controls.sidebar_w - 16.0
                } else {
                    base.controls.sidebar_w
                };
                for bot_name in ["Ada", "A very long assistant name", "运营日报助手"] {
                    let mut list = Conversations::default();
                    list.upsert("paused", bot_name, true);
                    list.touch(
                        "paused",
                        Some("preview".into()),
                        Some("2026-10-07T12:00:00Z".into()),
                    );
                    list.upsert("other", "Other", true);
                    list.touch("other", Some("other preview".into()), None);
                    let t = base.for_input(false, width);
                    let mut panel = view::conversation_list(
                        &t,
                        view::HomeList {
                            list: &list,
                            selected: None,
                            now: 1_791_806_400,
                            width,
                            query: "",
                            me_name: None,
                            self_menu: false,
                            scale: 1.0,
                            active_tasks: 0,
                            pinned_groups: HashSet::from(["paused".to_string()]),
                            hidden_groups: HashSet::new(),
                            paused_groups: HashSet::from(["paused".to_string()]),
                            show_hidden: false,
                            show_tools: true,
                        },
                    );
                    let mut tree = Tree::new(&panel);
                    let node = panel.as_widget_mut().layout(
                        &mut tree,
                        &renderer,
                        &layout::Limits::new(
                            Size::ZERO,
                            Size::new(
                                if skin_name == "solid" {
                                    width
                                } else {
                                    base.controls.sidebar_w
                                },
                                780.0,
                            ),
                        ),
                    );
                    let mut out = Collected::default();
                    panel.as_widget_mut().operate(
                        &mut tree,
                        Layout::new(&node),
                        &renderer,
                        &mut out,
                    );
                    let badge = out
                        .texts
                        .iter()
                        .find(|(text, _)| text == badge_text)
                        .unwrap_or_else(|| panic!("missing badge: {:?}", out.texts))
                        .1;
                    let center = badge.y + badge.height / 2.0;
                    let line: Vec<_> = out
                        .texts
                        .iter()
                        .filter(|(text, b)| {
                            text != badge_text && ((b.y + b.height / 2.0) - center).abs() < 5.0
                        })
                        .collect();
                    let names: Vec<_> = line.iter().filter(|(_, b)| b.x < badge.x).collect();
                    let dates: Vec<_> = line.iter().filter(|(_, b)| b.x > badge.x).collect();
                    let context =
                        format!("{skin_name} {locale:?} {width} {bot_name}: {:?}", out.texts);
                    assert_eq!(names.len(), 1, "{context}");
                    assert_eq!(dates.len(), 1, "{context}");
                    let (shown_name, name_box) = names[0];
                    let date = dates[0].1;
                    assert!(name_box.x + name_box.width <= badge.x, "{context}");
                    assert!(
                        badge.x + badge.width + 2.0 <= date.x,
                        "badge overlaps the date: {context}"
                    );
                    assert!(date.x + date.width <= base.controls.sidebar_w, "{context}");
                    let preview = out
                        .texts
                        .iter()
                        .find(|(text, _)| text == "preview")
                        .unwrap()
                        .1;
                    assert!(preview.y >= name_box.y + name_box.height - 0.5, "{context}");
                    if bot_name.starts_with("A very") {
                        assert!(shown_name.ends_with('…'), "{context}");
                    } else if bot_name != "Ada" {
                        // CJK glyph widths depend on the installed fallback font.
                        assert!(
                            shown_name == bot_name || shown_name.ends_with('…'),
                            "{context}"
                        );
                    }
                    if bot_name == "Ada" && locale == Locale::Zh {
                        assert_eq!(shown_name, "Ada", "{context}");
                    }
                }
            }
        }
    }

    fn robroz_ui_row_height() -> f32 {
        64.0
    }
}

#[cfg(test)]
mod delegation_layout_tests {
    use super::*;
    use iced::advanced::layout::{self, Layout};
    use iced::advanced::renderer::Headless;
    use iced::advanced::widget::{Id, Operation, Tree};
    use iced::{Pixels, Rectangle};
    use robroz_contract::TaskState;
    use std::future::Future;

    #[derive(Default)]
    struct Texts(Vec<(String, Rectangle)>);

    impl Operation for Texts {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &str) {
            self.0.push((text.to_string(), bounds));
        }
    }

    fn child_card(state: TaskState) -> StatusCard {
        let look = robroz_card::appearance(state, false);
        StatusCard {
            task_id: "t-copy".into(),
            bot_name: "Bea".into(),
            status_line: robroz_card::status_line(state, false).into(),
            tone: look.tone,
            palette: robroz_card::palette(look.tone),
            action: look.action,
            progress: None,
            step_progress: None,
            status_code: None,
            failure_code: None,
            failure_detail: None,
            failure: None,
            canceled_reason: None,
            bot_id: "bot-bea".into(),
            state,
            container_up: false,
            waiting_for: None,
            created_at: String::new(),
            updated_at: String::new(),
            local_started: None,
            started_at: None,
            steps: Vec::new(),
            expanded: false,
        }
    }

    fn contains(outer: Rectangle, inner: Rectangle) -> bool {
        const E: f32 = 0.5;
        inner.x + E >= outer.x
            && inner.y + E >= outer.y
            && inner.x + inner.width <= outer.x + outer.width + E
            && inner.y + inner.height <= outer.y + outer.height + E
    }

    #[test]
    fn delegated_child_card_actions_fit_inside_header_in_every_skin() {
        let _zh = i18n::scoped(Locale::Zh);
        let future =
            <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"));
        let mut future = std::pin::pin!(future);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        let renderer = loop {
            if let std::task::Poll::Ready(r) = future.as_mut().poll(&mut cx) {
                break r.expect("headless renderer");
            }
            std::thread::yield_now();
        };

        let mut book = robroz_ui::cards::v0413::DelegationBook::default();
        book.upsert(robroz_ui::cards::v0413::DelegationItem {
            id: "delegation:t-copy".into(),
            parent_task_id: "t-hero".into(),
            from_bot_id: "bot-ada".into(),
            to_bot_id: "bot-bea".into(),
            task_id: "t-copy".into(),
            state: TaskState::Queued,
            brief: "核对品牌手册并输出首页副标题文案".into(),
            rejected: false,
        });

        for mode in [Mode::Light, Mode::Dark] {
            for (name, base) in [
                ("solid", Skin::for_mode(mode)),
                ("macos", robroz_skin_macos::skin(mode)),
                ("fluent", robroz_skin_fluent::skin(mode)),
                ("adwaita", robroz_skin_adwaita::skin(mode)),
            ] {
                for width in [280.0_f32, 680.0] {
                    let t = base.for_input(false, width);
                    for state in [TaskState::Queued, TaskState::Running, TaskState::Blocked] {
                        let card = child_card(state);
                        {
                            let mut el = status_view(&t, &card, width, &book, &[]);
                            let mut tree = Tree::new(&el);
                            let node = el.as_widget_mut().layout(
                                &mut tree,
                                &renderer,
                                &layout::Limits::new(Size::ZERO, Size::new(width, 780.0)),
                            );
                            let mut texts = Texts::default();
                            el.as_widget_mut().operate(
                                &mut tree,
                                Layout::new(&node),
                                &renderer,
                                &mut texts,
                            );
                            let ctx = format!("{name} {mode:?} width={width} {state:?}");
                            let body = &node.children()[0];
                            let header = &body.children()[0];
                            let inner_row = &header.children()[0];
                            let card_bounds = node.bounds();
                            let body_bounds = body.bounds();

                            let find = |label: &str| {
                                texts
                                    .0
                                    .iter()
                                    .find(|(text, _)| text == label)
                                    .unwrap_or_else(|| {
                                        panic!("{ctx}: missing {label}; {:?}", texts.0)
                                    })
                                    .1
                            };
                            let link = texts
                                .0
                                .iter()
                                .find(|(text, _)| text.starts_with("由 "))
                                .unwrap_or_else(|| panic!("{ctx}: missing parent link"))
                                .1;
                            let append = find("追加");
                            let pad = view::status_card_padding(&t);
                            let content = Rectangle {
                                x: card_bounds.x + pad.left,
                                y: card_bounds.y + pad.top,
                                width: card_bounds.width - pad.left - pad.right,
                                height: card_bounds.height - pad.top - pad.bottom,
                            };
                            assert!(
                                contains(card_bounds, body_bounds),
                                "{ctx}: body outside card"
                            );

                            let title = &inner_row.children()[0];
                            let mut largest = title.bounds().height;
                            let mut buttons = 0;
                            for child in inner_row.children().iter().skip(1) {
                                let b = child.bounds();
                                if b.height <= 0.0 {
                                    continue; // flexible spacer
                                }
                                buttons += 1;
                                largest = largest.max(b.height);
                                let abs = Rectangle {
                                    x: body_bounds.x
                                        + header.bounds().x
                                        + inner_row.bounds().x
                                        + b.x,
                                    y: body_bounds.y
                                        + header.bounds().y
                                        + inner_row.bounds().y
                                        + b.y,
                                    ..b
                                };
                                assert!(
                                    contains(card_bounds, abs) && contains(content, abs),
                                    "{ctx}: button {abs:?} outside card content {content:?}"
                                );
                                assert!(
                                    contains(
                                        Rectangle {
                                            x: 0.0,
                                            y: 0.0,
                                            width: header.bounds().width,
                                            height: header.bounds().height,
                                        },
                                        Rectangle {
                                            x: inner_row.bounds().x + b.x,
                                            y: inner_row.bounds().y + b.y,
                                            ..b
                                        }
                                    ),
                                    "{ctx}: button {b:?} outside header {:?}",
                                    header.bounds()
                                );
                                assert!(
                                    abs.y + abs.height <= link.y,
                                    "{ctx}: button {abs:?} overlaps delegation link {link:?}"
                                );
                            }
                            assert!(buttons >= 1, "{ctx}: no action buttons");
                            assert!(
                                header.bounds().height >= largest,
                                "{ctx}: header height {} < {largest}",
                                header.bounds().height
                            );
                            assert!(
                                contains(content, append),
                                "{ctx}: append label outside card"
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Maps a failed option board answer to the status and code the friendly
/// message is chosen from. The backend text is never shown.
fn option_board_error(e: &api::ApiError) -> (u16, Option<&'static str>) {
    match e {
        api::ApiError::TokenRejected => (401, None),
        api::ApiError::NotBroOwner { .. } => (403, Some("not_bro_owner")),
        api::ApiError::NotFound(_) => (404, None),
        api::ApiError::Conflict(_) => (409, None),
        api::ApiError::BadRequest(_) => (400, None),
        api::ApiError::Status(s, _) => (*s, None),
        _ => (0, None),
    }
}

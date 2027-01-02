//! iced widgets for the new cards and the routines panel.
//!
//! Every colour, radius, border, padding and size comes from [`Skin`].
//! Paths and addresses are plain monospace text, never links. Widgets only
//! emit [`Action`]s; the app decides what to call.

use chrono::Local;
use iced::widget::text::{LineHeight, Wrapping};
use iced::widget::{
    button, canvas, column, container, hover, mouse_area, pick_list, row, scrollable, space, text,
    text_editor, text_input, tooltip, Space,
};
use iced::{
    font, Alignment, Background, Border, Color, Element, Fill, Font, Length, Padding, Pixels,
    Shadow as IcedShadow, Theme as IcedTheme, Vector,
};

use crate::cards::about;
use crate::cards::confirm::{self, ConfirmCard};
use crate::cards::group_approval;
use crate::cards::interact::{self, ApprovalActions, CardUi, Look, Note, OptionButton};
use crate::cards::mcp::{self, Book as McpBook};
use crate::cards::memories::{self, Book};
use crate::cards::queue::{append_bar_label, QueueRow};
use crate::cards::reminder::Reminder;
use crate::i18n::{host_text, Key};

use crate::cards::model;
use crate::cards::review_rules;

use crate::cards::images::{self, ComposerImages, GridLayout, ImageLightbox};
use crate::cards::routines::{self, Routines};
use crate::cards::search;
use crate::cards::secret;
use crate::cards::skills::{self, Book as SkillBook};
use crate::cards::status::{self, Dot};
use crate::cards::tasks::{self, TaskFilter, TasksBook};
use crate::cards::threads::{self, ThreadDrawer};
use crate::cards::{
    split_call_summary, split_skill_script_summary, ApprovalCard, Card, ChoiceCard, DraftCard,
};
use crate::conversations::{self, Conversation, Conversations};
use robroz_contract::{McpSecretIn, McpServer};

use crate::theme::{Mode, Rgb, Skin};
use crate::widgets::{CheckBox, Rings, Toggle};

/// What a click on a new card or the routines panel asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Wave 2 P1-2: open file picker to attach image(s) to the active composer.
    ImagePick,
    /// Wave 2 P1-2: remove one staged image from the composer draft strip.
    ImageRemove(String),
    /// Wave 2 P1-2: open the Lightbox preview at a specific image index.
    ImageLightboxOpen {
        images: Vec<robroz_contract::ImageAttachment>,
        index: usize,
    },
    /// Wave 2 P1-2: step to previous image in Lightbox.
    ImageLightboxPrev,
    /// Wave 2 P1-2: step to next image in Lightbox.
    ImageLightboxNext,
    /// Wave 2 P1-2: close Lightbox modal.
    ImageLightboxClose,
    /// Wave 2 P1-2: retry downloading a failed image attachment.
    ImageRetryLoad(String),
    /// Wave 3 P2-1: update masked draft on an in-chat secret request card.
    SecretDraftChanged(String, String),
    /// Wave 3 P2-1: toggle plaintext reveal on an in-chat secret request card.
    SecretToggleReveal(String),
    /// Wave 3 P2-1: submit secret value for an in-chat secret request card.
    SecretSubmit(String),
    /// Wave 3 P2-1: cancel an in-chat secret request card.
    SecretCancel(String),
    /// Wave 3 P2-1: update a masked secret input on an in-chat MCP proposal card.
    McpProposalSecretChanged(String, String, String),
    /// Wave 3 P2-1: toggle explicit local stdio execution confirmation.
    McpProposalToggleStdio(String, bool),
    /// Wave 3 P2-1: accept and install an in-chat custom MCP proposal.
    McpProposalAccept(String),
    /// Wave 3 P2-1: dismiss an in-chat custom MCP proposal.
    McpProposalDismiss(String),
    /// Wave 3 P2-2: start voice clip recording from the composer.
    VoiceStartRecord,
    /// Wave 3 P2-2: stop recording and upload audio clip for transcription.
    VoiceStopAndTranscribe,
    /// Wave 3 P2-2: cancel active voice recording without uploading.
    VoiceCancelRecord,
    /// Wave 3 P2-2: toggle compact/expanded density on an approval card.
    ApprovalToggleDensity(String),
    /// Wave 2 P1-1: open a group message's topic thread drawer.
    ThreadOpen {
        root_message_id: String,
    },
    /// Wave 2 P1-1: close the open thread drawer.
    ThreadClose,
    /// Wave 2 P1-1: retry loading the open thread.
    ThreadRetry,
    /// Wave 2 P1-1: edit the thread drawer's independent composer draft.
    ThreadDraftChanged(String),
    /// Wave 2 P1-1: send the thread drawer's reply.
    ThreadSend,
    /// Wave 2 P1-1: toggle expanding a long root message in the thread drawer.
    ThreadToggleRootExpand,
    /// Wave 1 P0-3: open the global tasks drawer/page.
    TasksOpen,
    /// Wave 1 P0-3: switch the global tasks filter tab.
    TasksFilter(TaskFilter),
    /// Wave 1 P0-3: refresh `GET /api/tasks`.
    TasksRefresh,
    /// Wave 1 P0-3: follow a `robroz://task/{id}` deep link to its chat & card.
    TaskOpenDeepLink {
        deep_link: String,
    },
    /// Single choice: send this option.
    Choose {
        card: String,
        option: String,
    },
    /// Multi choice: flip a pick locally.
    TogglePick {
        card: String,
        option: String,
    },
    /// Multi choice: send the picks.
    ConfirmChoice {
        card: String,
    },
    Decide {
        card: String,
        approve: bool,
    },
    SendDraft {
        card: String,
    },
    /// Open the bot's DM with the draft; no editor in the group.
    EditDraftInDm {
        card: String,
    },
    /// Stuck card: go to the DM to take over.
    TakeOver {
        card: String,
    },
    /// The owner's DM reminder row: open the group and its approval card.
    OpenApproval {
        group: String,
        card: String,
    },
    TogglePause {
        id: String,
    },
    /// Narrow screens: show or hide the full bot name on a card.
    ToggleBotName {
        card: String,
    },
    /// Conversation list: open this group or DM.
    OpenChat {
        group: String,
    },
    /// 「引入一个 bro」: open the create-bro page.
    NewBro,
    /// Create-bro page: the name field changed.
    NewBroName {
        text: String,
    },
    /// Create-bro page: 引入 (only while the name is not empty).
    NewBroCreate,
    /// Leave the create-bro or avatar page.
    AvatarPageClose,
    /// Title capsule `…` in a DM you own: open that bro's avatar page.
    AvatarPageOpen,
    /// Leave a bro's profile page.
    BroProfileClose,
    /// Picker: shape `0..12` (create page draft, or a save on the avatar page).
    AvatarShape(u8),
    /// Picker: colour `0..10`.
    AvatarColor(u8),
    /// Avatar page: clear the stored avatar (`null`) and use the id default.
    AvatarReset,
    /// Narrow screens: back from a chat to the list.
    BackToList,
    /// Chat title `…`: open or close the group / DM menu.
    GroupMenuOpen,
    GroupMenuClose,
    GroupProfileOpen,
    GroupProfileClose,
    FindInChatOpen,
    FindInChatClose,
    FindInChatEdit {
        text: String,
    },
    FindInChatSubmit,
    /// Group profile: rename the group (not a bro).
    GroupEditStart,
    GroupEdit {
        text: String,
    },
    GroupEditSave,
    GroupEditCancel,
    GroupDeleteAsk,
    /// Menu Rename: open the profile with the name box ready.
    GroupRenameOpen,
    /// Menu Members: open the member list (back goes to the profile).
    GroupMembersOpen,
    GroupDeleteConfirm,
    GroupDeleteCancel,
    GroupCopyId,
    MembersOpen,
    MembersClose,
    ProtocolStatusRefresh,
    GroupLeaderSet {
        bot_id: Option<String>,
    },
    SelfMenuOpen,
    SelfMenuClose,
    OpenSettings,
    /// A Settings row (PR5).
    SettingsGo {
        dest: crate::settings::Dest,
    },
    /// Round ‹ on a Settings choice or connection page: back to Settings.
    SettingsBack,
    /// Option `index` picked on a Settings choice page.
    SettingsChoose {
        index: usize,
    },
    OpenRoutines,
    SignOut,
    HomeSearchEdit {
        text: String,
    },
    /// Composer text changed.
    ComposerEdit {
        text: String,
    },
    /// Enter or 发送 in the composer.
    ComposerSend,
    /// v0.3 (#227): remove a queued message (POST /api/queue/{id}/remove).
    QueueRemove {
        id: String,
    },
    /// v0.3 (#227): jump to the task a dequeued message started or joined.
    QueueJumpToTask {
        task_id: String,
    },
    /// v0.3 (#227): set composer append target to an open task.
    AppendToTask {
        task_id: String,
        bot_name: String,
    },
    /// v0.3 (#227): clear the composer append target.
    AppendClear,
    /// Bro DM header: click the name to rename the bro.
    RenameStart,
    RenameEdit {
        text: String,
    },
    /// Enter in the rename box.
    RenameSave,
    /// Esc or 取消.
    RenameCancel,
    /// 记忆 page: open or close the 记一条 form.
    MemoryAddOpen,
    MemoryScopeFilterSet {
        filter: crate::cards::memories::MemoryScopeFilter,
    },
    /// 关于我 page: 添加 in 「我的资料」 or 「所有 bro 都记得」 (`shared`).
    AboutAddOpen {
        shared: bool,
    },
    MemoryAddClose,
    MemoryAddText {
        text: String,
    },
    MemoryAddScope {
        scope: String,
    },
    MemoryAddKind {
        kind: robroz_contract::MemoryKind,
    },
    MemoryAddSave,
    /// 改: edit this memory's text in place.
    MemoryEdit {
        id: String,
    },
    MemoryEditText {
        text: String,
    },
    MemoryEditSave,
    MemoryEditCancel,
    /// The multi-line draft box on the about page (add or edit).
    AboutEditor(text_editor::Action),
    /// 忘掉 once asks; the second 忘掉 deletes.
    MemoryForgetAsk {
        id: String,
    },
    MemoryForgetConfirm,
    MemoryForgetCancel,
    /// 记忆 page, pending entry: 记下 (`keep`) or 不用, through its confirm card.
    MemoryDecide {
        id: String,
        keep: bool,
    },
    /// Skill confirm card: open or close the full instruction.
    ToggleInstruction {
        card: String,
    },
    /// 「还有 N 条待确认」: show every pending confirm card of this task.
    UnfoldConfirms {
        task: String,
    },
    /// 技能 page: open or close the 加一项 form.
    SkillAddOpen,
    SkillAddClose,
    SkillAddSlug {
        text: String,
    },
    SkillAddTitle {
        text: String,
    },
    SkillAddInstruction {
        text: String,
    },
    SkillAddScope {
        scope: String,
    },
    SkillAddSave,
    /// 改: edit this skill's title and instruction in place.
    SkillEdit {
        slug: String,
    },
    SkillEditTitle {
        text: String,
    },
    SkillEditInstruction {
        text: String,
    },
    SkillEditSave,
    SkillEditCancel,
    /// 删除 once asks; the second 删除 forgets the skill.
    SkillDeleteAsk {
        slug: String,
    },
    SkillDeleteConfirm,
    SkillDeleteCancel,
    /// 技能 page, pending entry: 保存 (`keep`) or 不用, through its confirm card.
    SkillDecide {
        slug: String,
        keep: bool,
    },
    /// Open or close a long instruction on the 技能 page.
    SkillToggleInstruction {
        slug: String,
    },
    /// Enable or disable a kept skill in this group.
    SkillToggleGroup {
        slug: String,
        group: String,
    },
    /// Open the inline attach-script form on a kept skill.
    SkillScriptAddOpen {
        slug: String,
    },
    SkillScriptAddClose,
    SkillScriptAddName {
        text: String,
    },
    SkillScriptAddRuntime {
        runtime: robroz_contract::SkillScriptRuntime,
    },
    SkillScriptAddContent {
        text: String,
    },
    SkillScriptAddSave,
    /// Copy a skill script's full SHA-256 to the clipboard.
    SkillScriptCopySha {
        slug: String,
        name: String,
        sha256: String,
    },
    /// Two-step delete confirmation for an attached skill script.
    SkillScriptDeleteAsk {
        slug: String,
        name: String,
    },
    SkillScriptDeleteCancel,
    SkillScriptDeleteConfirm,
    /// MCP page: open the 加一台 form.
    McpAddOpen,
    McpFormClose,
    McpFormName {
        text: String,
    },
    McpFormTransport {
        http: bool,
    },
    McpFormCommand {
        text: String,
    },
    McpFormArgs {
        text: String,
    },
    McpFormUrl {
        text: String,
    },
    McpSecretName {
        index: usize,
        text: String,
    },
    McpSecretPlacement {
        index: usize,
        header: bool,
    },
    McpSecretKey {
        index: usize,
        text: String,
    },
    McpSecretClear {
        index: usize,
    },
    McpSecretCancel {
        index: usize,
    },
    McpSecretAdd,
    McpSecretRemove {
        index: usize,
    },
    McpSave,
    McpEdit {
        id: String,
    },
    /// Open or close a server's tool list.
    McpOpen {
        id: String,
    },
    McpDeleteAsk {
        id: String,
    },
    McpDeleteConfirm,
    McpDeleteCancel,
    /// Turn the server off (Disconnect in an enabled row's expanded part).
    McpToggleEnabled {
        id: String,
    },
    /// Connect on a row: switch it on, then test (a stdio command that is
    /// not approved opens the approval panel).
    McpConnect {
        id: String,
    },
    /// A category capsule or the "N connected" capsule.
    McpFilter {
        filter: mcp::Filter,
    },
    McpToggleGroup {
        id: String,
        group: String,
    },
    /// Confirm the stdio command after 409 `command_not_approved`.
    McpApproveCommand {
        id: String,
    },
    McpCancelCommand {
        id: String,
    },
    /// 联网搜索 page.
    SearchPick {
        provider: search::Provider,
    },
    SearchUrl {
        text: String,
    },
    SearchKey {
        text: String,
    },
    SearchClearKey,
    SearchCancelKey,
    SearchSave,

    /// 放行规则 page.
    ReviewDraft {
        text: String,
    },
    ReviewAdd,
    ReviewDelete {
        id: String,
    },
    /// 模型 page.
    ModelPick {
        preset: model::Preset,
    },
    ModelUrl {
        text: String,
    },
    ModelName {
        text: String,
    },
    ModelKey {
        text: String,
    },
    ModelClearKey,
    ModelCancelKey,
    ModelSave,
    /// Wave 4 (contract-v0.4.7) P3-1 & P3-2 actions.
    RoutinesSwitchTab(crate::cards::v047::RoutinesTab),
    RoutineRunNow(String),
    RoutineToggleHistory(String),
    RoutineLoadMoreRuns(String),
    RoutineStartEdit(String),
    RoutineCancelEdit(String),
    RoutineEditCron {
        id: String,
        value: String,
    },
    RoutineEditPrompt {
        id: String,
        value: String,
    },
    RoutineEditAssignee {
        id: String,
        bot_id: String,
    },
    RoutineSaveEdit(String),
    RoutineProposalStartEdit(String),
    RoutineProposalCancelEdit(String),
    RoutineProposalEditCron {
        id: String,
        value: String,
    },
    RoutineProposalEditPrompt {
        id: String,
        value: String,
    },
    RoutineProposalAccept(String),
    RoutineProposalDismiss(String),
    RoutineProposalSaveEdit(String),
    RoutineProposalJump(String),
    TriggerOpenCreate,
    TriggerCancelCreate,
    TriggerDraftName(String),
    TriggerDraftPrompt(String),
    TriggerDraftBot(String),
    TriggerDraftQuietStart(String),
    TriggerDraftQuietEnd(String),
    TriggerDraftQuietTz(String),
    TriggerSubmitCreate,
    TriggerToggle {
        id: String,
        enabled: bool,
    },
    TriggerDelete(String),
    TriggerSecretCopy,
    TriggerSecretDismiss,
    // Wave 5 (contract-v0.4.8) P4-1: channel / group settings
    GroupSettingsInstructionsChanged(String),
    GroupSettingsWorkdirChanged(String),
    GroupSettingsReplyPolicySelected(robroz_contract::ReplyPolicy),
    GroupSettingsSave,
    // Wave 5 (contract-v0.4.8) P4-2: draft cards
    DraftStartEdit(String),
    DraftCancelEdit(String),
    DraftEditRecipients {
        id: String,
        value: String,
    },
    DraftEditSubject {
        id: String,
        value: String,
    },
    DraftEditBody {
        id: String,
        value: String,
    },
    DraftSaveEdit(String),
    DraftConfirmSend(String),
    DraftDiscard(String),
    DraftRefresh(String),
    // Wave 5 (contract-v0.4.8) P4-3: per-bot runtime isolation
    BroRuntimeSelect {
        bot_id: String,
        isolation: robroz_contract::RuntimeIsolation,
    },
    // contract-v0.4.13: owner-only cross-owner delegation toggle
    BroDelegationToggle {
        bot_id: String,
        accept: bool,
    },
    // Wave 6 (contract-v0.4.9): admin users & per-user tokens
    AdminSelectUser(String),
    AdminOpenCreateUser,
    AdminCloseCreateUser,
    AdminCreateUserName(String),
    AdminCreateUserRole(robroz_contract::UserRole),
    AdminSubmitCreateUser,
    AdminOpenCreateToken,
    AdminCloseCreateToken,
    AdminCreateTokenLabel(String),
    AdminCreateTokenExpiry(crate::cards::v049::ExpiryPreset),
    AdminCreateTokenCustomExpiry(String),
    AdminSubmitCreateToken,
    AdminAskRevokeToken(String),
    AdminCancelRevokeToken,
    AdminConfirmRevokeToken,
    AdminCopyPlaintextToken,
    AdminDismissPlaintextToken,
    // contract-v0.4.10: 「我的令牌」 self-service
    MyOpenCreateToken,
    MyCloseCreateToken,
    MyCreateTokenLabel(String),
    MyCreateTokenExpiry(crate::cards::v049::ExpiryPreset),
    MyCreateTokenCustomExpiry(String),
    MySubmitCreateToken,
    MyAskRevokeToken(String),
    MyCancelRevokeToken,
    MyConfirmRevokeToken,
    MyCopyPlaintextToken,
    MyDismissPlaintextToken,
    // Wave 6 (contract-v0.4.11 & v0.4.12): bro contacts management
    BroDescEditStart,
    BroDescDraft(String),
    BroDescCancel,
    BroDescSave,
    BroTogglePin(String),
    BroToggleHide(String),
    SidebarToggleHidden,
    BroPause(String),
    BroResume(String),
    BroPauseAll,
    BroResumeAll,
    BroCopyAsk,
    BroCopyCancel,
    BroCopyConfirm,
    BroDeleteAsk,
    BroDeleteCancel,
    BroDeleteConfirm,
    PausedPromptResume {
        group_id: String,
        bot_id: String,
    },
    PausedPromptDismiss(String),
    /// v0.4.14: toggle one option on a multi-select option board.
    OptionBoardToggle {
        card: String,
        option: String,
    },
    /// v0.4.14: answer an option board with these option ids.
    OptionBoardAnswer {
        card: String,
        options: Vec<String>,
    },
}

/// Monospace advance as a fraction of font size (layout estimate only).
const MONO_ADVANCE: f32 = 0.6;

pub fn color(c: Rgb) -> Color {
    Color::from_rgb8(c[0], c[1], c[2])
}

pub(crate) fn faded(c: Rgb, alpha: f32) -> Color {
    let mut c = color(c);
    c.a = alpha;
    c
}

/// The UI font family. macOS and Windows name a Chinese-capable system
/// font that fontdb can actually index, so every glyph of a CJK string
/// comes from one font; left to the generic family (or a family fontdb
/// cannot open), the text engine falls back glyph by glyph and mixes
/// weights and even picks look-alike wrong characters (「发送」 → 「发遞」).
///
/// On macOS this is Hiragino Sans GB, from
/// `/System/Library/Fonts/Hiragino Sans GB.ttc` (W3 regular, W6 bold).
/// PingFang SC is not used: on recent macOS it lives in a hidden asset
/// path that fontdb does not index, so naming it fell back per glyph.
/// On Windows this is Microsoft YaHei UI. Elsewhere (Linux) it stays
/// the generic sans-serif.
pub const fn ui_family() -> font::Family {
    #[cfg(target_arch = "wasm32")]
    {
        // The browser build embeds a Noto Sans CJK SC subset (see
        // robroz-web). cosmic-text's fallback lists are empty on wasm, so a
        // CJK font is never picked as a fallback: select it explicitly.
        // The face also covers Latin.
        font::Family::Name("Noto Sans CJK SC")
    }
    #[cfg(all(not(target_arch = "wasm32"), target_os = "macos"))]
    {
        font::Family::Name("Hiragino Sans GB")
    }
    #[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
    {
        font::Family::Name("Microsoft YaHei UI")
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "macos", target_os = "windows")))]
    {
        font::Family::SansSerif
    }
}

/// Regular-weight UI font; also the application's default font.
pub const fn regular() -> Font {
    Font {
        family: ui_family(),
        ..Font::DEFAULT
    }
}

/// Bold UI font, same family as [`regular`]. On macOS, `Weight::Bold`
/// should resolve to the W6 face in `Hiragino Sans GB.ttc`.
/// On `wasm32`, iced's bundled Fira Sans only ships the regular face, so
/// we keep `regular()` to avoid blank glyphs.
pub fn bold() -> Font {
    #[cfg(target_arch = "wasm32")]
    {
        regular()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Font {
            weight: font::Weight::Bold,
            ..regular()
        }
    }
}

/// Weight 600, same family as [`regular`]. Primary buttons use this so
/// the face stays the UI font (Bold can pick a heavier, different face).
pub fn semibold() -> Font {
    #[cfg(target_arch = "wasm32")]
    {
        regular()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Font {
            weight: font::Weight::Semibold,
            ..regular()
        }
    }
}

/// Medium-weight (500) UI font on `wasm32`, where the web client embeds a
/// Noto Sans CJK SC Medium subset. Returns `desktop` unchanged on native
/// targets so desktop skins do not change.
pub fn medium_on_web(desktop: Font) -> Font {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = desktop;
        Font {
            weight: font::Weight::Medium,
            ..regular()
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        desktop
    }
}

/// Monospace font for paths and codes. Falls back to [`regular`] on `wasm32`
/// where no system monospace font is discoverable.
pub fn monospace_font() -> Font {
    #[cfg(target_arch = "wasm32")]
    {
        regular()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Font::MONOSPACE
    }
}

#[cfg(test)]
mod font_tests {
    use super::{bold, regular, ui_family};
    use iced::font::{self, Family};

    #[test]
    fn ui_family_is_a_fontdb_discoverable_system_font() {
        #[cfg(target_os = "macos")]
        assert_eq!(ui_family(), Family::Name("Hiragino Sans GB"));
        #[cfg(target_os = "windows")]
        assert_eq!(ui_family(), Family::Name("Microsoft YaHei UI"));
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        assert_eq!(ui_family(), Family::SansSerif);
    }

    #[test]
    fn bold_uses_the_same_family_as_regular() {
        assert_eq!(regular().family, ui_family());
        assert_eq!(bold().family, ui_family());
        assert_eq!(bold().weight, font::Weight::Bold);
    }

    #[test]
    fn medium_on_web_preserves_desktop_font_on_native() {
        assert_eq!(super::medium_on_web(bold()), bold());
        assert_eq!(super::medium_on_web(super::semibold()), super::semibold());
    }
}

fn shadow(t: &Skin) -> IcedShadow {
    match t.shadows.card {
        Some(s) => IcedShadow {
            color: faded(s.color, s.alpha),
            offset: Vector::new(s.offset.0, s.offset.1),
            blur_radius: s.blur,
        },
        None => IcedShadow::default(),
    }
}

fn gap<'a, M: 'a>(h: f32) -> Element<'a, M> {
    Space::new().height(Length::Fixed(h)).into()
}

// ---------- Surfaces used by the app shell too ----------

/// Page background (message stream, routines page).
pub fn page_style(t: Skin) -> impl Fn(&IcedTheme) -> container::Style {
    move |_| container::Style {
        background: Some(color(t.palette.window).into()),
        text_color: Some(color(t.palette.text)),
        ..container::Style::default()
    }
}

/// Sidebar: surface with a right divider look.
pub fn sidebar_style(t: Skin) -> impl Fn(&IcedTheme) -> container::Style {
    move |_| container::Style {
        background: Some(color(t.palette.sidebar).into()),
        text_color: Some(color(t.palette.text)),
        border: Border::default()
            .width(t.stroke.divider)
            .color(color(t.palette.divider)),
        ..container::Style::default()
    }
}

/// Sidebar entry.
pub fn nav_button_style(
    t: Skin,
    selected: bool,
) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |_, status| {
        let bg = if selected {
            Some(Background::Color(color(t.palette.control_checked)))
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            Some(Background::Color(color(t.palette.control_hover)))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: color(t.palette.text),
            border: Border::default().rounded(t.radii.row),
            ..button::Style::default()
        }
    }
}

/// Fill and text of a selected Language / Appearance segment. Dark uses
/// the solid-skin line colour ([`robroz_tokens::DARK`] `border`, the same
/// value as `divider` in the tokens) and `text`. Light keeps the skin's
/// `control_checked` and `text`.
fn segment_selected(t: &Skin) -> (Rgb, Rgb) {
    match t.mode {
        Mode::Dark => (robroz_tokens::DARK.border, robroz_tokens::DARK.text),
        Mode::Light => (t.palette.control_checked, t.palette.text),
    }
}

/// Segmented control (Language / Appearance rows). Same shape as
/// [`nav_button_style`]; the dark selected state uses
/// [`segment_selected`]. Sidebar nav keeps [`nav_button_style`].
pub fn segment_button_style(
    t: Skin,
    selected: bool,
) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, text) = if selected {
            let (fill, text) = segment_selected(&t);
            (Some(Background::Color(color(fill))), color(text))
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            (
                Some(Background::Color(color(t.palette.control_hover))),
                color(t.palette.text),
            )
        } else {
            (None, color(t.palette.text))
        };
        button::Style {
            background: bg,
            text_color: text,
            border: Border::default().rounded(t.radii.row),
            ..button::Style::default()
        }
    }
}

#[cfg(test)]
mod segment_tests {
    use super::segment_selected;
    use crate::theme::Skin;

    #[test]
    fn dark_selected_segment_uses_the_dark_line_and_text_tokens() {
        let t = Skin::dark();
        let (fill, text) = segment_selected(&t);
        assert_eq!(fill, robroz_tokens::DARK.border);
        assert_eq!(text, robroz_tokens::DARK.text);
        // Brighter than both the card and the old near-black checked fill,
        // so the chip no longer reads as a hole.
        assert!(luma(fill) > luma(t.palette.surface));
        assert!(luma(fill) > luma(t.palette.control_checked));
    }

    #[test]
    fn light_selected_segment_keeps_the_existing_tokens() {
        let t = Skin::light();
        let (fill, text) = segment_selected(&t);
        assert_eq!(fill, t.palette.control_checked);
        assert_eq!(text, t.palette.text);
    }

    fn luma(c: [u8; 3]) -> u32 {
        // Rec. 709, integer; only used to compare relative brightness.
        u32::from(c[0]) * 299 + u32::from(c[1]) * 587 + u32::from(c[2]) * 114
    }
}

/// New-card frame: `surface`, 1px `border`, radius from the skin.
pub fn card_style(t: Skin) -> impl Fn(&IcedTheme) -> container::Style {
    move |_| container::Style {
        background: Some(color(t.palette.surface).into()),
        text_color: Some(color(t.palette.text)),
        border: Border::default()
            .width(t.stroke.card)
            .color(color(t.palette.border))
            .rounded(t.radii.card),
        shadow: shadow(&t),
        ..container::Style::default()
    }
}

/// Frozen status card: fill and text from `robroz_card::palette()`
/// unchanged; the skin adds only the dark-mode outline.
pub fn status_card_style(
    t: Skin,
    fill: Rgb,
    text_rgb: Rgb,
) -> impl Fn(&IcedTheme) -> container::Style {
    move |_| {
        let border = match t.palette.status_outline {
            Some(c) => Border::default()
                .width(t.stroke.status_outline)
                .color(color(c)),
            None => Border::default(),
        };
        container::Style {
            text_color: Some(color(text_rgb)),
            background: Some(color(fill).into()),
            border: border.rounded(t.radii.status_card),
            ..container::Style::default()
        }
    }
}

/// Chat bubble: own = accentStrong fill with white text; a bro's = surface
/// with a 1px border and a uniform 18px radius. Own bubbles keep a tighter
/// corner nearest the sender on the first of a run.
pub fn bubble_style(t: Skin, own: bool, first: bool) -> impl Fn(&IcedTheme) -> container::Style {
    move |_| {
        let c = &t.chat;
        // Bro bubbles are a uniform 18px radius on surface. Own bubbles keep
        // the tighter corner nearest the sender on the first of a run.
        let mut radius = iced::border::radius(if own { c.own_radius } else { c.radius });
        if own && first {
            radius = radius.top_right(c.corner);
        }
        let (bg, fg, border) = if own {
            (c.own_bg, c.own_text, Border::default())
        } else {
            (
                c.bro_bg,
                t.palette.text,
                Border::default()
                    .width(t.stroke.card)
                    .color(color(c.bro_border)),
            )
        };
        container::Style {
            background: Some(color(bg).into()),
            text_color: Some(color(fg)),
            border: border.rounded(radius),
            ..container::Style::default()
        }
    }
}

/// Padding inside a bubble (10 / 14).
pub fn bubble_padding(t: &Skin) -> Padding {
    Padding::from([t.chat.pad_v, t.chat.pad_h])
}

/// Attachment chip inside an own bubble: pill with a thin outline.
pub fn chip_style(t: Skin) -> impl Fn(&IcedTheme) -> container::Style {
    move |_| container::Style {
        border: Border::default()
            .width(1.0)
            .color(color(t.chat.own_chip))
            .rounded(999.0),
        ..container::Style::default()
    }
}

/// A bro's avatar in the chat feed (shape and eyes, `chat.avatar` px).
pub fn chat_avatar<'a, M: 'a>(t: &Skin, a: crate::avatar::BroAvatar) -> Element<'a, M> {
    crate::avatar_view::bro_avatar(t, a, t.chat.avatar)
}

pub fn status_card_padding(t: &Skin) -> Padding {
    Padding::from([t.metrics.status_pad_v, t.metrics.status_pad_h])
}

pub fn card_padding(t: &Skin) -> Padding {
    Padding::from([t.controls.card_pad_v, t.controls.card_pad_h])
}

// ---------- Pieces ----------

pub fn status_dot<'a, M: 'a>(t: &Skin, d: Dot) -> Element<'a, M> {
    dot(t, d)
}

/// A status dot in an arbitrary colour (the running card uses the chat accent).
pub fn rgb_dot<'a, M: 'a>(t: &Skin, rgb: Rgb) -> Element<'a, M> {
    let c = color(rgb);
    let size = t.metrics.dot;
    container(Space::new().width(size).height(size))
        .style(move |_| container::Style {
            background: Some(c.into()),
            border: Border::default().rounded(size / 2.0),
            ..container::Style::default()
        })
        .into()
}

/// Take over in DM: outlined like Deny / Edit, 1px line border, ink text.
pub fn takeover_button_style(t: Skin) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hovered.then_some(color(t.palette.control_hover).into()),
            text_color: color(t.palette.text),
            border: Border::default()
                .width(t.stroke.card)
                .color(color(t.chat.bro_border))
                .rounded(t.radii.button),
            ..button::Style::default()
        }
    }
}

fn dot<'a, M: 'a>(t: &Skin, d: Dot) -> Element<'a, M> {
    let c = color(t.dot(d));
    let size = t.metrics.dot;
    container(Space::new().width(size).height(size))
        .style(move |_| container::Style {
            background: Some(c.into()),
            border: Border::default().rounded(size / 2.0),
            ..container::Style::default()
        })
        .into()
}

fn header<'a>(
    t: &Skin,
    card: &str,
    bot: &'a str,
    ui: &CardUi,
    label: impl Into<String>,
    d: Dot,
    hide_bot: bool,
) -> Element<'a, Action> {
    let status = row![
        dot(t, d),
        text(label.into())
            .size(t.type_.status)
            .color(color(t.palette.text2)),
    ]
    .spacing(t.metrics.dot_gap)
    .align_y(Alignment::Center);
    // In the chat feed the avatar already shows the bro; the first line
    // is only the status (and "Sent to owner's DM" under it on a group
    // approval card).
    if hide_bot {
        return status.into();
    }
    let name = |s: String| {
        text(s)
            .size(t.type_.bot)
            .font(medium_on_web(bold()))
            .color(color(t.palette.text))
    };
    // The settings page's own cards carry the host's 「设置」 as bot name.
    let bot = host_text(bot);
    let bot = bot.as_ref();
    // Narrow screens: names over 8 characters are cut; tapping toggles the
    // full name. Wide screens always show it whole.
    let bot_name: Element<'a, Action> = match status::short_bot_name(bot).filter(|_| t.narrow) {
        Some(short) => {
            let shown = if ui.name_expanded {
                bot.to_string()
            } else {
                short
            };
            let h = t.metrics.head_height;
            hit_area(
                t,
                name(shown).into(),
                None,
                h,
                Some(Action::ToggleBotName {
                    card: card.to_string(),
                }),
            )
        }
        None => name(bot.to_string()).into(),
    };
    row![bot_name, space::horizontal(), status,]
        .height(Length::Fixed(t.metrics.head_height.max(
            if t.narrow && !t.chrome.is_some_and(|c| c.compact_card_head) {
                t.controls.touch_target
            } else {
                0.0
            },
        )))
        .align_y(Alignment::Center)
        .into()
}

fn body<'a, M: 'a>(t: &Skin, s: &'a str) -> Element<'a, M> {
    text(s)
        .size(t.type_.body)
        .line_height(LineHeight::Absolute(Pixels(t.type_.body_line)))
        .color(color(t.palette.text))
        .into()
}

/// Host `call` summary shown verbatim: `{server}.{tool}` in monospace,
/// argument tail clipped to one line with "…". Other actions stay as
/// ordinary body text.
fn approval_summary<'a>(t: &Skin, card: &'a ApprovalCard, inner: f32) -> Element<'a, Action> {
    if let Some(sp) = split_skill_script_summary(&card.summary, card.path.as_deref()) {
        let mut meta = row![
            text(sp.skill_slug)
                .size(t.type_.foot)
                .color(color(t.palette.accent)),
            text(sp.script_name)
                .font(monospace_font())
                .size(t.type_.mono)
                .color(color(t.palette.text)),
        ]
        .spacing(t.metrics.dot_gap + 2.0)
        .align_y(Alignment::Center);
        if let Some(rt) = sp.runtime {
            meta = meta.push(
                container(
                    text(rt)
                        .font(monospace_font())
                        .size(t.type_.foot)
                        .color(color(t.palette.text2)),
                )
                .padding([1.0, 6.0])
                .style({
                    let bg = color(t.palette.sunken);
                    let bd = color(t.palette.border);
                    move |_: &iced::Theme| container::Style {
                        background: Some(bg.into()),
                        border: iced::Border {
                            color: bd,
                            width: 1.0,
                            radius: 999.0.into(),
                        },
                        ..Default::default()
                    }
                }),
            );
        }
        let mut col = column![
            meta.wrap(),
            text(host_text(sp.headline).into_owned())
                .size(t.type_.body)
                .line_height(LineHeight::Absolute(Pixels(t.type_.body_line)))
                .color(color(t.palette.text)),
        ]
        .spacing(4.0);
        if sp.has_collapsed_code {
            col = col.push(
                text(Key::ApprovalScriptCodeCollapsed)
                    .size(t.type_.foot)
                    .color(color(t.palette.text3)),
            );
        }
        return col.into();
    }
    let Some(parts) = split_call_summary(
        &card.summary,
        card.mcp_server.as_deref(),
        card.mcp_tool.as_deref(),
    ) else {
        return text(host_text(&card.summary).into_owned())
            .size(t.type_.body)
            .line_height(LineHeight::Absolute(Pixels(t.type_.body_line)))
            .color(color(t.palette.text))
            .into();
    };
    // The host writes `MCP_CALL_SUMMARY_PREFIX` server.tool
    // `MCP_CALL_ARGS_SEPARATOR` args; only the words around the tool name
    // are translated.
    let prefix: &str = if parts.prefix == robroz_contract::host_text::MCP_CALL_SUMMARY_PREFIX {
        Key::ViewCallPrefix.as_str()
    } else {
        parts.prefix
    };
    let mut line = row![
        text(prefix)
            .size(t.type_.body)
            .line_height(LineHeight::Absolute(Pixels(t.type_.body_line)))
            .color(color(t.palette.text)),
        text(parts.tool)
            .font(monospace_font())
            .size(t.type_.mono)
            .color(color(t.palette.text)),
    ]
    .spacing(0)
    .align_y(Alignment::Center);
    if let Some(args) = parts.args {
        let cols = call_args_cols(t, inner, prefix, parts.tool);
        let args = match args.strip_prefix(robroz_contract::host_text::MCP_CALL_ARGS_SEPARATOR) {
            Some(rest) => format!("{}{rest}", Key::ViewCallArgsSep),
            None => args.to_string(),
        };
        let clipped = status::clamp_lines(&args, cols, 1);
        line = line.push(
            text(clipped)
                .size(t.type_.body)
                .line_height(LineHeight::Absolute(Pixels(t.type_.body_line)))
                .wrapping(Wrapping::None)
                .color(color(t.palette.text)),
        );
    }
    line.into()
}

fn call_args_cols(t: &Skin, inner: f32, prefix: &str, tool: &str) -> usize {
    let unit = |s: &str| -> f32 {
        s.chars()
            .map(|c| if c.is_ascii() { 1.0 } else { 2.0 })
            .sum()
    };
    // No action tag on call cards, so the summary can use the full width.
    let prefix_w = unit(prefix) * t.type_.body * t.type_.unit_width;
    let tool_w = tool.chars().count() as f32 * t.type_.mono * MONO_ADVANCE;
    let room = inner - prefix_w - tool_w;
    (room / (t.type_.body * t.type_.unit_width)).max(4.0) as usize
}

pub(crate) fn footnote<'a, M: 'a>(t: &Skin, s: String) -> Element<'a, M> {
    text(s)
        .size(t.type_.foot)
        .line_height(LineHeight::Absolute(Pixels(t.type_.foot_line)))
        .color(color(t.palette.text3))
        .into()
}

fn approval_footnote_view<'a, M: 'a>(t: &Skin, foot: status::ApprovalFootnote) -> Element<'a, M> {
    let mut r = row![footnote(t, foot.text)].align_y(Alignment::Center);
    if let Some(time) = foot.time {
        r = r.push(footnote(t, time));
    }
    r.spacing(t.controls.button_gap).into()
}

/// Keep Chinese punctuation in the same CJK font as the surrounding text.
/// Linux's generic fallback can pick a different font for full-width brackets.
fn chinese_punctuation_font() -> Font {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    if crate::i18n::locale() == crate::i18n::Locale::Zh {
        return Font::with_name("Noto Sans CJK SC");
    }
    regular()
}

pub(crate) fn tag<'a, M: 'a>(t: &Skin, label: &'static str, fg: Rgb) -> Element<'a, M> {
    let border = t.palette.border2;
    let (bw, r) = (t.stroke.tag, t.radii.tag);
    let mut label_text = text(label).size(t.type_.tag).color(color(fg));
    if crate::i18n::locale() == crate::i18n::Locale::Zh && label.contains('（') {
        label_text = label_text.font(chinese_punctuation_font());
    }
    container(label_text)
        .padding(Padding::from([0.0, t.metrics.tag_pad_h]))
        .height(Length::Fixed(t.metrics.tag_height))
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            border: Border::default().width(bw).color(color(border)).rounded(r),
            ..container::Style::default()
        })
        .into()
}

/// Relative path or address chip. Plain text: not a link, not a button.
/// Path shown in a card: monospace, never a link. On narrow screens it is
/// shortened from the middle to fit `width` (the card's content width).
fn path_chip<'a, M: 'a>(t: &Skin, s: &'a str, width: f32) -> Element<'a, M> {
    let s: String = if t.narrow {
        let room = width - 2.0 * t.metrics.path_pad_h;
        let max = (room / (t.type_.mono * MONO_ADVANCE)).floor().max(8.0) as usize;
        status::middle_ellipsis(s, max)
    } else {
        s.to_string()
    };
    let bg = t.palette.sunken;
    let r = t.radii.path_chip;
    container(
        text(s)
            .font(monospace_font())
            .size(t.type_.mono)
            .wrapping(Wrapping::None)
            .color(color(t.palette.text2)),
    )
    .padding(Padding::from([0.0, t.metrics.path_pad_h]))
    .height(Length::Fixed(t.metrics.path_height))
    .align_y(Alignment::Center)
    .style(move |_| container::Style {
        background: Some(color(bg).into()),
        border: Border::default().rounded(r),
        ..container::Style::default()
    })
    .into()
}

/// A path for display in the given width: shortened from the middle on
/// narrow screens, unchanged otherwise. For paths outside the new cards
/// (the delivery card in the shell).
pub fn display_path(t: &Skin, path: &str, width: f32) -> String {
    if t.narrow {
        let max = (width / (t.type_.mono * MONO_ADVANCE)).floor().max(8.0) as usize;
        status::middle_ellipsis(path, max)
    } else {
        path.to_string()
    }
}

fn mono<'a, M: 'a>(t: &Skin, s: &'a str) -> Element<'a, M> {
    text(s)
        .font(monospace_font())
        .size(t.type_.mono)
        .color(color(t.palette.text2))
        .into()
}

/// Command or arg: monospace, wraps instead of truncating.
fn mono_wrap<'a, M: 'a>(t: &Skin, s: &'a str) -> Element<'a, M> {
    text(s)
        .font(monospace_font())
        .size(t.type_.mono)
        .wrapping(Wrapping::WordOrGlyph)
        .color(color(t.palette.text))
        .into()
}

fn field_label<'a, M: 'a>(t: &Skin, label: &'static str) -> Element<'a, M> {
    text(label)
        .size(t.type_.foot)
        .color(color(t.palette.text3))
        .into()
}

fn labelled<'a>(
    t: &Skin,
    label: &'static str,
    field: impl Into<Element<'a, Action>>,
) -> Element<'a, Action> {
    column![field_label(t, label), field.into()]
        .spacing(t.chrome.map_or(2.0, |c| c.field_label_gap))
        .into()
}

#[derive(Clone, Copy)]
enum Leading {
    None,
    Check,
    Box(bool),
}

/// Wrap a visual in a transparent button whose hit area is at least
/// `touch_target` on both axes, centred on the visual.
fn hit_area<'a>(
    t: &Skin,
    visual: Element<'a, Action>,
    visual_w: Option<f32>,
    visual_h: f32,
    on_press: Option<Action>,
) -> Element<'a, Action> {
    let pad_v = ((t.controls.touch_target - visual_h) / 2.0).max(0.0);
    let pad_h = visual_w.map_or(0.0, |w| ((t.controls.touch_target - w) / 2.0).max(0.0));
    button(visual)
        .padding(Padding::from([pad_v, pad_h]))
        .on_press_maybe(on_press)
        .style(|_, _| button::Style {
            background: None,
            ..button::Style::default()
        })
        .into()
}

/// The one button shape (SPEC §3): 32px visual inside a hit area of at
/// least `touch_target`.
/// `enabled` false fades to the disabled alpha unless the look is
/// `Selected` (an answered pick stays readable).
fn btn<'a>(
    t: &Skin,
    label: String,
    look: Look,
    leading: Leading,
    on_press: Option<Action>,
) -> Element<'a, Action> {
    btn_padded(t, label, look, leading, on_press, t.controls.button_px)
}

/// Padding of a 「去私聊接管」 / Take over in DM button: 6 vertical, 12
/// horizontal, on every platform.
pub const TAKE_OVER_PAD: [f32; 2] = [6.0, 12.0];

/// Gap between the status dot and the status word (or "Step n of m")
/// on a status card.
pub const STATUS_DOT_TEXT_GAP: f32 = 8.0;

fn btn_padded<'a>(
    t: &Skin,
    label: String,
    look: Look,
    leading: Leading,
    on_press: Option<Action>,
    pad_h: f32,
) -> Element<'a, Action> {
    btn_sized(
        t,
        label,
        look,
        leading,
        on_press,
        pad_h,
        ButtonLayout::default(),
    )
}

#[derive(Clone, Copy, Default)]
struct ButtonLayout {
    full: bool,
    unavailable: bool,
}

fn btn_sized<'a>(
    t: &Skin,
    label: String,
    look: Look,
    leading: Leading,
    on_press: Option<Action>,
    pad_h: f32,
    layout: ButtonLayout,
) -> Element<'a, Action> {
    let t = *t;
    let full = layout.full;
    let unavailable = layout.unavailable;
    let on_press = if unavailable { None } else { on_press };
    let enabled = on_press.is_some();
    let strong = matches!(
        look,
        Look::Primary | Look::Ink | Look::Selected | Look::Danger
    );
    let faded_out = unavailable
        || look == Look::Disabled
        || (!enabled && matches!(look, Look::Primary | Look::Ink | Look::Danger));
    let alpha = if faded_out {
        t.palette.disabled_alpha
    } else {
        1.0
    };
    let fg = match look {
        Look::Primary | Look::Danger => t.palette.on_accent,
        Look::Ink if t.chrome.is_some_and(|c| c.ink_primary) => t.palette.on_accent,
        Look::Ink => t.chat.primary_text,
        _ => t.palette.text,
    };
    let fg_color = faded(fg, alpha);
    let accessible_label = if unavailable {
        label.clone()
    } else {
        String::new()
    };
    let visual_state = move |state: u8| -> Element<'a, Action> {
        let hovered = state != 0;
        let mut content = row![]
            .spacing(t.metrics.check_gap)
            .align_y(Alignment::Center);
        match leading {
            Leading::None => {}
            Leading::Check => {
                content = content.push(crate::widgets::check_mark(
                    fg_color,
                    t.metrics.check_stroke,
                    t.metrics.check_w,
                    t.metrics.check_h,
                ));
            }
            Leading::Box(checked) => {
                content = content
                    .spacing(t.metrics.checkbox_gap)
                    .push(crate::widgets::checkbox(
                        CheckBox {
                            checked,
                            fill: faded(t.palette.text, alpha),
                            mark: color(t.palette.surface),
                            border: faded(t.palette.border2, alpha),
                            border_width: t.stroke.checkbox,
                            radius: t.radii.checkbox,
                            mark_stroke: t.metrics.check_stroke,
                        },
                        t.controls.checkbox,
                    ));
            }
        }
        content = content.push(
            text(label.clone())
                .size(t.type_.button)
                .font(if strong { semibold() } else { regular() })
                .color(fg_color),
        );
        let c = t.palette;
        let (bg, border) = match look {
            Look::Primary => {
                let fill = if let Some(p) = t.primary_colors() {
                    match state {
                        0 => p.fill,
                        1 => p.hover,
                        _ => p.pressed,
                    }
                } else if hovered {
                    c.accent_hover
                } else {
                    c.accent
                };
                (Some(faded(fill, alpha)), Border::default())
            }
            // Chat cards: ink on light, inverted on dark.
            Look::Ink if t.chrome.is_some_and(|c| c.ink_primary) => {
                let fill = match t.primary_colors() {
                    Some(p) => match state {
                        0 => p.fill,
                        1 => p.hover,
                        _ => p.pressed,
                    },
                    None => t.palette.accent,
                };
                (Some(faded(fill, alpha)), Border::default())
            }
            Look::Ink => (Some(faded(t.chat.primary_bg, alpha)), Border::default()),
            // Proposed red for 「删除规则」; UI姐 to confirm the exact colour.
            Look::Danger => {
                let fill = if hovered {
                    crate::theme::DANGER_HOVER
                } else {
                    crate::theme::DANGER
                };
                (Some(faded(fill, alpha)), Border::default())
            }
            Look::Selected => (
                Some(color(c.control_checked)),
                Border::default()
                    .width(t.stroke.selected)
                    .color(color(c.sel_border)),
            ),
            Look::Secondary | Look::Disabled => (
                hovered.then(|| color(c.control_hover)),
                Border::default()
                    .width(t.stroke.control)
                    .color(faded(c.border2, alpha)),
            ),
        };
        let visual = container(content)
            .height(Length::Fixed(t.controls.button_h))
            .padding(Padding::from([0.0, pad_h]))
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: bg.map(Background::Color),
                border: border.rounded(t.radii.button),
                shadow: shadow(&t),
                ..container::Style::default()
            });
        if full {
            visual.width(Fill).align_x(Alignment::Center).into()
        } else {
            visual.into()
        }
    };
    let visual = |hovered: bool| visual_state(u8::from(hovered));
    let shown: Element<'a, Action> =
        if enabled && matches!(look, Look::Primary) && t.primary_colors().is_some() {
            crate::press_visual::press_visual(visual_state(0), visual_state(1), visual_state(2))
        } else if enabled {
            hover(visual(false), visual(true))
        } else {
            visual(false)
        };
    let shown = if full {
        let pad_v = ((t.controls.touch_target - t.controls.button_h) / 2.0).max(0.0);
        button(shown)
            .width(Fill)
            .padding(Padding::from([pad_v, 0.0]))
            .on_press_maybe(on_press)
            .style(|_, _| button::Style {
                background: None,
                ..button::Style::default()
            })
            .into()
    } else {
        hit_area(&t, shown, None, t.controls.button_h, on_press)
    };
    if unavailable {
        crate::disabled_button::unavailable(shown, &accessible_label)
    } else {
        shown
    }
}

fn fluent_primary_fill(t: &Skin, status: button::Status) -> Option<crate::theme::Rgb> {
    t.primary_colors().map(|p| match status {
        button::Status::Hovered => p.hover,
        button::Status::Pressed => p.pressed,
        _ => p.fill,
    })
}

fn draft_button<'a>(
    t: &Skin,
    label: String,
    look: Look,
    on_press: Option<Action>,
    full: bool,
    unavailable: bool,
) -> Element<'a, Action> {
    btn_sized(
        t,
        label,
        look,
        Leading::None,
        on_press,
        t.controls.button_px,
        ButtonLayout { full, unavailable },
    )
}

fn buttons_row<'a>(t: &Skin, items: Vec<Element<'a, Action>>) -> Element<'a, Action> {
    row(items)
        .spacing(t.controls.button_gap)
        .wrap()
        // Keep the visual row gap at `button_gap`; hit-area padding already
        // counts toward it.
        .vertical_spacing(
            (t.controls.button_gap - (t.controls.touch_target - t.controls.button_h).max(0.0))
                .max(0.0),
        )
        .into()
}

fn frame<'a>(t: &Skin, content: Element<'a, Action>) -> Element<'a, Action> {
    container(content)
        .padding(card_padding(t))
        .width(Fill)
        .style(card_style(*t))
        .into()
}

/// 11px note line in a chat card (under the approval header).
const CHAT_NOTE_SIZE: f32 = 11.0;

/// An open approval card: the chat accent as its outline.
fn approval_frame<'a>(
    t: &Skin,
    card: &ApprovalCard,
    content: Element<'a, Action>,
) -> Element<'a, Action> {
    if card.state != crate::cards::ApprovalState::Pending {
        return frame(t, content);
    }
    let t = *t;
    container(content)
        .padding(card_padding(&t))
        .width(Fill)
        .style(move |th| container::Style {
            border: Border::default()
                .width(t.stroke.card)
                .color(color(t.chat.accent))
                .rounded(t.radii.card),
            ..card_style(t)(th)
        })
        .into()
}

// ---------- Cards ----------

/// What the connected backend can do, so the view never draws a button
/// whose endpoint does not exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Caps {
    /// Draft 发送 / 修改. Drafts are phase 2: only the fake source has them.
    pub draft_actions: bool,
}

impl Caps {
    /// Real host (phase 1): no draft buttons.
    pub const HOST: Caps = Caps {
        draft_actions: false,
    };
    /// `--fake` / `--gallery`: every card fully clickable.
    pub const FAKE: Caps = Caps {
        draft_actions: true,
    };
}

/// One new card. `width` is the stream's content width (for clamping the
/// draft preview); `ui` is that card's local state.
pub fn card<'a>(
    t: &Skin,
    card: &'a Card,
    ui: &CardUi,
    caps: Caps,
    width: f32,
    in_group: bool,
    hide_bot: bool,
    me: Option<&str>,
) -> Element<'a, Action> {
    match card {
        Card::Choice(c) => choice(t, c, ui, hide_bot),
        Card::Approval(c) => approval(t, c, ui, width, in_group, hide_bot, me),
        Card::Draft(c) => draft(t, c, ui, caps, width, hide_bot),
        Card::Confirm(c) => confirm_card(t, c, ui, width, hide_bot),
    }
}

/// A bro's proposal: tag 「记忆」/「技能」, the full text with who can use
/// it, then 记下 (保存) / 不用 until answered; the answer goes to the footnote.
pub fn confirm_card<'a>(
    t: &Skin,
    card: &'a ConfirmCard,
    ui: &CardUi,
    width: f32,
    hide_bot: bool,
) -> Element<'a, Action> {
    let (label, d) = card.status();
    let mut col = column![
        header(t, &card.id, &card.bot, ui, label, d, hide_bot),
        gap(t.metrics.head_gap)
    ];
    let tag_el = tag(t, card.tag(), t.palette.text2);
    match &card.title {
        // Skill: title + slug, instruction cut to three lines until opened.
        Some(title) => {
            let mut head = row![
                tag_el,
                text(title.as_str())
                    .size(t.type_.body)
                    .font(medium_on_web(bold()))
                    .color(color(t.palette.text)),
            ]
            .spacing(t.controls.button_gap)
            .align_y(Alignment::Center);
            if let Some(slug) = &card.slug {
                head = head.push(mono(t, slug));
            }
            col = col.push(head);
            if let Some(instruction) = &card.instruction {
                let inner = width - 2.0 * (t.controls.card_pad_h + t.stroke.card);
                let cols = (inner / (t.type_.body * t.type_.unit_width)).max(8.0) as usize;
                let cut = status::clamp_lines(instruction, cols, confirm::INSTRUCTION_LINES);
                let long = cut.ends_with('…');
                let shown = if ui.more_open || !long {
                    instruction.clone()
                } else {
                    cut
                };
                col = col.push(gap(t.metrics.head_gap)).push(
                    text(shown)
                        .size(t.type_.body)
                        .line_height(LineHeight::Absolute(Pixels(t.type_.body_line)))
                        .color(color(t.palette.text))
                        .width(Fill),
                );
                if long {
                    col = col.push(btn(
                        t,
                        if ui.more_open {
                            confirm::SHOW_LESS
                        } else {
                            confirm::SHOW_ALL
                        }
                        .into(),
                        Look::Secondary,
                        Leading::None,
                        Some(Action::ToggleInstruction {
                            card: card.id.clone(),
                        }),
                    ));
                }
            }
        }
        // Memory: the whole proposed text, then who can use it.
        None => {
            col = col.push(
                row![
                    tag_el,
                    container(body(t, card.text.as_deref().unwrap_or_default())).width(Fill),
                ]
                .spacing(t.controls.button_gap)
                .align_y(Alignment::Center),
            );
        }
    }
    if let Some(scope) = &card.scope_line {
        col = col.push(gap(t.metrics.head_gap)).push(
            text(scope.as_str())
                .size(t.type_.foot)
                .color(color(t.palette.text2)),
        );
    }
    if let Some(enabled) = confirm::confirm_actions(card, ui) {
        let id = &card.id;
        col = col.push(gap(t.metrics.body_gap)).push(buttons_row(
            t,
            vec![
                btn(
                    t,
                    card.keep_label().into(),
                    Look::Primary,
                    Leading::None,
                    enabled.then(|| Action::Decide {
                        card: id.clone(),
                        approve: true,
                    }),
                ),
                btn(
                    t,
                    confirm::DROP.into(),
                    if enabled {
                        Look::Secondary
                    } else {
                        Look::Disabled
                    },
                    Leading::None,
                    enabled.then(|| Action::Decide {
                        card: id.clone(),
                        approve: false,
                    }),
                ),
            ],
        ));
    }
    let foot = ui
        .note
        .as_ref()
        .map(|n| n.text())
        .or_else(|| card.footnote_in(&Local));
    if let Some(foot) = foot {
        col = col.push(gap(t.metrics.foot_gap)).push(footnote(t, foot));
    }
    frame(t, col.into())
}

/// 「还有 N 条待确认」 in place of a task's folded confirm cards.
pub fn confirm_more<'a>(t: &Skin, task: &str, n: usize) -> Element<'a, Action> {
    btn(
        t,
        confirm::more_label(n),
        Look::Secondary,
        Leading::None,
        Some(Action::UnfoldConfirms {
            task: task.to_string(),
        }),
    )
}

pub fn choice<'a>(
    t: &Skin,
    card: &'a ChoiceCard,
    ui: &CardUi,
    hide_bot: bool,
) -> Element<'a, Action> {
    let (label, d) = status::choice_status(&card.state);
    let buttons = interact::choice_buttons(card, ui);
    let confirm = interact::confirm_button(card, ui);
    debug_assert!(interact::primary_count(&buttons, confirm.as_ref()) <= 1);

    let items = buttons
        .into_iter()
        .map(|b: OptionButton| {
            let leading = match (b.checkbox, b.look) {
                (Some(checked), _) => Leading::Box(checked),
                (None, Look::Selected) => Leading::Check,
                _ => Leading::None,
            };
            let action = b.clickable.then(|| {
                if card.multi {
                    Action::TogglePick {
                        card: card.id.clone(),
                        option: b.id.clone(),
                    }
                } else {
                    Action::Choose {
                        card: card.id.clone(),
                        option: b.id.clone(),
                    }
                }
            });
            btn(t, b.label, b.look, leading, action)
        })
        .collect();

    let mut col = column![
        header(t, &card.id, &card.bot, ui, label, d, hide_bot),
        gap(t.metrics.head_gap),
        body(t, &card.prompt),
        gap(t.metrics.body_gap),
        buttons_row(t, items),
    ];
    if let Some((confirm_label, enabled)) = confirm {
        col = col.push(gap(t.metrics.body_gap)).push(
            row![
                text(status::MULTI_HINT)
                    .size(t.type_.foot)
                    .color(color(t.palette.text3)),
                space::horizontal(),
                btn(
                    t,
                    confirm_label,
                    Look::Primary,
                    Leading::None,
                    enabled.then(|| Action::ConfirmChoice {
                        card: card.id.clone()
                    }),
                ),
            ]
            .align_y(Alignment::Center),
        );
    }
    let foot = ui
        .note
        .as_ref()
        .map(|n| n.text())
        .or_else(|| status::choice_footnote(card, &Local));
    if let Some(foot) = foot {
        col = col.push(gap(t.metrics.foot_gap)).push(footnote(t, foot));
    }
    frame(t, col.into())
}

pub fn approval<'a>(
    t: &Skin,
    card: &'a ApprovalCard,
    ui: &CardUi,
    width: f32,
    in_group: bool,
    hide_bot: bool,
    me: Option<&str>,
) -> Element<'a, Action> {
    let inner = width - 2.0 * (t.controls.card_pad_h + t.stroke.card);
    // v0.2 host: a group card belongs to the bro's owner, who alone decides.
    if group_approval::owner_layout(in_group, card.is_rule(), group_approval::viewer(card, me)) {
        return group_approval_card(t, card, ui, inner, hide_bot, me);
    }
    let (label, d) = status::approval_status(&card.state);
    let mut col = column![header(t, &card.id, &card.bot, ui, label, d, hide_bot)];
    // Group thread: same header and action line as a DM card, with
    // 「已发到主人私聊」 on its own 11px line under the header, no buttons.
    let group_pending = in_group && card.state == crate::cards::ApprovalState::Pending;
    if group_pending && !card.is_rule() {
        col = col.push(
            text(review_rules::SENT_TO_OWNER)
                .size(CHAT_NOTE_SIZE)
                .color(color(t.palette.text2)),
        );
    }
    col = col.push(gap(t.metrics.head_gap));
    if card.is_rule() && !group_pending {
        return rule_approval(t, card, ui, col);
    }
    let actions = interact::approval_actions(card, ui);
    if actions == ApprovalActions::TakeOver {
        // Stuck: one line and one secondary button. No approve/deny, no
        // code input, no terminal.
        col = col
            .push(body(t, status::NEEDS_OWNER_LINE.as_str()))
            .push(gap(t.metrics.body_gap))
            .push(btn_padded(
                t,
                status::TAKE_OVER.into(),
                Look::Secondary,
                Leading::None,
                Some(Action::TakeOver {
                    card: card.id.clone(),
                }),
                TAKE_OVER_PAD[1],
            ));
    } else {
        col = approval_what(t, card, inner, col);
        if group_pending {
            return approval_frame(t, card, col.into());
        }
        if let ApprovalActions::Decide { enabled } = actions {
            let id = &card.id;
            col = col.push(gap(t.metrics.body_gap)).push(buttons_row(
                t,
                vec![
                    btn(
                        t,
                        Key::ViewApprove.into(),
                        Look::Ink,
                        Leading::None,
                        enabled.then(|| Action::Decide {
                            card: id.clone(),
                            approve: true,
                        }),
                    ),
                    btn(
                        t,
                        Key::ViewDeny.into(),
                        if enabled {
                            Look::Secondary
                        } else {
                            Look::Disabled
                        },
                        Leading::None,
                        enabled.then(|| Action::Decide {
                            card: id.clone(),
                            approve: false,
                        }),
                    ),
                ],
            ));
        }
    }
    if let Some(note) = ui.note.as_ref() {
        col = col
            .push(gap(t.metrics.foot_gap))
            .push(footnote(t, note.text()));
    } else if let Some(foot) = status::approval_footnote(&card.state, &Local) {
        col = col
            .push(gap(t.metrics.foot_gap))
            .push(approval_footnote_view(t, foot));
    }
    approval_frame(t, card, col.into())
}

/// Id of a card's frame, so the client can find it to scroll to (jump from
/// the DM reminder row).
pub fn card_anchor(card: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("card:{card}"))
}

/// 13px accent line under a card (a refused click).
const ACCENT_NOTE_SIZE: f32 = 13.0;

/// Card frame: `surface`, card stroke; the stroke turns accent while
/// `flash` is set (a jump from the DM reminder row).
fn flash_frame<'a>(
    t: &Skin,
    id: &str,
    content: Element<'a, Action>,
    flash: bool,
) -> Element<'a, Action> {
    let t = *t;
    container(content)
        .id(card_anchor(id))
        .padding(card_padding(&t))
        .width(Fill)
        .style(move |th| container::Style {
            border: Border::default()
                .width(t.stroke.card)
                .color(color(if flash {
                    t.chat.accent
                } else {
                    t.palette.border
                }))
                .rounded(t.radii.card),
            ..card_style(t)(th)
        })
        .into()
}

/// What the bro wants to do: the kind tag and summary, the path and why it
/// was blocked. Shared by the DM card and the group card.
fn approval_what<'a>(
    t: &Skin,
    card: &'a ApprovalCard,
    inner: f32,
    mut col: iced::widget::Column<'a, Action>,
) -> iced::widget::Column<'a, Action> {
    // A call card's host summary already starts with 「调用」, so the
    // action tag would repeat it. Other kinds keep the tag.
    let summary = container(approval_summary(t, card, inner)).width(Fill);
    let line: Element<'a, Action> = if card.kind == crate::cards::ActionKind::Call {
        summary.into()
    } else {
        row![
            tag(t, status::action_kind_label(card.kind), t.palette.text2),
            summary,
        ]
        .spacing(t.controls.button_gap)
        .align_y(Alignment::Center)
        .into()
    };
    col = col.push(line);
    if let Some(path) = &card.path {
        col = col
            .push(gap(t.metrics.head_gap))
            .push(path_chip(t, path, inner));
    }
    if let Some(shown) = crate::cards::codes::reason_text(card.reason_code, card.reason.as_deref())
    {
        col = col.push(gap(t.metrics.head_gap)).push(
            text(review_rules::blocked_reason_line(&shown))
                .size(t.type_.foot)
                .color(color(t.palette.text2)),
        );
    }
    col
}

/// An approval card in a group (v0.2): dot and status, what the bro wants,
/// one 11px line, and Approve / Deny for the owner only. Everyone else gets
/// no buttons at all, not even greyed ones.
fn group_approval_card<'a>(
    t: &Skin,
    card: &'a ApprovalCard,
    ui: &CardUi,
    inner: f32,
    hide_bot: bool,
    me: Option<&str>,
) -> Element<'a, Action> {
    let l = group_approval::lines(card, ui, me, &Local);
    let mut col = column![
        header(t, &card.id, &card.bot, ui, l.status, l.dot, hide_bot),
        gap(t.metrics.head_gap),
    ];
    col = approval_what(t, card, inner, col);
    if let Some(line) = l.line {
        col = col.push(gap(t.metrics.foot_gap)).push(footnote(t, line));
    }
    if let Some(error) = l.error {
        col = col.push(gap(t.metrics.foot_gap)).push(
            text(error)
                .size(ACCENT_NOTE_SIZE)
                .color(color(t.chat.accent)),
        );
    } else if let Some(note) = ui.note.as_ref().map(Note::text).filter(|n| !n.is_empty()) {
        col = col.push(gap(t.metrics.foot_gap)).push(footnote(t, note));
    }
    if let ApprovalActions::Decide { enabled } = l.actions {
        let id = &card.id;
        let pad = TAKE_OVER_PAD[1];
        let buttons = row![
            btn_padded(
                t,
                Key::ViewApprove.into(),
                Look::Primary,
                Leading::None,
                enabled.then(|| Action::Decide {
                    card: id.clone(),
                    approve: true,
                }),
                pad,
            ),
            btn_padded(
                t,
                Key::ViewDeny.into(),
                if enabled {
                    Look::Secondary
                } else {
                    Look::Disabled
                },
                Leading::None,
                enabled.then(|| Action::Decide {
                    card: id.clone(),
                    approve: false,
                }),
                pad,
            ),
        ]
        .spacing(t.controls.button_gap)
        .align_y(Alignment::Center);
        col = col
            .push(gap(t.metrics.body_gap))
            .push(row![space::horizontal(), buttons]);
    }
    flash_frame(t, &card.id, col.into(), ui.flash)
}

/// Font size of the reminder row's text.
const REMINDER_TEXT: f32 = 13.0;

/// The owner's DM reminder: dot, one line of text, the time on the right.
/// Not a card and no buttons; the whole row is the click target.
pub fn reminder_row<'a>(t: &Skin, r: &'a Reminder, me: Option<&str>) -> Element<'a, Action> {
    let t = *t;
    let mut line = row![
        dot(&t, r.dot()),
        text(r.text(&Local, me))
            .size(REMINDER_TEXT)
            .color(color(t.palette.text))
            .wrapping(Wrapping::None),
        space::horizontal(),
    ]
    .spacing(t.metrics.dot_gap)
    .align_y(Alignment::Center);
    if let Some(time) = r.time(&Local) {
        line = line.push(text(time).size(t.type_.foot).color(color(t.palette.text3)));
    }
    button(container(line).width(Fill).clip(true))
        .width(Fill)
        .padding(Padding::from([
            t.metrics.status_pad_v,
            t.metrics.status_pad_h,
        ]))
        .on_press(Action::OpenApproval {
            group: r.group_id.clone(),
            card: r.approval_id.clone(),
        })
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: hovered.then(|| color(t.palette.control_hover).into()),
                text_color: color(t.palette.text),
                border: Border::default().rounded(t.radii.button),
                ..button::Style::default()
            }
        })
        .into()
}

/// v0.3 (#227) single-line neutral capsule for a queued/dequeued/removed message.
pub fn queue_row<'a>(t: &Skin, q: &'a QueueRow, removing: bool) -> Element<'a, Action> {
    let t = *t;
    let label = text(q.text())
        .size(t.type_.foot)
        .color(color(t.palette.text2))
        .wrapping(Wrapping::None);
    let mut line = row![label, space::horizontal()]
        .spacing(t.metrics.dot_gap)
        .align_y(Alignment::Center);
    if q.can_remove() {
        let mut undo = button(text("撤销").size(t.type_.foot).color(color(if removing {
            t.palette.text3
        } else {
            t.palette.text2
        })))
        .padding(Padding::from([2.0, 8.0]))
        .style(move |_, status| {
            let hovered =
                !removing && matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: hovered.then(|| color(t.palette.control_hover).into()),
                text_color: color(t.palette.text2),
                border: Border::default()
                    .width(t.stroke.card)
                    .color(color(t.palette.border))
                    .rounded(t.radii.button),
                ..button::Style::default()
            }
        });
        if !removing {
            undo = undo.on_press(Action::QueueRemove { id: q.id.clone() });
        }
        line = line.push(undo);
    } else if let Some(time) = q.time(&Local) {
        line = line.push(text(time).size(t.type_.foot).color(color(t.palette.text3)));
    }
    let capsule = container(line)
        .width(Fill)
        .padding(Padding::from([6.0, 12.0]))
        .style(move |_| container::Style {
            background: Some(color(t.palette.sunken).into()),
            text_color: Some(color(t.palette.text2)),
            border: Border::default()
                .width(t.stroke.card)
                .color(color(t.palette.border))
                .rounded(12.0),
            ..container::Style::default()
        });
    if let Some(tid) = q.jump_task_id() {
        button(capsule)
            .width(Fill)
            .padding(0)
            .style(move |_, _| button::Style {
                background: None,
                text_color: color(t.palette.text2),
                border: Border::default(),
                ..button::Style::default()
            })
            .on_press(Action::QueueJumpToTask {
                task_id: tid.to_string(),
            })
            .into()
    } else {
        capsule.into()
    }
}

pub fn draft<'a>(
    t: &Skin,
    card: &'a DraftCard,
    ui: &CardUi,
    caps: Caps,
    width: f32,
    hide_bot: bool,
) -> Element<'a, Action> {
    let (label, d) = status::draft_status(&card.state);
    let lines = status::draft_preview_lines(&card.state);
    let inner = width - 2.0 * (t.controls.card_pad_h + t.metrics.preview_pad + t.stroke.card);
    let cols = (inner / (t.type_.preview * t.type_.unit_width)).max(8.0) as usize;
    let preview_text = status::clamp_lines(&card.body, cols, lines);

    let mut preview = column![].spacing(4);
    if let Some(subject) = &card.subject {
        preview = preview.push(
            text(subject.as_str())
                .size(t.type_.draft_title)
                .font(medium_on_web(bold()))
                .color(color(t.palette.text)),
        );
    }
    let mut body_text = text(preview_text)
        .size(t.type_.preview)
        .line_height(LineHeight::Absolute(Pixels(t.type_.preview_line)))
        .color(color(t.palette.text2));
    if lines == 1 {
        body_text = body_text.wrapping(Wrapping::None);
    }
    preview = preview.push(body_text);
    let (bg, r) = (t.palette.sunken, t.radii.preview);
    let preview_box = container(preview)
        .padding(t.metrics.preview_pad)
        .width(Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(color(bg).into()),
            border: Border::default().rounded(r),
            ..container::Style::default()
        });

    let mut col = column![
        header(t, &card.id, &card.bot, ui, label, d, hide_bot),
        gap(t.metrics.head_gap),
        row![
            tag(t, status::channel_label(card.channel), t.palette.text2),
            text(Key::ViewDraftTo)
                .size(t.type_.foot)
                .color(color(t.palette.text2)),
            mono(t, &card.to),
        ]
        .spacing(t.metrics.dot_gap)
        .align_y(Alignment::Center)
        .wrap(),
        gap(t.metrics.head_gap),
        preview_box,
    ];
    if let Some(enabled) = interact::draft_actions(card, ui, caps.draft_actions) {
        let id = &card.id;
        col = col.push(gap(t.metrics.body_gap)).push(buttons_row(
            t,
            vec![
                btn(
                    t,
                    Key::ViewDraftSend.into(),
                    Look::Primary,
                    Leading::None,
                    enabled.then(|| Action::SendDraft { card: id.clone() }),
                ),
                btn(
                    t,
                    Key::ViewDraftEdit.into(),
                    Look::Secondary,
                    Leading::None,
                    Some(Action::EditDraftInDm { card: id.clone() }),
                ),
            ],
        ));
    }
    let foot = ui
        .note
        .as_ref()
        .map(|n| n.text())
        .or_else(|| status::draft_footnote(&card.state, &Local));
    if let Some(foot) = foot {
        col = col.push(gap(t.metrics.foot_gap)).push(footnote(t, foot));
    }
    frame(t, col.into())
}

// ---------- Routines ----------

/// Full-width hairline (chat header / composer edges).
pub fn rule<'a, M: 'a>(t: &Skin) -> Element<'a, M> {
    divider(t, 0.0)
}

fn divider<'a, M: 'a>(t: &Skin, inset: f32) -> Element<'a, M> {
    let c = t.palette.divider;
    container(
        container(Space::new().width(Fill).height(t.stroke.divider)).style(move |_| {
            container::Style {
                background: Some(color(c).into()),
                ..container::Style::default()
            }
        }),
    )
    .padding(Padding::from([0.0, inset]))
    .width(Fill)
    .into()
}

fn boxed_routines_list<'a>(
    t: &Skin,
    rows: Element<'a, Action>,
    radius: f32,
) -> Element<'a, Action> {
    let bg = t.palette.surface;
    let border = t.palette.border;
    container(
        container(rows)
            .width(Fill)
            .clip(true)
            .style(move |_| container::Style {
                background: Some(color(bg).into()),
                border: Border {
                    color: color(border),
                    width: 1.0,
                    radius: radius.into(),
                },
                ..container::Style::default()
            }),
    )
    .width(Fill)
    .padding(Padding::from([12.0, t.metrics.row_pad_h]))
    .into()
}

/// The routines panel (SPEC §7). `now` is Unix seconds; times show in the
/// computer's local zone.
pub fn routines_panel<'a>(
    t: &Skin,
    routines: &'a Routines,
    now: i64,
    titled: bool,
) -> Element<'a, Action> {
    let m = t.metrics;
    let mut col = column![];
    if titled {
        let mut head = row![text(routines::TITLE)
            .size(t.type_.list_title)
            .font(bold())
            .color(color(t.palette.text))]
        .spacing(t.controls.button_gap)
        .align_y(Alignment::Center);
        if !routines.rows.is_empty() {
            head = head.push(
                text(routines.rows.len().to_string())
                    .size(t.type_.list_count)
                    .color(color(t.palette.text3)),
            );
        }
        col = column![
            container(head)
                .height(Length::Fixed(m.panel_head_height))
                .padding(Padding::from([0.0, m.row_pad_h]))
                .align_y(Alignment::Center),
            divider(t, 0.0),
        ];
    }

    if routines.rows.is_empty() {
        let rings = Rings {
            color: color(t.palette.text3),
            radius: m.empty_ring_r,
            stroke: m.empty_ring_stroke,
        };
        let size = rings.size();
        col = col.push(
            container(
                column![
                    canvas(rings).width(size.width).height(size.height),
                    gap(m.head_gap),
                    text(routines::EMPTY_TITLE)
                        .size(t.type_.empty_title)
                        .font(bold())
                        .color(color(t.palette.text2)),
                    gap(m.dot_gap),
                    text(routines::EMPTY_HINT)
                        .size(t.type_.empty_hint)
                        .color(color(t.palette.text3)),
                ]
                .align_x(Alignment::Center),
            )
            .width(Fill)
            .height(Length::Fixed(m.empty_height))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        );
    } else {
        let boxed_radius = t.chrome.and_then(|c| c.boxed_routines);
        let mut boxed = column![].spacing(0).width(Fill);
        for (i, r) in routines.rows.iter().enumerate() {
            if i > 0 {
                if boxed_radius.is_some() {
                    boxed = boxed.push(divider(t, 0.0));
                } else {
                    col = col.push(divider(t, m.row_pad_h));
                }
            }
            let name_color = if r.paused {
                t.palette.text3
            } else {
                t.palette.text
            };
            let mut right = row![].spacing(m.row_time_gap).align_y(Alignment::Center);
            if routines.failed.contains(&r.id) {
                right = right.push(
                    text(status::PAUSE_FAILED_NOTE)
                        .size(t.type_.foot)
                        .color(color(t.palette.text3)),
                );
            }
            right = right.push(match r.next_run_text(now) {
                Some(s) => {
                    Element::from(text(s).size(t.type_.row_time).color(color(t.palette.text2)))
                }
                None => tag(t, routines::PAUSED_TAG.as_str(), t.palette.text3),
            });
            let toggle = hit_area(
                t,
                canvas(Toggle {
                    on: !r.paused,
                    track_on: color(t.palette.accent),
                    track_off: color(t.palette.toggle_off),
                    knob: color(t.palette.knob),
                    knob_size: t.controls.knob,
                })
                .width(t.controls.switch_w)
                .height(t.controls.switch_h)
                .into(),
                Some(t.controls.switch_w),
                t.controls.switch_h,
                Some(Action::TogglePause { id: r.id.clone() }),
            );
            right = right.push(toggle);
            let item = row![
                text(r.name.as_str())
                    .size(t.type_.row_name)
                    .color(color(name_color))
                    .wrapping(Wrapping::None)
                    .width(Fill),
                right,
            ]
            .spacing(m.row_time_gap)
            .height(Length::Fixed(t.controls.row_h))
            .padding(Padding::from([
                0.0,
                if boxed_radius.is_some() {
                    14.0
                } else {
                    m.row_pad_h
                },
            ]))
            .align_y(Alignment::Center);
            if boxed_radius.is_some() {
                boxed = boxed.push(item);
            } else {
                col = col.push(item);
            }
        }
        if let Some(radius) = boxed_radius {
            col = col.push(boxed_routines_list(t, boxed.into(), radius));
        }
    }

    let tt = *t;
    container(col)
        .width(Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(color(tt.palette.surface).into()),
            text_color: Some(color(tt.palette.text)),
            border: Border::default()
                .width(tt.stroke.card)
                .color(color(tt.palette.border))
                .rounded(tt.radii.panel),
            shadow: shadow(&tt),
            ..container::Style::default()
        })
        .into()
}

// ---------- 记忆 page ----------

/// A failed save, shown where it happened: accent text, never silent.
fn inline_note<'a, M: 'a>(t: &Skin, note: &str) -> Element<'a, M> {
    text(note.to_string())
        .size(t.type_.foot)
        .color(color(t.palette.accent))
        .into()
}

/// The 记忆 page: one panel like the routines list. Groups by who may use a
/// memory (「所有 bro」 first, then each bro); pending apart from kept.
pub fn memories_panel<'a>(t: &Skin, book: &'a Book, now: i64, titled: bool) -> Element<'a, Action> {
    use robroz_contract::MemoryKind;
    let m = t.metrics;
    let busy = book.busy;
    let mut head = if titled {
        row![text(memories::TITLE)
            .size(t.type_.list_title)
            .font(bold())
            .color(color(t.palette.text))]
        .spacing(t.controls.button_gap)
        .align_y(Alignment::Center)
    } else {
        row![]
            .spacing(t.controls.button_gap)
            .align_y(Alignment::Center)
    };
    if titled && !book.is_empty() {
        head = head.push(
            text(book.bro_count().to_string())
                .size(t.type_.list_count)
                .color(color(t.palette.text3)),
        );
    }
    head = head.push(space::horizontal());
    if book.adding.is_none() {
        head = head.push(btn(
            t,
            memories::ADD.into(),
            Look::Secondary,
            Leading::None,
            (!busy).then_some(Action::MemoryAddOpen),
        ));
    }
    let mut col = if titled || book.adding.is_none() {
        column![
            container(head)
                .height(Length::Fixed(m.panel_head_height))
                .padding(Padding::from([0.0, m.row_pad_h]))
                .align_y(Alignment::Center),
            divider(t, 0.0),
        ]
    } else {
        column![]
    };
    let pad = Padding::from([m.row_pad_h * 0.75, m.row_pad_h]);

    // P0-1: Top segmented filter pills (全部 / 全局 / 当前对话).
    {
        use crate::cards::memories::MemoryScopeFilter;
        let mut pills = row![]
            .spacing(t.controls.button_gap)
            .align_y(Alignment::Center);
        for filter in MemoryScopeFilter::ALL {
            let active = book.scope_filter == filter;
            let enabled =
                filter != MemoryScopeFilter::Conversation || book.active_group_id.is_some();
            let look = if active {
                Look::Selected
            } else {
                Look::Secondary
            };
            pills = pills.push(btn(
                t,
                filter.label().into(),
                look,
                Leading::None,
                enabled.then_some(Action::MemoryScopeFilterSet { filter }),
            ));
        }
        col = col.push(
            container(pills)
                .width(Fill)
                .padding(Padding::from([8.0, m.row_pad_h])),
        );
        col = col.push(divider(t, 0.0));
    }

    if let Some(note) = &book.note {
        col = col.push(
            container(
                text(note.as_str())
                    .size(t.type_.foot)
                    .color(color(t.palette.text2)),
            )
            .padding(Padding::from([8.0, m.row_pad_h])),
        );
    }

    if let Some(new) = &book.adding {
        let mut input = text_input(memories::NEW_PLACEHOLDER.as_str(), &new.text)
            .size(t.type_.body)
            .padding(Padding::from([8.0, 10.0]));
        if !busy {
            input = input
                .on_input(|text| Action::MemoryAddText { text })
                .on_submit(Action::MemoryAddSave);
        }
        let mut scopes = row![].spacing(t.controls.button_gap);
        for (scope, label) in book.scope_choices() {
            let look = if new.scope.as_deref() == Some(scope.as_str()) {
                Look::Selected
            } else {
                Look::Secondary
            };
            scopes = scopes.push(btn(
                t,
                label,
                look,
                Leading::None,
                Some(Action::MemoryAddScope { scope }),
            ));
        }
        let mut kinds = row![].spacing(t.controls.button_gap);
        for kind in MemoryKind::ALL {
            let look = if kind == new.kind {
                Look::Selected
            } else {
                Look::Secondary
            };
            kinds = kinds.push(btn(
                t,
                memories::kind_label(kind).into(),
                look,
                Leading::None,
                Some(Action::MemoryAddKind { kind }),
            ));
        }
        let can_save = book.can_add();
        let mut form = column![input, scopes.wrap()].spacing(m.head_gap);
        // One grey row, always there: 「选一下谁能用这条」 until a scope is
        // picked, then 「只给 Bob 用」. Keeps 保存 from moving.
        if let Some(hint) = book.add_scope_hint() {
            form = form.push(text(hint).size(t.type_.foot).color(color(t.palette.text3)));
        }
        if let Some(note) = &book.add_note {
            form = form.push(inline_note(t, note));
        }
        col = col.push(
            container(
                column![
                    form,
                    kinds,
                    row![
                        btn(
                            t,
                            memories::SAVE.into(),
                            Look::Primary,
                            Leading::None,
                            can_save.then_some(Action::MemoryAddSave)
                        ),
                        btn(
                            t,
                            memories::CANCEL.into(),
                            Look::Secondary,
                            Leading::None,
                            (!busy).then_some(Action::MemoryAddClose)
                        ),
                    ]
                    .spacing(t.controls.button_gap),
                ]
                .spacing(m.head_gap),
            )
            .padding(pad),
        );
        col = col.push(divider(t, 0.0));
    }

    if book.loaded && book.is_empty() {
        let rings = Rings {
            color: color(t.palette.text3),
            radius: m.empty_ring_r,
            stroke: m.empty_ring_stroke,
        };
        let size = rings.size();
        col = col.push(
            container(
                column![
                    canvas(rings).width(size.width).height(size.height),
                    gap(m.head_gap),
                    text(memories::EMPTY_TITLE)
                        .size(t.type_.empty_title)
                        .font(bold())
                        .color(color(t.palette.text2)),
                    gap(m.dot_gap),
                    text(memories::EMPTY_HINT)
                        .size(t.type_.empty_hint)
                        .color(color(t.palette.text3)),
                ]
                .align_x(Alignment::Center),
            )
            .width(Fill)
            .height(Length::Fixed(m.empty_height))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        );
    }

    let entry = |mem: &'a robroz_contract::Memory, pending: bool| -> Element<'a, Action> {
        let source_key = memories::source_tag_key(&mem.scope);
        let source_color = match source_key {
            Key::MemoriesSourceConversation => t.palette.accent,
            _ => t.palette.text3,
        };
        let mut top = row![
            tag(t, memories::kind_label(mem.kind), t.palette.text2),
            tag(t, source_key.as_str(), source_color),
        ]
        .spacing(m.row_time_gap)
        .align_y(Alignment::Center);
        if pending {
            top = top.push(tag(t, memories::PENDING_TAG.as_str(), t.palette.accent));
        }
        top = top.push(space::horizontal());
        if book.just_saved.as_deref() == Some(mem.id.as_str()) {
            top = top.push(
                text(memories::SAVED)
                    .size(t.type_.row_time)
                    .color(color(t.palette.text2)),
            );
        }
        top = top.push(
            text(memories::updated_text(&mem.updated_at, now))
                .size(t.type_.row_time)
                .color(color(t.palette.text3)),
        );
        let editing = book.editing.as_ref().filter(|(id, _)| *id == mem.id);
        let asking = book.confirm_forget.as_deref() == Some(mem.id.as_str());
        let body: Element<'a, Action> = match editing {
            Some((_, draft)) => {
                let mut input = text_input("", draft)
                    .size(t.type_.body)
                    .padding(Padding::from([6.0, 8.0]));
                if !busy {
                    input = input
                        .on_input(|text| Action::MemoryEditText { text })
                        .on_submit(Action::MemoryEditSave);
                }
                input.into()
            }
            None => text(mem.text.as_str())
                .size(t.type_.body)
                .line_height(LineHeight::Absolute(Pixels(t.type_.body_line)))
                .color(color(t.palette.text))
                .width(Fill)
                .into(),
        };
        let actions: Element<'a, Action> = if pending {
            // 记下 / 不用 answer the entry's confirm card (robroz#66); an entry
            // without one (older host) stays display only. No 改/忘掉 here.
            match &mem.confirm_id {
                Some(_) => row![
                    btn(
                        t,
                        confirm::KEEP.into(),
                        Look::Primary,
                        Leading::None,
                        (!busy).then(|| Action::MemoryDecide {
                            id: mem.id.clone(),
                            keep: true,
                        })
                    ),
                    btn(
                        t,
                        confirm::DROP.into(),
                        if busy {
                            Look::Disabled
                        } else {
                            Look::Secondary
                        },
                        Leading::None,
                        (!busy).then(|| Action::MemoryDecide {
                            id: mem.id.clone(),
                            keep: false,
                        })
                    ),
                ]
                .spacing(t.controls.button_gap)
                .into(),
                None => Space::new().height(Length::Fixed(0.0)).into(),
            }
        } else if editing.is_some() {
            row![
                btn(
                    t,
                    memories::SAVE.into(),
                    Look::Primary,
                    Leading::None,
                    book.can_save_edit().then_some(Action::MemoryEditSave)
                ),
                btn(
                    t,
                    memories::CANCEL.into(),
                    Look::Secondary,
                    Leading::None,
                    (!busy).then_some(Action::MemoryEditCancel)
                ),
            ]
            .spacing(t.controls.button_gap)
            .into()
        } else if asking {
            row![
                text(memories::FORGET_ASK)
                    .size(t.type_.foot)
                    .color(color(t.palette.text2)),
                space::horizontal(),
                btn(
                    t,
                    memories::FORGET.into(),
                    Look::Primary,
                    Leading::None,
                    (!busy).then_some(Action::MemoryForgetConfirm)
                ),
                btn(
                    t,
                    memories::CANCEL.into(),
                    Look::Secondary,
                    Leading::None,
                    (!busy).then_some(Action::MemoryForgetCancel)
                ),
            ]
            .spacing(t.controls.button_gap)
            .align_y(Alignment::Center)
            .into()
        } else {
            row![
                btn(
                    t,
                    memories::EDIT.into(),
                    Look::Secondary,
                    Leading::None,
                    (!busy).then_some(Action::MemoryEdit { id: mem.id.clone() })
                ),
                btn(
                    t,
                    memories::FORGET.into(),
                    Look::Secondary,
                    Leading::None,
                    (!busy).then_some(Action::MemoryForgetAsk { id: mem.id.clone() })
                ),
            ]
            .spacing(t.controls.button_gap)
            .into()
        };
        let mut entry_col = column![top, body, actions].spacing(m.dot_gap + 2.0);
        if let Some(note) = book.note_for(&mem.id) {
            entry_col = entry_col.push(inline_note(t, note));
        }
        container(entry_col).padding(pad).width(Fill).into()
    };

    for (gi, group) in book.groups().into_iter().enumerate() {
        if gi > 0 {
            col = col.push(divider(t, 0.0));
        }
        col = col.push(
            container(
                text(group.title.clone())
                    .size(t.type_.row_name)
                    .font(bold())
                    .color(color(t.palette.text)),
            )
            .padding(Padding::from([m.row_pad_h * 0.75, m.row_pad_h])),
        );
        let sub = |label: &'static str, n: usize| -> Element<'a, Action> {
            container(
                text(format!("{label} {n}"))
                    .size(t.type_.foot)
                    .color(color(t.palette.text3)),
            )
            .padding(Padding::from([0.0, m.row_pad_h]))
            .into()
        };
        // 「待确认 N」 then 「已记下 N」; the kept head shows even when the
        // group has nothing pending, so every scope group reads the same.
        for (label, n) in group.heads() {
            if label == memories::KEPT_HEAD {
                if !group.pending.is_empty() {
                    col = col.push(divider(t, m.row_pad_h));
                    col = col.push(gap(m.dot_gap));
                }
                col = col.push(sub(label, n));
                break;
            }
            col = col.push(sub(label, n));
            for (i, mem) in group.pending.iter().enumerate() {
                if i > 0 {
                    col = col.push(divider(t, m.row_pad_h));
                }
                col = col.push(entry(mem, true));
            }
        }
        for (i, mem) in group.kept.iter().enumerate() {
            if i > 0 {
                col = col.push(divider(t, m.row_pad_h));
            }
            col = col.push(entry(mem, false));
        }
    }

    let tt = *t;
    container(col)
        .width(Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(color(tt.palette.surface).into()),
            text_color: Some(color(tt.palette.text)),
            border: Border::default()
                .width(tt.stroke.card)
                .color(color(tt.palette.border))
                .rounded(tt.radii.panel),
            shadow: shadow(&tt),
            ..container::Style::default()
        })
        .into()
}

// ---------- 关于我 page (v0.3) ----------

/// Amber for the usage bar, a failed save and the delete confirm.
fn amber(t: &Skin) -> Rgb {
    t.dot(Dot::Stuck)
}

/// Amber for text and outlines: the bright fill is too pale to read on a
/// light surface, so light mode darkens it; dark mode uses the fill.
fn amber_ink(t: &Skin) -> Rgb {
    match t.mode {
        Mode::Light => [0xa8, 0x6a, 0x00],
        _ => amber(t),
    }
}

/// A failed save on the 关于我 page: amber, never silent.
fn amber_note<'a, M: 'a>(t: &Skin, note: String) -> Element<'a, M> {
    text(note)
        .size(t.type_.foot)
        .line_height(LineHeight::Absolute(Pixels(t.type_.foot_line)))
        .color(color(amber_ink(t)))
        .into()
}

/// 编辑 / 删除: a flat text action.
fn about_action<'a>(
    t: &Skin,
    label: String,
    fg: Rgb,
    on_press: Option<Action>,
) -> Element<'a, Action> {
    let t = *t;
    let enabled = on_press.is_some();
    button(text(label).size(t.type_.foot).font(semibold()).color(faded(
        fg,
        if enabled {
            1.0
        } else {
            t.palette.disabled_alpha
        },
    )))
    .padding(Padding::from([8.0, 8.0]))
    .on_press_maybe(on_press)
    .style(|_, _| button::Style {
        background: None,
        ..button::Style::default()
    })
    .into()
}

/// 删除 once asked: outline and text in amber.
fn amber_outline_button<'a>(
    t: &Skin,
    label: String,
    on_press: Option<Action>,
) -> Element<'a, Action> {
    let t = *t;
    let enabled = on_press.is_some();
    let fg = color(amber_ink(&t));
    let visual = move |hovered: bool| -> Element<'a, Action> {
        container(
            text(label.clone())
                .size(t.type_.button)
                .font(semibold())
                .color(fg)
                .height(Fill)
                .align_y(Alignment::Center),
        )
        .height(Length::Fixed(t.controls.button_h))
        .padding(Padding::from([0.0, t.controls.button_px]))
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: hovered.then(|| color(t.palette.control_hover).into()),
            border: Border::default()
                .width(t.stroke.control.max(1.5))
                .color(fg)
                .rounded(t.radii.button),
            ..container::Style::default()
        })
        .into()
    };
    let shown = if enabled {
        hover(visual(false), visual(true))
    } else {
        visual(false)
    };
    hit_area(&t, shown, None, t.controls.button_h, on_press)
}

/// The raw scope of an entry no bro reads, as a small mono tag.
fn scope_chip<'a, M: 'a>(t: &Skin, label: &'a str) -> Element<'a, M> {
    let border = t.palette.border2;
    let (bw, r) = (t.stroke.tag, t.radii.tag);
    container(
        text(label)
            .size(t.type_.tag)
            .font(monospace_font())
            .color(color(t.palette.text2)),
    )
    .padding(Padding::from([2.0, t.metrics.tag_pad_h]))
    .style(move |_| container::Style {
        border: Border::default().width(bw).color(color(border)).rounded(r),
        ..container::Style::default()
    })
    .into()
}

/// The 「我的资料」 usage: 「76 / 1000 字」, a bar, and the near-full note.
fn about_meter<'a>(t: &Skin, usage: about::Usage, narrow: bool) -> Element<'a, Action> {
    let t = *t;
    let tone = match usage.level() {
        about::Level::Normal => t.palette.text,
        _ => amber(&t),
    };
    let ink = match usage.level() {
        about::Level::Normal => t.palette.text2,
        _ => amber_ink(&t),
    };
    let track = t.palette.border;
    let bar = iced::widget::progress_bar(0.0..=1.0, usage.fraction())
        .girth(Length::Fixed(6.0))
        .style(move |_| iced::widget::progress_bar::Style {
            background: color(track).into(),
            bar: color(tone).into(),
            border: Border::default().rounded(3.0),
        });
    let used = text(usage.text())
        .size(t.type_.foot)
        .font(if usage.level() == about::Level::Normal {
            regular()
        } else {
            semibold()
        })
        .color(color(ink));
    let note = usage.note().map(|n| {
        text(n)
            .size(t.type_.foot)
            .font(semibold())
            .color(color(ink))
    });
    if narrow {
        // Mobile: the count on its own line, the bar below at full width.
        let mut col = column![used, container(bar).width(Fill)].spacing(6);
        if let Some(n) = note {
            col = col.push(n);
        }
        return col.into();
    }
    let line = row![used, container(bar).width(Fill).align_y(Alignment::Center)]
        .spacing(12)
        .align_y(Alignment::Center);
    match note {
        Some(n) => line.push(n).into(),
        None => line.into(),
    }
}

/// One section: title row (with count and 添加), description, optional
/// extra (the usage bar), then the list card.
fn about_section<'a>(
    t: &Skin,
    title: &'static str,
    desc: &'static str,
    count: Option<String>,
    add: Option<Action>,
    extra: Option<Element<'a, Action>>,
    body: Element<'a, Action>,
) -> Element<'a, Action> {
    let mut head = row![text(title)
        .size(t.type_.row_name + 1.0)
        .font(bold())
        .color(color(t.palette.text))]
    .align_y(Alignment::Center)
    .spacing(t.controls.button_gap);
    head = head.push(space::horizontal());
    if let Some(c) = count {
        head = head.push(text(c).size(t.type_.foot).color(color(t.palette.text3)));
    }
    head = head.push(btn(
        t,
        format!("+ {}", about::ADD),
        Look::Secondary,
        Leading::None,
        add,
    ));
    let mut col = column![
        head,
        text(desc)
            .size(t.type_.foot)
            .line_height(LineHeight::Absolute(Pixels(t.type_.foot_line)))
            .color(color(t.palette.text3)),
    ]
    .spacing(6);
    if let Some(x) = extra {
        col = col.push(x);
    }
    col.push(body).into()
}

/// The card around a section's rows.
fn about_card<'a>(t: &Skin, rows: Vec<Element<'a, Action>>) -> Element<'a, Action> {
    let tt = *t;
    let mut col = column![].width(Fill);
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            col = col.push(divider(t, 0.0));
        }
        col = col.push(r);
    }
    container(col)
        .width(Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(color(tt.palette.surface).into()),
            text_color: Some(color(tt.palette.text)),
            border: Border::default()
                .width(tt.stroke.card)
                .color(color(tt.palette.border))
                .rounded(tt.radii.panel),
            shadow: shadow(&tt),
            ..container::Style::default()
        })
        .into()
}

/// 「还没有…」 inside an empty section's card.
fn about_empty<'a>(t: &Skin, copy: &'static str) -> Element<'a, Action> {
    container(text(copy).size(t.type_.foot).color(color(t.palette.text3)))
        .padding(Padding::from([16.0, t.metrics.row_pad_h]))
        .width(Fill)
        .into()
}

/// The 关于我 page: 「我的资料」 (user + profile, 1000 characters, usage
/// bar) and 「所有 bro 都记得」 (shared, one copy, a count). Design:
/// robroz-design step4-about-me. `width` is the content width, to place the
/// near-full note.

/// Wave 1 P0-3: cross-session task overview drawer/panel (`GET /api/tasks`).

/// Wave 2 P1-1: thread entry below a group message bubble.
/// - `reply_count == 0`: subtle `回复话题` button (`text3` -> hover `text2`).
/// - `reply_count > 0`: single-line pill (`sunken` bg + `1px border` + `radius 8`, hover `border2`).

/// Wave 2 P1-2: composer draft thumbnail strip (`56×56px`, `radius 8`, `6px` gap,
/// top-right `×` remove, right-side `N/9` mono counter, inline error without clearing).
pub fn composer_image_strip<'a>(t: &Skin, strip: &'a ComposerImages) -> Element<'a, Action> {
    let mut col = column![].spacing(6.0).width(Fill);
    if !strip.items.is_empty() {
        let mut thumbs = row![].spacing(6.0).align_y(Alignment::Center);
        for item in &strip.items {
            let id = item.id.clone();
            let bg = color(t.palette.sunken);
            let bd = color(t.palette.border);
            let preview: Element<'a, Action> = if let Some(bytes) = item.preview_bytes.as_ref() {
                iced::widget::image(iced::widget::image::Handle::from_bytes(bytes.clone()))
                    .width(Length::Fixed(56.0))
                    .height(Length::Fixed(56.0))
                    .content_fit(iced::ContentFit::Cover)
                    .into()
            } else {
                container(
                    text("IMG")
                        .size(t.type_.foot)
                        .font(monospace_font())
                        .color(color(t.palette.text3)),
                )
                .width(Length::Fixed(56.0))
                .height(Length::Fixed(56.0))
                .center_x(Length::Fixed(56.0))
                .center_y(Length::Fixed(56.0))
                .into()
            };
            let rm_bg = Color::from_rgba(0.0, 0.0, 0.0, 0.65);
            let rm_btn = button(text("×").size(t.type_.foot).color(Color::WHITE))
                .padding([1.0, 5.0])
                .style(move |_: &IcedTheme, _| button::Style {
                    background: Some(rm_bg.into()),
                    border: Border {
                        radius: 8.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Action::ImageRemove(id));

            let tile = container(iced::widget::stack![
                preview,
                container(rm_btn)
                    .width(Length::Fixed(56.0))
                    .height(Length::Fixed(56.0))
                    .align_x(iced::alignment::Horizontal::Right)
                    .align_y(iced::alignment::Vertical::Top)
                    .padding(2.0),
            ])
            .width(Length::Fixed(56.0))
            .height(Length::Fixed(56.0))
            .style(move |_: &IcedTheme| container::Style {
                background: Some(bg.into()),
                border: Border {
                    color: bd,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            });
            thumbs = thumbs.push(tile);
        }
        let strip_row = row![
            scrollable(thumbs)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(4).scroller_width(4),
                ))
                .width(Fill),
            text(strip.counter_label())
                .size(t.type_.foot)
                .font(monospace_font())
                .color(color(t.palette.text3)),
        ]
        .spacing(8.0)
        .align_y(Alignment::Center)
        .width(Fill);
        col = col.push(strip_row);
    }
    if let Some(err) = strip.error.as_deref() {
        col = col.push(inline_note(t, err));
    }
    col.into()
}

/// Wave 2 P1-2: multi-image message grid (1 / 2 / 3 / 4 / 5–9 + `+N` overflow,
/// max width `360px`, `4px` gap, outer `radius 10px`, inner `radius 4px`, per-tile error retry).
pub fn message_image_grid<'a>(
    t: &Skin,
    attachments: &'a [robroz_contract::ImageAttachment],
    loaded: &'a std::collections::HashMap<String, Result<iced::widget::image::Handle, String>>,
    narrow: bool,
) -> Element<'a, Action> {
    let layout = images::grid_layout(attachments.len(), narrow);
    let tile = |idx: usize, w: f32, h: f32, overflow: usize| -> Element<'a, Action> {
        let att = &attachments[idx];
        let bg = color(t.palette.sunken);
        let bd = color(t.palette.border);
        let inner: Element<'a, Action> = match loaded.get(&att.id) {
            Some(Ok(handle)) => {
                let img_el: Element<'a, Action> = iced::widget::image(handle.clone())
                    .width(Length::Fixed(w))
                    .height(Length::Fixed(h))
                    .content_fit(iced::ContentFit::Cover)
                    .into();
                let content: Element<'a, Action> = if overflow > 0 {
                    let scrim = Color::from_rgba(0.0, 0.0, 0.0, 0.55);
                    iced::widget::stack![
                        img_el,
                        container(
                            text(format!("+{overflow}"))
                                .size(t.type_.list_title)
                                .font(semibold())
                                .color(Color::WHITE),
                        )
                        .width(Length::Fixed(w))
                        .height(Length::Fixed(h))
                        .center_x(Length::Fixed(w))
                        .center_y(Length::Fixed(h))
                        .style(move |_: &IcedTheme| container::Style {
                            background: Some(scrim.into()),
                            ..Default::default()
                        }),
                    ]
                    .into()
                } else {
                    img_el
                };
                button(content)
                    .padding(0)
                    .style(|_: &IcedTheme, _| button::Style::default())
                    .on_press(Action::ImageLightboxOpen {
                        images: attachments.to_vec(),
                        index: idx,
                    })
                    .into()
            }
            Some(Err(_)) => container(
                column![
                    text(images::load_failed())
                        .size(t.type_.foot)
                        .color(color(t.palette.text3)),
                    btn(
                        t,
                        tasks::REFRESH.into(),
                        Look::Secondary,
                        Leading::None,
                        Some(Action::ImageRetryLoad(att.id.clone())),
                    ),
                ]
                .spacing(4.0)
                .align_x(Alignment::Center),
            )
            .width(Length::Fixed(w))
            .height(Length::Fixed(h))
            .center_x(Length::Fixed(w))
            .center_y(Length::Fixed(h))
            .into(),
            None => container(text("…").size(t.type_.foot).color(color(t.palette.text3)))
                .width(Length::Fixed(w))
                .height(Length::Fixed(h))
                .center_x(Length::Fixed(w))
                .center_y(Length::Fixed(h))
                .into(),
        };
        container(inner)
            .width(Length::Fixed(w))
            .height(Length::Fixed(h))
            .style(move |_: &IcedTheme| container::Style {
                background: Some(bg.into()),
                border: Border {
                    color: bd,
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            })
            .into()
    };

    let grid: Element<'a, Action> = match layout {
        GridLayout::Single => {
            let att = &attachments[0];
            let (w, h) = match (att.width, att.height) {
                (Some(aw), Some(ah)) if aw > 0 && ah > 0 => {
                    let scale = (320.0 / aw as f32).min(360.0 / ah as f32).min(1.0);
                    (
                        (aw as f32 * scale).max(120.0),
                        (ah as f32 * scale).max(120.0),
                    )
                }
                _ => (280.0, 210.0),
            };
            tile(0, w, h, 0)
        }
        GridLayout::TwoCol => row![tile(0, 174.0, 174.0, 0), tile(1, 174.0, 174.0, 0)]
            .spacing(4.0)
            .into(),
        GridLayout::ThreeAsymmetric => row![
            tile(0, 232.0, 232.0, 0),
            column![tile(1, 114.0, 114.0, 0), tile(2, 114.0, 114.0, 0)].spacing(4.0),
        ]
        .spacing(4.0)
        .into(),
        GridLayout::TwoByTwo => column![
            row![tile(0, 174.0, 174.0, 0), tile(1, 174.0, 174.0, 0)].spacing(4.0),
            row![tile(2, 174.0, 174.0, 0), tile(3, 174.0, 174.0, 0)].spacing(4.0),
        ]
        .spacing(4.0)
        .into(),
        GridLayout::ThreeColGrid { visible, overflow } => {
            let mut rows_col = column![].spacing(4.0);
            let mut i = 0;
            while i < visible {
                let mut r = row![].spacing(4.0);
                for _ in 0..3 {
                    if i >= visible {
                        break;
                    }
                    let ov = if i + 1 == visible { overflow } else { 0 };
                    r = r.push(tile(i, 114.0, 114.0, ov));
                    i += 1;
                }
                rows_col = rows_col.push(r);
            }
            rows_col.into()
        }
    };

    container(grid)
        .max_width(360.0)
        .style(|_: &IcedTheme| container::Style {
            border: Border {
                radius: 10.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

/// Wave 2 P1-2: Lightbox full-screen preview modal with `current/total` mono counter,
/// `×` close, `←`/`→` buttons, and dark translucent backdrop click-to-close.
pub fn image_lightbox<'a>(
    t: &Skin,
    lb: &'a ImageLightbox,
    loaded: &'a std::collections::HashMap<String, Result<iced::widget::image::Handle, String>>,
) -> Element<'a, Action> {
    let scrim = Color::from_rgba(0.0, 0.0, 0.0, 0.84);
    let top_bar = row![
        text(lb.counter_label())
            .size(t.type_.body)
            .font(monospace_font())
            .color(Color::WHITE),
        Space::new().width(Fill),
        btn(
            t,
            "×".to_string(),
            Look::Secondary,
            Leading::None,
            Some(Action::ImageLightboxClose),
        ),
    ]
    .align_y(Alignment::Center)
    .width(Fill);

    let center_el: Element<'a, Action> = if let Some(att) = lb.current() {
        match loaded.get(&att.id) {
            Some(Ok(handle)) => iced::widget::image(handle.clone())
                .width(Fill)
                .height(Fill)
                .content_fit(iced::ContentFit::Contain)
                .into(),
            Some(Err(_)) => column![
                text(images::load_failed())
                    .size(t.type_.body)
                    .color(Color::WHITE),
                btn(
                    t,
                    tasks::REFRESH.into(),
                    Look::Secondary,
                    Leading::None,
                    Some(Action::ImageRetryLoad(att.id.clone())),
                ),
            ]
            .spacing(8.0)
            .align_x(Alignment::Center)
            .into(),
            None => text("…").size(t.type_.body).color(Color::WHITE).into(),
        }
    } else {
        Space::new().into()
    };

    let nav = row![
        btn(
            t,
            format!("← {}", images::prev_label()),
            Look::Secondary,
            Leading::None,
            lb.has_prev().then_some(Action::ImageLightboxPrev),
        ),
        container(center_el)
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .center_y(Fill),
        btn(
            t,
            format!("{} →", images::next_label()),
            Look::Secondary,
            Leading::None,
            lb.has_next().then_some(Action::ImageLightboxNext),
        ),
    ]
    .spacing(12.0)
    .align_y(Alignment::Center)
    .width(Fill)
    .height(Fill);

    container(column![top_bar, nav].spacing(12.0).width(Fill).height(Fill))
        .padding(20.0)
        .width(Fill)
        .height(Fill)
        .style(move |_: &IcedTheme| container::Style {
            background: Some(scrim.into()),
            ..Default::default()
        })
        .into()
}

pub fn thread_entry<'a>(
    t: &Skin,
    root_message_id: &'a str,
    reply_count: u32,
    last_reply_at: Option<&'a str>,
    unread: bool,
) -> Element<'a, Action> {
    let root_id = root_message_id.to_string();
    if reply_count == 0 {
        let fg = color(t.palette.text3);
        let fg_hover = color(t.palette.text2);
        return button(text(threads::REPLY_ACTION).size(t.type_.foot))
            .padding([2.0, 6.0])
            .style(move |_: &IcedTheme, status| button::Style {
                background: None,
                text_color: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    fg_hover
                } else {
                    fg
                },
                ..Default::default()
            })
            .on_press(Action::ThreadOpen {
                root_message_id: root_id,
            })
            .into();
    }
    let mut inner = row![].spacing(6.0).align_y(Alignment::Center);
    if unread {
        inner = inner.push(rgb_dot(t, t.palette.accent));
    }
    inner = inner.push(
        text(threads::format_reply_count(reply_count))
            .size(t.type_.foot)
            .font(semibold())
            .color(color(t.palette.accent)),
    );
    if let Some(ts) = last_reply_at {
        inner = inner.push(text(ts).size(t.type_.foot).color(color(t.palette.text3)));
    }
    let bg = color(t.palette.sunken);
    let bd = color(t.palette.border);
    let bd_hover = color(t.palette.border2);
    button(inner)
        .padding([4.0, 8.0])
        .style(move |_: &IcedTheme, status| button::Style {
            background: Some(bg.into()),
            border: Border {
                color: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    bd_hover
                } else {
                    bd
                },
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        })
        .on_press(Action::ThreadOpen {
            root_message_id: root_id,
        })
        .into()
}

/// Wave 2 P1-1: right-side thread drawer (wide >=960px) or full-width secondary page (narrow).
/// Id of the scrollable reply list in the web thread drawer.
pub const THREAD_SCROLL: &str = "web-thread-replies";

pub fn thread_reply_anchor(id: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("thread-reply:{id}"))
}

fn frame_reply<'a>(
    t: &Skin,
    drawer: &ThreadDrawer,
    id: &str,
    content: Element<'a, Action>,
) -> Element<'a, Action> {
    if t.chrome.is_none() {
        return content;
    }
    let content: Element<'a, Action> = if drawer.highlighted_reply.as_deref() == Some(id) {
        // Same overlay as the desktop task highlight.
        let accent = color(t.chat.accent);
        let radius = t.radii.card;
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
        iced::widget::stack![content, overlay].into()
    } else {
        content
    };
    container(content)
        .id(thread_reply_anchor(id))
        .width(Fill)
        .into()
}

/// Scroll the web thread drawer to a reply, leaving room above it.
pub fn scroll_to_thread_reply<T: Send + 'static>(id: &str) -> iced::Task<T> {
    use iced::advanced::widget::operation::{Operation, Outcome, Scrollable};
    use iced::advanced::widget::{operate, Id};
    use iced::widget::operation::AbsoluteOffset;
    use iced::{Rectangle, Vector};

    struct Locate {
        reply: Id,
        feed: Id,
        top: Option<f32>,
        feed_box: Option<(Rectangle, Rectangle)>,
    }

    impl Operation<Option<AbsoluteOffset>> for Locate {
        fn traverse(
            &mut self,
            operate: &mut dyn FnMut(&mut dyn Operation<Option<AbsoluteOffset>>),
        ) {
            operate(self);
        }

        fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
            if id == Some(&self.reply) {
                self.top = Some(bounds.y);
            }
        }

        fn scrollable(
            &mut self,
            id: Option<&Id>,
            bounds: Rectangle,
            content_bounds: Rectangle,
            _translation: Vector,
            _state: &mut dyn Scrollable,
        ) {
            if id == Some(&self.feed) {
                self.feed_box = Some((bounds, content_bounds));
            }
        }

        fn finish(&self) -> Outcome<Option<AbsoluteOffset>> {
            Outcome::Some(match (self.top, self.feed_box) {
                (Some(top), Some((view, content))) => Some(AbsoluteOffset {
                    x: 0.0,
                    y: (top - content.y - 24.0).clamp(0.0, (content.height - view.height).max(0.0)),
                }),
                _ => None,
            })
        }
    }

    let feed = iced::widget::Id::new(THREAD_SCROLL);
    operate(Locate {
        reply: thread_reply_anchor(id),
        feed: feed.clone(),
        top: None,
        feed_box: None,
    })
    .then(move |offset| match offset {
        Some(AbsoluteOffset { x, y }) => iced::widget::operation::scroll_to(
            feed.clone(),
            AbsoluteOffset {
                x: Some(x),
                y: Some(y),
            },
        ),
        None => iced::Task::none(),
    })
}

pub fn thread_drawer<'a>(
    t: &Skin,
    drawer: &'a ThreadDrawer,
    narrow: bool,
    board_ui: &'a std::collections::HashMap<String, crate::cards::v0414::BoardUi>,
    component_images: &'a crate::cards::v0414::ImageStates,
    drawer_width: f32,
) -> Element<'a, Action> {
    // List padding is 10px each side, the inner container 12px each side,
    // and the wide drawer also has a 1px border on each side.
    let inset = 10.0 * 2.0 + 12.0 * 2.0 + if narrow { 0.0 } else { 2.0 };
    let card_width = (drawer_width - inset).max(120.0);
    let close_label = if narrow { "←" } else { "×" };
    let header_bar = container(
        row![
            text(threads::TITLE)
                .size(t.type_.body)
                .font(bold())
                .color(color(t.palette.text)),
            text(threads::format_reply_count(drawer.reply_count))
                .size(t.type_.foot)
                .color(color(t.palette.text3)),
            Space::new().width(Fill),
            btn(
                t,
                close_label.to_string(),
                Look::Secondary,
                Leading::None,
                Some(Action::ThreadClose),
            ),
        ]
        .spacing(8.0)
        .align_y(Alignment::Center)
        .width(Fill),
    )
    .padding([10.0, 12.0])
    .width(Fill);

    let header_bar = if t.chrome.is_some() {
        let skin = *t;
        let flat = move |_: &IcedTheme, status: button::Status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then(|| color(skin.palette.control_hover).into()),
            text_color: color(skin.palette.text),
            border: Border {
                color: iced::Color::TRANSPARENT,
                width: 0.0,
                radius: skin.radii.button.into(),
            },
            ..Default::default()
        };
        let content = if narrow {
            row![
                button(text("‹").size(22).color(color(t.palette.text)))
                    .padding(Padding::from([2.0, 12.0]))
                    .style(flat)
                    .on_press(Action::ThreadClose),
                row![
                    text(threads::TITLE)
                        .size(t.type_.body)
                        .font(bold())
                        .color(color(t.palette.text)),
                    text(threads::format_reply_count(drawer.reply_count))
                        .size(t.type_.foot)
                        .color(color(t.palette.text3)),
                ]
                .spacing(8.0)
                .align_y(Alignment::Center),
            ]
            .spacing(4.0)
            .align_y(Alignment::Center)
            .width(Fill)
        } else {
            row![
                text(threads::TITLE)
                    .size(t.type_.body)
                    .font(bold())
                    .color(color(t.palette.text)),
                text(threads::format_reply_count(drawer.reply_count))
                    .size(t.type_.foot)
                    .color(color(t.palette.text3)),
                Space::new().width(Fill),
                button(
                    container(text("×").size(20).color(color(t.palette.text)))
                        .width(Fill)
                        .height(Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .padding(0)
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(40.0))
                .style(flat)
                .on_press(Action::ThreadClose),
            ]
            .spacing(8.0)
            .align_y(Alignment::Center)
            .width(Fill)
        };
        container(content)
            .width(Fill)
            .height(Length::Fixed(chat_header_height(t)))
            .padding(Padding::from([0.0, if narrow { 0.0 } else { 12.0 }]))
            .align_y(Alignment::Center)
    } else {
        header_bar
    };

    let mut body = column![].spacing(10.0).width(Fill);

    if let Some(root) = &drawer.root_message {
        let lines: Vec<&str> = root.body.lines().collect();
        let truncated = !drawer.root_expanded && lines.len() > 6;
        let shown = if truncated {
            format!(
                "{}…",
                lines[..6].join(
                    "
"
                )
            )
        } else {
            root.body.clone()
        };
        let mut root_col =
            column![text(shown).size(t.type_.body).color(color(t.palette.text)),].spacing(6.0);
        if truncated || (drawer.root_expanded && lines.len() > 6) {
            let toggle = button(
                text(if drawer.root_expanded { "▲" } else { "▼" })
                    .size(t.type_.foot)
                    .color(color(t.palette.accent)),
            )
            .padding([2.0, 4.0])
            .style(|_: &IcedTheme, _| button::Style::default())
            .on_press(Action::ThreadToggleRootExpand);
            root_col = root_col.push(toggle);
        }
        let bg = color(t.palette.sunken);
        let bd = color(t.palette.border);
        body = body.push(container(root_col).padding([10.0, 12.0]).width(Fill).style(
            move |_: &IcedTheme| container::Style {
                background: Some(bg.into()),
                border: Border {
                    color: bd,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            },
        ));
        body = body.push(rule(t));
    }

    if let Some(err) = drawer.error.as_deref() {
        body = body.push(
            row![
                inline_note(t, err),
                btn(
                    t,
                    tasks::REFRESH.into(),
                    Look::Secondary,
                    Leading::None,
                    (!drawer.loading).then_some(Action::ThreadRetry),
                ),
            ]
            .spacing(8.0)
            .align_y(Alignment::Center),
        );
    }

    if drawer.events.is_empty() && !drawer.loading {
        body = body.push(
            container(
                text(threads::EMPTY)
                    .size(t.type_.empty_hint)
                    .color(color(t.palette.text3)),
            )
            .padding([12.0, 4.0]),
        );
    } else {
        for ev in &drawer.events {
            if let robroz_contract::Event::Delivery {
                id,
                summary,
                bot_name,
                ..
            } = ev
            {
                if let Some(card) = drawer.components.iter().find(|c| &c.id == id) {
                    // The desktop thread drawer has no separate sender row
                    // for cards, so show the sender above the card.
                    if !card.bot_name.is_empty() {
                        body = body.push(
                            text(card.bot_name.as_str())
                                .size(t.type_.foot)
                                .font(semibold())
                                .color(color(t.palette.text2)),
                        );
                    }
                    body = body.push(frame_reply(
                        t,
                        drawer,
                        id,
                        (crate::cards::v0414::component_card_without_sender(
                            t,
                            card,
                            board_ui.get(id),
                            component_images,
                            card_width,
                        ))
                        .into(),
                    ));
                } else {
                    let bg = color(t.palette.surface);
                    let bd = color(t.palette.border);
                    let mut msg_col = column![].spacing(4.0);
                    if let Some(name) = bot_name.as_deref().filter(|n| !n.is_empty()) {
                        msg_col = msg_col.push(
                            text(name)
                                .size(t.type_.foot)
                                .font(semibold())
                                .color(color(t.palette.text2)),
                        );
                    }
                    msg_col = msg_col.push(
                        text(host_text(summary).into_owned())
                            .size(t.type_.body)
                            .color(color(t.palette.text)),
                    );
                    body = body.push(frame_reply(
                        t,
                        drawer,
                        id,
                        (container(msg_col).padding([8.0, 12.0]).width(Fill).style(
                            move |_: &IcedTheme| container::Style {
                                background: Some(bg.into()),
                                border: Border {
                                    color: bd,
                                    width: 1.0,
                                    radius: 10.0.into(),
                                },
                                ..Default::default()
                            },
                        ))
                        .into(),
                    ));
                }
                continue;
            }
            if let robroz_contract::Event::Message {
                id: reply_id,
                body: text_body,
                author_name,
                ..
            } = ev
            {
                // unchanged below
                let bg = color(t.palette.surface);
                let bd = color(t.palette.border);
                let mut msg_col = column![].spacing(4.0);
                if let Some(name) = author_name.as_deref().filter(|n| !n.is_empty()) {
                    msg_col = msg_col.push(
                        text(name)
                            .size(t.type_.foot)
                            .font(semibold())
                            .color(color(t.palette.text2)),
                    );
                }
                msg_col = msg_col.push(
                    text(text_body.as_str())
                        .size(t.type_.body)
                        .color(color(t.palette.text)),
                );
                body = body.push(frame_reply(
                    t,
                    drawer,
                    reply_id,
                    (container(msg_col).padding([8.0, 12.0]).width(Fill).style(
                        move |_: &IcedTheme| container::Style {
                            background: Some(bg.into()),
                            border: Border {
                                color: bd,
                                width: 1.0,
                                radius: 10.0.into(),
                            },
                            ..Default::default()
                        },
                    ))
                    .into(),
                ));
            }
        }
    }

    let mut list = scrollable(container(body).padding([8.0, 12.0]).width(Fill))
        .height(Fill)
        .width(Fill);
    if t.chrome.is_some() {
        list = list.id(THREAD_SCROLL);
    }

    let mut input = text_input(threads::COMPOSER_PLACEHOLDER.as_str(), &drawer.draft)
        .size(t.type_.body)
        .padding([8.0, 10.0]);
    if !drawer.sending {
        input = input
            .on_input(Action::ThreadDraftChanged)
            .on_submit(Action::ThreadSend);
    }
    let composer = container(
        row![
            input.width(Fill),
            btn(
                t,
                "↑".to_string(),
                Look::Primary,
                Leading::None,
                drawer.can_send().then_some(Action::ThreadSend),
            ),
        ]
        .spacing(8.0)
        .align_y(Alignment::Center)
        .width(Fill),
    )
    .padding([8.0, 12.0])
    .width(Fill);

    let composer: Element<'a, Action> = if t.chrome.is_some_and(|c| c.composer_send_inside) {
        let c = &t.chat;
        let can_send = drawer.can_send();
        let mut input = text_input(threads::COMPOSER_PLACEHOLDER.as_str(), &drawer.draft)
            .size(t.type_.body)
            .padding(Padding {
                top: 0.0,
                right: 8.0,
                bottom: 0.0,
                left: c.composer_pad_left,
            })
            .style(composer_input_style(*t))
            .width(Fill);
        if !drawer.sending {
            input = input
                .on_input(Action::ThreadDraftChanged)
                .on_submit(Action::ThreadSend);
        }
        let arrow = text("↑").size(16).color(faded(
            t.palette.on_accent,
            if can_send {
                1.0
            } else {
                c.composer_send_empty_opacity
            },
        ));
        let send = button(
            container(arrow)
                .width(Length::Fixed(c.composer_send))
                .height(Length::Fixed(c.composer_send))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .padding(0)
        .width(Length::Fixed(c.composer_send))
        .height(Length::Fixed(c.composer_send))
        .style(composer_send_style(*t, can_send))
        .on_press_maybe(can_send.then_some(Action::ThreadSend));
        let right = 8.0 + t.stroke.card;
        let vertical = 8.0 + t.stroke.card;
        let height = c.composer_height.max(
            c.composer_send
                .max(if narrow || t.narrow { 44.0 } else { 0.0 })
                + 2.0 * vertical,
        );
        let input_row = row![
            container(input)
                .width(Fill)
                .height(Fill)
                .align_y(Alignment::Center),
            send
        ]
        .spacing(0)
        .align_y(Alignment::Center)
        .height(Length::Fixed(height))
        .padding(Padding {
            top: vertical,
            right,
            bottom: vertical,
            left: 0.0,
        });
        container(
            container(input_row)
                .width(Fill)
                .style(composer_card_style(*t))
                .clip(true),
        )
        .padding([8.0, 12.0])
        .width(Fill)
        .into()
    } else {
        composer.into()
    };

    let bg = color(t.palette.surface);
    let bd = color(t.palette.border);
    container(
        column![header_bar, rule(t), list, rule(t), composer]
            .height(Fill)
            .width(Fill),
    )
    .height(Fill)
    .width(Fill)
    .style(move |_: &IcedTheme| container::Style {
        background: Some(bg.into()),
        border: Border {
            color: bd,
            width: if narrow { 0.0 } else { 1.0 },
            ..Default::default()
        },
        ..Default::default()
    })
    .into()
}

pub fn tasks_panel<'a>(t: &Skin, book: &'a TasksBook, titled: bool) -> Element<'a, Action> {
    let mut root = column![].spacing(12.0).width(Fill);
    if titled {
        root = root.push(
            text(tasks::TITLE)
                .size(t.type_.bot)
                .font(bold())
                .color(color(t.palette.text)),
        );
    }

    let mut tabs = row![].spacing(4.0).align_y(Alignment::Center);
    for tab in TaskFilter::ALL_TABS {
        let active = book.filter == tab;
        let count = book.count_for(tab);
        let label = if count > 0 && tab != TaskFilter::All {
            format!("{} ({count})", tab.label().as_str())
        } else {
            tab.label().as_str().to_string()
        };
        tabs = tabs.push(
            button(text(label).size(t.type_.foot).font(if active {
                semibold()
            } else {
                Font::DEFAULT
            }))
            .padding([5.0, 10.0])
            .style(segment_button_style(*t, active))
            .on_press(Action::TasksFilter(tab)),
        );
    }
    let pill_bg = color(t.palette.sunken);
    let pill_bd = color(t.palette.border);
    let filter_bar = row![
        container(tabs)
            .padding(3.0)
            .style(move |_: &IcedTheme| container::Style {
                background: Some(pill_bg.into()),
                border: Border {
                    color: pill_bd,
                    width: 1.0,
                    radius: 999.0.into(),
                },
                ..Default::default()
            }),
        Space::new().width(Fill),
        btn(
            t,
            tasks::REFRESH.into(),
            Look::Secondary,
            Leading::None,
            (!book.loading).then_some(Action::TasksRefresh),
        ),
    ]
    .spacing(8.0)
    .align_y(Alignment::Center)
    .width(Fill);
    root = root.push(filter_bar.wrap());

    if let Some(err) = book.error.as_deref() {
        root = root.push(inline_note(t, err));
    }

    let shown = book.visible_tasks();
    if shown.is_empty() {
        let msg = if book.tasks.is_empty() {
            tasks::EMPTY
        } else {
            tasks::EMPTY_FILTER
        };
        root = root.push(
            container(
                text(msg)
                    .size(t.type_.empty_hint)
                    .color(color(t.palette.text2)),
            )
            .padding([16.0, 4.0]),
        );
    } else {
        let mut list = column![].spacing(8.0).width(Fill);
        for task in shown {
            let canceled_label =
                crate::cards::v0411::canceled_task_label(task.canceled_reason.as_deref());
            let is_blocked =
                canceled_label.is_none() && task.state == robroz_contract::TaskState::Blocked;
            let dot = if canceled_label.is_some() {
                Dot::Void
            } else {
                match task.state {
                    robroz_contract::TaskState::Blocked => Dot::Stuck,
                    robroz_contract::TaskState::Running => Dot::Waiting,
                    robroz_contract::TaskState::Queued => Dot::Void,
                    robroz_contract::TaskState::Done => Dot::Done,
                }
            };
            let title = TasksBook::title_snippet(&task.prompt);
            let row_content = row![
                status_dot(t, dot),
                column![
                    text(title)
                        .size(t.type_.body)
                        .font(if is_blocked {
                            semibold()
                        } else {
                            Font::DEFAULT
                        })
                        .color(color(if canceled_label.is_some() {
                            t.palette.text3
                        } else {
                            t.palette.text
                        })),
                    {
                        let mut meta = row![
                            text(task.group_name.as_str())
                                .size(t.type_.foot)
                                .color(color(if is_blocked {
                                    t.palette.accent
                                } else {
                                    t.palette.text2
                                })),
                            text(task.assignee_bot_name.as_str())
                                .size(t.type_.foot)
                                .color(color(t.palette.text3)),
                        ]
                        .spacing(8.0)
                        .align_y(Alignment::Center);
                        if let Some(lbl) = canceled_label {
                            meta = meta.push(tag(t, lbl, t.palette.text3));
                        }
                        meta
                    },
                ]
                .spacing(2.0)
                .width(Fill),
                text(tasks::OPEN_HINT)
                    .size(t.type_.foot)
                    .color(color(t.palette.text3)),
            ]
            .spacing(10.0)
            .align_y(Alignment::Center)
            .width(Fill);

            let bg = color(if is_blocked {
                t.palette.sunken
            } else {
                t.palette.surface
            });
            let bd = color(if is_blocked {
                t.palette.accent
            } else {
                t.palette.border
            });
            let bd_hover = color(t.palette.border2);
            let card_btn = button(row_content)
                .padding([10.0, 12.0])
                .width(Fill)
                .style(move |_: &IcedTheme, status| {
                    let mut style = button::Style {
                        background: Some(bg.into()),
                        border: Border {
                            color: bd,
                            width: if is_blocked { 1.5 } else { 1.0 },
                            radius: 10.0.into(),
                        },
                        ..Default::default()
                    };
                    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                        style.border.color = if is_blocked { bd } else { bd_hover };
                    }
                    style
                })
                .on_press(Action::TaskOpenDeepLink {
                    deep_link: task.deep_link.clone(),
                });
            list = list.push(card_btn);
        }
        root = root.push(list);
    }

    scrollable(container(root).padding([12.0, 16.0]).width(Fill))
        .height(Fill)
        .width(Fill)
        .into()
}

pub fn about_panel<'a>(
    t: &Skin,
    book: &'a Book,
    draft: &'a text_editor::Content,
    width: f32,
) -> Element<'a, Action> {
    let m = t.metrics;
    let busy = book.busy;
    let narrow = width < 560.0;
    let sections = book.about();
    let pad = Padding::from([m.row_pad_h * 0.75, m.row_pad_h]);

    // The box shared by the add form and an open edit: input, 「这条 N 字」,
    // 取消 and 保存, and the refusal under the input.
    let editor = |_draft: &'a str,
                  _on_input: fn(String) -> Action,
                  on_submit: Action,
                  can_save: bool,
                  on_cancel: Action,
                  note: Option<&'a str>|
     -> Element<'a, Action> {
        let n = about::char_count(_draft.trim());
        let over = n > about::ENTRY_MAX;
        let refused = note.is_some();
        let base = field_input_style(*t);
        let ink = amber_ink(t);
        // About 5 lines tall; longer drafts scroll inside the box.
        let line = t.type_.body_line;
        let mut input = text_editor(draft)
            .placeholder(about::NEW_PLACEHOLDER.as_str())
            .size(t.type_.body)
            .line_height(LineHeight::Absolute(Pixels(line)))
            .padding(Padding::from([8.0, 10.0]))
            .height(Length::Fixed(line * 5.0 + 16.0))
            .style(move |theme, status| {
                let field = base(
                    theme,
                    match status {
                        text_editor::Status::Focused { .. } => {
                            text_input::Status::Focused { is_hovered: false }
                        }
                        text_editor::Status::Hovered => text_input::Status::Hovered,
                        text_editor::Status::Active | text_editor::Status::Disabled => {
                            text_input::Status::Active
                        }
                    },
                );
                text_editor::Style {
                    background: field.background,
                    border: if refused {
                        Border {
                            color: color(ink),
                            ..field.border
                        }
                    } else {
                        field.border
                    },
                    placeholder: field.placeholder,
                    value: field.value,
                    selection: field.selection,
                }
            });
        if !busy {
            input = input.on_action(Action::AboutEditor);
        }
        let mut col = column![input].spacing(8);
        if let Some(note) = note {
            col = col.push(amber_note(t, note.to_string()));
        }
        let count = text(Key::AboutEntryChars.fill(&[&n]))
            .size(t.type_.foot)
            .font(if over { semibold() } else { regular() })
            .color(color(if over { amber_ink(t) } else { t.palette.text3 }));
        col = col.push(
            row![
                count,
                space::horizontal(),
                btn(
                    t,
                    about::CANCEL.into(),
                    Look::Secondary,
                    Leading::None,
                    (!busy).then_some(on_cancel)
                ),
                btn(
                    t,
                    about::SAVE.into(),
                    Look::Primary,
                    Leading::None,
                    can_save.then_some(on_submit)
                ),
            ]
            .spacing(t.controls.button_gap)
            .align_y(Alignment::Center),
        );
        container(col).padding(pad).width(Fill).into()
    };

    // One entry row: text, optional raw-scope tag, 编辑 / 删除.
    let entry = |mem: &'a robroz_contract::Memory,
                 label: Option<&'a str>,
                 unreadable: bool|
     -> Element<'a, Action> {
        if let Some((_, draft)) = book.editing.as_ref().filter(|(id, _)| *id == mem.id) {
            return editor(
                draft,
                |text| Action::MemoryEditText { text },
                Action::MemoryEditSave,
                book.can_save_edit(),
                Action::MemoryEditCancel,
                book.note_for(&mem.id),
            );
        }
        let asking = book.confirm_forget.as_deref() == Some(mem.id.as_str());
        let body = text(mem.text.as_str())
            .size(t.type_.body)
            .line_height(LineHeight::Absolute(Pixels(t.type_.body_line)))
            .color(color(t.palette.text))
            .width(Fill);
        let confirm_actions = || -> Element<'a, Action> {
            row![
                about_action(
                    t,
                    about::CANCEL.into(),
                    t.palette.text2,
                    (!busy).then_some(Action::MemoryForgetCancel)
                ),
                amber_outline_button(
                    t,
                    about::DELETE.into(),
                    (!busy).then_some(Action::MemoryForgetConfirm)
                ),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        };
        let actions: Element<'a, Action> = if asking {
            confirm_actions()
        } else {
            row![
                about_action(
                    t,
                    about::EDIT.into(),
                    t.palette.text2,
                    (!busy).then(|| Action::MemoryEdit { id: mem.id.clone() })
                ),
                about_action(
                    t,
                    about::DELETE.into(),
                    t.palette.text2,
                    (!busy).then(|| Action::MemoryForgetAsk { id: mem.id.clone() })
                ),
            ]
            .spacing(0)
            .align_y(Alignment::Center)
            .into()
        };
        let mut col = if asking && narrow {
            // Mobile delete confirm: text, prompt, then 取消 / 删除 on their own row.
            column![
                body,
                text(book.delete_ask_for(&mem.id))
                    .size(t.type_.foot)
                    .color(color(t.palette.text2)),
                row![space::horizontal(), confirm_actions()],
            ]
            .spacing(6)
        } else {
            column![row![body, actions].spacing(12).align_y(Alignment::Center)].spacing(6)
        };
        if let Some(label) = label {
            col = col.push(scope_chip(t, label));
        }
        if unreadable {
            col = col.push(
                text(about::UNREADABLE)
                    .size(t.type_.foot)
                    .color(color(t.palette.text3)),
            );
        }
        if asking && !narrow {
            col = col.push(
                text(book.delete_ask_for(&mem.id))
                    .size(t.type_.foot)
                    .color(color(t.palette.text2)),
            );
        }
        if let Some(note) = book.note_for(&mem.id) {
            col = col.push(amber_note(t, note.to_string()));
        }
        container(col).padding(pad).width(Fill).into()
    };

    // 「等你确认」: an old profile entry the person has not answered yet.
    let pending_row = |mem: &'a robroz_contract::Memory| -> Element<'a, Action> {
        let tone = amber(t);
        let ink = amber_ink(t);
        let mut col = column![
            text(about::PENDING_TAG)
                .size(t.type_.foot)
                .font(semibold())
                .color(color(ink)),
            text(mem.text.as_str())
                .size(t.type_.body)
                .line_height(LineHeight::Absolute(Pixels(t.type_.body_line)))
                .color(color(t.palette.text)),
        ]
        .spacing(4);
        if mem.confirm_id.is_some() {
            col = col.push(
                text(about::PENDING_HINT)
                    .size(t.type_.foot)
                    .color(color(ink)),
            );
            col = col.push(
                row![
                    btn(
                        t,
                        about::PENDING_NO.into(),
                        Look::Secondary,
                        Leading::None,
                        (!busy).then(|| Action::MemoryDecide {
                            id: mem.id.clone(),
                            keep: false,
                        })
                    ),
                    btn(
                        t,
                        about::PENDING_KEEP.into(),
                        Look::Primary,
                        Leading::None,
                        (!busy).then(|| Action::MemoryDecide {
                            id: mem.id.clone(),
                            keep: true,
                        })
                    ),
                ]
                .spacing(t.controls.button_gap),
            );
        }
        if let Some(note) = book.note_for(&mem.id) {
            col = col.push(amber_note(t, note.to_string()));
        }
        let tinted = Color {
            a: 0.10,
            ..color(tone)
        };
        container(col)
            .padding(pad)
            .width(Fill)
            .style(move |_| container::Style {
                background: Some(tinted.into()),
                ..container::Style::default()
            })
            .into()
    };

    let add_form = |shared: bool| -> Option<Element<'a, Action>> {
        if book.adding_shared() != Some(shared) {
            return None;
        }
        let new = book.adding.as_ref()?;
        Some(editor(
            &new.text,
            |text| Action::MemoryAddText { text },
            Action::MemoryAddSave,
            book.can_add(),
            Action::MemoryAddClose,
            book.add_note.as_deref(),
        ))
    };
    let add_open =
        |shared: bool| (!busy && book.adding.is_none()).then_some(Action::AboutAddOpen { shared });

    // 我的资料
    let mut rows: Vec<Element<'a, Action>> = Vec::new();
    rows.extend(add_form(false));
    rows.extend(sections.pending.iter().map(|mem| pending_row(mem)));
    rows.extend(sections.profile.iter().map(|mem| entry(mem, None, false)));
    let profile_body = if rows.is_empty() {
        about_card(t, vec![about_empty(t, about::EMPTY_PROFILE.as_str())])
    } else {
        about_card(t, rows)
    };
    let profile = about_section(
        t,
        about::PROFILE_TITLE.as_str(),
        about::PROFILE_DESC.as_str(),
        None,
        add_open(false),
        Some(about_meter(t, book.profile_usage(), narrow)),
        profile_body,
    );

    // 所有 bro 都记得
    let mut rows: Vec<Element<'a, Action>> = Vec::new();
    rows.extend(add_form(true));
    rows.extend(
        sections
            .shared
            .iter()
            .map(|row| entry(row.memory, row.label, row.unreadable())),
    );
    let shared_body = if rows.is_empty() {
        about_card(t, vec![about_empty(t, about::EMPTY_SHARED.as_str())])
    } else {
        about_card(t, rows)
    };
    let shared = about_section(
        t,
        about::SHARED_TITLE.as_str(),
        about::SHARED_DESC.as_str(),
        Some(Key::AboutSharedCount.fill(&[&sections.shared.len()])),
        add_open(true),
        None,
        shared_body,
    );

    let mut page = column![].spacing(24).width(Fill);
    page = page.push(
        text(about::LEAD)
            .size(t.type_.foot)
            .color(color(t.palette.text3)),
    );
    if let Some(note) = &book.note {
        page = page.push(
            text(note.as_str())
                .size(t.type_.foot)
                .color(color(t.palette.text2)),
        );
    }
    page.push(profile).push(shared).into()
}

// ---------- 技能 page ----------

/// The 技能 page: same grouping as the 记忆 page, plus a 3-line
/// instruction, edit of title and instruction, a confirm before 删除,
/// and a per-group enable toggle on kept entries.
pub fn skills_panel<'a>(
    t: &Skin,
    book: &'a SkillBook,
    now: i64,
    width: f32,
    titled: bool,
) -> Element<'a, Action> {
    let m = t.metrics;
    let busy = book.busy;
    let mut head = if titled {
        row![text(skills::TITLE)
            .size(t.type_.list_title)
            .font(bold())
            .color(color(t.palette.text))]
        .spacing(t.controls.button_gap)
        .align_y(Alignment::Center)
    } else {
        row![]
            .spacing(t.controls.button_gap)
            .align_y(Alignment::Center)
    };
    if titled && !book.skills.is_empty() {
        head = head.push(
            text(book.skills.len().to_string())
                .size(t.type_.list_count)
                .color(color(t.palette.text3)),
        );
    }
    head = head.push(space::horizontal());
    if book.adding.is_none() {
        head = head.push(btn(
            t,
            skills::ADD.into(),
            Look::Secondary,
            Leading::None,
            (!busy).then_some(Action::SkillAddOpen),
        ));
    }
    let mut col = if titled || book.adding.is_none() {
        column![
            container(head)
                .height(Length::Fixed(m.panel_head_height))
                .padding(Padding::from([0.0, m.row_pad_h]))
                .align_y(Alignment::Center),
            divider(t, 0.0),
        ]
    } else {
        column![]
    };
    let pad = Padding::from([m.row_pad_h * 0.75, m.row_pad_h]);

    if let Some(note) = &book.note {
        col = col.push(
            container(
                text(note.as_str())
                    .size(t.type_.foot)
                    .color(color(t.palette.text2)),
            )
            .padding(Padding::from([8.0, m.row_pad_h])),
        );
    }

    if let Some(new) = &book.adding {
        let mut slug = text_input(skills::SLUG_PLACEHOLDER.as_str(), &new.slug)
            .size(t.type_.body)
            .padding(Padding::from([8.0, 10.0]));
        let mut title = text_input(skills::TITLE_PLACEHOLDER.as_str(), &new.title)
            .size(t.type_.body)
            .padding(Padding::from([8.0, 10.0]));
        let mut instruction =
            text_input(skills::INSTRUCTION_PLACEHOLDER.as_str(), &new.instruction)
                .size(t.type_.body)
                .padding(Padding::from([8.0, 10.0]));
        if !busy {
            slug = slug.on_input(|text| Action::SkillAddSlug { text });
            title = title.on_input(|text| Action::SkillAddTitle { text });
            instruction = instruction
                .on_input(|text| Action::SkillAddInstruction { text })
                .on_submit(Action::SkillAddSave);
        }
        let mut scopes = row![].spacing(t.controls.button_gap);
        for (scope, label) in book.scope_choices() {
            let look = if new.scope.as_deref() == Some(scope.as_str()) {
                Look::Selected
            } else {
                Look::Secondary
            };
            scopes = scopes.push(btn(
                t,
                label,
                look,
                Leading::None,
                Some(Action::SkillAddScope { scope }),
            ));
        }
        let can_save = book.can_add();
        let mut form = column![slug, title, instruction, scopes.wrap()].spacing(m.head_gap);
        if let Some(hint) = book.add_scope_hint() {
            form = form.push(text(hint).size(t.type_.foot).color(color(t.palette.text3)));
        }
        if let Some(note) = &book.add_note {
            form = form.push(inline_note(t, note));
        }
        col = col.push(
            container(
                column![
                    form,
                    row![
                        btn(
                            t,
                            skills::SAVE.into(),
                            Look::Primary,
                            Leading::None,
                            can_save.then_some(Action::SkillAddSave)
                        ),
                        btn(
                            t,
                            skills::CANCEL.into(),
                            Look::Secondary,
                            Leading::None,
                            (!busy).then_some(Action::SkillAddClose)
                        ),
                    ]
                    .spacing(t.controls.button_gap),
                ]
                .spacing(m.head_gap),
            )
            .padding(pad),
        );
        col = col.push(divider(t, 0.0));
    }

    if book.loaded && book.is_empty() {
        let rings = Rings {
            color: color(t.palette.text3),
            radius: m.empty_ring_r,
            stroke: m.empty_ring_stroke,
        };
        let size = rings.size();
        col = col.push(
            container(
                column![
                    canvas(rings).width(size.width).height(size.height),
                    gap(m.head_gap),
                    text(skills::EMPTY_TITLE)
                        .size(t.type_.empty_title)
                        .font(bold())
                        .color(color(t.palette.text2)),
                    gap(m.dot_gap),
                    text(skills::EMPTY_HINT)
                        .size(t.type_.empty_hint)
                        .color(color(t.palette.text3)),
                ]
                .align_x(Alignment::Center),
            )
            .width(Fill)
            .height(Length::Fixed(m.empty_height))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        );
    }

    let inner = (width - 2.0 * (t.controls.card_pad_h + t.stroke.card)).max(80.0);
    let cols = (inner / (t.type_.body * t.type_.unit_width)).max(8.0) as usize;

    let entry = |skill: &'a robroz_contract::Skill, pending: bool| -> Element<'a, Action> {
        let mut top = row![
            text(skill.title.as_str())
                .size(t.type_.body)
                .font(bold())
                .color(color(t.palette.text)),
            mono(t, &skill.slug),
        ]
        .spacing(m.row_time_gap)
        .align_y(Alignment::Center);
        if pending {
            top = top.push(tag(t, skills::PENDING_TAG.as_str(), t.palette.accent));
        }
        top = top.push(space::horizontal());
        if book.just_saved.as_deref() == Some(skill.slug.as_str()) {
            top = top.push(
                text(skills::SAVED)
                    .size(t.type_.row_time)
                    .color(color(t.palette.text2)),
            );
        }
        top = top.push(
            text(skills::updated_text(&skill.updated_at, now))
                .size(t.type_.row_time)
                .color(color(t.palette.text3)),
        );
        let editing = book.editing.as_ref().filter(|e| e.slug == skill.slug);
        let asking = book.confirm_delete.as_deref() == Some(skill.slug.as_str());
        let body: Element<'a, Action> = match editing {
            Some(edit) => {
                let mut title = text_input(skills::TITLE_PLACEHOLDER.as_str(), &edit.title)
                    .size(t.type_.body)
                    .padding(Padding::from([6.0, 8.0]));
                let mut instruction =
                    text_input(skills::INSTRUCTION_PLACEHOLDER.as_str(), &edit.instruction)
                        .size(t.type_.body)
                        .padding(Padding::from([6.0, 8.0]));
                if !busy {
                    title = title.on_input(|text| Action::SkillEditTitle { text });
                    instruction = instruction
                        .on_input(|text| Action::SkillEditInstruction { text })
                        .on_submit(Action::SkillEditSave);
                }
                column![title, instruction].spacing(m.dot_gap).into()
            }
            None => {
                let cut = status::clamp_lines(&skill.instruction, cols, skills::INSTRUCTION_LINES);
                let long = cut.ends_with('…');
                let open = book.open.contains(&skill.slug);
                let shown = if open || !long {
                    skill.instruction.clone()
                } else {
                    cut
                };
                let mut body = column![text(shown)
                    .size(t.type_.body)
                    .line_height(LineHeight::Absolute(Pixels(t.type_.body_line)))
                    .color(color(t.palette.text))
                    .width(Fill)]
                .spacing(m.dot_gap);
                if long {
                    body = body.push(btn(
                        t,
                        if open {
                            confirm::SHOW_LESS
                        } else {
                            confirm::SHOW_ALL
                        }
                        .into(),
                        Look::Secondary,
                        Leading::None,
                        Some(Action::SkillToggleInstruction {
                            slug: skill.slug.clone(),
                        }),
                    ));
                }
                body.into()
            }
        };
        let actions: Element<'a, Action> = if pending {
            match &skill.confirm_id {
                Some(_) => row![
                    btn(
                        t,
                        confirm::SAVE.into(),
                        Look::Primary,
                        Leading::None,
                        (!busy).then(|| Action::SkillDecide {
                            slug: skill.slug.clone(),
                            keep: true,
                        })
                    ),
                    btn(
                        t,
                        confirm::DROP.into(),
                        if busy {
                            Look::Disabled
                        } else {
                            Look::Secondary
                        },
                        Leading::None,
                        (!busy).then(|| Action::SkillDecide {
                            slug: skill.slug.clone(),
                            keep: false,
                        })
                    ),
                ]
                .spacing(t.controls.button_gap)
                .into(),
                None => Space::new().height(Length::Fixed(0.0)).into(),
            }
        } else if editing.is_some() {
            row![
                btn(
                    t,
                    skills::SAVE.into(),
                    Look::Primary,
                    Leading::None,
                    book.can_save_edit().then_some(Action::SkillEditSave)
                ),
                btn(
                    t,
                    skills::CANCEL.into(),
                    Look::Secondary,
                    Leading::None,
                    (!busy).then_some(Action::SkillEditCancel)
                ),
            ]
            .spacing(t.controls.button_gap)
            .into()
        } else if asking {
            row![
                text(skills::DELETE_ASK)
                    .size(t.type_.foot)
                    .color(color(t.palette.text2)),
                space::horizontal(),
                btn(
                    t,
                    skills::DELETE.into(),
                    Look::Primary,
                    Leading::None,
                    (!busy).then_some(Action::SkillDeleteConfirm)
                ),
                btn(
                    t,
                    skills::CANCEL.into(),
                    Look::Secondary,
                    Leading::None,
                    (!busy).then_some(Action::SkillDeleteCancel)
                ),
            ]
            .spacing(t.controls.button_gap)
            .align_y(Alignment::Center)
            .into()
        } else {
            row![
                btn(
                    t,
                    skills::EDIT.into(),
                    Look::Secondary,
                    Leading::None,
                    (!busy).then_some(Action::SkillEdit {
                        slug: skill.slug.clone()
                    })
                ),
                btn(
                    t,
                    skills::DELETE.into(),
                    Look::Secondary,
                    Leading::None,
                    (!busy).then_some(Action::SkillDeleteAsk {
                        slug: skill.slug.clone()
                    })
                ),
            ]
            .spacing(t.controls.button_gap)
            .into()
        };
        let mut entry_col = column![top, body, actions].spacing(m.dot_gap + 2.0);
        if !pending && editing.is_none() && !asking && !book.chats.is_empty() {
            let mut toggles = row![text(skills::GROUP_ENABLE)
                .size(t.type_.foot)
                .color(color(t.palette.text3))]
            .spacing(t.controls.button_gap)
            .align_y(Alignment::Center);
            for (group, name) in &book.chats {
                let load = book.group_load_state(group);
                let known = (load == skills::GroupLoad::Ready)
                    .then(|| book.enable_state(group, &skill.slug).known())
                    .flatten();
                let hint = match load {
                    skills::GroupLoad::Failed => Some(skills::LOAD_FAILED),
                    skills::GroupLoad::Ready if known.is_some() => None,
                    _ => Some(skills::LOADING),
                };
                let (track_on, track_off, knob) = if known.is_some() {
                    (
                        color(t.palette.accent),
                        color(t.palette.toggle_off),
                        color(t.palette.knob),
                    )
                } else {
                    let grey = color(t.palette.text3);
                    (grey, grey, color(t.palette.surface))
                };
                let toggle = hit_area(
                    t,
                    canvas(Toggle {
                        on: known.unwrap_or(false),
                        track_on,
                        track_off,
                        knob,
                        knob_size: t.controls.knob,
                    })
                    .width(t.controls.switch_w)
                    .height(t.controls.switch_h)
                    .into(),
                    Some(t.controls.switch_w),
                    t.controls.switch_h,
                    known.and_then(|_| {
                        (!busy).then(|| Action::SkillToggleGroup {
                            slug: skill.slug.clone(),
                            group: group.clone(),
                        })
                    }),
                );
                let mut cell = row![
                    text(name.as_str())
                        .size(t.type_.foot)
                        .color(color(t.palette.text2)),
                    toggle,
                ]
                .spacing(m.dot_gap)
                .align_y(Alignment::Center);
                if let Some(hint) = hint {
                    cell = cell.push(text(hint).size(t.type_.foot).color(color(t.palette.text3)));
                }
                toggles = toggles.push(cell);
            }
            entry_col = entry_col.push(toggles.wrap());
        }
        if !pending && editing.is_none() && !asking {
            let scripts = book.scripts_for(&skill.slug);
            let adding_here = book
                .adding_script
                .as_ref()
                .filter(|d| d.skill_slug == skill.slug);
            let mut scripts_head = row![
                text(skills::SCRIPTS_HEAD)
                    .size(t.type_.foot)
                    .color(color(t.palette.text3)),
                text(format!(
                    "{}/{}",
                    scripts.len(),
                    robroz_contract::SKILL_SCRIPTS_PER_SKILL_MAX
                ))
                .font(monospace_font())
                .size(t.type_.foot)
                .color(color(t.palette.text3)),
                space::horizontal(),
            ]
            .spacing(m.dot_gap)
            .align_y(Alignment::Center);
            if adding_here.is_none() && scripts.len() < robroz_contract::SKILL_SCRIPTS_PER_SKILL_MAX
            {
                scripts_head = scripts_head.push(btn(
                    t,
                    skills::SCRIPTS_ADD.into(),
                    Look::Secondary,
                    Leading::None,
                    (!busy).then(|| Action::SkillScriptAddOpen {
                        slug: skill.slug.clone(),
                    }),
                ));
            }
            let mut scripts_box = column![scripts_head].spacing(6.0);
            if scripts.is_empty() && adding_here.is_none() {
                scripts_box = scripts_box.push(
                    text(skills::SCRIPTS_EMPTY)
                        .size(t.type_.foot)
                        .color(color(t.palette.text3)),
                );
            }
            for sc in scripts {
                let asking_sc = book
                    .confirm_delete_script
                    .as_ref()
                    .is_some_and(|(s, n)| s == &skill.slug && n == &sc.name);
                let copied_here = book
                    .copied_sha256
                    .as_ref()
                    .is_some_and(|(s, n)| s == &skill.slug && n == &sc.name);
                let sha_label = if copied_here {
                    skills::SCRIPTS_COPIED_SHA.as_str().to_string()
                } else {
                    skills::short_sha256(&sc.sha256).to_string()
                };
                let sha_btn = btn(
                    t,
                    sha_label,
                    if copied_here {
                        Look::Selected
                    } else {
                        Look::Secondary
                    },
                    Leading::None,
                    (!busy).then(|| Action::SkillScriptCopySha {
                        slug: skill.slug.clone(),
                        name: sc.name.clone(),
                        sha256: sc.sha256.clone(),
                    }),
                );
                let rt_badge = container(
                    text(sc.runtime.to_string())
                        .font(monospace_font())
                        .size(t.type_.foot)
                        .color(color(t.palette.text2)),
                )
                .padding([1.0, 6.0])
                .style({
                    let bg = color(t.palette.sunken);
                    let bd = color(t.palette.border);
                    move |_: &iced::Theme| container::Style {
                        background: Some(bg.into()),
                        border: iced::Border {
                            color: bd,
                            width: 1.0,
                            radius: 999.0.into(),
                        },
                        ..Default::default()
                    }
                });
                let mut sc_row = row![
                    text(sc.name.as_str())
                        .font(monospace_font())
                        .size(t.type_.mono)
                        .color(color(t.palette.text)),
                    rt_badge,
                    text(skills::format_script_size(sc.size_bytes))
                        .font(monospace_font())
                        .size(t.type_.foot)
                        .color(color(t.palette.text3)),
                    sha_btn,
                    space::horizontal(),
                ]
                .spacing(m.dot_gap + 2.0)
                .align_y(Alignment::Center);
                if asking_sc {
                    sc_row = sc_row
                        .push(
                            text(skills::SCRIPTS_DELETE_ASK)
                                .size(t.type_.foot)
                                .color(color(t.palette.text2)),
                        )
                        .push(btn(
                            t,
                            skills::DELETE.into(),
                            Look::Primary,
                            Leading::None,
                            (!busy).then_some(Action::SkillScriptDeleteConfirm),
                        ))
                        .push(btn(
                            t,
                            skills::CANCEL.into(),
                            Look::Secondary,
                            Leading::None,
                            (!busy).then_some(Action::SkillScriptDeleteCancel),
                        ));
                } else {
                    sc_row = sc_row.push(btn(
                        t,
                        skills::DELETE.into(),
                        Look::Secondary,
                        Leading::None,
                        (!busy).then(|| Action::SkillScriptDeleteAsk {
                            slug: skill.slug.clone(),
                            name: sc.name.clone(),
                        }),
                    ));
                }
                scripts_box = scripts_box.push(sc_row.wrap());
            }
            if let Some(draft) = adding_here {
                let mut name_in =
                    text_input(skills::SCRIPTS_NAME_PLACEHOLDER.as_str(), &draft.name)
                        .size(t.type_.body)
                        .padding([8.0, 10.0]);
                let mut content_in =
                    text_input(skills::SCRIPTS_CONTENT_PLACEHOLDER.as_str(), &draft.content)
                        .size(t.type_.mono)
                        .padding([8.0, 10.0]);
                if !busy {
                    name_in = name_in.on_input(|text| Action::SkillScriptAddName { text });
                    content_in = content_in
                        .on_input(|text| Action::SkillScriptAddContent { text })
                        .on_submit(Action::SkillScriptAddSave);
                }
                let mut rt_row = row![].spacing(m.dot_gap).align_y(Alignment::Center);
                for rt in [
                    robroz_contract::SkillScriptRuntime::Sh,
                    robroz_contract::SkillScriptRuntime::Python,
                    robroz_contract::SkillScriptRuntime::Node,
                ] {
                    let chosen = draft.runtime == rt;
                    rt_row = rt_row.push(btn(
                        t,
                        rt.to_string(),
                        if chosen {
                            Look::Selected
                        } else {
                            Look::Secondary
                        },
                        Leading::None,
                        (!busy).then(|| Action::SkillScriptAddRuntime { runtime: rt }),
                    ));
                }
                let mut form = column![name_in, rt_row, content_in].spacing(6.0);
                if let Some(problem) = book.script_problem(draft) {
                    if !draft.name.is_empty() || !draft.content.is_empty() {
                        form = form.push(
                            text(problem)
                                .size(t.type_.foot)
                                .color(color(t.palette.text3)),
                        );
                    }
                }
                form = form.push(
                    row![
                        btn(
                            t,
                            skills::SAVE.into(),
                            Look::Primary,
                            Leading::None,
                            book.can_save_script().then_some(Action::SkillScriptAddSave),
                        ),
                        btn(
                            t,
                            skills::CANCEL.into(),
                            Look::Secondary,
                            Leading::None,
                            (!busy).then_some(Action::SkillScriptAddClose),
                        ),
                    ]
                    .spacing(t.controls.button_gap),
                );
                let bg = color(t.palette.sunken);
                let bd = color(t.palette.border);
                scripts_box = scripts_box.push(container(form).padding(10.0).style(
                    move |_: &iced::Theme| container::Style {
                        background: Some(bg.into()),
                        border: iced::Border {
                            color: bd,
                            width: 1.0,
                            radius: 8.0.into(),
                        },
                        ..Default::default()
                    },
                ));
            }
            entry_col = entry_col.push(scripts_box);
        }
        if let Some(note) = book.note_for(&skill.slug) {
            entry_col = entry_col.push(inline_note(t, note));
        }
        container(entry_col).padding(pad).width(Fill).into()
    };

    for (gi, group) in book.groups().into_iter().enumerate() {
        if gi > 0 {
            col = col.push(divider(t, 0.0));
        }
        col = col.push(
            container(
                text(group.title.clone())
                    .size(t.type_.row_name)
                    .font(bold())
                    .color(color(t.palette.text)),
            )
            .padding(Padding::from([m.row_pad_h * 0.75, m.row_pad_h])),
        );
        let sub = |label: &'static str, n: usize| -> Element<'a, Action> {
            container(
                text(format!("{label} {n}"))
                    .size(t.type_.foot)
                    .color(color(t.palette.text3)),
            )
            .padding(Padding::from([0.0, m.row_pad_h]))
            .into()
        };
        for (label, n) in group.heads() {
            if label == skills::KEPT_HEAD {
                if !group.pending.is_empty() {
                    col = col.push(divider(t, m.row_pad_h));
                    col = col.push(gap(m.dot_gap));
                }
                col = col.push(sub(label, n));
                break;
            }
            col = col.push(sub(label, n));
            for (i, skill) in group.pending.iter().enumerate() {
                if i > 0 {
                    col = col.push(divider(t, m.row_pad_h));
                }
                col = col.push(entry(skill, true));
            }
        }
        for (i, skill) in group.kept.iter().enumerate() {
            if i > 0 {
                col = col.push(divider(t, m.row_pad_h));
            }
            col = col.push(entry(skill, false));
        }
    }

    let tt = *t;
    container(col)
        .width(Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(color(tt.palette.surface).into()),
            text_color: Some(color(tt.palette.text)),
            border: Border::default()
                .width(tt.stroke.card)
                .color(color(tt.palette.border))
                .rounded(tt.radii.panel),
            shadow: shadow(&tt),
            ..container::Style::default()
        })
        .into()
}

// ---------- MCP page ----------

/// Count and Add for the Settings title row (right of ‹ MCP), so they
/// do not sit on a second, empty-left row. Phone: count only; no Add.
pub fn mcp_title_trailing<'a>(t: &Skin, book: &'a McpBook) -> Element<'a, Action> {
    mcp_title_actions(t, book)
}

fn mcp_title_actions<'a>(t: &Skin, book: &'a McpBook) -> Element<'a, Action> {
    let mut actions = row![]
        .spacing(t.controls.button_gap)
        .align_y(Alignment::Center);
    let connected = book.connected_count();
    if connected > 0 {
        actions = actions.push(
            text(mcp::connected_count_text(connected))
                .size(robroz_tokens::mcp::COUNT_TEXT)
                .color(color(t.palette.text2)),
        );
    }
    // Phone is view-only. A narrow desktop window still shows Add.
    if book.form.is_none() && mcp::can_edit(t) {
        actions = actions.push(btn(
            t,
            mcp::ADD.into(),
            Look::Secondary,
            Leading::None,
            (!book.busy).then_some(Action::McpAddOpen),
        ));
    }
    actions.into()
}

fn mcp_title_row<'a>(t: &Skin, book: &'a McpBook, titled: bool) -> Element<'a, Action> {
    let mut head = if titled {
        row![text(mcp::TITLE)
            .size(t.type_.list_title)
            .font(bold())
            .color(color(t.palette.text))]
        .spacing(t.controls.button_gap)
        .align_y(Alignment::Center)
    } else {
        row![]
            .spacing(t.controls.button_gap)
            .align_y(Alignment::Center)
    };
    head = head.push(space::horizontal());
    head = head.push(mcp_title_actions(t, book));
    head.into()
}

/// The MCP page: a list of servers, each with Connect or a Connected
/// status, plus a form to add or edit one, a tool list, and per-group toggles.
///
/// `titled` is true only when this panel draws its own title. The Settings
/// sub-page chrome (`settings_sub_page`) passes `false` and supplies the
/// round ‹ and 20px title itself.
pub fn mcp_panel<'a>(
    t: &Skin,
    book: &'a McpBook,
    _now: i64,
    _width: f32,
    titled: bool,
) -> Element<'a, Action> {
    let m = t.metrics;
    let busy = book.busy;
    let filter = book.active_filter();
    // When `titled` is false, the Settings chrome already shows the title
    // and `mcp_title_trailing` (count + Add) on that same row.
    let mut col = if titled {
        column![
            container(mcp_title_row(t, book, true))
                .height(Length::Fixed(m.panel_head_height))
                .padding(Padding::from([0.0, m.row_pad_h]))
                .align_y(Alignment::Center)
                .width(Fill),
            divider(t, 0.0),
        ]
    } else {
        column![]
    };
    let pad = Padding::from([m.row_pad_h * 0.75, m.row_pad_h]);

    if let Some(note) = &book.note {
        col = col.push(
            container(
                text(note.as_str())
                    .size(t.type_.foot)
                    .color(color(t.palette.text2)),
            )
            .padding(Padding::from([8.0, m.row_pad_h])),
        );
    }

    if book.form.as_ref().is_some_and(|f| f.id.is_none()) {
        col = col.push(container(mcp_form(t, book, busy)).padding(pad));
        col = col.push(divider(t, 0.0));
    }

    if book.loaded && book.is_empty() && book.form.is_none() {
        let rings = Rings {
            color: color(t.palette.text3),
            radius: m.empty_ring_r,
            stroke: m.empty_ring_stroke,
        };
        let size = rings.size();
        col = col.push(
            container(
                column![
                    canvas(rings).width(size.width).height(size.height),
                    gap(m.head_gap),
                    text(mcp::EMPTY_TITLE)
                        .size(t.type_.empty_title)
                        .font(bold())
                        .color(color(t.palette.text2)),
                    gap(m.dot_gap),
                    text(mcp::EMPTY_HINT)
                        .size(t.type_.empty_hint)
                        .color(color(t.palette.text3)),
                ]
                .align_x(Alignment::Center)
                .spacing(0),
            )
            .center_x(Fill)
            .padding(Padding::from([40.0, m.row_pad_h])),
        );
        return col.into();
    }

    if book.show_categories() {
        let mut caps = row![mcp_capsule(
            t,
            mcp::FILTER_ALL.into(),
            filter == mcp::Filter::All,
            mcp::Filter::All,
        )]
        .spacing(robroz_tokens::mcp::CAPSULE_GAP)
        .align_y(Alignment::Center);
        for tr in book.transports() {
            caps = caps.push(mcp_capsule(
                t,
                tr.label().into(),
                filter == mcp::Filter::Transport(tr),
                mcp::Filter::Transport(tr),
            ));
        }
        col = col.push(
            scrollable(container(caps).padding(Padding::from([12.0, m.row_pad_h])))
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(0).scroller_width(0),
                ))
                .width(Fill),
        );
    }

    let mut list = column![];
    for (i, server) in book.visible().enumerate() {
        if i > 0 {
            list = list.push(divider(t, 0.0));
        }
        let editing = book
            .form
            .as_ref()
            .is_some_and(|f| f.id.as_deref() == Some(server.id.as_str()));
        if editing {
            list = list.push(container(mcp_form(t, book, busy)).padding(pad));
            continue;
        }
        list = list.push(
            container(mcp_row(t, book, server, busy, _width)).padding(Padding {
                top: 0.0,
                bottom: if book.open.as_deref() == Some(server.id.as_str()) {
                    m.row_pad_h * 0.75
                } else {
                    0.0
                },
                left: m.row_pad_h,
                right: m.row_pad_h,
            }),
        );
    }
    col = col.push(list);
    col.into()
}

fn mcp_form<'a>(t: &Skin, book: &'a McpBook, busy: bool) -> Element<'a, Action> {
    let m = t.metrics;
    let form = book.form.as_ref().expect("form open");
    let mut name = text_input(mcp::NAME_PLACEHOLDER.as_str(), &form.name)
        .size(t.type_.body)
        .padding(field_padding())
        .style(field_input_style(*t));
    if !busy {
        name = name.on_input(|text| Action::McpFormName { text });
    }
    let mut transports = row![].spacing(t.controls.button_gap);
    for (http, label) in [(false, mcp::STDIO), (true, mcp::HTTP)] {
        let selected = form.transport == mcp::Transport::Http && http
            || form.transport == mcp::Transport::Stdio && !http;
        let look = if selected {
            Look::Selected
        } else {
            Look::Secondary
        };
        transports = transports.push(btn(
            t,
            label.into(),
            look,
            Leading::None,
            Some(Action::McpFormTransport { http }),
        ));
    }
    let mut fields =
        column![labelled(t, mcp::LABEL_NAME.as_str(), name), transports].spacing(m.head_gap);
    match form.transport {
        mcp::Transport::Stdio => {
            let mut command = text_input(mcp::COMMAND_PLACEHOLDER.as_str(), &form.command)
                .size(t.type_.body)
                .padding(field_padding())
                .style(field_input_style(*t));
            let mut args = text_input(mcp::ARGS_PLACEHOLDER.as_str(), &form.args)
                .size(t.type_.body)
                .padding(field_padding())
                .style(field_input_style(*t));
            if !busy {
                command = command.on_input(|text| Action::McpFormCommand { text });
                args = args.on_input(|text| Action::McpFormArgs { text });
            }
            fields = fields
                .push(labelled(t, mcp::LABEL_COMMAND.as_str(), command))
                .push(labelled(t, mcp::LABEL_ARGS.as_str(), args));
        }
        mcp::Transport::Http => {
            let mut url = text_input(mcp::URL_PLACEHOLDER.as_str(), &form.url)
                .size(t.type_.body)
                .padding(field_padding())
                .style(field_input_style(*t));
            if !busy {
                url = url.on_input(|text| Action::McpFormUrl { text });
            }
            fields = fields.push(labelled(t, mcp::LABEL_URL.as_str(), url));
        }
    }
    for (index, secret) in form.secrets.iter().enumerate() {
        fields = fields.push(mcp_secret_row(t, index, secret, busy));
    }
    fields = fields.push(btn(
        t,
        mcp::ADD_SECRET.into(),
        Look::Secondary,
        Leading::None,
        (!busy).then_some(Action::McpSecretAdd),
    ));
    if let Some(note) = &book.form_note {
        fields = fields.push(inline_note(t, note));
    }
    let can_save = form.problem().is_none();
    column![
        fields,
        row![
            btn(
                t,
                mcp::SAVE.into(),
                Look::Primary,
                Leading::None,
                (can_save && !busy).then_some(Action::McpSave)
            ),
            btn(
                t,
                mcp::CANCEL.into(),
                Look::Secondary,
                Leading::None,
                (!busy).then_some(Action::McpFormClose)
            ),
        ]
        .spacing(t.controls.button_gap),
    ]
    .spacing(m.head_gap)
    .into()
}

fn masked_key_row<'a>(
    t: &Skin,
    key: &'a secret::MaskedKey,
    placeholder: &'static str,
    busy: bool,
    on_draft: impl Fn(String) -> Action + 'a,
    on_clear: Action,
    on_undo: Action,
    on_submit: Option<Action>,
) -> Element<'a, Action> {
    if key.shows_stored() {
        row![
            text(secret::filled(key.last4.as_deref()))
                .size(t.type_.body)
                .color(color(t.palette.text)),
            space::horizontal(),
            btn(
                t,
                secret::CLEAR.into(),
                Look::Secondary,
                Leading::None,
                (!busy).then_some(on_clear),
            ),
        ]
        .spacing(t.controls.button_gap)
        .align_y(Alignment::Center)
        .width(Fill)
        .into()
    } else if key.clearing {
        row![
            text(secret::PENDING_CLEAR)
                .size(t.type_.body)
                .color(color(t.palette.text2)),
            space::horizontal(),
            btn(
                t,
                secret::UNDO.into(),
                Look::Secondary,
                Leading::None,
                (!busy).then_some(on_undo),
            ),
        ]
        .spacing(t.controls.button_gap)
        .align_y(Alignment::Center)
        .width(Fill)
        .into()
    } else {
        let mut input = text_input(placeholder, &key.draft)
            .secure(true)
            .size(t.type_.body)
            .padding(field_padding())
            .style(field_input_style(*t));
        if !busy {
            input = input.on_input(on_draft);
            if let Some(submit) = on_submit {
                input = input.on_submit(submit);
            }
        }
        input.into()
    }
}

fn mcp_secret_row<'a>(
    t: &Skin,
    index: usize,
    secret: &'a mcp::SecretDraft,
    busy: bool,
) -> Element<'a, Action> {
    let mut name = text_input(mcp::SECRET_NAME_PLACEHOLDER.as_str(), &secret.name)
        .size(t.type_.body)
        .padding(field_padding())
        .style(field_input_style(*t));
    if !busy {
        name = name.on_input(move |text| Action::McpSecretName { index, text });
    }
    let env_look = if secret.placement == McpSecretIn::Env {
        Look::Selected
    } else {
        Look::Secondary
    };
    let header_look = if secret.placement == McpSecretIn::Header {
        Look::Selected
    } else {
        Look::Secondary
    };
    let place = row![
        btn(
            t,
            mcp::ENV.into(),
            env_look,
            Leading::None,
            Some(Action::McpSecretPlacement {
                index,
                header: false
            }),
        ),
        btn(
            t,
            mcp::HEADER.into(),
            header_look,
            Leading::None,
            Some(Action::McpSecretPlacement {
                index,
                header: true
            }),
        ),
        btn(
            t,
            mcp::REMOVE_SECRET.into(),
            Look::Secondary,
            Leading::None,
            (!busy).then_some(Action::McpSecretRemove { index }),
        ),
    ]
    .spacing(t.controls.button_gap)
    .align_y(Alignment::Center);
    let key_row = masked_key_row(
        t,
        &secret.key,
        mcp::SECRET_KEY_PLACEHOLDER.as_str(),
        busy,
        move |text| Action::McpSecretKey { index, text },
        Action::McpSecretClear { index },
        Action::McpSecretCancel { index },
        None,
    );
    column![
        labelled(t, mcp::LABEL_SECRET_NAME.as_str(), name),
        place,
        labelled(t, mcp::LABEL_SECRET_KEY.as_str(), key_row),
    ]
    .spacing(t.metrics.head_gap)
    .into()
}

/// A switch drawn with containers, not `canvas(Toggle)`. Iced's canvas
/// cache can leave a stale geometry when the first row used to be the
/// empty-state Rings, or when a row is removed.
pub(crate) fn switch_control<'a>(
    t: &Skin,
    on: bool,
    track_on: iced::Color,
    track_off: iced::Color,
    knob: iced::Color,
    on_press: Option<Action>,
) -> Element<'a, Action> {
    let w = t.controls.switch_w;
    let h = t.controls.switch_h;
    let k = t.controls.knob;
    let inset = ((h - k) / 2.0).max(0.0);
    let knob_dot = container(space::horizontal())
        .width(Length::Fixed(k))
        .height(Length::Fixed(k))
        .style(move |_| container::Style {
            background: Some(knob.into()),
            border: Border::default().rounded(k / 2.0),
            ..container::Style::default()
        });
    let track = container(knob_dot)
        .width(Length::Fixed(w))
        .height(Length::Fixed(h))
        .padding(Padding::from([inset, inset]))
        .align_x(if on { Alignment::End } else { Alignment::Start })
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(if on { track_on } else { track_off }.into()),
            border: Border::default().rounded(h / 2.0),
            ..container::Style::default()
        });
    hit_area(t, track.into(), Some(w), h, on_press)
}

/// A 36px capsule on the MCP page; the selected one is inverted (text
/// colour fill, page colour text).
fn mcp_capsule<'a>(
    t: &Skin,
    label: String,
    selected: bool,
    filter: mcp::Filter,
) -> Element<'a, Action> {
    use robroz_tokens::mcp as k;
    let t = *t;
    let fg = if selected {
        t.palette.content
    } else {
        t.palette.text
    };
    button(
        text(label)
            .size(k::CAPSULE_TEXT)
            .height(Fill)
            .align_y(Alignment::Center)
            .wrapping(text::Wrapping::None)
            .color(color(fg)),
    )
    .height(Length::Fixed(k::CAPSULE))
    .padding(Padding::from([0.0, k::CAPSULE_PAD]))
    .style(move |theme, status| {
        if selected {
            button::Style {
                background: Some(Background::Color(color(t.palette.text))),
                text_color: color(t.palette.content),
                border: Border::default().rounded(t.button_radius(k::CAPSULE / 2.0)),
                ..button::Style::default()
            }
        } else {
            let mut st = float_button_style(t)(theme, status);
            st.border.radius = (t.button_radius(k::CAPSULE / 2.0)).into();
            st
        }
    })
    .on_press(Action::McpFilter { filter })
    .into()
}

/// Connect: a 32px capsule on the surface2 fill (same treatment as the
/// group profile's Edit capsule).
fn mcp_connect_button<'a>(t: &Skin, on_press: Option<Action>) -> Element<'a, Action> {
    use robroz_tokens::mcp as k;
    let t = *t;
    let mut b = button(
        text(mcp::CONNECT)
            .size(k::CAPSULE_TEXT)
            .font(semibold())
            .height(Fill)
            .align_y(Alignment::Center)
            .wrapping(text::Wrapping::None)
            .color(color(t.palette.text)),
    )
    .height(Length::Fixed(k::CONNECT_H))
    .padding(Padding::from([0.0, k::CAPSULE_PAD]))
    .style(move |theme, status| {
        let mut st = float_button_style(t)(theme, status);
        st.border.radius = (t.button_radius(k::CONNECT_H / 2.0)).into();
        st
    });
    if let Some(a) = on_press {
        b = b.on_press(a);
    }
    b.into()
}

/// Outline delete: 1px border, `danger` text, no red fill. The confirm
/// already follows.
fn mcp_delete_button<'a>(t: &Skin, on_press: Option<Action>) -> Element<'a, Action> {
    danger_outline_button(t, mcp::DELETE.into(), on_press)
}

/// Outline + danger red text, no red fill. Used by MCP and rules Delete.
fn danger_outline_button<'a>(
    t: &Skin,
    label: String,
    on_press: Option<Action>,
) -> Element<'a, Action> {
    let t = *t;
    let enabled = on_press.is_some();
    let fg = color(crate::theme::DANGER);
    let visual = move |hovered: bool| -> Element<'a, Action> {
        container(
            text(label.clone())
                .size(t.type_.button)
                .font(semibold())
                .color(fg)
                .height(Fill)
                .align_y(Alignment::Center),
        )
        .height(Length::Fixed(t.controls.button_h))
        .padding(Padding::from([0.0, t.controls.button_px]))
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: hovered.then(|| color(t.palette.control_hover).into()),
            border: Border::default()
                .width(t.stroke.control)
                .color(color(t.palette.border2))
                .rounded(t.radii.button),
            shadow: shadow(&t),
            ..container::Style::default()
        })
        .into()
    };
    let shown = if enabled {
        hover(visual(false), visual(true))
    } else {
        visual(false)
    };
    hit_area(&t, shown, None, t.controls.button_h, on_press)
}

/// 6px status dot (Connected uses `status.done`; unapproved command uses
/// `status.blocked`).
fn mcp_status_dot<'a>(_t: &Skin, rgb: [u8; 3]) -> Element<'a, Action> {
    let size = robroz_tokens::mcp::CONNECTED_DOT;
    let c = color(rgb);
    container(Space::new().width(size).height(size))
        .style(move |_| container::Style {
            background: Some(c.into()),
            border: Border::default().rounded(size / 2.0),
            ..container::Style::default()
        })
        .into()
}

/// 6px `status.done` dot used in front of the Connected label.
fn mcp_connected_dot<'a>(t: &Skin) -> Element<'a, Action> {
    mcp_status_dot(t, t.status.done)
}

/// 44px r12 icon tile. The contract has no icon field, so the tile carries
/// the name's first letter on the sunken fill.
fn mcp_icon_tile<'a>(t: &Skin, name: &str) -> Element<'a, Action> {
    use robroz_tokens::mcp as k;
    let t = *t;
    container(
        text(mcp::icon_letter(name))
            .size(k::ICON_TEXT)
            .font(bold())
            .color(color(t.palette.text2)),
    )
    .center_x(Length::Fixed(k::ICON))
    .center_y(Length::Fixed(k::ICON))
    .style(move |_| container::Style {
        background: Some(color(t.palette.sunken).into()),
        border: Border {
            color: color(t.palette.border2),
            width: 1.0,
            radius: k::ICON_R.into(),
        },
        ..container::Style::default()
    })
    .into()
}

fn mcp_row<'a>(
    t: &Skin,
    book: &'a McpBook,
    server: &'a McpServer,
    busy: bool,
    width: f32,
) -> Element<'a, Action> {
    let m = t.metrics;
    let id = server.id.clone();
    let open = book.open.as_deref() == Some(server.id.as_str());
    let asking = book.confirm_delete.as_deref() == Some(server.id.as_str());
    // An unapproved stdio command is said on the second line ("Approve the
    // command to load its tools"), so the 64px row carries no extra tag.
    let name = text(server.name.as_str())
        .size(robroz_tokens::mcp::ROW_NAME)
        .font(semibold())
        .wrapping(text::Wrapping::None)
        .color(color(t.palette.text));
    // The second line: the latest test result when there is one, else the
    // tool count (or "needs approval").
    let has_test = book.test_for(&server.id).is_some();
    let (sub, sub_rgb) = match book.test_for(&server.id) {
        Some(test @ mcp::TestState::Running) => (test.text(), t.palette.text3),
        Some(test) => (test.text(), t.palette.text2),
        None => (mcp::row_subtitle(server), t.palette.text3),
    };
    let cols = mcp::subtitle_cols(
        width,
        t.type_.unit_width,
        t.metrics.row_pad_h,
        t.controls.button_gap,
    );
    let sub_text = text(mcp::clamp_subtitle(&sub, cols))
        .size(robroz_tokens::mcp::ROW_SUB)
        .line_height(iced::widget::text::LineHeight::Absolute(iced::Pixels(
            robroz_tokens::mcp::ROW_SUB + 4.0,
        )))
        .wrapping(text::Wrapping::Word)
        .color(color(sub_rgb));
    let sub_line: Element<'a, Action> = if mcp::shows_approval_status(server, has_test) {
        row![mcp_status_dot(t, t.status.blocked), sub_text]
            .spacing(6.0)
            .align_y(Alignment::Center)
            .into()
    } else {
        sub_text.into()
    };
    let title = container(column![name, sub_line].spacing(2.0))
        .width(Fill)
        .clip(true);
    let connected: Element<'a, Action> = row![
        mcp_connected_dot(t),
        text(mcp::CONNECTED)
            .size(robroz_tokens::mcp::CAPSULE_TEXT)
            .wrapping(text::Wrapping::None)
            .color(color(t.palette.text2)),
    ]
    .spacing(6.0)
    .align_y(Alignment::Center)
    .into();
    // Phone is list + status only: no Connect button.
    let right: Element<'a, Action> = if mcp::is_connected(server) {
        connected
    } else if mcp::can_edit(t) {
        mcp_connect_button(t, (!busy).then(|| Action::McpConnect { id: id.clone() }))
    } else {
        iced::widget::Space::new().width(0).height(0).into()
    };
    let top = row![
        button(
            row![mcp_icon_tile(t, &server.name), title]
                .spacing(robroz_tokens::mcp::ICON_GAP)
                .align_y(Alignment::Center)
        )
        .padding(0)
        .width(Fill)
        .style(|_, _| button::Style {
            background: None,
            ..button::Style::default()
        })
        .on_press(Action::McpOpen { id: id.clone() }),
        right,
    ]
    .spacing(t.controls.button_gap)
    .align_y(Alignment::Center)
    .height(Length::Fixed(robroz_tokens::mcp::ROW))
    .width(Fill);

    // 16px between the tool list, the group list, and the action buttons.
    let mut col = column![top].spacing(16.0);
    if open {
        if mcp::can_edit(t) && book.command_prompt_for(&server.id).is_some() {
            col = col.push(mcp_command_prompt(t, book, server, busy));
        } else {
            col = col.push(mcp_tools(t, book, server));
        }
        // Group toggles are an edit control; hide them on the phone.
        if mcp::can_edit(t) && !book.chats.is_empty() {
            col = col.push(mcp_group_toggles(t, book, &server.id, busy));
        }
        // Phone is view-only: no add / edit / disconnect / delete, so no
        // action row and no delete confirm (no dead or greyed controls).
        // Gated on platform (`can_edit`), not window width.
        if mcp::can_edit(t) {
            if asking {
                col = col.push(
                    column![
                        text(mcp::DELETE_ASK)
                            .size(t.type_.foot)
                            .color(color(t.palette.text2)),
                        row![
                            btn(
                                t,
                                mcp::DELETE.into(),
                                Look::Primary,
                                Leading::None,
                                (!busy).then_some(Action::McpDeleteConfirm),
                            ),
                            btn(
                                t,
                                mcp::CANCEL.into(),
                                Look::Secondary,
                                Leading::None,
                                Some(Action::McpDeleteCancel),
                            ),
                        ]
                        .spacing(t.controls.button_gap),
                    ]
                    .spacing(m.dot_gap),
                );
            } else {
                let mut actions = row![btn(
                    t,
                    mcp::EDIT.into(),
                    Look::Secondary,
                    Leading::None,
                    (!busy).then_some(Action::McpEdit { id: id.clone() }),
                )];
                if mcp::shows_disconnect(server) {
                    actions = actions.push(btn(
                        t,
                        mcp::DISCONNECT.into(),
                        Look::Secondary,
                        Leading::None,
                        (!busy).then(|| Action::McpToggleEnabled { id: id.clone() }),
                    ));
                }
                actions = actions.push(mcp_delete_button(
                    t,
                    (!busy).then_some(Action::McpDeleteAsk { id: id.clone() }),
                ));
                col = col.push(actions.spacing(t.controls.button_gap));
            }
        }
    }
    if let Some(note) = book.note_for(&server.id) {
        col = col.push(inline_note(t, note));
    }
    col.into()
}

fn mcp_command_prompt<'a>(
    t: &Skin,
    book: &'a McpBook,
    server: &'a McpServer,
    busy: bool,
) -> Element<'a, Action> {
    let prompt = book.command_prompt_for(&server.id).expect("prompt");
    let command_block = column![
        field_label(t, mcp::LABEL_PROMPT_COMMAND.as_str()),
        mono_wrap(t, prompt.command.as_str()),
    ]
    .spacing(2.0);
    let mut args_block = column![field_label(t, mcp::LABEL_PROMPT_ARGS.as_str())].spacing(2.0);
    for arg in &prompt.args {
        args_block = args_block.push(mono_wrap(t, arg.as_str()));
    }
    let id = server.id.clone();
    let mut col = column![
        command_block,
        args_block,
        text(mcp::COMMAND_RUNS_LOCAL)
            .size(t.type_.foot)
            .color(color(t.palette.text3)),
        row![
            btn(
                t,
                mcp::APPROVE_RUN.into(),
                Look::Primary,
                Leading::None,
                (!busy).then_some(Action::McpApproveCommand { id: id.clone() }),
            ),
            btn(
                t,
                mcp::CANCEL.into(),
                Look::Secondary,
                Leading::None,
                Some(Action::McpCancelCommand { id }),
            ),
        ]
        .spacing(t.controls.button_gap),
    ]
    .spacing(t.metrics.dot_gap);
    if let Some(err) = book.approve_note_for(&server.id) {
        col = col.push(text(err).size(t.type_.foot).color(color(t.palette.accent)));
    }
    col.into()
}

fn mcp_tools<'a>(t: &Skin, book: &'a McpBook, server: &'a McpServer) -> Element<'a, Action> {
    if mcp::command_unapproved(server) && book.command_prompt_for(&server.id).is_none() {
        return text(mcp::TOOLS_NEED_APPROVAL)
            .size(t.type_.foot)
            .color(color(t.palette.text3))
            .into();
    }
    match book.tools.get(&server.id) {
        None => text(mcp::LOADING)
            .size(t.type_.foot)
            .color(color(t.palette.text3))
            .into(),
        Some(Err(err)) => text(mcp::cannot_connect(err))
            .size(t.type_.foot)
            .color(color(t.palette.text2))
            .into(),
        Some(Ok(tools)) if tools.is_empty() => text(Key::ViewMcpNoTools)
            .size(t.type_.foot)
            .color(color(t.palette.text3))
            .into(),
        Some(Ok(tools)) => {
            let mut list = column![].spacing(t.metrics.dot_gap);
            for tool in tools {
                let mut row = row![text(tool.name.as_str())
                    .size(t.type_.body)
                    .color(color(t.palette.text))]
                .spacing(t.controls.button_gap)
                .align_y(Alignment::Center);
                if tool.needs_approval {
                    row = row.push(tag(t, mcp::NEEDS_APPROVAL.as_str(), t.palette.accent));
                }
                let mut item = column![row];
                if let Some(desc) = &tool.description {
                    item = item.push(
                        text(desc.as_str())
                            .size(t.type_.foot)
                            .color(color(t.palette.text3)),
                    );
                }
                list = list.push(item);
            }
            list.into()
        }
    }
}

fn mcp_group_toggles<'a>(
    t: &Skin,
    book: &'a McpBook,
    server_id: &str,
    busy: bool,
) -> Element<'a, Action> {
    let m = t.metrics;
    let mut list = column![text(mcp::GROUP_ENABLE)
        .size(t.type_.foot)
        .color(color(t.palette.text3))]
    .spacing(m.dot_gap);
    // Toggle rows are a fixed 44px (`mcp::GROUP_ROW`) on wide and narrow
    // desktop. Spacing them with `dot_gap` on top of `touch_target` made
    // the pitch ~38px wide and ~50px narrow.
    let mut rows = column![];
    for (group, name) in &book.chats {
        let load = book.group_load_state(group);
        let known = (load == mcp::GroupLoad::Ready)
            .then(|| book.enable_state(group, server_id))
            .flatten();
        let hint = match load {
            mcp::GroupLoad::Failed => Some(mcp::LOAD_FAILED),
            mcp::GroupLoad::Ready if known.is_some() => None,
            _ => Some(mcp::LOADING),
        };
        let (track_on, track_off, knob) = if known.is_some() {
            (
                color(t.palette.accent),
                color(t.palette.toggle_off),
                color(t.palette.knob),
            )
        } else {
            let grey = color(t.palette.text3);
            (grey, grey, color(t.palette.surface))
        };
        let toggle = switch_control(
            t,
            known.unwrap_or(false),
            track_on,
            track_off,
            knob,
            known.and_then(|_| {
                (!busy).then(|| Action::McpToggleGroup {
                    id: server_id.to_string(),
                    group: group.clone(),
                })
            }),
        );
        let mut label = column![text(name.as_str())
            .size(t.type_.body)
            .color(color(t.palette.text))]
        .spacing(2.0);
        if let Some(hint) = hint {
            label = label.push(text(hint).size(t.type_.foot).color(color(t.palette.text3)));
        }
        rows = rows.push(
            row![container(label).width(Fill), toggle]
                .spacing(t.controls.button_gap)
                .align_y(Alignment::Center)
                .height(Length::Fixed(robroz_tokens::mcp::GROUP_ROW))
                .width(Fill),
        );
    }
    list = list.push(rows);
    list.into()
}

// ---------- Conversation list ----------

fn avatar_at<'a, M: 'a>(t: &Skin, name: &str, size: f32) -> Element<'a, M> {
    let t = *t;
    container(
        text(conversations::initial(name))
            .size((size * 0.4).max(11.0))
            .font(bold())
            .color(color(t.palette.text2)),
    )
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(move |_| {
        let fill = if t.mode == Mode::Dark {
            t.palette.surface
        } else {
            t.palette.sunken
        };
        container::Style {
            background: Some(color(fill).into()),
            border: Border::default().rounded(size / 2.0),
            ..container::Style::default()
        }
    })
    .into()
}

/// Time column width estimate (`10月7日`, `昨天`, `23:59`).
const TIME_W: f32 = 44.0;
/// Accent bar on the open chat's row (drawn in the row's left padding).
const SELECTED_BAR: f32 = 3.0;
const ROW_PAD_H: f32 = 8.0;
const ROW_GAP: f32 = 8.0;

/// A conversation row: the open chat sits on `surface` with a border, so
/// it stands out on the sidebar in both themes; hover uses `control_hover`.
pub fn conversation_row_style(
    t: Skin,
    selected: bool,
) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, border) = if let (true, Some(c)) = (selected, t.chrome) {
            (
                Some(Background::Color(color(t.palette.control_checked))),
                Border::default().rounded(c.conversation_radius),
            )
        } else if selected {
            (
                Some(Background::Color(color(t.palette.surface))),
                Border::default()
                    .width(t.stroke.card)
                    .color(color(t.palette.border2))
                    .rounded(t.radii.row),
            )
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            (
                Some(Background::Color(color(t.palette.control_hover))),
                Border::default().rounded(t.radii.row),
            )
        } else {
            (None, Border::default().rounded(t.radii.row))
        };
        button::Style {
            background: bg,
            text_color: color(t.palette.text),
            border,
            ..button::Style::default()
        }
    }
}

/// Width units that fit in `px` at font size `size`.
fn units_in(t: &Skin, px: f32, size: f32) -> usize {
    (px / (size * t.type_.unit_width)).max(4.0) as usize
}

fn unread_dot<'a, M: 'a>(t: &Skin) -> Element<'a, M> {
    use robroz_tokens::home as h;
    let d = h::UNREAD_DOT;
    let accent = t.palette.accent;
    container(
        Space::new()
            .width(Length::Fixed(d))
            .height(Length::Fixed(d)),
    )
    .style(move |_| container::Style {
        background: Some(color(accent).into()),
        border: Border::default().rounded(d / 2.0),
        ..container::Style::default()
    })
    .into()
}

/// Up to three group avatars, stacked and overlapped like the chat title
/// capsule (24px, 8px overlap). The ring matches the row background.
fn group_face<'a>(
    t: &Skin,
    avatars: &[crate::avatar::BroAvatar],
    ring: crate::theme::Rgb,
) -> Element<'a, Action> {
    use robroz_tokens::home as h;
    let n = avatars.len().min(3);
    crate::avatar_view::avatar_stack_at(
        t,
        &avatars[..n],
        0,
        ring,
        h::GROUP_STACK,
        h::GROUP_STACK_OVERLAP,
    )
}

fn conversation_row<'a>(
    t: &Skin,
    c: &'a Conversation,
    selected: bool,
    paused: bool,
    now: i64,
    width: f32,
) -> Element<'a, Action> {
    use robroz_tokens::home as h;
    let time = c
        .last_at
        .as_deref()
        .map(|at| conversations::list_time(at, now, &Local))
        .unwrap_or_default();
    let ring = if selected {
        if t.chrome.is_some() {
            t.palette.control_checked
        } else {
            t.palette.surface
        }
    } else {
        t.palette.window
    };
    let face: Element<'a, Action> = if !c.dm && !c.group_avatars.is_empty() {
        group_face(t, &c.group_avatars, ring)
    } else {
        match c.bro_avatar {
            Some(a) => crate::avatar_view::bro_avatar(t, a, h::ROW_AVATAR),
            None => avatar_at(t, &c.name, h::ROW_AVATAR),
        }
    };
    let face = container(face)
        .width(Length::Fixed(h::ROW_FACE_W))
        .align_x(Alignment::Center);
    let body_w = width - 2.0 * ROW_PAD_H - ROW_GAP - h::ROW_FACE_W;
    let paused_w = if !paused {
        0.0
    } else if crate::i18n::locale() == crate::i18n::Locale::Zh {
        50.0
    } else {
        62.0
    };
    let name = conversations::fit(
        &c.name,
        units_in(t, body_w - TIME_W - paused_w, h::ROW_NAME),
    );
    let truncated = name != c.name;
    let has_preview = conversations::has_preview(c);
    let preview = conversations::fit(
        c.preview.as_deref().unwrap_or_default(),
        units_in(t, body_w, h::ROW_PREVIEW),
    );
    let mut time_col = column![text(time)
        .size(h::ROW_TIME)
        .wrapping(Wrapping::None)
        .color(color(t.palette.text3))]
    .spacing(4)
    .align_x(Alignment::End);
    if c.unread > 0 {
        time_col = time_col.push(unread_dot(t));
    }
    let top: Element<'a, Action> = if paused {
        let warn = admin_warning_color(t);
        let badge = |pad: f32| -> Element<'a, Action> {
            container(
                text(Key::BroPausedBadge)
                    .size(10.5)
                    .color(warn)
                    .wrapping(Wrapping::None),
            )
            .padding(Padding::from([0.0, pad]))
            .style(move |_| container::Style {
                border: Border {
                    color: warn,
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..container::Style::default()
            })
            .into()
        };
        let chars: Vec<char> = c.name.chars().collect();
        let limit = 64;
        let start = chars.len().min(limit);
        let mut candidates = Vec::new();
        for n in (0..=start).rev() {
            let mut candidate: String = chars[..n].iter().collect();
            if n < chars.len() {
                candidate.push('…');
            }
            candidates.push(
                text(candidate)
                    .size(
                        t.chrome
                            .and_then(|c| c.row_name_size)
                            .unwrap_or(h::ROW_NAME),
                    )
                    .font(medium_on_web(bold()))
                    .wrapping(Wrapping::None)
                    .color(color(t.palette.text))
                    .into(),
            );
        }
        crate::paused_row::paused_row(
            time_col.into(),
            badge(4.0),
            badge(2.0),
            candidates,
            has_preview,
        )
    } else {
        let name_row = row![text(name)
            .size(
                t.chrome
                    .and_then(|c| c.row_name_size)
                    .unwrap_or(h::ROW_NAME)
            )
            .font(medium_on_web(bold()))
            .wrapping(Wrapping::None)
            .color(color(t.palette.text)),]
        .spacing(5)
        .align_y(Alignment::Center);
        row![container(name_row).width(Fill).clip(true), time_col,]
            .spacing(6)
            // No preview: the name sits on the row's centre line, no empty line
            // below it.
            .align_y(if has_preview {
                Alignment::Start
            } else {
                Alignment::Center
            })
            .into()
    };
    let mut body = column![top].spacing(2).width(Fill).clip(true);
    if has_preview {
        body = body.push(
            container(
                text(preview)
                    .size(h::ROW_PREVIEW)
                    .wrapping(Wrapping::None)
                    .color(color(t.palette.text2)),
            )
            .width(Fill)
            .clip(true),
        );
    }
    let row_h = t.chrome.map_or(h::ROW, |c| c.conversation_h);
    let body: Element<'a, Action> = if t.chrome.is_some() {
        container(body)
            .width(Fill)
            .height(Fill)
            .align_y(Alignment::Center)
            .into()
    } else {
        body.into()
    };
    let mut line = row![face, body].spacing(ROW_GAP).align_y(Alignment::Center);
    if t.chrome.is_some() {
        line = line.height(Fill);
    }
    let content: Element<'a, Action> = container(line)
        .width(Fill)
        .height(Length::Fixed(row_h))
        .padding(Padding::from([0.0, ROW_PAD_H]))
        .align_y(Alignment::Center)
        .clip(t.chrome.is_some())
        .into();
    let hide_bar = t.chrome.is_some_and(|c| c.hide_selected_bar);
    let inner: Element<'a, Action> = if selected && !hide_bar {
        let accent = t.palette.accent;
        let (bar_w, bar_h, bar_r) = t.chrome.and_then(|c| c.selected_pill).unwrap_or((
            SELECTED_BAR,
            h::ROW_AVATAR - 8.0,
            SELECTED_BAR / 2.0,
        ));
        let bar = container(Space::new())
            .width(Length::Fixed(bar_w))
            .height(Length::Fixed(bar_h))
            .style(move |_| container::Style {
                background: Some(color(accent).into()),
                border: Border::default().rounded(bar_r),
                ..container::Style::default()
            });
        iced::widget::stack![
            content,
            container(bar)
                .height(Fill)
                .align_y(Alignment::Center)
                .padding(Padding {
                    left: 2.0,
                    ..Padding::ZERO
                }),
        ]
        .into()
    } else {
        content
    };
    let mut row_button = button(inner).width(Fill).padding(0);
    if let Some(c) = t.chrome {
        row_button = row_button.height(Length::Fixed(c.conversation_h));
    }
    let row_btn: Element<'a, Action> = row_button
        .style(conversation_row_style(*t, selected))
        .on_press(Action::OpenChat {
            group: c.group_id.clone(),
        })
        .into();
    // Truncated names show the full name on hover. The sidebar stays 220px.
    let paused_may_truncate = paused && {
        let estimate: usize = c
            .name
            .chars()
            .map(|ch| if ch.is_ascii() { 1 } else { 2 })
            .sum();
        estimate as f32 * h::ROW_NAME * t.type_.unit_width > body_w - TIME_W - paused_w
    };
    if truncated || paused_may_truncate {
        name_tooltip(t, row_btn, c.name.clone())
    } else {
        row_btn
    }
}

fn name_tooltip<'a>(t: &Skin, content: Element<'a, Action>, full: String) -> Element<'a, Action> {
    let t = *t;
    tooltip(
        content,
        container(
            text(full)
                .size(t.type_.foot)
                .color(color(t.palette.text))
                .wrapping(Wrapping::None),
        )
        .padding(Padding::from([6.0, 8.0]))
        .style(move |_| container::Style {
            background: Some(color(t.palette.surface).into()),
            border: Border::default()
                .width(1.0)
                .color(color(t.palette.border2))
                .rounded(8.0),
            ..container::Style::default()
        }),
        tooltip::Position::FollowCursor,
    )
    .gap(8)
    .into()
}

/// Inputs for the v0.2 home list (sidebar or narrow full-screen).
pub struct HomeList<'a> {
    pub list: &'a Conversations,
    pub selected: Option<&'a str>,
    pub now: i64,
    pub width: f32,
    pub query: &'a str,
    pub me_name: Option<&'a str>,
    pub self_menu: bool,
    pub scale: f32,
    pub active_tasks: usize,
    pub pinned_groups: std::collections::HashSet<String>,
    pub hidden_groups: std::collections::HashSet<String>,
    pub paused_groups: std::collections::HashSet<String>,
    pub show_hidden: bool,
    /// Show the tasks and plus buttons above the list. Desktop: true.
    /// The web shell sets false: it has no tasks page or create flow yet.
    pub show_tools: bool,
}

fn translucent(rgb: crate::theme::Rgb, a: f32) -> Color {
    let mut c = color(rgb);
    c.a = a;
    c
}

/// Flat, frameless button: no fill or border at rest, a light hover fill.
fn flat_button_style(t: Skin) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hovered.then(|| Background::Color(color(t.palette.control_hover))),
            text_color: color(t.palette.text),
            border: Border {
                radius: t.radii.button.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

fn float_button_style(t: Skin) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |_, status| {
        let a = match status {
            button::Status::Hovered | button::Status::Pressed => 0.94,
            _ => 0.82,
        };
        button::Style {
            background: Some(Background::Color(translucent(t.palette.surface, a))),
            text_color: color(t.palette.text),
            border: Border {
                color: color(t.palette.border2),
                width: 1.0,
                radius: t.button_radius(robroz_tokens::home::FLOAT_BTN / 2.0).into(),
            },
            ..button::Style::default()
        }
    }
}

fn sidebar_tool_style(t: Skin) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = float_button_style(t)(theme, status);
        if t.chrome.is_some() {
            style.border.radius = t.radii.button.into();
        }
        style
    }
}

fn plus_button(t: &Skin) -> Element<'static, Action> {
    use robroz_tokens::home as h;
    let size = t.chrome.map_or(h::FLOAT_BTN, |c| c.sidebar_button_h);
    button(
        text("+")
            .size(if t.chrome.is_some() { 18.0 } else { 22.0 })
            .height(Fill)
            .width(Fill)
            .center()
            .color(color(t.palette.text)),
    )
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .padding(0)
    .style(sidebar_tool_style(*t))
    .on_press(Action::NewBro)
    .into()
}

/// Search capsule: the capsule draws the fill and border; the input is
/// borderless and transparent, 16px in from each side.
fn sidebar_search_metrics(t: &Skin) -> (f32, f32) {
    match t.chrome {
        Some(c) if t.narrow || t.phone || t.controls.touch_target > 32.0 => {
            (c.search_touch_h, c.search_touch_radius)
        }
        Some(c) => (c.search_h, c.search_radius),
        None => (
            robroz_tokens::home::SEARCH,
            robroz_tokens::home::SEARCH / 2.0,
        ),
    }
}

fn search_capsule<'a>(t: &Skin, query: &'a str, scale: f32) -> Element<'a, Action> {
    if t.chrome.is_some() {
        let t = *t;
        let (height, radius) = sidebar_search_metrics(&t);
        let input = text_input(Key::HomeSearchPlaceholder.as_str(), query)
            .id(SEARCH_INPUT)
            .size(if t.narrow || t.phone {
                t.type_.body
            } else {
                t.type_.button
            })
            .padding(0)
            .width(Fill)
            .style(composer_input_style(t))
            .on_input(|text| Action::HomeSearchEdit { text });
        return container(
            row![
                crate::icons::icon(crate::icons::Glyph::Search, t.palette.text2, 14.0, scale),
                input
            ]
            .spacing(6.0)
            .align_y(Alignment::Center),
        )
        .width(Fill)
        .height(Length::Fixed(height))
        .padding(Padding::from([0.0, 8.0]))
        .align_y(Alignment::Center)
        .style(move |_| {
            let focused = web_ime_visual().search_focused;
            container::Style {
                background: Some(Background::Color(translucent(t.palette.surface, 0.92))),
                border: Border {
                    color: if focused {
                        WEB_FOCUS_BORDER
                    } else {
                        color(t.palette.border2)
                    },
                    width: 1.0,
                    radius: radius.into(),
                },
                ..container::Style::default()
            }
        })
        .into();
    }
    capsule_search(
        t,
        Key::HomeSearchPlaceholder.as_str(),
        query,
        Some(|text| Action::HomeSearchEdit { text }),
        None,
    )
}

/// The home search capsule: a borderless transparent input inside a
/// pill, 16px side padding. Find-in-chat uses the same component.
fn capsule_search<'a>(
    t: &Skin,
    placeholder: &'static str,
    query: &'a str,
    on_input: Option<fn(String) -> Action>,
    on_submit: Option<Action>,
) -> Element<'a, Action> {
    use robroz_tokens::home as h;
    let t = *t;
    let mut input = text_input(placeholder, query)
        .size(t.type_.body)
        .padding(0)
        .width(Fill)
        .style(composer_input_style(t));
    if let Some(on_input) = on_input {
        input = input.on_input(on_input);
    }
    if let Some(on_submit) = on_submit {
        input = input.on_submit(on_submit);
    }
    container(input)
        .width(Fill)
        .height(Length::Fixed(h::SEARCH))
        .padding(Padding::from([0.0, h::SEARCH_PAD]))
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(translucent(t.palette.surface, 0.92))),
            border: Border {
                color: color(t.palette.border2),
                width: 1.0,
                radius: (h::SEARCH / 2.0).into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// 32px circle with the first letter, on `surface` with a hairline so it
/// reads as a circle on the sidebar fill.
fn self_avatar<'a>(t: &Skin, name: &str) -> Element<'a, Action> {
    let t = *t;
    container(
        text(conversations::initial(name))
            .size(t.type_.row_name)
            .font(bold())
            .color(color(t.palette.text)),
    )
    .width(Length::Fixed(32.0))
    .height(Length::Fixed(32.0))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(move |_| container::Style {
        background: Some(color(t.palette.surface).into()),
        border: Border::default()
            .width(1.0)
            .color(color(t.palette.border2))
            .rounded(16.0),
        ..container::Style::default()
    })
    .into()
}

/// Self row: 32px avatar, name, chevron. It never changes look when its
/// menu is open: the menu floats above it (see `conversation_list`).
fn self_row<'a>(t: &Skin, name: &'a str, open: bool) -> Element<'a, Action> {
    use robroz_tokens::home as h;
    let row_el = container(
        row![
            self_avatar(t, name),
            text(name.to_string())
                .size(h::ROW_NAME)
                .color(color(t.palette.text))
                .width(Fill),
            text("›").size(18.0).color(color(t.palette.text3)),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .height(Fill)
    .align_y(Alignment::Center);
    button(row_el)
        .width(Fill)
        .height(Length::Fixed(if t.chrome.is_some() {
            32.0
        } else {
            h::CARD_ROW
        }))
        .padding(Padding::from([0.0, 12.0]))
        .style(conversation_row_style(*t, false))
        .on_press(if open {
            Action::SelfMenuClose
        } else {
            Action::SelfMenuOpen
        })
        .into()
}

fn menu_row<'a>(
    t: &Skin,
    glyph: crate::icons::Glyph,
    label: String,
    danger: bool,
    scale: f32,
    on: Action,
) -> Element<'a, Action> {
    use robroz_tokens::home as h;
    let t = *t;
    let ink = if danger {
        crate::theme::DANGER
    } else {
        t.palette.text
    };
    let body = container(
        row![
            crate::icons::icon(glyph, ink, h::MENU_ICON, scale),
            text(label)
                .size(h::MENU_TEXT)
                .wrapping(Wrapping::None)
                .color(color(ink)),
        ]
        .spacing(h::MENU_ICON_GAP)
        .align_y(Alignment::Center),
    )
    .height(Fill)
    .align_y(Alignment::Center);
    button(body)
        .width(Fill)
        .height(Length::Fixed(h::MENU_ROW))
        .padding(Padding::from([0.0, 12.0]))
        .style(move |_, status| {
            let bg = if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                Some(Background::Color(color(t.palette.control_hover)))
            } else {
                None
            };
            button::Style {
                background: bg,
                text_color: color(ink),
                border: Border::default().rounded(h::MENU_R - h::MENU_PAD),
                ..button::Style::default()
            }
        })
        .on_press(on)
        .into()
}

/// 1px divider with 4px above and 4px below.
fn menu_divider<'a>(t: &Skin) -> Element<'a, Action> {
    use robroz_tokens::home as h;
    let t = *t;
    container(
        container(Space::new().height(Length::Fixed(1.0)))
            .width(Fill)
            .style(move |_| container::Style {
                background: Some(color(t.palette.divider).into()),
                ..container::Style::default()
            }),
    )
    .width(Fill)
    .padding(Padding {
        top: h::MENU_DIVIDER_GAP,
        bottom: h::MENU_DIVIDER_GAP,
        left: 8.0,
        right: 8.0,
    })
    .into()
}

/// Popover surface: 4px inner padding, items 36px, rounded 16.
fn popover_box<'a>(t: &Skin, width: f32, rows: Vec<Element<'a, Action>>) -> Element<'a, Action> {
    use robroz_tokens::home as h;
    let t = *t;
    let mut col = column![].width(Fill);
    for r in rows {
        col = col.push(r);
    }
    container(col)
        .width(Length::Fixed(width))
        .padding(h::MENU_PAD)
        .style(move |_| container::Style {
            background: Some(color(t.palette.surface).into()),
            border: Border {
                color: color(t.palette.border2),
                width: 1.0,
                radius: h::MENU_R.into(),
            },
            shadow: IcedShadow {
                color: Color {
                    a: 0.16,
                    ..color(t.palette.text)
                },
                offset: Vector::new(0.0, 4.0),
                blur_radius: 16.0,
            },
            ..container::Style::default()
        })
        .into()
}

fn self_menu_popover<'a>(t: &Skin, width: f32, scale: f32) -> Element<'a, Action> {
    let t = *t;
    let rows = vec![
        menu_row(
            &t,
            crate::icons::Glyph::Settings,
            Key::SettingsTitle.into(),
            false,
            scale,
            Action::OpenSettings,
        ),
        menu_divider(&t),
        menu_row(
            &t,
            crate::icons::Glyph::SignOut,
            Key::SignOutOnThisDevice.into(),
            true,
            scale,
            Action::SignOut,
        ),
    ];
    popover_box(&t, width, rows)
}

/// Group / DM `•••` menu: View profile, Find in chat and, for people who
/// can manage the group, Rename, Members and (after a divider, red)
/// Delete group. The three manage entries share one condition, so they
/// always appear together.
pub fn group_menu_popover<'a>(t: &Skin, can_manage: bool, scale: f32) -> Element<'a, Action> {
    use crate::home::GroupMenuEntry as E;
    use crate::icons::Glyph;
    let t = *t;
    let mut rows = Vec::new();
    for entry in crate::home::group_menu_entries(can_manage) {
        let (glyph, key, danger, on) = match entry {
            E::Profile => (
                Glyph::Profile,
                Key::GroupMenuProfile,
                false,
                Action::GroupProfileOpen,
            ),
            E::Find => (
                Glyph::Search,
                Key::GroupMenuFind,
                false,
                Action::FindInChatOpen,
            ),
            E::Rename => (
                Glyph::Pencil,
                Key::GroupMenuRename,
                false,
                Action::GroupRenameOpen,
            ),
            E::Members => (
                Glyph::Members,
                Key::GroupProfileMembers,
                false,
                Action::GroupMembersOpen,
            ),
            E::Delete => {
                rows.push(menu_divider(&t));
                (
                    Glyph::Delete,
                    Key::GroupMenuDelete,
                    true,
                    Action::GroupDeleteAsk,
                )
            }
        };
        rows.push(menu_row(&t, glyph, key.into(), danger, scale, on));
    }
    popover_box(&t, robroz_tokens::home::MENU_W, rows)
}

/// Shared visibility, ordering and hidden-toggle label for every skin.
fn sidebar_contents<'a>(home: &HomeList<'a>) -> (Vec<&'a Conversation>, Option<String>) {
    let mut hidden_count = 0usize;
    let mut pinned = Vec::new();
    let mut normal = Vec::new();
    for c in home.list.matching(home.query) {
        if home.hidden_groups.contains(&c.group_id) {
            hidden_count += 1;
            if !home.show_hidden {
                continue;
            }
        }
        if home.pinned_groups.contains(&c.group_id) {
            pinned.push(c);
        } else {
            normal.push(c);
        }
    }
    pinned.extend(normal);
    let toggle = if hidden_count == 0 {
        None
    } else if home.show_hidden {
        Some(crate::i18n::t(Key::SidebarHideHidden).to_string())
    } else {
        Some(Key::SidebarShowHidden.fill(&[&hidden_count]))
    };
    (pinned, toggle)
}

/// The IM list: a `+` on top, 64px rows, a floating search capsule and
/// the self-row (Settings / sign out). `width` fits the preview line.
pub fn conversation_list<'a>(t: &Skin, home: HomeList<'a>) -> Element<'a, Action> {
    use robroz_tokens::home as h;
    let mut rows = column![].spacing(0);
    let mut tasks_btn_row = row![text(tasks::ENTRY)
        .size(t.type_.body)
        .font(semibold())
        .color(color(t.palette.text)),]
    .spacing(6.0)
    .align_y(Alignment::Center);
    if home.active_tasks > 0 {
        let badge_bg = color(t.primary_colors().map_or(t.palette.accent, |p| p.fill));
        let badge_fg = color(t.palette.on_accent);
        tasks_btn_row = tasks_btn_row.push(
            container(
                text(home.active_tasks.to_string())
                    .size(t.type_.foot)
                    .font(semibold())
                    .color(badge_fg),
            )
            .padding([1.0, 6.0])
            .style(move |_: &IcedTheme| container::Style {
                background: Some(badge_bg.into()),
                border: Border {
                    radius: 999.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        );
    }
    let tasks_btn = if let Some(c) = t.chrome {
        button(
            container(tasks_btn_row)
                .height(Fill)
                .align_y(Alignment::Center),
        )
        .height(Length::Fixed(c.sidebar_button_h))
        .padding([0.0, 10.0])
        .style(sidebar_tool_style(*t))
        .on_press(Action::TasksOpen)
    } else {
        button(tasks_btn_row)
            .padding([6.0, 10.0])
            .style(float_button_style(*t))
            .on_press(Action::TasksOpen)
    };
    let tools = row![tasks_btn, Space::new().width(Fill), plus_button(t)]
        .align_y(Alignment::Center)
        .width(Fill);
    let mac = t.chrome.is_some();
    let sidebar_top: Option<Element<'a, Action>> = if mac && home.show_tools {
        Some(
            column![
                container(tools)
                    .width(Fill)
                    .height(Length::Fixed(chat_header_height(t) - t.stroke.divider))
                    .align_y(Alignment::Center)
                    .padding(Padding::from([0.0, 16.0])),
                divider(t, 0.0)
            ]
            .width(Fill)
            .into(),
        )
    } else if home.show_tools {
        rows = rows.push(container(tools).width(Fill).padding(8.0));
        None
    } else {
        None
    };
    if mac {
        rows = rows.push(Space::new().height(4.0));
    }
    // All skins, including Adwaita's boxed list, render the same filtered rows
    // and the toggle derived from that same state.
    let (shown, hidden_toggle) = sidebar_contents(&home);
    if home.list.is_empty() {
        rows = rows.push(
            container(
                text(conversations::EMPTY_HINT)
                    .size(t.type_.empty_hint)
                    .color(color(t.palette.text2)),
            )
            .padding(12.0),
        );
    } else if shown.is_empty() {
        rows = rows.push(
            container(
                text(Key::FindInChatNoResults)
                    .size(t.type_.empty_hint)
                    .color(color(t.palette.text2)),
            )
            .padding(12.0),
        );
    } else if let Some(radius) = t.chrome.and_then(|c| c.boxed_list) {
        // Adwaita boxed list: all rows inside one rounded card, split by
        // 1px separators.
        let mut boxed = column![].spacing(0).width(Fill);
        for (i, c) in shown.into_iter().enumerate() {
            if i > 0 {
                boxed = boxed.push(divider(t, 0.0));
            }
            boxed = boxed.push(conversation_row(
                t,
                c,
                home.selected == Some(c.group_id.as_str()),
                home.paused_groups.contains(&c.group_id),
                home.now,
                home.width - 16.0,
            ));
        }
        let boxed_bg = t.palette.surface;
        let boxed_border = t.palette.border;
        rows =
            rows.push(
                container(container(boxed).width(Fill).clip(true).style(move |_| {
                    container::Style {
                        background: Some(color(boxed_bg).into()),
                        border: Border {
                            color: color(boxed_border),
                            width: 1.0,
                            radius: radius.into(),
                        },
                        ..container::Style::default()
                    }
                }))
                .width(Fill)
                .padding(Padding::from([8.0, 8.0])),
            );
    } else {
        for c in shown {
            rows = rows.push(conversation_row(
                t,
                c,
                home.selected == Some(c.group_id.as_str()),
                home.paused_groups.contains(&c.group_id),
                home.now,
                home.width,
            ));
        }
    }
    if let Some(lbl) = hidden_toggle {
        rows = rows.push(
            container(
                button(
                    text(lbl)
                        .size(12.0)
                        .font(chinese_punctuation_font())
                        .color(color(t.palette.text3)),
                )
                .padding(Padding::from([4.0, 10.0]))
                .style(nav_button_style(*t, false))
                .on_press(Action::SidebarToggleHidden),
            )
            .width(Fill)
            .padding(Padding::from([4.0, 8.0])),
        );
    }
    // Room to scroll the last row above the floating capsule and self-row.
    rows = rows.push(Space::new().height(h::SEARCH + h::SEARCH_LIFT + h::CARD_ROW + 12.0));
    let inset = if mac { 8.0 } else { 0.0 };
    let list: Element<'a, Action> = if mac {
        container(scrollable(rows).height(Fill).width(Fill))
            .width(Fill)
            .height(Fill)
            .padding(Padding {
                left: inset,
                right: inset,
                bottom: inset,
                top: 0.0,
            })
            .into()
    } else {
        scrollable(rows).height(Fill).width(Fill).into()
    };
    let footer_gap = t.chrome.map_or(8.0, |c| c.search_gap);
    let (search_h, _) = sidebar_search_metrics(t);
    let self_h = if mac { 32.0 } else { h::CARD_ROW };
    let mut footer = column![].spacing(footer_gap);
    if let Some(name) = home.me_name {
        footer = footer.push(self_row(t, name, home.self_menu));
    }
    footer = footer.push(search_capsule(t, home.query, home.scale));
    let footer = container(footer).width(Fill).padding(Padding {
        bottom: h::SEARCH_LIFT + inset,
        left: 12.0 + inset,
        right: 12.0 + inset,
        top: 0.0,
    });
    let footer = container(footer)
        .width(Fill)
        .height(Fill)
        .align_y(Alignment::End);
    let layers: Element<'a, Action> = if home.self_menu && home.me_name.is_some() {
        // The menu floats 4px above the self row: it is its own layer, so
        // the row and the search capsule do not move when it opens. The
        // dismiss layer sits under the footer so the row still toggles it.
        let width = h::MENU_W.min((home.width - 16.0).max(0.0));
        let menu = container(self_menu_popover(t, width, home.scale))
            .width(Fill)
            .height(Fill)
            .align_y(Alignment::End)
            .padding(Padding {
                left: 12.0 + inset,
                bottom: h::SEARCH_LIFT + inset + search_h + footer_gap + self_h + h::MENU_GAP,
                ..Padding::ZERO
            });
        iced::widget::stack![
            list,
            menu_dismiss_layer(Action::SelfMenuClose),
            footer,
            menu
        ]
        .width(Fill)
        .height(Fill)
        .into()
    } else {
        iced::widget::stack![list, footer]
            .width(Fill)
            .height(Fill)
            .into()
    };
    match sidebar_top {
        Some(top) => column![top, layers].width(Fill).height(Fill).into(),
        None => layers,
    }
}

// ---------- Chat page ----------

/// Rename state for a bro DM's header; `None` in groups.
#[derive(Debug, Clone, Copy, Default)]
pub struct HeaderRename<'a> {
    /// `Some(draft)` while editing.
    pub draft: Option<&'a str>,
    pub saving: bool,
    /// Last rename error.
    pub note: Option<&'a str>,
}

/// Widget id of the rename box, focused when editing starts.
pub const RENAME_INPUT: &str = "robroz-rename-bro";

/// Widget id of the sidebar/list search box.
pub const SEARCH_INPUT: &str = "robroz-search-input";

/// Widget id of the chat composer text input.
pub const COMPOSER_INPUT: &str = "robroz-composer-input";

/// Web-only IME visuals for the shared composer and search capsule.
/// Desktop never sets this, so native skins stay unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WebImeVisual {
    pub composer_focused: bool,
    pub search_focused: bool,
    pub composing: bool,
    pub preedit: String,
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static WEB_IME_VISUAL: std::cell::RefCell<WebImeVisual> =
        std::cell::RefCell::new(WebImeVisual::default());
}

/// Update web IME visuals. No-op on native targets.
pub fn set_web_ime_visual(visual: WebImeVisual) {
    #[cfg(target_arch = "wasm32")]
    WEB_IME_VISUAL.with(|cell| *cell.borrow_mut() = visual);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = visual;
}

fn web_ime_visual() -> WebImeVisual {
    #[cfg(target_arch = "wasm32")]
    {
        WEB_IME_VISUAL.with(|cell| cell.borrow().clone())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        WebImeVisual::default()
    }
}

const WEB_FOCUS_BORDER: Color = Color::from_rgb(
    0xb8 as f32 / 255.0,
    0x4d as f32 / 255.0,
    0x1b as f32 / 255.0,
);

/// Reserved height of the chat title bar, not counting a rename error line.
/// The feed is padded by this so the first card sits below the bar, and
/// the bar itself is an opaque `window` fill so scrolled messages cannot
/// draw through it.
pub fn chat_header_height(t: &Skin) -> f32 {
    t.controls
        .touch_target
        .max(t.controls.button_h)
        .max(robroz_tokens::home::FLOAT_BTN)
        + 12.0
}

/// Who is in the title capsule: up to three avatars, then `+N`.
#[derive(Debug, Clone, Copy, Default)]
pub struct HeaderBros<'a> {
    pub avatars: &'a [crate::avatar::BroAvatar],
    pub more: usize,
    /// You own this DM's bro: View profile opens its avatar page.
    pub can_edit: bool,
    /// `contract-v0.4.11`: show 「已暂停」 badge in header when paused.
    pub paused: bool,
    /// Hide the round menu button. Desktop: false. The web shell sets true
    /// because the group menu is not available there yet.
    pub hide_menu: bool,
}

fn chat_header_row<'a>(
    t: &Skin,
    name: &str,
    dm: bool,
    back: bool,
    unread: u64,
    rename: Option<HeaderRename<'_>>,
    bros: HeaderBros<'_>,
) -> iced::widget::Row<'a, Action> {
    use robroz_tokens::base::avatar as tok;
    use robroz_tokens::home as h;
    let hbtn = h::FLOAT_BTN;
    let mut bar = row![].spacing(8).align_y(Alignment::Center);
    if back {
        // Chevron icon and unread count share one centre line, 4px apart.
        let mut back_label = row![crate::icons::icon(
            crate::icons::Glyph::Back,
            t.palette.text,
            h::MORE_ICON,
            2.0,
        )]
        .spacing(h::BACK_GAP)
        .align_y(Alignment::Center);
        if unread > 0 {
            let n = if unread > 99 {
                "99+".into()
            } else {
                unread.to_string()
            };
            back_label = back_label.push(
                text(n)
                    .size(12.0)
                    .color(color(t.palette.text2))
                    .align_y(Alignment::Center),
            );
        }
        bar = bar.push(
            button(
                container(back_label)
                    .height(Fill)
                    .align_y(Alignment::Center),
            )
            .height(Length::Fixed(hbtn))
            .padding(Padding::from([0.0, 12.0]))
            .style({
                let t = *t;
                move |theme, status| {
                    if t.chrome.is_some_and(|c| c.flat_back) {
                        flat_button_style(t)(theme, status)
                    } else {
                        float_button_style(t)(theme, status)
                    }
                }
            })
            .on_press(Action::BackToList),
        );
    }
    let title = || {
        text(name.to_string())
            .size(t.type_.list_title)
            .font(medium_on_web(bold()))
            .wrapping(Wrapping::None)
            .color(color(t.palette.text))
    };
    match rename {
        Some(HeaderRename {
            draft: Some(draft),
            saving,
            ..
        }) => {
            let mut input = text_input(conversations::RENAME_PLACEHOLDER.as_str(), draft)
                .id(RENAME_INPUT)
                .size(t.type_.row_name)
                .padding(Padding::from([6.0, 8.0]));
            if !saving {
                input = input
                    .on_input(|text| Action::RenameEdit { text })
                    .on_submit(Action::RenameSave);
            }
            let changed = !draft.trim().is_empty() && draft.trim() != name.trim();
            bar = bar
                .push(container(input).width(Fill))
                .push(btn(
                    t,
                    Key::ViewRenameSave.into(),
                    Look::Primary,
                    Leading::None,
                    (!saving && changed).then_some(Action::RenameSave),
                ))
                .push(btn(
                    t,
                    Key::ViewRenameCancel.into(),
                    Look::Secondary,
                    Leading::None,
                    (!saving).then_some(Action::RenameCancel),
                ));
        }
        _ => {
            let mut inner = row![].spacing(8).align_y(Alignment::Center);
            if !bros.avatars.is_empty() {
                inner = inner.push(crate::avatar_view::avatar_stack(
                    t,
                    bros.avatars,
                    bros.more,
                    if t.chrome.is_some_and(|c| c.flat_chat_title) {
                        t.palette.window
                    } else {
                        t.palette.surface
                    },
                ));
            }
            inner = match rename {
                Some(_) => inner.push(
                    button(
                        row![
                            title(),
                            text(conversations::RENAME_HINT)
                                .size(t.type_.tag)
                                .color(color(t.palette.text3)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding::from([4.0, 6.0]))
                    .style(nav_button_style(*t, false))
                    .on_press(Action::RenameStart),
                ),
                None => inner.push(title()),
            };
            if dm {
                inner = inner.push(tag(t, Key::ViewDmTag.as_str(), t.palette.text2));
            }
            if bros.paused {
                let warn = admin_warning_color(t);
                inner = inner.push(
                    container(
                        text(Key::BroPausedBadge)
                            .size(11.0)
                            .font(semibold())
                            .color(warn)
                            .wrapping(Wrapping::None),
                    )
                    .padding(Padding::from([1.0, 6.0]))
                    .style(move |_| container::Style {
                        border: Border {
                            color: warn,
                            width: 1.0,
                            radius: 4.0.into(),
                        },
                        ..container::Style::default()
                    }),
                );
            }
            let flat_title = t.chrome.is_some_and(|c| c.flat_chat_title);
            let left = if flat_title {
                0.0
            } else if bros.avatars.is_empty() {
                14.0
            } else {
                tok::TITLE_PAD
            };
            bar = bar.push(
                container(inner)
                    .height(Length::Fixed(tok::TITLE_HEIGHT))
                    .align_y(Alignment::Center)
                    .padding(Padding {
                        top: 0.0,
                        right: if flat_title { 0.0 } else { 14.0 },
                        bottom: 0.0,
                        left,
                    })
                    .style(crate::avatar_view::capsule_style(*t)),
            );
            bar = bar.push(space::horizontal());
            if !bros.hide_menu {
                bar = bar.push(crate::avatar_view::round_button(
                    t,
                    crate::icons::Glyph::More,
                    Action::GroupMenuOpen,
                ));
            }
        }
    }
    bar
}

/// Top of the chat page: a floating bar with the stacked bro avatars
/// (24px, 8px overlap, at most three then `+N`), the group or bro name
/// and `私聊` for a DM; on the right a round `…` that opens the group
/// menu. `back` adds 「‹」 and the unread count from other chats, for
/// narrow screens. There is no divider under the bar.
pub fn chat_header<'a>(
    t: &Skin,
    name: &str,
    dm: bool,
    back: bool,
    unread: u64,
    rename: Option<HeaderRename<'_>>,
    bros: HeaderBros<'_>,
) -> Element<'a, Action> {
    let bar = chat_header_row(t, name, dm, back, unread, rename, bros);
    let mut col = column![container(bar)
        .width(Fill)
        .height(Length::Fixed(chat_header_height(t)))
        .align_y(Alignment::Center)]
    .spacing(0);
    if let Some(note) = rename.and_then(|r| r.note) {
        col = col.push(container(footnote(&t, note.to_string())).padding(Padding {
            bottom: 6.0,
            ..Padding::ZERO
        }));
    }
    let bg = t.palette.window;
    if t.chrome.is_some() {
        // Overlay the full-width hairline at the bottom edge without
        // changing the height reserved for the header.
        let header = container(col)
            .width(Fill)
            .padding(Padding::from([0.0, t.metrics.stream_padding]))
            .style(move |_| container::Style {
                background: Some(color(bg).into()),
                ..container::Style::default()
            });
        return iced::widget::stack![
            header,
            container(divider(t, 0.0))
                .width(Fill)
                .height(Fill)
                .align_y(Alignment::End)
        ]
        .width(Fill)
        .into();
    }
    container(col)
        .width(Fill)
        .padding(Padding::from([0.0, t.metrics.stream_padding]))
        .style(move |_| container::Style {
            background: Some(color(bg).into()),
            border: Border::default(),
            ..container::Style::default()
        })
        .into()
}

/// Web chat header: the trailing control is in the same row as the title,
/// and the divider spans the whole header.
#[allow(clippy::too_many_arguments)]
pub fn chat_header_with_trailing<'a, M: 'a>(
    t: &Skin,
    name: &str,
    dm: bool,
    back: bool,
    unread: u64,
    bros: HeaderBros<'_>,
    trailing: Element<'a, M>,
    map: impl Fn(Action) -> M + 'a,
    horizontal_padding: f32,
) -> Element<'a, M> {
    let bar = chat_header_row(t, name, dm, back, unread, None, bros).width(Fill);
    let leading: Element<'a, M> = Element::from(bar).map(map);
    let content = container(
        row![leading, trailing]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Fill),
    )
    .width(Fill)
    .height(Length::Fixed(chat_header_height(t)))
    .align_y(Alignment::Center)
    .padding(Padding::from([0.0, horizontal_padding]));
    let bg = t.palette.window;
    container(column![content, divider(t, 0.0)].spacing(0).width(Fill))
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(color(bg).into()),
            ..container::Style::default()
        })
        .into()
}

/// Centred date line between runs that fall on different local days.
pub fn date_separator<'a, M: 'a>(t: &Skin, label: String) -> Element<'a, M> {
    let gap = t.chat.date_gap;
    container(
        text(label)
            .size(t.chat.date_size)
            .color(color(t.palette.text3)),
    )
    .width(Fill)
    .center_x(Fill)
    .padding(Padding::from([gap, 0.0]))
    .into()
}

/// Bottom of the chat page: a radius-20 card with the input and a 32px
/// send button at the bottom right. An attachment-thumbnail row is
/// reserved above the input inside the card, and is omitted while there
/// are no attachments (the feature is not wired yet). Enter sends.
/// `note` is the last send error, shown above the card. There is no +
/// or microphone button until those actions exist.
pub fn composer<'a>(
    t: &Skin,
    draft: &str,
    hint: &str,
    sending: bool,
    note: Option<&str>,
    append_bot_name: Option<&str>,
) -> Element<'a, Action> {
    let c = &t.chat;
    let ime = web_ime_visual();
    let can_send = !sending && !ime.composing && !draft.trim().is_empty();
    let mut input = text_input(hint, draft)
        .id(COMPOSER_INPUT)
        .size(t.type_.body)
        .padding(Padding {
            top: 0.0,
            right: 8.0,
            bottom: 0.0,
            left: c.composer_pad_left,
        })
        .style(composer_input_style(*t));
    if !sending {
        input = input
            .on_input(|text| Action::ComposerEdit { text })
            .on_submit(Action::ComposerSend);
    }
    let arrow = text("↑").size(16).color(faded(
        t.palette.on_accent,
        if can_send {
            1.0
        } else {
            c.composer_send_empty_opacity
        },
    ));
    let mut send = button(
        container(arrow)
            .width(Length::Fixed(c.composer_send))
            .height(Length::Fixed(c.composer_send))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .padding(0)
    .width(Length::Fixed(c.composer_send))
    .height(Length::Fixed(c.composer_send))
    .style(composer_send_style(*t, can_send));
    if can_send {
        send = send.on_press(Action::ComposerSend);
    }
    let input: Element<'a, Action> = if ime.composer_focused || ime.composing {
        Element::new(ImeMarks {
            child: input.into(),
            draft: draft.to_string(),
            preedit: ime.preedit.clone(),
            composing: ime.composing,
            focused: ime.composer_focused,
            text_size: t.type_.body,
            pad_left: c.composer_pad_left,
            color: t.palette.text,
        })
    } else {
        input.into()
    };
    let send_inside = t.chrome.is_some_and(|c| c.composer_send_inside);
    let input_row: Element<'a, Action> = if send_inside {
        // Include the card border so the gap is measured from its inner edge.
        let right = 8.0 + t.stroke.card;
        let vertical = 8.0 + t.stroke.card;
        let height = c
            .composer_height
            .max(c.composer_send.max(if t.narrow { 44.0 } else { 0.0 }) + 2.0 * vertical);
        row![
            container(input)
                .width(Fill)
                .height(Fill)
                .align_y(Alignment::Center),
            send
        ]
        .spacing(0)
        .align_y(Alignment::Center)
        .height(Length::Fixed(height))
        .padding(Padding {
            top: vertical,
            right,
            bottom: vertical,
            left: 0.0,
        })
        .into()
    } else {
        row![
            container(input)
                .width(Fill)
                .height(Fill)
                .align_y(Alignment::Center),
            send
        ]
        .spacing(0)
        .align_y(Alignment::End)
        .height(Length::Fixed(c.composer_height - c.composer_send_inset))
        .padding(Padding {
            top: 0.0,
            right: c.composer_send_inset,
            bottom: c.composer_send_inset,
            left: 0.0,
        })
        .into()
    };

    // The 56px thumbnail row is reserved above this input row. It is
    // not drawn while there are no attachments.
    let mut card_body = column![];
    card_body = push_composer_thumbs(card_body, *t, &[]);
    card_body = card_body.push(input_row);
    let mut card = container(card_body)
        .width(Fill)
        .style(composer_card_style(*t));
    if send_inside {
        card = card.clip(true);
    }
    let mut col = column![].spacing(4);
    if let Some(n) = note {
        col = col.push(footnote(t, n.to_string()));
    }
    if let Some(bot_name) = append_bot_name {
        let skin = *t;
        let clear = button(
            text("×")
                .size(skin.type_.foot)
                .color(color(skin.palette.text2)),
        )
        .padding(Padding::from([1.0, 6.0]))
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: hovered.then(|| color(skin.palette.control_hover).into()),
                text_color: color(skin.palette.text2),
                border: Border::default().rounded(skin.radii.button),
                ..button::Style::default()
            }
        })
        .on_press(Action::AppendClear);
        let bar = container(
            row![
                text(append_bar_label(bot_name))
                    .size(skin.type_.foot)
                    .color(color(skin.palette.text2)),
                space::horizontal(),
                clear,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .width(Fill)
        .padding(Padding::from([5.0, 12.0]))
        .style(move |_| container::Style {
            background: Some(color(skin.palette.sunken).into()),
            text_color: Some(color(skin.palette.text2)),
            border: Border::default()
                .width(skin.stroke.card)
                .color(color(skin.palette.border))
                .rounded(10.0),
            ..container::Style::default()
        });
        col = col.push(bar);
    }
    col = col.push(card);
    container(col)
        .width(Fill)
        .padding(Padding {
            top: 0.0,
            right: 0.0,
            bottom: c.composer_bottom,
            left: 0.0,
        })
        .into()
}

/// A reserved thumbnail for the composer attachment row. The row stays
/// hidden until something is placed here.
struct ComposerThumb {
    name: String,
}

fn push_composer_thumbs<'a>(
    col: iced::widget::Column<'a, Action>,
    t: Skin,
    thumbs: &'a [ComposerThumb],
) -> iced::widget::Column<'a, Action> {
    if thumbs.is_empty() {
        return col;
    }
    let size = t.chat.thumb_size;
    col.push(
        row(thumbs.iter().map(|thumb| {
            container(
                text(thumb.name.as_str())
                    .size(t.type_.tag)
                    .color(color(t.palette.text)),
            )
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .padding(4)
            .style(move |_: &IcedTheme| container::Style {
                background: Some(color(t.palette.sunken).into()),
                border: Border::default()
                    .width(t.stroke.card)
                    .color(color(t.palette.border))
                    .rounded(8.0),
                ..container::Style::default()
            })
            .into()
        }))
        .spacing(8)
        .padding(Padding {
            top: t.chat.composer_send_inset,
            right: t.chat.composer_send_inset,
            bottom: 0.0,
            left: t.chat.composer_pad_left,
        }),
    )
}

/// Draws the IME caret and preedit underline over a composer input.
struct ImeMarks<'a> {
    child: Element<'a, Action>,
    draft: String,
    preedit: String,
    composing: bool,
    focused: bool,
    text_size: f32,
    pad_left: f32,
    color: crate::theme::Rgb,
}

impl iced::advanced::widget::Widget<Action, iced::Theme, iced::Renderer> for ImeMarks<'_> {
    fn children(&self) -> Vec<iced::advanced::widget::Tree> {
        vec![iced::advanced::widget::Tree::new(&self.child)]
    }
    fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.child));
    }
    fn size(&self) -> iced::Size<Length> {
        self.child.as_widget().size()
    }
    fn layout(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        self.child
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }
    fn update(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        event: &iced::Event,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::advanced::mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Action>,
        viewport: &iced::Rectangle,
    ) {
        self.child.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }
    fn operate(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        self.child
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn mouse_interaction(
        &self,
        tree: &iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::advanced::mouse::Cursor,
        viewport: &iced::Rectangle,
        renderer: &iced::Renderer,
    ) -> iced::advanced::mouse::Interaction {
        self.child.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
    fn draw(
        &self,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::advanced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        self.child.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        let bounds = layout.bounds();
        let ink = color(self.color);
        let text_x = bounds.x + self.pad_left;
        if self.composing && !self.preedit.is_empty() {
            let start = self.draft.rfind(&self.preedit).unwrap_or(self.draft.len());
            let prefix = &self.draft[..start];
            let x0 = text_x + measure_text_width(prefix, self.text_size);
            let x1 = x0 + measure_text_width(&self.preedit, self.text_size);
            let y = bounds.y + bounds.height * 0.5 + self.text_size * 0.55;
            iced::advanced::Renderer::fill_quad(
                renderer,
                iced::advanced::renderer::Quad {
                    bounds: iced::Rectangle {
                        x: x0,
                        y,
                        width: (x1 - x0).max(1.0),
                        height: 1.0,
                    },
                    ..iced::advanced::renderer::Quad::default()
                },
                ink,
            );
        }
        if self.focused {
            let x = text_x + measure_text_width(&self.draft, self.text_size) + 1.0;
            let h = self.text_size + 2.0;
            let y = bounds.y + (bounds.height - h) * 0.5;
            iced::advanced::Renderer::fill_quad(
                renderer,
                iced::advanced::renderer::Quad {
                    bounds: iced::Rectangle {
                        x,
                        y,
                        width: 1.0,
                        height: h,
                    },
                    ..iced::advanced::renderer::Quad::default()
                },
                ink,
            );
        }
    }
}

fn measure_text_width(content: &str, size: f32) -> f32 {
    use iced::advanced::text::{self, Paragraph as _};
    if content.is_empty() {
        return 0.0;
    }
    let paragraph = <iced::Renderer as text::Renderer>::Paragraph::with_text(text::Text {
        content,
        bounds: iced::Size::new(f32::INFINITY, f32::INFINITY),
        size: iced::Pixels(size),
        line_height: text::LineHeight::default(),
        font: regular(),
        align_x: text::Alignment::Left,
        align_y: iced::alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
    });
    paragraph.min_width()
}

fn composer_input_style(t: Skin) -> impl Fn(&IcedTheme, text_input::Status) -> text_input::Style {
    move |_, _| {
        let sel = t.palette.selection;
        text_input::Style {
            background: Color::TRANSPARENT.into(),
            border: Border::default(),
            icon: color(t.palette.text),
            placeholder: color(t.palette.text3),
            value: color(t.palette.text),
            selection: faded(sel.rgb, sel.alpha),
        }
    }
}

fn composer_card_style(t: Skin) -> impl Fn(&IcedTheme) -> container::Style {
    let focused = web_ime_visual().composer_focused;
    move |_| container::Style {
        background: Some(color(t.palette.surface).into()),
        border: Border::default()
            .width(if focused { 1.0 } else { t.stroke.card })
            .color(if focused {
                WEB_FOCUS_BORDER
            } else {
                color(t.palette.border)
            })
            .rounded(t.control_radius(t.chat.composer_radius)),
        ..container::Style::default()
    }
}

fn composer_send_style(
    t: Skin,
    can_send: bool,
) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    let alpha = if can_send {
        1.0
    } else {
        t.chat.composer_send_empty_opacity
    };
    let fill = faded(t.palette.accent_strong, alpha);
    let r = t.chat.composer_send / 2.0;
    move |_, status| button::Style {
        background: Some(
            fluent_primary_fill(&t, status)
                .filter(|_| can_send)
                .map_or(fill, |v| faded(v, alpha))
                .into(),
        ),
        text_color: faded(t.palette.on_accent, alpha),
        border: Border::default().rounded(r),
        shadow: IcedShadow::default(),
        snap: false,
    }
}

// ---------- 联网搜索 page ----------

/// The 联网搜索 page: provider, key or address, one test after each save.
pub fn search_panel<'a>(t: &Skin, page: &'a search::Page, titled: bool) -> Element<'a, Action> {
    use search::Provider;
    let m = t.metrics;
    let busy = page.busy;
    let mut col = column![];
    if titled {
        let mut head = row![text(search::TITLE)
            .size(t.type_.list_title)
            .font(bold())
            .color(color(t.palette.text))]
        .spacing(t.controls.button_gap)
        .align_y(Alignment::Center);
        if page.from_env() {
            head = head.push(
                container(
                    text(search::FROM_ENV)
                        .size(t.type_.tag)
                        .color(color(t.palette.text2)),
                )
                .padding(Padding::from([2.0, m.tag_pad_h]))
                .style(card_style(*t)),
            );
        }
        col = column![
            container(head)
                .height(Length::Fixed(m.panel_head_height))
                .padding(Padding::from([0.0, m.row_pad_h]))
                .align_y(Alignment::Center),
            divider(t, 0.0),
        ];
    } else if page.from_env() {
        col = col.push(
            container(
                text(search::FROM_ENV)
                    .size(t.type_.tag)
                    .color(color(t.palette.text2)),
            )
            .padding(Padding::from([2.0, m.tag_pad_h])),
        );
    }
    let pad = Padding::from([m.row_pad_h * 0.75, m.row_pad_h]);
    let mut body = column![].spacing(10);
    if page.current.as_ref().is_some_and(|c| c.provider.is_none()) && page.provider.is_none() {
        body = body.push(text(search::NOT_SET).color(color(t.palette.text2)));
    }
    let mut picks = row![].spacing(t.controls.button_gap);
    for p in [Provider::Brave, Provider::Searxng] {
        let look = if page.provider == Some(p) {
            Look::Selected
        } else {
            Look::Secondary
        };
        picks = picks.push(btn(
            t,
            p.label().into(),
            look,
            Leading::None,
            (!busy).then_some(Action::SearchPick { provider: p }),
        ));
    }
    body = body.push(picks);
    match page.provider {
        Some(Provider::Brave) => {
            body = body.push(masked_key_row(
                t,
                &page.key,
                search::KEY_PLACEHOLDER.as_str(),
                busy,
                |text| Action::SearchKey { text },
                Action::SearchClearKey,
                Action::SearchCancelKey,
                Some(Action::SearchSave),
            ));
        }
        Some(Provider::Searxng) => {
            let mut input = text_input(search::URL_PLACEHOLDER.as_str(), &page.url)
                .size(t.type_.body)
                .padding(field_padding())
                .style(field_input_style(*t));
            if !busy {
                input = input
                    .on_input(|text| Action::SearchUrl { text })
                    .on_submit(Action::SearchSave);
            }
            body = body.push(input);
        }
        None => {}
    }
    let mut foot = row![btn(
        t,
        search::SAVE.into(),
        Look::Primary,
        Leading::None,
        page.can_save().then_some(Action::SearchSave),
    )]
    .spacing(t.controls.button_gap)
    .align_y(Alignment::Center);
    if let Some(line) = page.test_line() {
        let c = match page.test {
            Some(search::Test::Failed(_)) => t.palette.accent,
            _ => t.palette.text2,
        };
        foot = foot.push(text(line).size(t.type_.foot).color(color(c)));
    }
    body = body.push(foot);
    if let Some(note) = &page.note {
        body = body.push(inline_note(t, note));
    }
    col = col.push(container(body).padding(pad));
    container(col).width(Fill).style(card_style(*t)).into()
}

// ---------- 模型 page ----------

/// Shared fill for settings fields: the same white (or dark-theme base) as
/// iced's default text input, not the beige card `surface`.
fn field_fill(theme: &IcedTheme) -> Color {
    theme.extended_palette().background.base.color
}

fn field_padding() -> Padding {
    Padding::from([8.0, 10.0])
}

fn field_border(t: &Skin, c: Rgb) -> Border {
    Border {
        color: color(c),
        width: t.chrome.map_or(t.stroke.control, |c| c.field_border),
        radius: t.chrome.map_or(2.0, |c| c.field_radius).into(),
    }
}

fn field_pick_style(t: Skin) -> impl Fn(&IcedTheme, pick_list::Status) -> pick_list::Style {
    move |theme, status| {
        let border = match status {
            pick_list::Status::Hovered | pick_list::Status::Opened { .. } => t.palette.text,
            pick_list::Status::Active => t.palette.border,
        };
        pick_list::Style {
            text_color: color(t.palette.text),
            placeholder_color: color(t.palette.text3),
            handle_color: color(t.palette.text),
            background: field_fill(theme).into(),
            border: field_border(&t, border),
        }
    }
}

fn field_pick_menu_style(t: Skin) -> impl Fn(&IcedTheme) -> iced::widget::overlay::menu::Style {
    move |theme| iced::widget::overlay::menu::Style {
        background: field_fill(theme).into(),
        border: field_border(&t, t.palette.border),
        text_color: color(t.palette.text),
        selected_text_color: color(t.palette.text),
        selected_background: color(t.palette.control_hover).into(),
        shadow: IcedShadow::default(),
    }
}

fn field_input_style(t: Skin) -> impl Fn(&IcedTheme, text_input::Status) -> text_input::Style {
    move |theme, status| {
        let border = match status {
            text_input::Status::Focused { .. } => t.palette.focus,
            text_input::Status::Hovered => t.palette.text,
            text_input::Status::Active | text_input::Status::Disabled => t.palette.border,
        };
        let sel = t.palette.selection;
        text_input::Style {
            background: field_fill(theme).into(),
            border: field_border(&t, border),
            icon: color(t.palette.text),
            placeholder: color(t.palette.text3),
            value: color(t.palette.text),
            selection: faded(sel.rgb, sel.alpha),
        }
    }
}

/// Settings-page rule input: white fill even when disabled; text and
/// placeholder drop to 40% opacity. The 「添加」 button keeps its usual
/// disabled look.
fn review_rule_input_style(
    t: Skin,
) -> impl Fn(&IcedTheme, text_input::Status) -> text_input::Style {
    move |theme, status| {
        let disabled = matches!(status, text_input::Status::Disabled);
        let border = match status {
            text_input::Status::Focused { .. } => t.palette.focus,
            text_input::Status::Hovered => t.palette.text,
            text_input::Status::Active | text_input::Status::Disabled => t.palette.border,
        };
        let alpha = if disabled { 0.4 } else { 1.0 };
        let sel = t.palette.selection;
        text_input::Style {
            background: field_fill(theme).into(),
            border: field_border(&t, border),
            icon: faded(t.palette.text, alpha),
            placeholder: faded(t.palette.text3, alpha),
            value: faded(t.palette.text, alpha),
            selection: faded(sel.rgb, sel.alpha),
        }
    }
}

/// The 模型 page: preset, address, model name, masked key, one test after each save.
pub fn model_panel<'a>(t: &Skin, page: &'a model::Page, titled: bool) -> Element<'a, Action> {
    let m = t.metrics;
    let busy = page.busy;
    let mut col = column![];
    if titled {
        let mut head = row![text(model::TITLE)
            .size(t.type_.list_title)
            .font(bold())
            .color(color(t.palette.text))]
        .spacing(t.controls.button_gap)
        .align_y(Alignment::Center);
        if page.from_env() {
            head = head.push(
                container(
                    text(model::FROM_ENV)
                        .size(t.type_.tag)
                        .color(color(t.palette.text2)),
                )
                .padding(Padding::from([2.0, m.tag_pad_h]))
                .style(card_style(*t)),
            );
        }
        col = column![
            container(head)
                .height(Length::Fixed(m.panel_head_height))
                .padding(Padding::from([0.0, m.row_pad_h]))
                .align_y(Alignment::Center),
            divider(t, 0.0),
        ];
    } else if page.from_env() {
        col = col.push(
            container(
                text(model::FROM_ENV)
                    .size(t.type_.tag)
                    .color(color(t.palette.text2)),
            )
            .padding(Padding::from([2.0, m.tag_pad_h])),
        );
    }
    let pad = Padding::from([m.row_pad_h * 0.75, m.row_pad_h]);
    let mut body = column![].spacing(t.chrome.map_or(10.0, |c| c.field_group_gap));
    if page.not_set() {
        body = body.push(text(model::NOT_SET).color(color(t.palette.text2)));
    }
    let preset = pick_list(model::Preset::ALL, page.preset, |preset| {
        Action::ModelPick { preset }
    })
    .placeholder(model::PRESET_PLACEHOLDER)
    .text_size(t.type_.body)
    .padding(field_padding())
    .width(Fill)
    .handle(pick_list::Handle::Arrow { size: None })
    .style(field_pick_style(*t))
    .menu_style(field_pick_menu_style(*t));
    body = body.push(labelled(t, model::LABEL_PRESET.as_str(), preset));

    let mut url = text_input(model::URL_PLACEHOLDER, &page.url)
        .size(t.type_.body)
        .padding(field_padding())
        .style(field_input_style(*t));
    if !busy {
        url = url.on_input(|text| Action::ModelUrl { text });
    }
    body = body.push(labelled(t, model::LABEL_URL.as_str(), url));

    let mut name = text_input(page.model_placeholder(), &page.model)
        .size(t.type_.body)
        .padding(field_padding())
        .style(field_input_style(*t));
    if !busy {
        name = name
            .on_input(|text| Action::ModelName { text })
            .on_submit(Action::ModelSave);
    }
    let mut name_block = column![labelled(t, model::LABEL_MODEL.as_str(), name)];
    if page.preset == Some(model::Preset::OpenRouter) {
        name_block = name_block.push(
            text(model::OPENROUTER_HINT)
                .size(t.type_.foot)
                .color(color(t.palette.text3)),
        );
    }
    body = body.push(name_block.spacing(2.0));

    if page.shows_key() {
        body = body.push(labelled(
            t,
            model::LABEL_KEY.as_str(),
            masked_key_row(
                t,
                &page.key,
                model::KEY_PLACEHOLDER,
                busy,
                |text| Action::ModelKey { text },
                Action::ModelClearKey,
                Action::ModelCancelKey,
                Some(Action::ModelSave),
            ),
        ));
    }

    let mut save_skin = *t;
    if let Some(c) = t.chrome {
        save_skin.controls.button_h = c.save_h;
    }
    let mut foot = row![btn(
        &save_skin,
        model::SAVE.into(),
        Look::Primary,
        Leading::None,
        page.can_save().then_some(Action::ModelSave),
    )]
    .spacing(t.controls.button_gap)
    .align_y(Alignment::Center);
    match &page.test {
        Some(model::Test::Ok) => {
            foot = foot.push(
                row![
                    dot(t, Dot::Done),
                    text(model::WORKS)
                        .size(t.type_.foot)
                        .color(color(t.palette.text)),
                ]
                .spacing(6.0)
                .align_y(Alignment::Center),
            );
        }
        Some(model::Test::Failed(_)) => {
            if let Some(line) = page.test_line() {
                foot = foot.push(text(line).size(t.type_.foot).color(color(t.palette.accent)));
            }
        }
        Some(model::Test::Running) => {
            foot = foot.push(
                text(model::TESTING)
                    .size(t.type_.foot)
                    .color(color(t.palette.text2)),
            );
        }
        None => {}
    }
    body = body.push(foot);
    if let Some(note) = &page.note {
        body = body.push(inline_note(t, note));
    }
    col = col.push(container(body).padding(pad));
    container(col).width(Fill).style(card_style(*t)).into()
}
/// #68 confirm layout shared by the owner-DM card and the in-page card.
fn rule_confirm_fields<'a>(
    t: &Skin,
    kind: crate::cards::ActionKind,
    summary: &'a str,
    id: &'a str,
    state: &'a crate::cards::ApprovalState,
    show_buttons: bool,
    enabled: bool,
    note: Option<String>,
    mut col: iced::widget::Column<'a, Action>,
) -> iced::widget::Column<'a, Action> {
    if matches!(state, crate::cards::ApprovalState::Expired { .. }) {
        col = col.push(
            text(review_rules::EXPIRED)
                .size(t.type_.foot)
                .color(color(t.palette.text2)),
        );
        col = col.push(gap(t.metrics.head_gap));
    }
    col = col.push(body(t, summary));
    // Members cannot confirm, so they do not see this line — only the
    // waiting status and the rule text.
    if let Some(hint) =
        review_rules::confirm_hint(kind == crate::cards::ActionKind::RuleDelete, show_buttons)
    {
        col = col
            .push(gap(t.metrics.head_gap))
            .push(text(hint).size(t.type_.foot).color(color(t.palette.text2)));
    }
    if show_buttons {
        let (ok, look) = if kind == crate::cards::ActionKind::RuleDelete {
            (review_rules::DELETE_ACTION, Look::Danger)
        } else {
            (review_rules::ADD_ACTION, Look::Primary)
        };
        col = col.push(gap(t.metrics.body_gap)).push(buttons_row(
            t,
            vec![
                btn(
                    t,
                    ok.into(),
                    look,
                    Leading::None,
                    enabled.then(|| Action::Decide {
                        card: id.to_string(),
                        approve: true,
                    }),
                ),
                btn(
                    t,
                    review_rules::DROP.into(),
                    if enabled {
                        Look::Secondary
                    } else {
                        Look::Disabled
                    },
                    Leading::None,
                    enabled.then(|| Action::Decide {
                        card: id.to_string(),
                        approve: false,
                    }),
                ),
            ],
        ));
    }
    if let Some(note) = note {
        col = col.push(gap(t.metrics.foot_gap)).push(footnote(t, note));
    } else if let Some(foot) = status::approval_footnote(state, &Local) {
        col = col
            .push(gap(t.metrics.foot_gap))
            .push(approval_footnote_view(t, foot));
    }
    col
}

/// In-page confirm card on the 放行规则 settings page.
fn rule_confirm_on_page<'a>(
    t: &Skin,
    pending: &'a review_rules::Pending,
    enabled: bool,
    can_decide: bool,
) -> Element<'a, Action> {
    let kind = if pending.is_add() {
        crate::cards::ActionKind::RuleAdd
    } else {
        crate::cards::ActionKind::RuleDelete
    };
    // Only an admin may answer; everyone else gets the status line and
    // no buttons at all (not greyed out).
    let show_buttons = pending.is_open() && can_decide;
    let mut head = column![];
    if pending.is_open() && !can_decide {
        head = head
            .push(
                text(review_rules::WAITING_FOR_ADMIN)
                    .size(t.type_.foot)
                    .color(color(t.palette.text2)),
            )
            .push(gap(t.metrics.head_gap));
    }
    let col = rule_confirm_fields(
        t,
        kind,
        &pending.text,
        &pending.id,
        &pending.state,
        show_buttons,
        enabled,
        None,
        head,
    );
    container(col)
        .padding(card_padding(t))
        .width(Fill)
        .style(card_style(*t))
        .into()
}

/// Owner-DM card for adding or deleting a rule: #68 confirm layout.
fn rule_approval<'a>(
    t: &Skin,
    card: &'a ApprovalCard,
    ui: &CardUi,
    col: iced::widget::Column<'a, Action>,
) -> Element<'a, Action> {
    let actions = interact::approval_actions(card, ui);
    let show_buttons = matches!(actions, ApprovalActions::Decide { .. });
    let enabled = matches!(actions, ApprovalActions::Decide { enabled: true });
    let note = ui.note.as_ref().map(|n| n.text());
    frame(
        t,
        rule_confirm_fields(
            t,
            card.kind,
            &card.summary,
            &card.id,
            &card.state,
            show_buttons,
            enabled,
            note,
            col,
        )
        .into(),
    )
}

/// The 放行规则 page: add an input, list confirmed rules, confirm in place.
/// `can_decide`: [`review_rules::may_decide`] for the signed-in user.
pub fn review_rules_panel<'a>(
    t: &Skin,
    page: &'a review_rules::Page,
    can_decide: bool,
) -> Element<'a, Action> {
    let locked = page.locked();
    let mut body_col = column![].spacing(12).width(Fill);
    // Placeholder is a wrapping hint, not a single-line field string, so
    // a narrow window does not cut the English mid-word ("…PRs wher").
    let mut input = text_input("", &page.draft)
        .size(t.type_.body)
        .padding(field_padding())
        .width(Fill)
        .style(review_rule_input_style(*t));
    let can_edit = review_rules::shows_edit_controls(can_decide);
    if can_edit && !locked {
        input = input
            .on_input(|text| Action::ReviewDraft { text })
            .on_submit(Action::ReviewAdd);
    }
    if can_edit {
        let mut field = column![input].spacing(4).width(Fill);
        if page.draft.is_empty() {
            field = field.push(
                text(review_rules::PLACEHOLDER)
                    .size(t.type_.foot)
                    .color(color(t.palette.text3))
                    .wrapping(Wrapping::Word)
                    .width(Fill),
            );
        }
        body_col = body_col.push(
            row![
                field,
                btn(
                    t,
                    review_rules::ADD.into(),
                    Look::Primary,
                    Leading::None,
                    (!locked).then_some(Action::ReviewAdd),
                ),
            ]
            .spacing(t.controls.button_gap)
            .align_y(Alignment::Start),
        );
    }
    if let Some(note) = &page.note {
        if *note == review_rules::ALREADY_ANSWERED {
            body_col = body_col.push(
                text(note.as_str())
                    .size(t.type_.foot)
                    .color(color(t.palette.text2)),
            );
        } else {
            body_col = body_col.push(inline_note(t, note));
        }
    }
    let rules_slice = page.rules.as_deref().unwrap_or(&[]);
    let matched_delete_ids: Vec<&str> = rules_slice
        .iter()
        .filter_map(|r| {
            page.pending
                .iter()
                .find(|p| p.matches_delete_of(r))
                .map(|p| p.id.as_str())
        })
        .collect();
    for pending in &page.pending {
        if pending.is_add() || !matched_delete_ids.contains(&pending.id.as_str()) {
            body_col = body_col.push(rule_confirm_on_page(t, pending, !page.busy, can_decide));
        }
    }
    match &page.rules {
        None => {
            body_col = body_col.push(
                text(review_rules::LOADING)
                    .size(t.type_.body)
                    .color(color(t.palette.text2)),
            );
        }
        Some(rules) if rules.is_empty() && page.pending.is_empty() => {
            body_col = body_col.push(
                text(review_rules::EMPTY)
                    .size(t.type_.body)
                    .color(color(t.palette.text2)),
            );
        }
        Some(rules) => {
            for r in rules {
                if let Some(pending) = page.pending.iter().find(|p| p.matches_delete_of(r)) {
                    body_col =
                        body_col.push(rule_confirm_on_page(t, pending, !page.busy, can_decide));
                    continue;
                }
                let date = r.added_on(&Local);
                let mut row_el = column![text(r.text.as_str())
                    .size(t.type_.body)
                    .color(color(t.palette.text)),]
                .spacing(4);
                if !date.is_empty() {
                    row_el =
                        row_el.push(text(date).size(t.type_.foot).color(color(t.palette.text2)));
                }
                let id = r.id.clone();
                let rule_row: Element<'a, Action> = if can_edit {
                    row![
                        container(row_el).width(Fill),
                        danger_outline_button(
                            t,
                            review_rules::DELETE.into(),
                            (!locked).then_some(Action::ReviewDelete { id }),
                        ),
                    ]
                    .spacing(t.controls.button_gap)
                    .align_y(Alignment::Center)
                    .into()
                } else {
                    container(row_el).width(Fill).into()
                };
                body_col = body_col.push(rule_row);
            }
        }
    }
    body_col.into()
}

/// Data for the group profile page.
pub struct GroupProfile<'a> {
    pub name: &'a str,
    pub avatars: &'a [crate::avatar::BroAvatar],
    pub more: usize,
    pub can_manage: bool,
    pub routines_on: Option<u64>,
    pub members: Option<u64>,
    pub edit: Option<&'a str>,
    pub saving: bool,
    pub note: Option<&'a str>,
    pub copied: bool,
    pub menu_open: bool,
    pub scale: f32,
    pub settings: Option<&'a crate::cards::v048::GroupSettingsState>,
}

pub(crate) fn bro_avatar_row<'a>(t: &Skin, scale: f32) -> Element<'a, Action> {
    bro_profile_link(
        t,
        crate::icons::Glyph::Pencil,
        Key::AvatarTitle.into(),
        String::new(),
        scale,
        Action::AvatarPageOpen,
    )
}

pub(crate) fn bro_routines_row<'a>(t: &Skin, count: u64, scale: f32) -> Element<'a, Action> {
    bro_profile_link(
        t,
        crate::icons::Glyph::Routines,
        Key::BroRoutinesTitle.into(),
        Key::BroRoutinesCount.fill(&[&count]),
        scale,
        Action::OpenRoutines,
    )
}

fn bro_profile_link<'a>(
    t: &Skin,
    glyph: crate::icons::Glyph,
    title: String,
    value: String,
    scale: f32,
    on: Action,
) -> Element<'a, Action> {
    use robroz_tokens::home as h;
    let t_copy = *t;
    container(profile_card_row(t, glyph, title, value, scale, Some(on)))
        .width(Fill)
        .max_width(h::PROFILE_CARD_MAX)
        .style(move |_| container::Style {
            background: Some(color(t_copy.palette.surface).into()),
            border: Border {
                color: color(t_copy.palette.border2),
                width: 1.0,
                radius: h::CARD_R.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn profile_card_row<'a>(
    t: &Skin,
    glyph: crate::icons::Glyph,
    title: String,
    value: String,
    scale: f32,
    on: Option<Action>,
) -> Element<'a, Action> {
    use robroz_tokens::home as h;
    let body = container(
        row![
            crate::icons::icon(glyph, t.palette.text, h::CARD_ICON, scale),
            text(title)
                .size(t.type_.body)
                .color(color(t.palette.text))
                .width(Fill),
            text(value).size(t.type_.body).color(color(t.palette.text2)),
            text("›").size(18.0).color(color(t.palette.text3)),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .height(Fill)
    .align_y(Alignment::Center);
    let mut b = button(body)
        .width(Fill)
        .height(Length::Fixed(h::CARD_ROW))
        .padding(Padding::from([0.0, 16.0]))
        .style(conversation_row_style(*t, false));
    if let Some(on) = on {
        b = b.on_press(on);
    }
    b.into()
}

/// Top of a popover that belongs to a round top-bar button: 4px under it.
fn below_round_button(bar_top: f32, bar_h: f32) -> f32 {
    use robroz_tokens::base::avatar as tok;
    bar_top + (bar_h + tok::MORE_BUTTON) / 2.0 + robroz_tokens::home::MENU_GAP
}

fn profile_more_menu<'a>(t: &Skin, can_manage: bool, scale: f32) -> Element<'a, Action> {
    let t = *t;
    let mut rows = vec![menu_row(
        &t,
        crate::icons::Glyph::Copy,
        Key::GroupProfileCopyId.into(),
        false,
        scale,
        Action::GroupCopyId,
    )];
    if can_manage {
        rows.push(menu_divider(&t));
        rows.push(menu_row(
            &t,
            crate::icons::Glyph::Delete,
            Key::GroupMenuDelete.into(),
            true,
            scale,
            Action::GroupDeleteAsk,
        ));
    }
    container(popover_box(&t, robroz_tokens::home::MENU_W, rows))
        .width(Fill)
        .padding(Padding {
            top: below_round_button(PROFILE_BAR_PAD, robroz_tokens::base::avatar::MORE_BUTTON),
            right: PROFILE_BAR_PAD.max(t.metrics.stream_padding),
            ..Padding::ZERO
        })
        .align_x(Alignment::End)
        .into()
}

/// Vertical padding of the profile page's top bar.
const PROFILE_BAR_PAD: f32 = 8.0;

/// Group profile: 96px stacked avatars, name, Edit, Routines / Members
/// card, and a top-right `•••` with Copy ID and Delete group.
pub fn group_profile_page<'a>(t: &Skin, p: GroupProfile<'a>) -> Element<'a, Action> {
    use robroz_tokens::home as h;
    let t = *t;
    let back =
        crate::avatar_view::round_button(&t, crate::icons::Glyph::Back, Action::GroupProfileClose);
    let more =
        crate::avatar_view::round_button(&t, crate::icons::Glyph::More, Action::GroupMenuOpen);
    let title_key = if p.edit.is_some() {
        Key::GroupMenuRename
    } else {
        Key::MemoriesKindProfile
    };
    let title = text(title_key)
        .size(robroz_tokens::settings::TITLE)
        .font(bold())
        .color(color(t.palette.text));
    let bar = container(
        row![back, title, space::horizontal(), more]
            .spacing(12)
            .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding(Padding::from([PROFILE_BAR_PAD, t.metrics.stream_padding]));
    let face = if p.avatars.is_empty() {
        avatar_at(&t, p.name, h::PROFILE_AVATAR)
    } else {
        crate::avatar_view::avatar_stack_at(
            &t,
            p.avatars,
            p.more,
            t.palette.window,
            h::PROFILE_AVATAR,
            h::PROFILE_AVATAR * 8.0 / 24.0,
        )
    };
    let mut col = column![bar]
        .spacing(0)
        .align_x(Alignment::Center)
        .width(Fill);
    col = col.push(container(face).padding(Padding {
        top: 12.0,
        ..Padding::ZERO
    }));
    col = col.push(
        container(
            text(p.name.to_string())
                .size(h::PROFILE_NAME)
                .font(bold())
                .color(color(t.palette.text)),
        )
        .padding(Padding {
            top: h::PROFILE_NAME_GAP,
            ..Padding::ZERO
        }),
    );
    if let Some(draft) = p.edit {
        let mut input = text_input(conversations::RENAME_PLACEHOLDER.as_str(), draft)
            .size(t.type_.body)
            .padding(Padding::from([6.0, 12.0]));
        if !p.saving {
            input = input
                .on_input(|text| Action::GroupEdit { text })
                .on_submit(Action::GroupEditSave);
        }
        let changed = !draft.trim().is_empty() && draft.trim() != p.name.trim();
        col = col.push(
            container(
                row![
                    container(input).width(Fill),
                    btn(
                        &t,
                        Key::ViewRenameSave.into(),
                        Look::Primary,
                        Leading::None,
                        (!p.saving && changed).then_some(Action::GroupEditSave),
                    ),
                    btn(
                        &t,
                        Key::ViewRenameCancel.into(),
                        Look::Secondary,
                        Leading::None,
                        (!p.saving).then_some(Action::GroupEditCancel),
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fixed(360.0))
            .padding(Padding {
                top: h::PROFILE_EDIT_GAP,
                ..Padding::ZERO
            }),
        );
    } else if p.can_manage {
        col = col.push(
            container(
                button(
                    text(Key::GroupProfileEdit)
                        .size(t.type_.foot)
                        .height(Fill)
                        .align_y(Alignment::Center)
                        .color(color(t.palette.text)),
                )
                .height(Length::Fixed(h::PROFILE_EDIT_H))
                .padding(Padding::from([0.0, 14.0]))
                .style(float_button_style(t))
                .on_press(Action::GroupEditStart),
            )
            .padding(Padding {
                top: h::PROFILE_EDIT_GAP,
                ..Padding::ZERO
            }),
        );
    }
    if let Some(note) = p.note {
        col = col.push(container(footnote(&t, note.to_string())).padding(Padding {
            top: 8.0,
            ..Padding::ZERO
        }));
    }
    if p.copied {
        col = col.push(
            container(
                text(Key::GroupProfileCopied)
                    .size(t.type_.foot)
                    .color(color(t.palette.text2)),
            )
            .padding(8.0),
        );
    }
    let mut card = column![];
    if let Some(n) = p.routines_on {
        card = card.push(profile_card_row(
            &t,
            crate::icons::Glyph::Routines,
            Key::RoutinesTitle.into(),
            Key::GroupProfileRoutinesOn.fill(&[&n]),
            p.scale,
            Some(Action::OpenRoutines),
        ));
    }
    if p.can_manage {
        if let Some(n) = p.members {
            card = card.push(profile_card_row(
                &t,
                crate::icons::Glyph::Members,
                Key::GroupProfileMembers.into(),
                n.to_string(),
                p.scale,
                Some(Action::MembersOpen),
            ));
        }
    }
    // The card is at most 720px (the chat column) and centred; narrower
    // windows keep a 16px margin each side. The 24px under Edit is outside
    // the card, so the card hugs its rows.
    let card = container(card)
        .width(Fill)
        .max_width(h::PROFILE_CARD_MAX)
        .style(move |_| container::Style {
            background: Some(color(t.palette.surface).into()),
            border: Border {
                color: color(t.palette.border2),
                width: 1.0,
                radius: h::CARD_R.into(),
            },
            ..container::Style::default()
        });
    col = col.push(container(card).width(Fill).center_x(Fill).padding(Padding {
        top: h::PROFILE_CARD_GAP,
        left: h::PROFILE_SIDE,
        right: h::PROFILE_SIDE,
        bottom: if p.settings.is_some() {
            12.0
        } else {
            h::PROFILE_SIDE
        },
    }));
    if let Some(settings) = p.settings {
        col = col.push(
            container(group_settings_card(&t, settings, p.can_manage))
                .width(Fill)
                .center_x(Fill)
                .padding(Padding {
                    top: 0.0,
                    left: h::PROFILE_SIDE,
                    right: h::PROFILE_SIDE,
                    bottom: h::PROFILE_SIDE,
                }),
        );
    }
    let page = scrollable(col).height(Fill).width(Fill);
    if p.menu_open {
        iced::widget::stack![
            page,
            menu_dismiss_layer(Action::GroupMenuClose),
            profile_more_menu(&t, p.can_manage, p.scale)
        ]
        .width(Fill)
        .height(Fill)
        .into()
    } else {
        page.into()
    }
}

fn menu_dismiss_layer<'a>(on: Action) -> Element<'a, Action> {
    mouse_area(container(Space::new()).width(Fill).height(Fill))
        .on_press(on)
        .into()
}

/// Click-outside layer for the chat `•••` menu; no scrim. The popover is
/// right-aligned to the button and sits 4px below it.
pub fn group_menu_overlay<'a>(
    t: &Skin,
    can_manage: bool,
    scale: f32,
    pad: f32,
) -> Element<'a, Action> {
    let bar_h = chat_header_height(t);
    let menu = container(group_menu_popover(t, can_manage, scale))
        .width(Fill)
        .height(Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::Start)
        .padding(Padding {
            top: below_round_button(0.0, bar_h),
            right: pad,
            ..Padding::ZERO
        });
    iced::widget::stack![menu_dismiss_layer(Action::GroupMenuClose), menu]
        .width(Fill)
        .height(Fill)
        .into()
}

/// Desktop-centred delete confirmation, 400px wide. Cancel is on the
/// left; Delete is red and not the default focus.
pub fn delete_group_dialog<'a>(t: &Skin, name: &str) -> Element<'a, Action> {
    use robroz_tokens::home as h;
    let t = *t;
    let body = column![
        text(Key::GroupDeleteTitle.fill(&[&name]))
            .size(t.type_.list_title)
            .font(bold())
            .color(color(t.palette.text)),
        text(Key::GroupDeleteBody)
            .size(t.type_.body)
            .color(color(t.palette.text2)),
        row![
            container(btn(
                &t,
                Key::ViewRenameCancel.into(),
                Look::Secondary,
                Leading::None,
                Some(Action::GroupDeleteCancel),
            ))
            .width(Fill),
            container(btn(
                &t,
                Key::GroupDeleteConfirm.into(),
                Look::Danger,
                Leading::None,
                Some(Action::GroupDeleteConfirm),
            ))
            .width(Fill),
        ]
        .spacing(12),
    ]
    .spacing(16)
    .width(Length::Fixed(h::DIALOG_W));
    let card = container(body)
        .padding(24.0)
        .style(move |_| container::Style {
            background: Some(color(t.palette.surface).into()),
            border: Border {
                color: color(t.palette.border2),
                width: 1.0,
                radius: 16.0.into(),
            },
            shadow: IcedShadow {
                color: Color {
                    a: 0.20,
                    ..color(t.palette.text)
                },
                offset: Vector::new(0.0, 8.0),
                blur_radius: 24.0,
            },
            ..container::Style::default()
        });
    let dim = Color {
        a: 0.32,
        ..color(t.palette.text)
    };
    iced::widget::stack![
        mouse_area(
            container(Space::new())
                .width(Fill)
                .height(Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(dim)),
                    ..container::Style::default()
                })
        )
        .on_press(Action::GroupDeleteCancel),
        container(card).width(Fill).height(Fill).center(Fill)
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

pub fn find_in_chat_page<'a>(
    t: &Skin,
    query: &'a str,
    hits: &'a [robroz_contract::GroupSearchHit],
    busy: bool,
    now: i64,
) -> Element<'a, Action> {
    let back =
        crate::avatar_view::round_button(t, crate::icons::Glyph::Back, Action::FindInChatClose);
    let title = text(Key::FindInChatTitle)
        .size(t.type_.list_title)
        .font(bold())
        .color(color(t.palette.text));
    let bar = container(row![back, title].spacing(12).align_y(Alignment::Center))
        .width(Fill)
        .padding(Padding::from([8.0, t.metrics.stream_padding]));
    let input = capsule_search(
        t,
        Key::FindInChatPlaceholder.as_str(),
        query,
        (!busy).then_some(|text| Action::FindInChatEdit { text }),
        Some(Action::FindInChatSubmit),
    );
    let mut col = column![
        bar,
        container(input).padding(Padding::from([0.0, t.metrics.stream_padding]))
    ]
    .spacing(12)
    .width(Fill);
    if query.trim().is_empty() {
        col = col.push(
            container(
                text(Key::FindInChatEmpty)
                    .size(t.type_.body)
                    .color(color(t.palette.text2)),
            )
            .padding(t.metrics.stream_padding),
        );
    } else if !busy && hits.is_empty() {
        col = col.push(
            container(
                text(Key::FindInChatNoResults)
                    .size(t.type_.body)
                    .color(color(t.palette.text2)),
            )
            .padding(t.metrics.stream_padding),
        );
    } else {
        for h in hits.iter() {
            let when = conversations::list_time(&h.created_at, now, &Local);
            let who = h.author_name.as_deref().unwrap_or("");
            let head = row![
                text(who.to_string())
                    .size(t.type_.foot)
                    .font(bold())
                    .color(color(t.palette.text)),
                space::horizontal(),
                text(when).size(t.type_.foot).color(color(t.palette.text3)),
            ]
            .align_y(Alignment::Center);
            col = col.push(
                container(
                    column![
                        head,
                        text(h.snippet.clone())
                            .size(t.type_.body)
                            .color(color(t.palette.text2)),
                    ]
                    .spacing(4),
                )
                .width(Fill)
                .padding(Padding::from([10.0, t.metrics.stream_padding])),
            );
        }
    }
    scrollable(col).height(Fill).width(Fill).into()
}

/// Inputs for [`members_page`] (P1-3 group protocol status & leader controls).
pub struct MembersPageState<'a> {
    pub members: Option<&'a robroz_contract::GroupMembers>,
    pub protocol_status: Option<&'a crate::protocol_status::GroupProtocolStatusView>,
    pub protocol_error: Option<&'a str>,
    pub protocol_busy: bool,
    pub leader_busy: bool,
    pub leader_note: Option<&'a str>,
    pub can_manage: bool,
    pub is_dm: bool,
}

fn compact_action_btn<'a>(
    t: Skin,
    label: String,
    enabled: bool,
    on_press: Action,
) -> Element<'a, Action> {
    let mut b = button(
        text(label)
            .size(12.0)
            .color(color(if enabled {
                t.palette.text2
            } else {
                t.palette.text3
            }))
            .wrapping(Wrapping::None),
    )
    .padding(Padding::from([4.0, 10.0]))
    .style(move |_, st| button::Style {
        background: Some(
            match st {
                button::Status::Hovered if enabled => color(t.palette.control_hover),
                _ => color(t.palette.surface),
            }
            .into(),
        ),
        border: Border {
            color: color(t.palette.border2),
            width: 1.0,
            radius: t.button_radius(999.0).into(),
        },
        text_color: color(if enabled {
            t.palette.text2
        } else {
            t.palette.text3
        }),
        ..button::Style::default()
    });
    if enabled {
        b = b.on_press(on_press);
    }
    b.into()
}

pub fn members_page<'a, F>(
    t: &Skin,
    state: MembersPageState<'a>,
    mut avatar_of: F,
    scale: f32,
) -> Element<'a, Action>
where
    F: FnMut(&str) -> crate::avatar::BroAvatar,
{
    use crate::protocol_status::{
        leader_summary, ordered_bros, participant_for, state_label_key, state_tone, watermark_text,
        ParticipantTone,
    };

    let _ = scale;
    let t_copy = *t;
    let mut col = column![].spacing(0).width(Fill);
    let Some(members) = state.members else {
        return settings_frame(
            t_copy,
            Key::MembersTitle.into(),
            Some(Action::MembersClose),
            col.into(),
            std::convert::identity,
            None,
        );
    };

    // P1-3: Top routing summary + manual refresh (group rooms only; hidden for DM).
    if !state.is_dm {
        let summary = leader_summary(
            members,
            state.protocol_status,
            crate::i18n::t(Key::GroupLeaderSummaryPrefix),
            crate::i18n::t(Key::GroupLeaderSummarySuffix),
            crate::i18n::t(Key::GroupLeaderSummaryNone),
        );
        let refresh_btn = compact_action_btn(
            t_copy,
            crate::i18n::t(Key::GroupProtocolRefresh).to_string(),
            !state.protocol_busy,
            Action::ProtocolStatusRefresh,
        );
        let summary_row = row![
            text(summary)
                .size(13.0)
                .color(color(t.palette.text2))
                .width(Fill),
            refresh_btn,
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let mut header_col = column![summary_row].spacing(6).width(Fill);

        // Fault tolerance: protocol-status error never blocks members list; calm inline notice + retry.
        if let Some(err) = state.protocol_error {
            let notice = format!("{}: {err}", crate::i18n::t(Key::GroupProtocolLoadError));
            let retry_btn = compact_action_btn(
                t_copy,
                crate::i18n::t(Key::GroupProtocolRetry).to_string(),
                !state.protocol_busy,
                Action::ProtocolStatusRefresh,
            );
            header_col = header_col.push(
                row![
                    text(notice)
                        .size(12.0)
                        .color(color(t.status.waiting))
                        .width(Fill),
                    retry_btn,
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }

        // Inline leader update error notice (403 / 400).
        if let Some(note) = state.leader_note {
            header_col = header_col.push(
                text(note.to_string())
                    .size(12.0)
                    .color(color(crate::theme::DANGER)),
            );
        }

        col = col.push(
            container(header_col)
                .width(Fill)
                .padding(Padding::from([10.0, 12.0]))
                .style(move |_| container::Style {
                    background: Some(color(t_copy.palette.surface).into()),
                    border: Border {
                        color: color(t_copy.palette.border),
                        width: 1.0,
                        radius: 10.0.into(),
                    },
                    ..container::Style::default()
                }),
        );
        col = col.push(Space::new().height(Length::Fixed(8.0)));
    }

    let leader_id = if state.is_dm {
        None
    } else {
        state
            .protocol_status
            .and_then(|s| s.leader_bot_id.as_deref())
    };
    let bros = if state.is_dm {
        members.bros.iter().collect::<Vec<_>>()
    } else {
        ordered_bros(members, state.protocol_status)
    };

    for b in bros {
        let face = crate::avatar_view::bro_avatar(t, avatar_of(&b.bot_id), 40.0);
        let is_leader = leader_id == Some(b.bot_id.as_str());

        // Main row: bro.name + solid Leader pill (if leader) + status dot & short label (group only).
        let mut main_row = row![text(b.name.clone()).size(15.0).color(color(t.palette.text))]
            .spacing(6)
            .align_y(Alignment::Center);

        if is_leader {
            main_row = main_row.push(
                container(
                    text(Key::GroupLeaderBadge)
                        .size(11.0)
                        .color(color(t.palette.on_accent))
                        .wrapping(Wrapping::None),
                )
                .padding(Padding::from([2.0, 7.0]))
                .style(move |_| container::Style {
                    background: Some(color(t_copy.palette.accent_strong).into()),
                    border: Border {
                        radius: 999.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }),
            );
        }

        let participant = if state.is_dm {
            None
        } else {
            participant_for(state.protocol_status, &b.bot_id)
        };

        if let Some(p) = participant {
            let (dot_rgb, text_rgb) = match state_tone(&p.state) {
                ParticipantTone::Running => (t.status.done, t.status.done),
                ParticipantTone::Blocked => (t.status.waiting, t.status.waiting),
                ParticipantTone::Idle => (t.palette.text3, t.palette.text3),
                ParticipantTone::Dormant => (t.palette.border2, t.palette.text3),
            };
            let dot = container(
                Space::new()
                    .width(Length::Fixed(7.0))
                    .height(Length::Fixed(7.0)),
            )
            .style(move |_| container::Style {
                background: Some(color(dot_rgb).into()),
                border: Border {
                    radius: 999.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            });
            let state_txt = text(state_label_key(&p.state))
                .size(11.5)
                .color(color(text_rgb))
                .wrapping(Wrapping::None);
            main_row = main_row.push(row![dot, state_txt].spacing(4).align_y(Alignment::Center));
        }

        // Sub row: left ownerName (if present), right monospace watermark + unread pill / synced.
        let mut sub_row = row![].spacing(8).align_y(Alignment::Center).width(Fill);
        if let Some(owner) = b.owner_name.as_deref() {
            sub_row = sub_row.push(
                text(owner.to_string())
                    .size(12.0)
                    .color(color(t.palette.text3))
                    .width(Fill),
            );
        } else {
            sub_row = sub_row.push(Space::new().width(Fill));
        }

        if let Some(p) = participant {
            let wm = watermark_text(
                p.head_seq,
                p.read_seq,
                crate::i18n::t(Key::GroupProtocolNoWatermark),
            );
            sub_row = sub_row.push(
                text(wm)
                    .size(12.0)
                    .font(monospace_font())
                    .color(color(t.palette.text2))
                    .wrapping(Wrapping::None),
            );
            if p.head_seq > 0 {
                if p.unread_count > 0 {
                    sub_row = sub_row.push(
                        container(
                            text(format!("+{}", p.unread_count))
                                .size(11.0)
                                .font(monospace_font())
                                .color(color(t.palette.on_accent))
                                .wrapping(Wrapping::None),
                        )
                        .padding(Padding::from([1.0, 6.0]))
                        .style(move |_| container::Style {
                            background: Some(
                                color(
                                    t_copy
                                        .primary_colors()
                                        .map_or(t_copy.palette.accent, |p| p.fill),
                                )
                                .into(),
                            ),
                            border: Border {
                                radius: 999.0.into(),
                                ..Border::default()
                            },
                            ..container::Style::default()
                        }),
                    );
                } else {
                    sub_row = sub_row.push(
                        text(Key::GroupProtocolSynced)
                            .size(11.5)
                            .color(color(t.palette.text3))
                            .wrapping(Wrapping::None),
                    );
                }
            }
        }

        let body = column![main_row, sub_row].spacing(3).width(Fill);

        let mut row_el = row![face, body].spacing(12).align_y(Alignment::Center);

        // Leader toggle button (creator/manager only, group rooms only).
        if !state.is_dm && state.can_manage {
            let (btn_label, next_leader) = if is_leader {
                (crate::i18n::t(Key::GroupClearLeader).to_string(), None)
            } else {
                (
                    crate::i18n::t(Key::GroupSetLeader).to_string(),
                    Some(b.bot_id.clone()),
                )
            };
            row_el = row_el.push(compact_action_btn(
                t_copy,
                btn_label,
                !state.leader_busy,
                Action::GroupLeaderSet {
                    bot_id: next_leader,
                },
            ));
        }

        col = col.push(
            container(row_el)
                .width(Fill)
                .padding(Padding::from([10.0, 0.0])),
        );
    }

    for u in &members.users {
        let name = u.name.clone().unwrap_or_else(|| u.user_id.clone());
        let face = avatar_at(t, &name, 40.0);
        col = col.push(
            container(
                row![face, text(name).size(16.0).color(color(t.palette.text)),]
                    .spacing(12)
                    .align_y(Alignment::Center),
            )
            .width(Fill)
            .padding(Padding::from([10.0, 0.0])),
        );
    }
    settings_frame(
        t_copy,
        Key::MembersTitle.into(),
        Some(Action::MembersClose),
        col.into(),
        std::convert::identity,
        None,
    )
}

/// One Settings row as drawn: label, optional `text2` value, then `›`.
pub struct SettingsRowView {
    pub label: String,
    pub value: Option<String>,
    pub on: Action,
}

/// A titled group of rows on one card.
pub struct SettingsGroupView {
    pub title: String,
    pub rows: Vec<SettingsRowView>,
}

/// Inputs for [`settings_page`].
pub struct SettingsPage {
    pub title: String,
    /// Round ‹ in the top-left; `None` on the desktop landing.
    pub back: Option<Action>,
    pub groups: Vec<SettingsGroupView>,
    /// Red row on its own card under the groups.
    pub sign_out: Option<(String, Action)>,
    /// 12px `text3` line, centred at the bottom.
    pub version: Option<String>,
    pub scale: f32,
}

fn settings_card<'a>(t: Skin, rows: Vec<Element<'a, Action>>) -> Element<'a, Action> {
    use robroz_tokens::settings as st;
    let mut col = column![];
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            col = col.push(
                container(Space::new().height(Length::Fixed(st::DIVIDER)))
                    .width(Fill)
                    .style(move |_| container::Style {
                        background: Some(color(t.palette.border).into()),
                        ..container::Style::default()
                    }),
            );
        }
        col = col.push(r);
    }
    container(col)
        .width(Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(color(t.palette.surface).into()),
            border: Border {
                color: color(t.palette.border2),
                width: 1.0,
                radius: st::CARD_R.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn settings_row<'a>(
    t: Skin,
    label: String,
    label_rgb: crate::theme::Rgb,
    trailing: Option<Element<'a, Action>>,
    on: Action,
) -> Element<'a, Action> {
    use robroz_tokens::settings as st;
    let mut r = row![text(label)
        .size(t.type_.body)
        .color(color(label_rgb))
        .wrapping(Wrapping::None)
        .width(Fill)]
    .spacing(8)
    .align_y(Alignment::Center);
    if let Some(tr) = trailing {
        r = r.push(tr);
    }
    button(container(r).height(Fill).align_y(Alignment::Center))
        .width(Fill)
        .height(Length::Fixed(st::ROW))
        .padding(Padding::from([0.0, st::SIDE_PAD]))
        .style(settings_row_style(t))
        .on_press(on)
        .into()
}

/// Idle fill is `surface`, same as the card, so a row cannot punch a
/// hole through to the page (the 记忆 row did this with a transparent
/// conversation-row style).
fn settings_row_style(t: Skin) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(color(if hovered {
                t.palette.control_hover
            } else {
                t.palette.surface
            }))),
            text_color: color(t.palette.text),
            border: Border::default(),
            ..button::Style::default()
        }
    }
}

fn settings_trailing<'a>(t: Skin, value: Option<String>) -> Element<'a, Action> {
    let mut r = row![].spacing(8).align_y(Alignment::Center);
    if let Some(v) = value {
        r = r.push(
            text(v)
                .size(t.type_.body)
                .color(color(t.palette.text2))
                .wrapping(Wrapping::None),
        );
    }
    r = r.push(text("›").size(18.0).color(color(t.palette.text3)));
    r.into()
}

/// Shared frame of the Settings pages: top bar (round ‹ when given and the
/// title), then a column at most 720px wide, 16px from the sides. `ui`
/// lifts the ‹ [`Action`] into the page's message type.
fn settings_frame<'a, M: 'a>(
    t: Skin,
    title: String,
    back: Option<Action>,
    body: Element<'a, M>,
    ui: fn(Action) -> M,
    trailing: Option<Element<'a, M>>,
) -> Element<'a, M> {
    use robroz_tokens::settings as st;
    let mut bar = row![].spacing(12).align_y(Alignment::Center);
    if let Some(b) = back {
        bar = bar.push(crate::avatar_view::round_button(&t, crate::icons::Glyph::Back, b).map(ui));
    }
    bar = bar.push(
        text(title)
            .size(st::TITLE)
            .font(bold())
            .color(color(t.palette.text)),
    );
    bar = bar.push(space::horizontal());
    if let Some(extra) = trailing {
        bar = bar.push(extra);
    }
    if t.chrome.is_some() {
        let head = column![container(bar)
            .width(Fill)
            .height(Length::Fixed(chat_header_height(&t) - t.stroke.divider))
            .align_y(Alignment::Center)]
        .width(Fill)
        .max_width(st::MAX_W);
        let inner = column![body].width(Fill).max_width(st::MAX_W);
        return column![
            container(head)
                .width(Fill)
                .padding(Padding::from([0.0, st::SIDE_PAD]))
                .align_x(Alignment::Center),
            divider(&t, 0.0),
            scrollable(
                container(inner)
                    .width(Fill)
                    .padding(Padding {
                        top: 8.0,
                        right: st::SIDE_PAD,
                        bottom: st::BOTTOM_PAD,
                        left: st::SIDE_PAD,
                    })
                    .align_x(Alignment::Center),
            )
            .height(Fill)
            .width(Fill)
        ]
        .width(Fill)
        .height(Fill)
        .into();
    }
    let inner = column![
        container(bar)
            .width(Fill)
            .height(Length::Fixed(robroz_tokens::home::FLOAT_BTN + 16.0))
            .align_y(Alignment::Center),
        body,
    ]
    .spacing(8)
    .width(Fill)
    .max_width(st::MAX_W);
    scrollable(
        container(inner)
            .width(Fill)
            .padding(Padding {
                top: 0.0,
                right: st::SIDE_PAD,
                bottom: st::BOTTOM_PAD,
                left: st::SIDE_PAD,
            })
            .align_x(Alignment::Center),
    )
    .height(Fill)
    .width(Fill)
    .into()
}

/// Settings (PR5): grouped cards (r16, `surface`), 24px between groups,
/// each with a 12px `text3` title 8px above; 44px rows split by 1px
/// `border` lines, 16px side padding; value in `text2` then `›`; Sign
/// out on its own red card (44px, text centred); the version 12px
/// `text3`, centred, with 24px below it.
pub fn settings_page<'a>(t: &Skin, p: SettingsPage) -> Element<'a, Action> {
    use robroz_tokens::settings as st;
    let t = *t;
    let mut col = column![].spacing(st::GROUP_GAP).width(Fill);
    for g in p.groups {
        let rows = g
            .rows
            .into_iter()
            .map(|r| {
                let trailing = settings_trailing(t, r.value);
                settings_row(t, r.label, t.palette.text, Some(trailing), r.on)
            })
            .collect();
        col = col.push(
            column![
                container(
                    text(g.title)
                        .size(st::GROUP_TITLE)
                        .color(color(t.palette.text3)),
                )
                .padding(Padding::from([0.0, st::SIDE_PAD])),
                settings_card(t, rows),
            ]
            .spacing(st::GROUP_TITLE_GAP),
        );
    }
    if let Some((label, on)) = p.sign_out {
        col = col.push(settings_card(
            t,
            vec![settings_row(t, label, crate::theme::DANGER, None, on)],
        ));
    }
    if let Some(v) = p.version {
        col = col.push(
            text(v)
                .size(st::VERSION)
                .color(color(t.palette.text3))
                .width(Fill)
                .align_x(Alignment::Center),
        );
    }
    settings_frame(t, p.title, p.back, col.into(), std::convert::identity, None)
}

/// A Settings choice page (Language, Appearance): one card, the active
/// option ticked in the accent colour. Picking emits
/// [`Action::SettingsChoose`].
pub fn settings_choice_page<'a>(
    t: &Skin,
    title: String,
    options: Vec<(String, bool)>,
    scale: f32,
) -> Element<'a, Action> {
    let t = *t;
    let rows = options
        .into_iter()
        .enumerate()
        .map(|(index, (label, on))| {
            let tick: Element<'a, Action> = if on {
                crate::icons::icon(crate::icons::Glyph::Check, t.palette.accent, 16.0, scale).into()
            } else {
                Space::new().width(Length::Fixed(16.0)).into()
            };
            settings_row(
                t,
                label,
                t.palette.text,
                Some(tick),
                Action::SettingsChoose { index },
            )
        })
        .collect();
    settings_frame(
        t,
        title,
        Some(Action::SettingsBack),
        settings_card(t, rows),
        std::convert::identity,
        None,
    )
}

/// A Settings sub-page that hosts another view under the same top bar
/// (round ‹ and a 20px title) and 720px width cap.
pub fn settings_sub_page<'a, M: 'a>(
    t: &Skin,
    title: String,
    back: Action,
    body: Element<'a, M>,
    ui: fn(Action) -> M,
) -> Element<'a, M> {
    settings_sub_page_with(t, title, back, body, None, ui)
}

/// Like [`settings_sub_page`], with optional trailing widgets on the
/// right of the title row (MCP puts the connected count and Add there).
pub fn settings_sub_page_with<'a, M: 'a>(
    t: &Skin,
    title: String,
    back: Action,
    body: Element<'a, M>,
    trailing: Option<Element<'a, M>>,
    ui: fn(Action) -> M,
) -> Element<'a, M> {
    settings_frame(*t, title, Some(back), body, ui, trailing)
}

// ===========================================================================
// Wave 3 (contract-v0.4.6): P2-1 Secret & MCP Proposal Cards + P2-2 Voice & Compact Approval
// ===========================================================================

/// Wave 3 P2-1: In-chat secret request card (`SecretRequestCard`).
/// - Pending: sunken card (10px radius, 1px border), title + target badge,
///   description + privacy hint, masked input + reveal toggle, Cancel + Submit securely.
/// - Submitted: collapsed single-line `✓ Saved (····{last4})` (never shows plaintext).
/// - Cancelled / Expired: muted collapsed single-line.
pub fn secret_request_card<'a>(
    t: &Skin,
    card: &'a robroz_contract::SecretRequestCard,
    form: &'a crate::cards::v046::SecretRequestFormState,
) -> Element<'a, Action> {
    use robroz_contract::{SecretRequestStatus, SecretRequestTarget};

    let bg = color(t.palette.sunken);
    let surf = color(t.palette.surface);
    let bd = color(t.palette.border);
    let ink = color(t.palette.text);
    let muted = color(t.palette.text2);
    let ok = color(t.status.done);
    let err_col = color(t.status.blocked);
    let on_accent = color(t.palette.on_accent);

    let card_style = move |_: &iced::Theme| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: bd,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    };

    match card.status {
        SecretRequestStatus::Submitted => {
            let last4 = card.key_last4.as_deref().unwrap_or("••••");
            let label = Key::SecretSavedMask.fill(&[&last4]);
            return container(
                row![
                    text(format!("✓ {label}")).size(13).color(ok),
                    text(&card.label).size(12).color(muted),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(card_style)
            .into();
        }
        SecretRequestStatus::Cancelled | SecretRequestStatus::Expired => {
            return container(
                row![
                    text(crate::i18n::t(Key::ViewRenameCancel))
                        .size(13)
                        .color(muted),
                    text(&card.label).size(12).color(muted),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(card_style)
            .into();
        }
        SecretRequestStatus::Pending => {}
    }

    let (target_kind_label, target_key) = match &card.target {
        SecretRequestTarget::McpServerSecret { secret_name, .. } => ("MCP", secret_name.as_str()),
        SecretRequestTarget::EnvSecret { env_name } => ("ENV", env_name.as_str()),
    };

    let id_input = card.id.clone();
    let id_reveal = card.id.clone();
    let id_cancel = card.id.clone();
    let id_submit = card.id.clone();

    let header = row![
        text(&card.label).size(14).color(ink),
        container(
            text(format!("{target_kind_label} / {target_key}"))
                .size(11)
                .font(monospace_font())
                .color(muted)
        )
        .padding([2, 6])
        .style(move |_: &iced::Theme| container::Style {
            background: Some(Background::Color(surf)),
            border: Border {
                color: bd,
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        }),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut body = column![header].spacing(8);
    if let Some(desc) = card.description.as_deref().filter(|d| !d.trim().is_empty()) {
        body = body.push(text(desc).size(13).color(ink));
    }
    body = body.push(
        text(crate::i18n::t(Key::SecretPrivateHint))
            .size(11)
            .color(muted),
    );

    let secret_input = text_input("••••••••", &form.draft)
        .secure(!form.revealed)
        .on_input(move |v| Action::SecretDraftChanged(id_input.clone(), v))
        .size(13)
        .padding([8, 10])
        .width(Length::Fill);

    let reveal_btn = button(
        text(if form.revealed { "◉" } else { "○" })
            .size(13)
            .color(muted),
    )
    .padding([6, 10])
    .on_press(Action::SecretToggleReveal(id_reveal));

    body = body.push(
        row![secret_input, reveal_btn]
            .spacing(6)
            .align_y(Alignment::Center),
    );

    if let Some(err) = form.error.as_deref() {
        body = body.push(text(err).size(12).color(err_col));
    }

    let cancel_btn = button(
        text(crate::i18n::t(Key::ViewRenameCancel))
            .size(13)
            .color(muted),
    )
    .padding([7, 12])
    .on_press_maybe((!form.submitting).then_some(Action::SecretCancel(id_cancel)));

    let submit_btn = button(
        text(crate::i18n::t(Key::SecretSubmit))
            .size(13)
            .color(on_accent),
    )
    .padding([7, 14])
    .on_press_maybe(form.can_submit().then_some(Action::SecretSubmit(id_submit)));

    body = body.push(
        row![cancel_btn, submit_btn]
            .spacing(8)
            .align_y(Alignment::Center),
    );

    container(body)
        .padding([12, 14])
        .width(Length::Fill)
        .style(card_style)
        .into()
}

/// Wave 3 P2-1: In-chat custom MCP proposal card (`McpProposalCard`).
pub fn mcp_proposal_card<'a>(
    t: &Skin,
    card: &'a robroz_contract::McpProposalCard,
    form: &'a crate::cards::v046::McpProposalFormState,
) -> Element<'a, Action> {
    use robroz_contract::McpProposalStatus;

    let bg = color(t.palette.sunken);
    let surf = color(t.palette.surface);
    let bd = color(t.palette.border);
    let ink = color(t.palette.text);
    let muted = color(t.palette.text2);
    let ok = color(t.status.done);
    let err_col = color(t.status.blocked);
    let on_accent = color(t.palette.on_accent);

    let card_style = move |_: &iced::Theme| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: bd,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    };

    match card.status {
        McpProposalStatus::Installed => {
            return container(
                text(format!(
                    "✓ {} — {}",
                    card.name,
                    crate::i18n::t(Key::McpProposalAccept)
                ))
                .size(13)
                .color(ok),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(card_style)
            .into();
        }
        McpProposalStatus::Dismissed | McpProposalStatus::Expired => {
            return container(
                text(format!(
                    "{} — {}",
                    card.name,
                    crate::i18n::t(Key::McpProposalDismiss)
                ))
                .size(13)
                .color(muted),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(card_style)
            .into();
        }
        McpProposalStatus::Pending => {}
    }

    let is_stdio = card.transport.eq_ignore_ascii_case("stdio");
    let badge_text = if is_stdio { "stdio" } else { "HTTP" };

    let header = row![
        text(&card.name).size(14).color(ink),
        container(
            text(badge_text)
                .size(11)
                .font(monospace_font())
                .color(muted)
        )
        .padding([2, 6])
        .style(move |_: &iced::Theme| container::Style {
            background: Some(Background::Color(surf)),
            border: Border {
                color: bd,
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        }),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut body = column![header].spacing(8);
    if let Some(summary) = card.summary.as_deref().filter(|s| !s.trim().is_empty()) {
        body = body.push(text(summary).size(13).color(ink));
    }

    let endpoint_preview = if is_stdio {
        let cmd = card.command.as_deref().unwrap_or("");
        let args = card.args.as_ref().map(|v| v.join(" ")).unwrap_or_default();
        if args.is_empty() {
            cmd.to_string()
        } else {
            format!("{cmd} {args}")
        }
    } else {
        card.url.clone().unwrap_or_default()
    };
    if !endpoint_preview.is_empty() {
        body = body.push(
            container(
                text(endpoint_preview)
                    .size(12)
                    .font(monospace_font())
                    .color(ink),
            )
            .padding([6, 8])
            .width(Length::Fill)
            .style(move |_: &iced::Theme| container::Style {
                background: Some(Background::Color(surf)),
                border: Border {
                    color: bd,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            }),
        );
    }

    for spec in &card.secret_specs {
        let val = form
            .secrets
            .get(&spec.name)
            .map(|s| s.as_str())
            .unwrap_or("");
        let card_id = card.id.clone();
        let spec_name = spec.name.clone();
        let label = if spec.required {
            format!("{} *", spec.name)
        } else {
            spec.name.clone()
        };
        body = body.push(
            column![
                text(label).size(11).font(monospace_font()).color(muted),
                text_input("••••••••", val)
                    .secure(true)
                    .on_input(move |v| {
                        Action::McpProposalSecretChanged(card_id.clone(), spec_name.clone(), v)
                    })
                    .size(13)
                    .padding([6, 8])
                    .width(Length::Fill),
            ]
            .spacing(4),
        );
    }

    if is_stdio {
        let card_id = card.id.clone();
        body = body.push(
            iced::widget::checkbox(form.approve_stdio_command)
                .label(crate::i18n::t(Key::McpProposalStdioConfirm))
                .on_toggle(move |checked| Action::McpProposalToggleStdio(card_id.clone(), checked))
                .size(16)
                .text_size(12),
        );
    }

    if let Some(err) = form.error.as_deref() {
        body = body.push(text(err).size(12).color(err_col));
    }

    let id_dismiss = card.id.clone();
    let id_accept = card.id.clone();
    let dismiss_btn = button(
        text(crate::i18n::t(Key::McpProposalDismiss))
            .size(13)
            .color(muted),
    )
    .padding([7, 12])
    .on_press_maybe((!form.submitting).then_some(Action::McpProposalDismiss(id_dismiss)));
    let accept_btn = button(
        text(crate::i18n::t(Key::McpProposalAccept))
            .size(13)
            .color(on_accent),
    )
    .padding([7, 14])
    .on_press_maybe(
        form.can_accept(card)
            .then_some(Action::McpProposalAccept(id_accept)),
    );

    body = body.push(
        row![dismiss_btn, accept_btn]
            .spacing(8)
            .align_y(Alignment::Center),
    );

    container(body)
        .padding([12, 14])
        .width(Length::Fill)
        .style(card_style)
        .into()
}

/// Wave 3 P2-2: Composer voice input controls.
pub fn voice_composer_controls<'a>(
    t: &Skin,
    voice: &'a crate::cards::v046::VoiceRecorderState,
) -> Element<'a, Action> {
    use crate::cards::v046::{format_voice_timer, VoicePhase};

    let bg = color(t.palette.sunken);
    let bd = color(t.palette.border);
    let ink = color(t.palette.text);
    let muted = color(t.palette.text2);
    let err_col = color(t.status.blocked);
    let on_accent = color(t.palette.on_accent);

    let main_ctrl: Element<'a, Action> = match voice.phase {
        VoicePhase::Idle => {
            let skin = *t;
            button(
                container(text("🎤").size(15).color(ink))
                    .width(Fill)
                    .height(Fill)
                    .center_x(Fill)
                    .center_y(Fill),
            )
            .padding(0)
            .width(Length::Fixed(36.0))
            .height(Length::Fixed(36.0))
            .style(move |_, st| button::Style {
                background: Some(
                    color(match st {
                        button::Status::Hovered | button::Status::Pressed => {
                            skin.palette.control_hover
                        }
                        _ => skin.palette.surface,
                    })
                    .into(),
                ),
                border: Border {
                    color: color(if skin.primary_colors().is_some() {
                        skin.palette.accent
                    } else {
                        skin.palette.accent_strong
                    }),
                    width: 1.0,
                    radius: skin.button_radius(8.0).into(),
                },
                text_color: color(skin.palette.text),
                ..button::Style::default()
            })
            .on_press(Action::VoiceStartRecord)
            .into()
        }
        VoicePhase::Recording { elapsed_ms } => {
            let timer = format_voice_timer(elapsed_ms);
            let label = Key::VoiceRecording.fill(&[&timer]);
            container(
                row![
                    text("●").size(12).color(err_col),
                    text(label).size(12).font(monospace_font()).color(ink),
                    button(
                        text(crate::i18n::t(Key::ViewRenameCancel))
                            .size(12)
                            .color(muted)
                    )
                    .padding([4, 8])
                    .style(float_button_style(*t))
                    .on_press(Action::VoiceCancelRecord),
                    button(
                        text(crate::i18n::t(Key::ConversationsSend))
                            .size(12)
                            .color(on_accent)
                    )
                    .padding([4, 10])
                    .style({
                        let skin = *t;
                        move |_, status| button::Style {
                            background: Some(
                                color(
                                    fluent_primary_fill(&skin, status)
                                        .unwrap_or(skin.palette.accent_strong),
                                )
                                .into(),
                            ),
                            border: Border::default().rounded(skin.button_radius(8.0)),
                            text_color: color(skin.palette.on_accent),
                            ..button::Style::default()
                        }
                    })
                    .on_press(Action::VoiceStopAndTranscribe),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([6, 10])
            .style(move |_: &iced::Theme| container::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    color: bd,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            })
            .into()
        }
        VoicePhase::Transcribing => container(
            text(crate::i18n::t(Key::VoiceTranscribing))
                .size(12)
                .color(muted),
        )
        .padding([6, 10])
        .into(),
    };

    if let Some(err) = voice.error.as_deref() {
        column![main_ctrl, text(err).size(11).color(err_col)]
            .spacing(4)
            .into()
    } else {
        main_ctrl
    }
}

/// Wave 3 P2-2: Compact mobile approval card (`ApprovalCardDensity::Compact`)
/// with 2-line layout + 44px-tall side-by-side Reject/Approve buttons and
/// top-right `Details` / `Less` toggle.
pub fn approval_card_compact<'a>(
    t: &Skin,
    card: &'a crate::cards::ApprovalCard,
    density: robroz_contract::ApprovalCardDensity,
) -> Element<'a, Action> {
    use robroz_contract::ApprovalCardDensity;

    let bg = color(t.palette.sunken);
    let bd = color(t.palette.border);
    let ink = color(t.palette.text);
    let muted = color(t.palette.text2);
    let err_col = color(t.status.blocked);
    let on_accent = color(t.palette.on_accent);

    let id_toggle = card.id.clone();
    let toggle_label = match density {
        ApprovalCardDensity::Compact => crate::i18n::t(Key::ApprovalExpand),
        ApprovalCardDensity::Expanded => crate::i18n::t(Key::ApprovalCollapse),
    };
    let toggle_btn = button(text(toggle_label).size(12).color(muted))
        .padding([4, 8])
        .on_press(Action::ApprovalToggleDensity(id_toggle));

    let action_label = crate::cards::status::action_kind_label(card.kind);
    let top_row = row![
        text(format!("{action_label} — {}", card.summary))
            .size(13)
            .color(ink)
            .width(Length::Fill),
        toggle_btn,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut col = column![top_row].spacing(8);

    if density == ApprovalCardDensity::Expanded {
        if let Some(path) = card.path.as_deref() {
            col = col.push(text(path).size(12).font(monospace_font()).color(muted));
        }
        if let Some(reason) = card.reason.as_deref() {
            col = col.push(text(reason).size(12).color(muted));
        }
    }

    if matches!(card.state, crate::cards::ApprovalState::Pending) {
        let id_reject = card.id.clone();
        let id_approve = card.id.clone();
        let reject_btn = button(
            container(text(crate::i18n::t(Key::ViewDeny)).size(13).color(err_col))
                .width(Length::Fill)
                .height(Length::Fixed(44.0))
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .width(Length::FillPortion(1))
        .on_press(Action::Decide {
            card: id_reject,
            approve: false,
        });

        let approve_btn = button(
            container(
                text(crate::i18n::t(Key::ViewApprove))
                    .size(13)
                    .color(on_accent),
            )
            .width(Length::Fill)
            .height(Length::Fixed(44.0))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
        )
        .width(Length::FillPortion(1))
        .on_press(Action::Decide {
            card: id_approve,
            approve: true,
        });

        col = col.push(row![reject_btn, approve_btn].spacing(8));
    }

    container(col)
        .padding([10, 12])
        .width(Length::Fill)
        .style(move |_: &iced::Theme| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: bd,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        })
        .into()
}

// ---------- Wave 4 (contract-v0.4.7) P3-1 & P3-2 ----------

/// Bro option passed to Wave 4 views so labels show bro names and owner checks work.
#[derive(Debug, Clone)]
pub struct Wave4BroInfo {
    pub id: String,
    pub name: String,
    pub owner_user_id: Option<String>,
}

/// Warning text color. The yellow status dot color is too light for text on
/// light backgrounds; the dark primary color keeps at least 4.5:1 contrast.
fn wave4_warning_color(t: &Skin) -> iced::Color {
    match t.mode {
        Mode::Light => color(t.palette.accent_pressed),
        Mode::Dark => color(t.status.blocked),
    }
}

/// Signing instructions. Each identifier is its own non-wrapping text, and
/// only the row itself wraps between identifiers.
fn webhook_signing_hint<'a>(t: &Skin) -> Element<'a, Action> {
    let hint = crate::i18n::t(Key::TriggersWebhookSigningHint);
    let mut parts = Vec::new();
    for (i, part) in hint.split(" · ").enumerate() {
        if i == 0 {
            if let Some(idx) = part.find('：') {
                parts.push(part[..idx + '：'.len_utf8()].trim());
                parts.push(part[idx + '：'.len_utf8()..].trim());
                continue;
            } else if let Some(idx) = part.find(": ") {
                parts.push(&part[..idx + 1]);
                parts.push(part[idx + 2..].trim());
                continue;
            }
        }
        parts.push(part);
    }
    let items: Vec<Element<'a, Action>> = parts
        .into_iter()
        .enumerate()
        .map(|(i, part)| {
            let label = if i >= 2 {
                format!("· {part}")
            } else {
                part.to_string()
            };
            text(label)
                .size(11.5)
                .color(color(t.palette.text2))
                .wrapping(Wrapping::None)
                .into()
        })
        .collect();
    row(items).spacing(6).wrap().vertical_spacing(4).into()
}

/// Inline one-time webhook secret card (UI review rules):
/// - Inline in place (never a toast, never a backdrop-dismissable modal).
/// - Full secret in monospace + 「复制」 button (becomes 「已复制」 for 2s).
/// - Warning color line below: 「关闭后无法再查看」.
/// - Closes ONLY via 「我已保存」 button.
pub fn webhook_secret_once_card<'a>(
    t: &Skin,
    card: &'a crate::cards::v047::OneTimeSecretCard,
    narrow: bool,
) -> Element<'a, Action> {
    let t_copy = *t;
    let warn_col = wave4_warning_color(t);
    let copy_label = if card.copied {
        crate::i18n::t(Key::WebhookSecretCopied)
    } else {
        crate::i18n::t(Key::WebhookSecretCopy)
    };
    let copy_btn = button(
        text(copy_label)
            .size(12)
            .color(color(if card.copied {
                t.status.done
            } else {
                t.palette.on_accent
            }))
            .wrapping(Wrapping::None),
    )
    .padding(Padding::from([6.0, 12.0]))
    .style(move |_, status| {
        let fill = fluent_primary_fill(&t_copy, status).unwrap_or(t_copy.palette.accent_strong);
        button::Style {
            background: Some(
                color(if card.copied {
                    t_copy.palette.surface
                } else {
                    fill
                })
                .into(),
            ),
            border: Border {
                color: color(if card.copied {
                    t_copy.status.done
                } else {
                    fill
                }),
                width: 1.0,
                radius: t_copy.button_radius(8.0).into(),
            },
            text_color: color(if card.copied {
                t_copy.status.done
            } else {
                t_copy.palette.on_accent
            }),
            ..button::Style::default()
        }
    })
    .on_press(Action::TriggerSecretCopy);

    let secret_box = container(
        text(card.secret.as_str())
            .size(12.5)
            .font(monospace_font())
            .color(color(t.palette.text))
            .wrapping(Wrapping::WordOrGlyph),
    )
    .width(Fill)
    .padding(Padding::from([8.0, 10.0]))
    .style(move |_| container::Style {
        background: Some(color(t_copy.palette.sunken).into()),
        border: Border {
            color: color(t_copy.palette.border2),
            width: 1.0,
            radius: 6.0.into(),
        },
        ..container::Style::default()
    });

    let secret_row: Element<'a, Action> = if narrow {
        column![secret_box, copy_btn].spacing(6).width(Fill).into()
    } else {
        row![secret_box, copy_btn]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Fill)
            .into()
    };

    let saved_btn = button(
        container(
            text(Key::WebhookSecretSavedBtn)
                .size(13)
                .font(semibold())
                .color(color(t.palette.text)),
        )
        .padding(Padding::from([6.0, 14.0])),
    )
    .style(move |_, st| button::Style {
        background: Some(
            color(match st {
                button::Status::Hovered => t_copy.palette.control_hover,
                _ => t_copy.palette.surface,
            })
            .into(),
        ),
        border: Border {
            color: color(t_copy.palette.border2),
            width: 1.0,
            radius: 8.0.into(),
        },
        text_color: color(t_copy.palette.text),
        ..button::Style::default()
    })
    .on_press(Action::TriggerSecretDismiss);

    let content = column![
        text(Key::WebhookSecretOnceTitle)
            .size(14)
            .font(bold())
            .color(color(t.palette.text)),
        text(card.webhook_path.as_str())
            .size(12)
            .font(monospace_font())
            .color(color(t.palette.text2)),
        secret_row,
        webhook_signing_hint(t),
        text(Key::WebhookSecretWarning)
            .size(12.5)
            .font(semibold())
            .color(warn_col),
        row![Space::new().width(Fill), saved_btn].align_y(Alignment::Center),
    ]
    .spacing(8)
    .width(Fill);

    container(content)
        .width(Fill)
        .padding(Padding::from([12.0, 14.0]))
        .style(move |_| container::Style {
            background: Some(color(t_copy.palette.surface).into()),
            border: Border {
                color: warn_col,
                width: 1.5,
                radius: 10.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// Wave 4 Routines & Triggers panel.
/// - Tab switch: 例行任务 | 触发器
/// - Routines: Run now (immediate 「排队中」 + disabled; 409 inline 「上一次还在运行」),
///   paused routines still runnable without changing paused badge, inline edit (`PatchSchedule`),
///   and expandable Run History LIST (dot, relative time with full timestamp tooltip, duration,
///   bottom 「加载更多」 button, no page numbers, no table).
/// - Triggers: toggle switch for `enabled`, quiet hours text 「23:00–07:00 静默（Europe/London）」,
///   strictly read-only for non-bro-owners (no toggle/edit/delete controls), and inline one-time
///   secret card on creation.
#[allow(clippy::too_many_arguments)]
pub fn routines_wave4_panel<'a>(
    t: &Skin,
    routines: &'a Routines,
    w4: &'a crate::cards::v047::RoutinesWave4State,
    triggers: &'a crate::cards::v047::TriggersState,
    bros: Vec<Wave4BroInfo>,
    me_id: Option<&'a str>,
    now: i64,
    narrow: bool,
) -> Element<'a, Action> {
    use crate::cards::v047::{self, RoutinesTab};
    let t_copy = *t;
    let m = t.metrics;

    let tab_btn = |tab: RoutinesTab, label: Key| -> Element<'a, Action> {
        let active = w4.tab == tab;
        button(
            text(label)
                .size(13)
                .font(if active { semibold() } else { regular() })
                .color(color(if active {
                    t.palette.on_accent
                } else {
                    t.palette.text2
                }))
                .wrapping(Wrapping::None),
        )
        .padding(Padding::from([5.0, 12.0]))
        .style(move |_, status| {
            let active_fill =
                fluent_primary_fill(&t_copy, status).unwrap_or(t_copy.palette.accent_strong);
            button::Style {
                background: Some(
                    color(if active {
                        active_fill
                    } else {
                        t_copy.palette.surface
                    })
                    .into(),
                ),
                border: Border {
                    color: color(if active {
                        active_fill
                    } else {
                        t_copy.palette.border2
                    }),
                    width: 1.0,
                    radius: t_copy.button_radius(999.0).into(),
                },
                text_color: color(if active {
                    t_copy.palette.on_accent
                } else {
                    t_copy.palette.text2
                }),
                ..button::Style::default()
            }
        })
        .on_press(Action::RoutinesSwitchTab(tab))
        .into()
    };

    let tab_bar = container(
        row![
            tab_btn(RoutinesTab::Routines, routines::TITLE),
            tab_btn(RoutinesTab::Triggers, Key::TriggersTab),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([10.0, m.row_pad_h]))
    .width(Fill);

    let mut root = column![tab_bar, divider(t, 0.0)].width(Fill);

    match w4.tab {
        RoutinesTab::Routines => {
            if routines.rows.is_empty() {
                root = root.push(routines_panel(t, routines, now, false));
                return root.into();
            }
            let boxed_radius = t.chrome.and_then(|c| c.boxed_routines);
            let mut boxed = column![].spacing(0).width(Fill);
            for (i, r) in routines.rows.iter().enumerate() {
                if i > 0 {
                    if boxed_radius.is_some() {
                        boxed = boxed.push(divider(t, 0.0));
                    } else {
                        root = root.push(divider(t, m.row_pad_h));
                    }
                }
                let name_color = if r.paused {
                    t.palette.text3
                } else {
                    t.palette.text
                };
                let bro_name = bros
                    .iter()
                    .find(|b| b.id == r.assignee_bot_id)
                    .map(|b| b.name.as_str())
                    .unwrap_or(r.assignee_bot_id.as_str());

                let mut right = row![].spacing(m.row_time_gap).align_y(Alignment::Center);
                if routines.failed.contains(&r.id) {
                    right = right.push(
                        text(status::PAUSE_FAILED_NOTE)
                            .size(t.type_.foot)
                            .color(color(t.palette.text3)),
                    );
                }
                right = right.push(match r.next_run_text(now) {
                    Some(s) => {
                        Element::from(text(s).size(t.type_.row_time).color(color(t.palette.text2)))
                    }
                    None => tag(t, routines::PAUSED_TAG.as_str(), t.palette.text3),
                });
                let toggle = switch_control(
                    t,
                    !r.paused,
                    color(t.palette.accent),
                    color(t.palette.toggle_off),
                    color(t.palette.knob),
                    Some(Action::TogglePause { id: r.id.clone() }),
                );
                right = right.push(toggle);

                let top_line = row![
                    column![
                        text(r.name.as_str())
                            .size(t.type_.row_name)
                            .color(color(name_color)),
                        row![
                            text(r.cron.as_str())
                                .size(11.5)
                                .font(monospace_font())
                                .color(color(t.palette.text3)),
                            text("·").size(11.5).color(color(t.palette.text3)),
                            text(bro_name.to_string())
                                .size(11.5)
                                .color(color(t.palette.text3)),
                        ]
                        .spacing(6),
                    ]
                    .spacing(2)
                    .width(Fill),
                    right,
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .width(Fill);

                // Run now button + inline 409 conflict text (NO dialog) + Edit + Run history toggle.
                let rn = w4.run_now.get(&r.id);
                let queuing = rn.is_some_and(|s| s.queuing);
                let conflict_inline = rn.is_some_and(|s| s.conflict_inline);
                let run_now_label = if queuing {
                    crate::i18n::t(Key::RoutineRunQueuing)
                } else {
                    crate::i18n::t(Key::RoutineRunNow)
                };
                let run_now_btn = compact_action_btn(
                    t_copy,
                    run_now_label.to_string(),
                    !queuing,
                    Action::RoutineRunNow(r.id.clone()),
                );
                let is_editing = w4.editing.contains_key(&r.id);
                let edit_btn = compact_action_btn(
                    t_copy,
                    crate::i18n::t(if is_editing {
                        Key::RoutineCancel
                    } else {
                        Key::RoutineEdit
                    })
                    .to_string(),
                    true,
                    if is_editing {
                        Action::RoutineCancelEdit(r.id.clone())
                    } else {
                        Action::RoutineStartEdit(r.id.clone())
                    },
                );
                let hist = w4.histories.get(&r.id);
                let hist_expanded = hist.is_some_and(|h| h.expanded);
                let hist_label = format!(
                    "{} {}",
                    crate::i18n::t(Key::RoutineHistoryTitle),
                    if hist_expanded { "▾" } else { "▸" }
                );
                let hist_btn = compact_action_btn(
                    t_copy,
                    hist_label,
                    true,
                    Action::RoutineToggleHistory(r.id.clone()),
                );

                let mut actions_row = row![run_now_btn].spacing(8).align_y(Alignment::Center);
                if conflict_inline {
                    actions_row = actions_row.push(
                        text(Key::RoutineRunInProgressInline)
                            .size(12)
                            .color(wave4_warning_color(t)),
                    );
                } else if let Some(err) = rn.and_then(|s| s.error.as_deref()) {
                    actions_row =
                        actions_row.push(text(err).size(12).color(wave4_warning_color(t)));
                }
                actions_row = actions_row.push(edit_btn).push(hist_btn);

                let mut item_col = column![top_line, actions_row].spacing(8).width(Fill);

                // Inline edit form (PatchSchedule)
                if let Some(form) = w4.editing.get(&r.id) {
                    let id_c = r.id.clone();
                    let id_p = r.id.clone();
                    let cron_in = text_input(crate::i18n::t(Key::RoutineCronLabel), &form.cron)
                        .on_input(move |v| Action::RoutineEditCron {
                            id: id_c.clone(),
                            value: v,
                        })
                        .size(12.5)
                        .font(monospace_font())
                        .padding([6, 8]);
                    let prompt_in =
                        text_input(crate::i18n::t(Key::RoutinePromptLabel), &form.prompt)
                            .on_input(move |v| Action::RoutineEditPrompt {
                                id: id_p.clone(),
                                value: v,
                            })
                            .size(12.5)
                            .padding([6, 8]);

                    let mut bro_pills = row![text(Key::RoutineAssigneeLabel)
                        .size(12)
                        .color(color(t.palette.text2))]
                    .spacing(6)
                    .align_y(Alignment::Center);
                    for b in &bros {
                        let picked = form.assignee_bot_id == b.id;
                        bro_pills = bro_pills.push(compact_action_btn(
                            t_copy,
                            if picked {
                                format!("● {}", b.name)
                            } else {
                                b.name.clone()
                            },
                            !picked,
                            Action::RoutineEditAssignee {
                                id: r.id.clone(),
                                bot_id: b.id.to_string(),
                            },
                        ));
                    }

                    let mut edit_box = column![cron_in, prompt_in, bro_pills]
                        .spacing(6)
                        .width(Fill);
                    if let Some(err) = form.error.as_deref() {
                        edit_box = edit_box.push(text(err).size(12).color(wave4_warning_color(t)));
                    }
                    let save_btn = compact_action_btn(
                        t_copy,
                        crate::i18n::t(Key::RoutineSave).to_string(),
                        !form.saving && form.build_patch(r).is_some(),
                        Action::RoutineSaveEdit(r.id.clone()),
                    );
                    let cancel_btn = compact_action_btn(
                        t_copy,
                        crate::i18n::t(Key::RoutineCancel).to_string(),
                        !form.saving,
                        Action::RoutineCancelEdit(r.id.clone()),
                    );
                    edit_box = edit_box.push(row![save_btn, cancel_btn].spacing(8));
                    item_col = item_col.push(
                        container(edit_box)
                            .width(Fill)
                            .padding(Padding::from([8.0, 10.0]))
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
                }

                // Expandable Run History LIST (NOT a table; dot + relative time w/ hover tooltip + duration + Load more)
                if let Some(h) = hist.filter(|h| h.expanded) {
                    let mut list_col = column![].spacing(4).width(Fill);
                    if h.loading && h.runs.is_empty() {
                        list_col = list_col.push(
                            text(Key::RoutineHistoryLoading)
                                .size(12)
                                .color(color(t.palette.text3)),
                        );
                    } else if let Some(err) = h.error.as_deref() {
                        list_col = list_col.push(text(err).size(12).color(wave4_warning_color(t)));
                    } else if h.runs.is_empty() {
                        list_col = list_col.push(
                            text(Key::RoutineHistoryEmpty)
                                .size(12)
                                .color(color(t.palette.text3)),
                        );
                    } else {
                        for (ri, run) in h.runs.iter().enumerate() {
                            if ri > 0 {
                                list_col = list_col.push(divider(t, 0.0));
                            }
                            let dot = status_dot(t, v047::run_status_dot(run.status));
                            let rel = v047::format_relative_time(&run.started_at, now);
                            let full_ts = v047::format_full_timestamp(&run.started_at);
                            let time_el = name_tooltip(
                                t,
                                text(rel).size(12.5).color(color(t.palette.text)).into(),
                                full_ts,
                            );
                            let dur = v047::format_run_duration_for(run, now);
                            // Monospace digits with regular text for units, so CJK
                            // units keep normal spacing.
                            let mut dur_el = row![].spacing(4).align_y(Alignment::Center);
                            for part in dur.split(' ') {
                                let cut = part
                                    .find(|c: char| !c.is_ascii_digit())
                                    .unwrap_or(part.len());
                                let (digits, unit) = part.split_at(cut);
                                let mut piece = row![].align_y(Alignment::Center);
                                if !digits.is_empty() {
                                    piece = piece.push(
                                        text(digits.to_string())
                                            .size(12)
                                            .font(monospace_font())
                                            .color(color(t.palette.text2))
                                            .wrapping(Wrapping::None),
                                    );
                                }
                                if !unit.is_empty() {
                                    piece = piece.push(
                                        text(unit.to_string())
                                            .size(12)
                                            .font(regular())
                                            .color(color(t.palette.text2))
                                            .wrapping(Wrapping::None),
                                    );
                                }
                                dur_el = dur_el.push(piece);
                            }
                            let status_lbl = crate::cards::v0411::routine_skip_reason_label(
                                run.skip_reason.as_deref(),
                            )
                            .unwrap_or_else(|| v047::run_status_label(run.status));
                            let run_row = row![
                                dot,
                                time_el,
                                text(status_lbl).size(11.5).color(color(t.palette.text3)),
                                Space::new().width(Fill),
                                dur_el,
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .width(Fill);
                            list_col = list_col
                                .push(container(run_row).padding(Padding::from([4.0, 2.0])));
                        }
                        if h.next_cursor.is_some() {
                            let load_more_btn = compact_action_btn(
                                t_copy,
                                crate::i18n::t(if h.loading {
                                    Key::RoutineHistoryLoading
                                } else {
                                    Key::RoutineHistoryLoadMore
                                })
                                .to_string(),
                                !h.loading,
                                Action::RoutineLoadMoreRuns(r.id.clone()),
                            );
                            list_col = list_col.push(
                                container(load_more_btn)
                                    .width(Fill)
                                    .padding(Padding::from([6.0, 0.0]))
                                    .align_x(Alignment::Center),
                            );
                        }
                    }
                    item_col = item_col.push(
                        container(list_col)
                            .width(Fill)
                            .padding(Padding::from([8.0, 10.0]))
                            .style(move |_| container::Style {
                                background: Some(color(t_copy.palette.sunken).into()),
                                border: Border {
                                    color: color(t_copy.palette.border),
                                    width: if boxed_radius.is_some() { 0.0 } else { 1.0 },
                                    radius: if boxed_radius.is_some() {
                                        6.0_f32
                                    } else {
                                        8.0_f32
                                    }
                                    .into(),
                                },
                                ..container::Style::default()
                            }),
                    );
                }

                if boxed_radius.is_some() {
                    boxed = boxed.push(crate::content_height::content_height(
                        container(item_col.height(Length::Shrink))
                            .padding(Padding::from([12.0, 14.0]))
                            .width(Fill)
                            .height(Length::Shrink)
                            .into(),
                    ));
                } else {
                    root = root.push(
                        container(item_col)
                            .padding(Padding::from([10.0, m.row_pad_h]))
                            .width(Fill),
                    );
                }
            }
            if let Some(radius) = boxed_radius {
                root = root.push(boxed_routines_list(t, boxed.into(), radius));
            }
        }
        RoutinesTab::Triggers => {
            let mut body = column![].spacing(10).width(Fill);
            let owned_bros: Vec<&Wave4BroInfo> = bros
                .iter()
                .filter(|b| v047::can_manage_trigger(me_id, b.owner_user_id.as_deref()))
                .collect();

            let mut head = row![text(Key::TriggersTitle)
                .size(14)
                .font(bold())
                .color(color(t.palette.text))]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Fill);
            head = head.push(Space::new().width(Fill));
            if !owned_bros.is_empty() && !triggers.creating && triggers.one_time_secret.is_none() {
                head = head.push(compact_action_btn(
                    t_copy,
                    format!("+ {}", crate::i18n::t(Key::TriggersCreate)),
                    true,
                    Action::TriggerOpenCreate,
                ));
            }
            body = body.push(head);

            // Inline one-time webhook secret card (if just created)
            if let Some(secret_card) = triggers.one_time_secret.as_ref() {
                body = body.push(webhook_secret_once_card(t, secret_card, narrow));
            }

            // Inline create form
            if triggers.creating {
                let f = &triggers.form;
                let mut bro_row = row![text(Key::RoutineAssigneeLabel)
                    .size(12)
                    .color(color(t.palette.text2))]
                .spacing(6)
                .align_y(Alignment::Center);
                for b in &owned_bros {
                    let picked = f.assignee_bot_id == b.id;
                    bro_row = bro_row.push(compact_action_btn(
                        t_copy,
                        if picked {
                            format!("● {}", b.name)
                        } else {
                            b.name.clone()
                        },
                        !picked,
                        Action::TriggerDraftBot(b.id.to_string()),
                    ));
                }
                let name_in = text_input(crate::i18n::t(Key::TriggersNameLabel), &f.name)
                    .on_input(Action::TriggerDraftName)
                    .size(12.5)
                    .padding([6, 8]);
                let prompt_in = text_input(crate::i18n::t(Key::RoutinePromptLabel), &f.prompt)
                    .on_input(Action::TriggerDraftPrompt)
                    .size(12.5)
                    .padding([6, 8]);
                let qs_in = text_input(crate::i18n::t(Key::TriggersQuietStart), &f.quiet_start)
                    .on_input(Action::TriggerDraftQuietStart)
                    .size(12)
                    .font(monospace_font())
                    .padding([6, 8]);
                let qe_in = text_input(crate::i18n::t(Key::TriggersQuietEnd), &f.quiet_end)
                    .on_input(Action::TriggerDraftQuietEnd)
                    .size(12)
                    .font(monospace_font())
                    .padding([6, 8]);
                let qtz_in = text_input(crate::i18n::t(Key::TriggersQuietTz), &f.quiet_timezone)
                    .on_input(Action::TriggerDraftQuietTz)
                    .size(12)
                    .padding([6, 8]);
                let qh_row: Element<'a, Action> = if narrow {
                    column![row![qs_in, qe_in].spacing(6), qtz_in]
                        .spacing(6)
                        .into()
                } else {
                    row![qs_in, qe_in, qtz_in].spacing(6).into()
                };
                let mut fcol =
                    column![bro_row, name_in, prompt_in, qh_row, webhook_signing_hint(t)]
                        .spacing(6)
                        .width(Fill);
                if let Some(err) = f.error.as_deref() {
                    fcol = fcol.push(text(err).size(12).color(wave4_warning_color(t)));
                }
                fcol = fcol.push(
                    row![
                        compact_action_btn(
                            t_copy,
                            crate::i18n::t(Key::TriggersCreate).to_string(),
                            f.can_submit(),
                            Action::TriggerSubmitCreate,
                        ),
                        compact_action_btn(
                            t_copy,
                            crate::i18n::t(Key::RoutineCancel).to_string(),
                            !f.submitting,
                            Action::TriggerCancelCreate,
                        ),
                    ]
                    .spacing(8),
                );
                body = body.push(
                    container(fcol)
                        .width(Fill)
                        .padding(Padding::from([10.0, 12.0]))
                        .style(move |_| container::Style {
                            background: Some(color(t_copy.palette.sunken).into()),
                            border: Border {
                                color: color(t_copy.palette.border),
                                width: 1.0,
                                radius: 10.0.into(),
                            },
                            ..container::Style::default()
                        }),
                );
            }

            if let Some(err) = triggers.error.as_deref() {
                body = body.push(text(err).size(12).color(wave4_warning_color(t)));
            }

            if triggers.triggers.is_empty() {
                body = body.push(
                    text(Key::TriggersEmpty)
                        .size(13)
                        .color(color(t.palette.text3)),
                );
            } else {
                for trg in &triggers.triggers {
                    let bro = bros.iter().find(|b| b.id == trg.assignee_bot_id);
                    let bro_name = bro
                        .map(|b| b.name.as_str())
                        .unwrap_or(trg.assignee_bot_id.as_str());
                    let is_owner = !triggers.denied_bots.contains(&trg.assignee_bot_id)
                        && v047::can_manage_trigger(
                            me_id,
                            bro.and_then(|b| b.owner_user_id.as_deref()),
                        );

                    let title_str = trg
                        .name
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(trg.prompt.as_str());
                    let mut left = column![row![
                        text(title_str)
                            .size(14)
                            .font(semibold())
                            .color(color(if trg.enabled {
                                t.palette.text
                            } else {
                                t.palette.text3
                            })),
                        text("·").size(12).color(color(t.palette.text3)),
                        text(bro_name.to_string())
                            .size(12)
                            .color(color(t.palette.text2)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),]
                    .spacing(4)
                    .width(Fill);

                    {
                        let path = triggers.webhook_url(
                            &trg.webhook_path
                                .clone()
                                .unwrap_or_else(|| format!("/api/hooks/{}", trg.id)),
                        );
                        let masked = match trg.secret_last4.as_deref() {
                            Some(last4) => format!("{path}  (····{last4})"),
                            None => path.to_string(),
                        };
                        left = left.push(
                            text(masked)
                                .size(11.5)
                                .font(monospace_font())
                                .color(color(t.palette.text2)),
                        );
                    }
                    if let Some(qh) = trg.quiet_hours.as_ref() {
                        left = left.push(
                            text(v047::format_quiet_hours(qh))
                                .size(12)
                                .color(color(t.palette.text2)),
                        );
                    }
                    // Strictly hide toggle / delete for non-bro-owners (read-only list).
                    let row_el: Element<'a, Action> = if is_owner {
                        let toggling = triggers.toggling.contains(&trg.id);
                        let deleting = triggers.deleting.contains(&trg.id);
                        let toggle_ctrl = switch_control(
                            t,
                            trg.enabled,
                            color(t.palette.accent),
                            color(t.palette.toggle_off),
                            color(t.palette.knob),
                            Some(Action::TriggerToggle {
                                id: trg.id.clone(),
                                enabled: !trg.enabled,
                            }),
                        );
                        let del_btn = compact_action_btn(
                            t_copy,
                            crate::i18n::t(Key::TriggersDelete).to_string(),
                            !deleting && !toggling,
                            Action::TriggerDelete(trg.id.clone()),
                        );
                        let controls = row![toggle_ctrl, del_btn]
                            .spacing(8)
                            .align_y(Alignment::Center);
                        if narrow {
                            column![left, controls].spacing(6).width(Fill).into()
                        } else {
                            row![left, controls]
                                .spacing(10)
                                .align_y(Alignment::Center)
                                .width(Fill)
                                .into()
                        }
                    } else {
                        left.into()
                    };

                    body = body.push(
                        container(row_el)
                            .width(Fill)
                            .padding(Padding::from([10.0, 12.0]))
                            .style(move |_| container::Style {
                                background: Some(color(t_copy.palette.surface).into()),
                                border: Border {
                                    color: color(t_copy.palette.border),
                                    width: 1.0,
                                    radius: 10.0.into(),
                                },
                                ..container::Style::default()
                            }),
                    );
                }
            }

            root = root.push(
                container(body)
                    .padding(Padding::from([10.0, m.row_pad_h]))
                    .width(Fill),
            );
        }
    }

    root.into()
}

/// Wave 4 P3-1: In-chat Routine Proposal Card (`RoutineProposalCard`).
/// - Always displays `revision` number on every card.
/// - Superseded old card: entire card greyed out, label 「已被新提案取代」 + link jumping
///   to new card, ALL action buttons hidden.
/// - On 409 `routine_proposal_stale`: top banner 「内容已更新，请查看新卡」.
/// - Consistent with Wave 3 compact approval cards on `<640px`.
pub fn routine_proposal_card<'a>(
    t: &Skin,
    card: &'a robroz_contract::RoutineProposalCard,
    form: &'a crate::cards::v047::RoutineProposalFormState,
    assignee_name: &'a str,
    narrow: bool,
) -> Element<'a, Action> {
    use robroz_contract::RoutineProposalStatus;

    let t_copy = *t;
    let is_superseded = card.status == RoutineProposalStatus::Superseded;
    let bg = color(if is_superseded {
        t.palette.sunken
    } else {
        t.palette.surface
    });
    let bd = color(t.palette.border);
    let primary_text = color(if is_superseded {
        t.palette.text3
    } else {
        t.palette.text
    });
    let secondary_text = color(if is_superseded {
        t.palette.text3
    } else {
        t.palette.text2
    });
    let muted = color(t.palette.text3);
    let warn_col = wave4_warning_color(t);

    let mut col = column![].spacing(8).width(Fill);

    // 409 routine_proposal_stale banner at top of card
    if form.stale {
        col = col.push(
            container(
                text(Key::RoutineProposalStaleBanner)
                    .size(12)
                    .font(semibold())
                    .color(warn_col),
            )
            .width(Fill)
            .padding(Padding::from([6.0, 8.0]))
            .style(move |_| container::Style {
                background: Some(faded(t_copy.status.blocked, 0.10).into()),
                border: Border {
                    color: warn_col,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..container::Style::default()
            }),
        );
    }

    // Header: bot name + title + revision badge (ALWAYS shown) + status tag
    let rev_text = Key::RoutineProposalRevision.fill(&[&card.revision]);
    let mut header = row![
        text(format!(
            "{} · {}",
            card.bot_name,
            crate::i18n::t(Key::RoutineProposalTitle)
        ))
        .size(13)
        .font(semibold())
        .color(primary_text)
        .width(Fill),
        container(
            text(rev_text)
                .size(t.type_.tag)
                .color(color(t.palette.text3))
                .wrapping(Wrapping::None),
        )
        .padding(Padding::from([2.0, 6.0]))
        .style(move |_| container::Style {
            background: Some(color(t_copy.palette.sunken).into()),
            border: Border {
                color: color(t_copy.palette.border),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..container::Style::default()
        }),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .width(Fill);

    match card.status {
        RoutineProposalStatus::Superseded => {
            header = header.push(tag(
                t,
                crate::i18n::t(Key::RoutineProposalSupersededTag),
                t.palette.text3,
            ));
        }
        RoutineProposalStatus::Accepted => {
            header = header.push(tag(
                t,
                crate::i18n::t(Key::RoutineProposalAcceptedTag),
                t.status.done,
            ));
        }
        RoutineProposalStatus::Dismissed => {
            header = header.push(tag(
                t,
                crate::i18n::t(Key::RoutineProposalDismissedTag),
                t.palette.text3,
            ));
        }
        RoutineProposalStatus::Expired => {
            header = header.push(tag(
                t,
                crate::i18n::t(Key::RoutineProposalExpiredTag),
                t.palette.text3,
            ));
        }
        RoutineProposalStatus::Pending => {}
    }
    col = col.push(header);

    // Body: draft or inline edit inputs (only when pending & editing)
    if form.editing && card.status == RoutineProposalStatus::Pending {
        let id_c = card.id.clone();
        let id_p = card.id.clone();
        col = col.push(
            text_input(crate::i18n::t(Key::RoutineCronLabel), &form.cron)
                .on_input(move |v| Action::RoutineProposalEditCron {
                    id: id_c.clone(),
                    value: v,
                })
                .size(12.5)
                .font(monospace_font())
                .padding([6, 8]),
        );
        col = col.push(
            text_input(crate::i18n::t(Key::RoutinePromptLabel), &form.prompt)
                .on_input(move |v| Action::RoutineProposalEditPrompt {
                    id: id_p.clone(),
                    value: v,
                })
                .size(12.5)
                .padding([6, 8]),
        );
    } else {
        col = col.push(
            text(card.draft.prompt.as_str())
                .size(13.5)
                .color(primary_text),
        );
        col = col.push(
            row![
                text(card.draft.cron.as_str())
                    .size(12)
                    .font(monospace_font())
                    .color(secondary_text),
                text("·").size(12).color(muted),
                text(assignee_name).size(12).color(secondary_text),
            ]
            .spacing(6),
        );
    }

    if let Some(err) = form.error.as_deref() {
        col = col.push(text(err).size(12).color(warn_col));
    }

    // Superseded card: jump link to newer card, ZERO action buttons.
    if is_superseded {
        if let Some(new_id) = card.superseded_by_card_id.as_deref() {
            let jump_btn = button(
                text(Key::RoutineProposalJumpNew)
                    .size(12.5)
                    .color(color(t.palette.accent_strong)),
            )
            .padding(Padding::from([4.0, 0.0]))
            .style(move |_, _| button::Style {
                background: None,
                border: Border::default(),
                text_color: color(t_copy.palette.accent_strong),
                ..button::Style::default()
            })
            .on_press(Action::RoutineProposalJump(new_id.to_string()));
            col = col.push(jump_btn);
        }
    } else if card.status == RoutineProposalStatus::Pending {
        if form.editing {
            let can_save = !form.submitting && form.build_edit(card).is_some();
            col = col.push(
                row![
                    compact_action_btn(
                        t_copy,
                        crate::i18n::t(Key::RoutineProposalSaveEdit).to_string(),
                        can_save,
                        Action::RoutineProposalSaveEdit(card.id.clone()),
                    ),
                    compact_action_btn(
                        t_copy,
                        crate::i18n::t(Key::RoutineCancel).to_string(),
                        !form.submitting,
                        Action::RoutineProposalCancelEdit(card.id.clone()),
                    ),
                ]
                .spacing(8),
            );
        } else {
            let btn_h = if narrow { 40.0 } else { 32.0 };
            let dismiss_btn = button(
                container(
                    text(Key::RoutineProposalDismiss)
                        .size(13)
                        .color(secondary_text),
                )
                .width(Fill)
                .height(Length::Fixed(btn_h))
                .center_x(Fill)
                .center_y(Fill),
            )
            .width(Length::FillPortion(1))
            .height(Length::Fixed(btn_h))
            .style(move |_, _| button::Style {
                background: Some(
                    color(
                        t_copy
                            .chrome
                            .and_then(|c| c.dismiss_fill)
                            .unwrap_or(t_copy.palette.sunken),
                    )
                    .into(),
                ),
                border: Border {
                    color: color(t_copy.palette.border2),
                    width: 1.0,
                    radius: 8.0.into(),
                },
                text_color: secondary_text,
                ..button::Style::default()
            })
            .on_press(Action::RoutineProposalDismiss(card.id.clone()));

            let edit_btn = button(
                container(text(Key::RoutineProposalEdit).size(13).color(primary_text))
                    .width(Fill)
                    .height(Length::Fixed(btn_h))
                    .center_x(Fill)
                    .center_y(Fill),
            )
            .width(Length::FillPortion(1))
            .height(Length::Fixed(btn_h))
            .style(move |_, _| button::Style {
                background: Some(color(t_copy.palette.surface).into()),
                border: Border {
                    color: color(t_copy.palette.border2),
                    width: 1.0,
                    radius: 8.0.into(),
                },
                text_color: primary_text,
                ..button::Style::default()
            })
            .on_press(Action::RoutineProposalStartEdit(card.id.clone()));

            let accept_btn = button(
                container(
                    text(Key::RoutineProposalAccept)
                        .size(13)
                        .font(semibold())
                        .color(color(t.palette.on_accent)),
                )
                .width(Fill)
                .height(Length::Fixed(btn_h))
                .center_x(Fill)
                .center_y(Fill),
            )
            .width(Length::FillPortion(2))
            .height(Length::Fixed(btn_h))
            .style(move |_, status| {
                let fill =
                    fluent_primary_fill(&t_copy, status).unwrap_or(t_copy.palette.accent_strong);
                button::Style {
                    background: Some(color(fill).into()),
                    border: Border {
                        color: color(fill),
                        width: 1.0,
                        radius: t_copy.button_radius(8.0).into(),
                    },
                    text_color: color(t_copy.palette.on_accent),
                    ..button::Style::default()
                }
            })
            .on_press(Action::RoutineProposalAccept(card.id.clone()));

            col = col.push(
                row![dismiss_btn, edit_btn, accept_btn]
                    .spacing(8)
                    .width(Fill),
            );
        }
    }

    container(col)
        .padding(Padding::from([10.0, 12.0]))
        .width(Fill)
        .style(move |_: &iced::Theme| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: bd,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        })
        .into()
}

// ---------- Wave 5 (contract-v0.4.8) P4-1 & P4-2 ----------

fn wave5_input_style(t: Skin) -> impl Fn(&IcedTheme, text_input::Status) -> text_input::Style {
    let radius = t.chrome.map_or(6.0, |c| c.field_radius);
    let bw = t.chrome.map_or(1.0, |c| c.field_border);
    move |_, status| {
        let border = match status {
            text_input::Status::Focused { .. } => t.palette.focus,
            _ => t.palette.border2,
        };
        let sel = t.palette.selection;
        text_input::Style {
            background: color(t.palette.window).into(),
            border: Border {
                color: color(border),
                width: bw,
                radius: radius.into(),
            },
            icon: color(t.palette.text2),
            placeholder: color(t.palette.text3),
            value: color(t.palette.text),
            selection: faded(sel.rgb, sel.alpha),
        }
    }
}

/// Circular radio indicator in brand vermilion (never system blue).
pub(crate) fn radio_dot<'a>(t: Skin, selected: bool) -> Element<'a, Action> {
    let radio_on = if t.primary_colors().is_some() {
        t.palette.accent
    } else {
        t.palette.accent_strong
    };
    let outer_color = if selected {
        radio_on
    } else {
        t.chrome
            .and_then(|c| c.radio_off)
            .unwrap_or(t.palette.border2)
    };
    let inner: Element<'a, Action> = if selected {
        container(
            Space::new()
                .width(Length::Fixed(8.0))
                .height(Length::Fixed(8.0)),
        )
        .style(move |_| container::Style {
            background: Some(color(radio_on).into()),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
    } else {
        Space::new()
            .width(Length::Fixed(8.0))
            .height(Length::Fixed(8.0))
            .into()
    };
    container(inner)
        .width(Length::Fixed(16.0))
        .height(Length::Fixed(16.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(color(t.palette.surface).into()),
            border: Border {
                color: color(outer_color),
                width: 1.5,
                radius: 999.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// Wave 5 P4-1: Channel / group settings card on `GroupProfile`.
/// - Creators / admins see editable controls + Save button.
/// - Non-creators see read-only display with no interactive controls.
pub fn group_settings_card<'a>(
    t: &Skin,
    state: &'a crate::cards::v048::GroupSettingsState,
    can_manage: bool,
) -> Element<'a, Action> {
    use robroz_tokens::home as h;
    let t_copy = *t;
    let label_gap = t.chrome.map_or(4.0, |c| c.field_label_gap);
    let group_gap = t.chrome.map_or(14.0, |c| c.field_group_gap);
    let save_h = t.chrome.map_or(32.0, |c| c.save_h);
    let warn_col = wave4_warning_color(t);

    let mut header = row![text(Key::GroupSettingsTitle)
        .size(14)
        .font(semibold())
        .color(color(t.palette.text))]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Fill);
    if !can_manage {
        header = header.push(Space::new().width(Fill)).push(
            container(
                text(Key::GroupSettingsReadOnlyHint)
                    .size(11.5)
                    .color(color(t.palette.text3)),
            )
            .padding(Padding::from([2.0, 8.0]))
            .style(move |_| container::Style {
                background: Some(color(t_copy.palette.sunken).into()),
                border: Border {
                    radius: 6.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            }),
        );
    }

    // 1. Shared instructions + char counter (max 8000)
    let count = state.instructions_char_count();
    let over_limit = state.instructions_over_limit();
    let counter_col = if over_limit {
        warn_col
    } else {
        color(t.palette.text3)
    };
    let mut inst_header = row![text(Key::GroupSettingsInstructionsLabel)
        .size(12.5)
        .font(semibold())
        .color(color(t.palette.text2))
        .width(Fill)]
    .align_y(Alignment::Center)
    .width(Fill);
    if can_manage {
        inst_header = inst_header.push(
            text(Key::GroupSettingsInstructionsCounter.fill(&[&count]))
                .size(11.5)
                .font(monospace_font())
                .color(counter_col),
        );
    }
    let mut inst_col = column![inst_header].spacing(label_gap).width(Fill);
    if can_manage {
        let mut inp = text_input(
            Key::GroupSettingsInstructionsPlaceholder.as_str(),
            &state.instructions_draft,
        )
        .size(13)
        .padding(Padding::from([8.0, 10.0]))
        .style(wave5_input_style(t_copy));
        if !state.saving {
            inp = inp.on_input(Action::GroupSettingsInstructionsChanged);
        }
        inst_col = inst_col.push(inp);
        if over_limit {
            inst_col = inst_col.push(
                text(Key::GroupSettingsInstructionsTooLong)
                    .size(11.5)
                    .color(warn_col),
            );
        }
    } else {
        let val = if state.instructions_draft.trim().is_empty() {
            crate::i18n::t(Key::GroupSettingsUnset).to_string()
        } else {
            state.instructions_draft.clone()
        };
        let val_col = if state.instructions_draft.trim().is_empty() {
            color(t.palette.text3)
        } else {
            color(t.palette.text)
        };
        inst_col = inst_col.push(text(val).size(13).color(val_col).width(Fill));
    }

    // 2. Relative workdir (monospace input + relative-path hint)
    let wd_valid = state.workdir_valid();
    let mut wd_col = column![text(Key::GroupSettingsWorkdirLabel)
        .size(12.5)
        .font(semibold())
        .color(color(t.palette.text2))]
    .spacing(label_gap)
    .width(Fill);
    if can_manage {
        let mut inp = text_input(
            Key::GroupSettingsWorkdirPlaceholder.as_str(),
            &state.workdir_draft,
        )
        .font(monospace_font())
        .size(13)
        .padding(Padding::from([8.0, 10.0]))
        .style(wave5_input_style(t_copy));
        if !state.saving {
            inp = inp.on_input(Action::GroupSettingsWorkdirChanged);
        }
        wd_col = wd_col.push(inp);
    } else {
        let val = if state.workdir_draft.trim().is_empty() {
            crate::i18n::t(Key::GroupSettingsUnset).to_string()
        } else {
            state.workdir_draft.clone()
        };
        let val_col = if state.workdir_draft.trim().is_empty() {
            color(t.palette.text3)
        } else {
            color(t.palette.text)
        };
        wd_col = wd_col.push(
            text(val)
                .size(13)
                .font(monospace_font())
                .color(val_col)
                .width(Fill),
        );
    }
    if can_manage {
        wd_col = wd_col.push(
            text(Key::GroupSettingsWorkdirHint)
                .size(11.5)
                .color(color(t.palette.text3)),
        );
    }
    if !wd_valid {
        wd_col = wd_col.push(
            text(Key::HostGroupWorkdirInvalid)
                .size(11.5)
                .font(semibold())
                .color(warn_col),
        );
    }

    // 3. Reply policy 3-option radio group, each with a one-line explanation
    let mut policy_col = column![text(Key::GroupSettingsReplyPolicyLabel)
        .size(12.5)
        .font(semibold())
        .color(color(t.palette.text2))]
    .spacing(6)
    .width(Fill);

    for policy in crate::cards::v048::REPLY_POLICIES {
        let selected = state.reply_policy_draft == policy;
        let (title_key, desc_key) = crate::cards::v048::reply_policy_copy(policy);
        let row_body = row![
            container(radio_dot(t_copy, selected)).padding(Padding {
                top: 2.0,
                ..Padding::ZERO
            }),
            column![
                text(title_key)
                    .size(13)
                    .font(if selected { semibold() } else { regular() })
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

        if can_manage {
            let mut opt_btn = button(
                container(row_body)
                    .width(Fill)
                    .padding(Padding::from([8.0, 10.0])),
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
            if !state.saving {
                opt_btn = opt_btn.on_press(Action::GroupSettingsReplyPolicySelected(policy));
            }
            policy_col = policy_col.push(opt_btn);
        }
    }

    if !can_manage {
        let (title_key, desc_key) = crate::cards::v048::reply_policy_copy(state.reply_policy_draft);
        policy_col = policy_col.push(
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
    }

    let mut body = column![header, inst_col, wd_col, policy_col]
        .spacing(group_gap)
        .width(Fill);

    if let Some(err) = state.error.as_deref() {
        body = body.push(
            text(err.to_string())
                .size(12)
                .font(semibold())
                .color(warn_col),
        );
    }

    if can_manage {
        let can_save = state.can_save(can_manage);
        let btn_label = if state.saving {
            crate::i18n::t(Key::GroupSettingsSaving)
        } else {
            crate::i18n::t(Key::GroupSettingsSave)
        };
        let mut save_btn = button(
            container(
                text(btn_label)
                    .size(13)
                    .font(semibold())
                    .color(color(t.palette.on_accent)),
            )
            .height(Length::Fixed(save_h))
            .align_y(Alignment::Center)
            .padding(Padding::from([0.0, 14.0])),
        )
        .padding(0)
        .style(move |_, st| {
            let alpha = if can_save { 1.0 } else { 0.45 };
            let base = match st {
                _ if can_save && t_copy.primary_colors().is_some() => {
                    fluent_primary_fill(&t_copy, st).unwrap()
                }
                button::Status::Pressed if can_save => t_copy.palette.accent_pressed,
                _ => t_copy.palette.accent_strong,
            };
            button::Style {
                background: Some(faded(base, alpha).into()),
                text_color: faded(t_copy.palette.on_accent, alpha),
                border: Border {
                    radius: t_copy.button_radius(8.0).into(),
                    ..Border::default()
                },
                shadow: IcedShadow::default(),
                snap: false,
            }
        });
        if can_save {
            save_btn = save_btn.on_press(Action::GroupSettingsSave);
        }

        let mut footer = row![save_btn].spacing(10).align_y(Alignment::Center);
        if state.saved && !state.saving {
            footer = footer.push(
                text(Key::GroupSettingsSaved)
                    .size(12)
                    .color(color(t.status.done)),
            );
        }
        body = body.push(footer);
    }

    container(body)
        .width(Fill)
        .max_width(h::PROFILE_CARD_MAX)
        .padding(Padding::from([16.0, 16.0]))
        .style(move |_| container::Style {
            background: Some(color(t_copy.palette.surface).into()),
            border: Border {
                color: color(t_copy.palette.border2),
                width: 1.0,
                radius: h::CARD_R.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// Wave 5 P4-2: In-chat Draft Card (`DraftCard`) for external send approval.
/// - Shows send target (channel + recipients, optional subject) and `revision` at top.
/// - Body is untrusted external content: rendered strictly as plain text (no markdown links).
/// - In-place editing for bro owner; bottom actions: 「丢弃」「编辑」「确认发送」 (owner only).
/// - Sent / discarded: entire card greyed read-only with terminal badge, all buttons hidden.
/// - 409 `draft_stale`: dark vermilion (#9f4217) banner at card top with Refresh button.
/// - Send is one-shot: button disabled immediately on click, never auto-retried.
pub fn draft_card<'a>(
    t: &Skin,
    card: &'a robroz_contract::DraftCard,
    form: &'a crate::cards::v048::DraftCardFormState,
    is_owner: bool,
    narrow: bool,
) -> Element<'a, Action> {
    let t_copy = *t;
    let is_final = card.status.is_final();
    let bg = color(if is_final {
        t.palette.sunken
    } else {
        t.palette.surface
    });
    let bd = color(t.palette.border);
    let primary_text = color(if is_final {
        t.palette.text3
    } else {
        t.palette.text
    });
    let secondary_text = color(if is_final {
        t.palette.text3
    } else {
        t.palette.text2
    });
    let muted = color(t.palette.text3);
    let warn_col = wave4_warning_color(t);

    let mut col = column![].spacing(8).width(Fill);

    // 409 draft_stale banner at top of card (dark vermilion #9f4217 on light)
    if form.stale && !is_final {
        let refresh_btn = compact_action_btn(
            t_copy,
            crate::i18n::t(Key::DraftCardRefresh).to_string(),
            !form.is_busy() && !form.refreshing,
            Action::DraftRefresh(card.id.clone()),
        );
        col = col.push(
            container(
                row![
                    text(Key::DraftCardStaleBanner)
                        .size(12)
                        .font(semibold())
                        .color(warn_col)
                        .width(Fill),
                    refresh_btn,
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Fill),
            )
            .width(Fill)
            .padding(Padding::from([6.0, 10.0]))
            .style(move |_| container::Style {
                background: Some(faded(t_copy.palette.accent_pressed, 0.08).into()),
                border: Border {
                    color: warn_col,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..container::Style::default()
            }),
        );
    }

    // Header: bot name + title + revision badge + status pill
    let rev_text = Key::DraftCardRevision.fill(&[&card.revision]);
    let status_key = crate::cards::v048::draft_status_key(card.status);
    let pending_tag = t.chrome.and_then(|c| c.pending_tag);
    let status_pill_bg = match card.status {
        robroz_contract::DraftStatus::Pending => {
            pending_tag.map_or_else(|| faded(t.palette.accent_strong, 0.12), |(_, bg)| color(bg))
        }
        robroz_contract::DraftStatus::Sent => faded(t.status.done, 0.14),
        robroz_contract::DraftStatus::Discarded => color(t.palette.border),
    };
    let status_pill_fg = match card.status {
        robroz_contract::DraftStatus::Pending => {
            color(pending_tag.map_or(t.palette.accent_pressed, |(fg, _)| fg))
        }
        robroz_contract::DraftStatus::Sent => color(t.status.done),
        robroz_contract::DraftStatus::Discarded => muted,
    };

    let rev_badge = container(
        text(rev_text)
            .size(11)
            .font(monospace_font())
            .color(muted)
            .wrapping(Wrapping::None),
    )
    .padding(Padding::from([2.0, 6.0]))
    .style(move |_| container::Style {
        background: Some(color(t_copy.palette.sunken).into()),
        border: Border {
            color: bd,
            width: 1.0,
            radius: 4.0.into(),
        },
        ..container::Style::default()
    });

    let status_badge = container(
        text(status_key)
            .size(11)
            .font(semibold())
            .color(status_pill_fg)
            .wrapping(Wrapping::None),
    )
    .padding(Padding::from([2.0, 7.0]))
    .style(move |_| container::Style {
        background: Some(status_pill_bg.into()),
        border: Border {
            radius: 999.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    });

    let title_el = text(format!(
        "{} · {}",
        card.bot_name,
        crate::i18n::t(Key::DraftCardTitle)
    ))
    .size(13)
    .font(semibold())
    .color(primary_text);

    let header: Element<'a, Action> = if narrow {
        column![
            title_el,
            row![rev_badge, status_badge]
                .spacing(6)
                .align_y(Alignment::Center),
        ]
        .spacing(4)
        .width(Fill)
        .into()
    } else {
        row![title_el, Space::new().width(Fill), rev_badge, status_badge,]
            .spacing(6)
            .align_y(Alignment::Center)
            .width(Fill)
            .into()
    };
    col = col.push(header);

    // Send target row: channel badge + recipients
    let ch_key = crate::cards::v048::draft_channel_key(card.content.channel);
    let ch_pill = container(
        text(ch_key)
            .size(11)
            .font(semibold())
            .color(secondary_text)
            .wrapping(Wrapping::None),
    )
    .padding(Padding::from([2.0, 7.0]))
    .style(move |_| container::Style {
        background: Some(color(t_copy.palette.window).into()),
        border: Border {
            color: bd,
            width: 1.0,
            radius: 4.0.into(),
        },
        ..container::Style::default()
    });

    if form.editing && is_owner && !is_final {
        let id = card.id.clone();
        let id_r = id.clone();
        let id_s = id.clone();
        let id_b = id.clone();

        let rec_input = text_input(
            Key::DraftCardRecipientsPlaceholder.as_str(),
            &form.recipients_input,
        )
        .size(12.5)
        .padding(Padding::from([6.0, 8.0]))
        .style(wave5_input_style(t_copy))
        .on_input(move |value| Action::DraftEditRecipients {
            id: id_r.clone(),
            value,
        });

        let subj_input = text_input(
            Key::DraftCardSubjectPlaceholder.as_str(),
            &form.subject_input,
        )
        .size(12.5)
        .padding(Padding::from([6.0, 8.0]))
        .style(wave5_input_style(t_copy))
        .on_input(move |value| Action::DraftEditSubject {
            id: id_s.clone(),
            value,
        });

        let body_input = text_input(Key::DraftCardBodyPlaceholder.as_str(), &form.body_input)
            .size(13)
            .padding(Padding::from([8.0, 10.0]))
            .style(wave5_input_style(t_copy))
            .on_input(move |value| Action::DraftEditBody {
                id: id_b.clone(),
                value,
            });

        col = col.push(
            column![
                row![
                    ch_pill,
                    text(Key::DraftCardTargetLabel).size(11.5).color(muted)
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                rec_input,
                text(Key::DraftCardSubjectLabel).size(11.5).color(muted),
                subj_input,
                text(Key::DraftCardBodyLabel).size(11.5).color(muted),
                body_input,
            ]
            .spacing(6)
            .width(Fill),
        );

        let can_save = !form.is_busy() && form.build_patch(card).is_some();
        let save_btn = btn(
            t,
            Key::DraftCardSaveEdit.into(),
            Look::Primary,
            Leading::None,
            can_save.then_some(Action::DraftSaveEdit(card.id.clone())),
        );
        let cancel_btn = btn(
            t,
            Key::DraftCardCancelEdit.into(),
            Look::Secondary,
            Leading::None,
            (!form.is_busy()).then_some(Action::DraftCancelEdit(card.id.clone())),
        );
        col = col.push(
            row![save_btn, cancel_btn]
                .spacing(8)
                .align_y(Alignment::Center),
        );
    } else {
        // Read view: target (channel + recipients) + optional subject + plain-text body
        let target_text = card.content.recipients.join(", ");
        col = col.push(
            row![
                ch_pill,
                text(format!(
                    "{}: {}",
                    crate::i18n::t(Key::DraftCardTargetLabel),
                    target_text
                ))
                .size(12.5)
                .color(secondary_text)
                .width(Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Fill),
        );

        if let Some(subj) = card.content.subject.as_deref() {
            if !subj.trim().is_empty() {
                col = col.push(
                    text(format!(
                        "{}: {}",
                        crate::i18n::t(Key::DraftCardSubjectLabel),
                        subj
                    ))
                    .size(12.5)
                    .font(semibold())
                    .color(primary_text),
                );
            }
        }

        // Untrusted external draft body: strictly plain text, never parsed as markdown.
        col = col.push(
            container(text(card.content.body.clone()).size(13).color(primary_text))
                .width(Fill)
                .padding(Padding::from([8.0, 10.0]))
                .style(move |_| container::Style {
                    background: Some(
                        color(if is_final {
                            t_copy.palette.sunken
                        } else {
                            t_copy.palette.window
                        })
                        .into(),
                    ),
                    border: Border {
                        color: bd,
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..container::Style::default()
                }),
        );

        if !is_final {
            col = col.push(text(Key::DraftCardUntrustedHint).size(11).color(muted));
        }

        // Inline error (never raw backend message or requestId)
        if let Some(err) = form.error.as_deref() {
            col = col.push(
                text(err.to_string())
                    .size(12)
                    .font(semibold())
                    .color(warn_col),
            );
        }

        // Bottom actions: hidden when sent/discarded; owner-only when pending.
        if !is_final {
            if is_owner {
                let discard_btn = btn(
                    t,
                    Key::DraftCardDiscard.into(),
                    Look::Secondary,
                    Leading::None,
                    form.can_discard(card)
                        .then(|| Action::DraftDiscard(card.id.clone())),
                );
                let edit_btn = draft_button(
                    t,
                    Key::DraftCardEdit.into(),
                    Look::Secondary,
                    form.can_send_or_edit(card)
                        .then(|| Action::DraftStartEdit(card.id.clone())),
                    false,
                    form.stale,
                );
                let send_label = if form.sending {
                    Key::DraftCardSending.into()
                } else {
                    Key::DraftCardConfirmSend.into()
                };
                let send_action = form
                    .can_send_or_edit(card)
                    .then(|| Action::DraftConfirmSend(card.id.clone()));
                let send_btn = draft_button(
                    t,
                    send_label,
                    Look::Primary,
                    send_action,
                    narrow,
                    form.stale,
                );
                let actions: Element<'a, Action> = if narrow {
                    column![
                        row![discard_btn, edit_btn]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        send_btn,
                    ]
                    .spacing(6)
                    .width(Fill)
                    .into()
                } else {
                    row![discard_btn, edit_btn, Space::new().width(Fill), send_btn]
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .width(Fill)
                        .into()
                };
                col = col.push(actions);
            } else {
                col = col.push(
                    text(Key::DraftCardOwnerOnlyHint.fill(&[&card.bot_name]))
                        .size(11.5)
                        .color(muted),
                );
            }
        }
    }

    container(col)
        .width(Fill)
        .padding(Padding::from([12.0, 14.0]))
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border {
                color: bd,
                width: 1.0,
                radius: t_copy.radii.card.into(),
            },
            ..container::Style::default()
        })
        .into()
}

// ---------------------------------------------------------------------------
// Wave 6 (contract-v0.4.9): Admin Users & Tokens management page
// ---------------------------------------------------------------------------

pub(crate) fn admin_warning_color(t: &Skin) -> Color {
    match t.mode {
        Mode::Light => Color::from_rgb8(0x9f, 0x42, 0x17),
        Mode::Dark => Color::from_rgb8(0xf0, 0x91, 0x5f),
    }
}

pub(crate) fn admin_warning_banner_bg() -> Color {
    Color::from_rgb8(0x9f, 0x42, 0x17)
}

pub(crate) fn admin_primary_btn<'a, M: Clone + 'a>(
    t: Skin,
    label: String,
    enabled: bool,
    on_press: M,
) -> Element<'a, M> {
    let mut b = button(
        text(label)
            .size(13)
            .font(semibold())
            .color(color(if enabled {
                t.palette.on_accent
            } else {
                t.palette.text3
            }))
            .wrapping(Wrapping::None),
    )
    .padding(Padding::from([6.0, 14.0]))
    .style(move |_, status| {
        if !enabled {
            return button::Style {
                background: Some(color(t.palette.sunken).into()),
                border: Border {
                    color: color(t.palette.border),
                    width: 1.0,
                    radius: t.button_radius(8.0).into(),
                },
                text_color: color(t.palette.text3),
                ..button::Style::default()
            };
        }
        let fill = fluent_primary_fill(&t, status).unwrap_or(match status {
            button::Status::Hovered => t.palette.accent_hover,
            button::Status::Pressed => t.palette.accent_pressed,
            _ => t.palette.accent_strong,
        });
        button::Style {
            background: Some(color(fill).into()),
            border: Border {
                color: color(fill),
                width: 1.0,
                radius: t.button_radius(8.0).into(),
            },
            text_color: color(t.palette.on_accent),
            ..button::Style::default()
        }
    });
    if enabled {
        b = b.on_press(on_press);
    }
    b.into()
}

pub(crate) fn admin_outline_btn<'a, M: Clone + 'a>(
    t: Skin,
    label: String,
    text_col: Color,
    border_col: Color,
    enabled: bool,
    on_press: M,
) -> Element<'a, M> {
    let mut b = button(
        text(label)
            .size(12.5)
            .font(semibold())
            .color(if enabled {
                text_col
            } else {
                color(t.palette.text3)
            })
            .wrapping(Wrapping::None),
    )
    .padding(Padding::from([5.0, 12.0]))
    .style(move |_, status| button::Style {
        background: Some(match status {
            button::Status::Hovered if enabled => color(t.palette.control_hover).into(),
            _ => Color::TRANSPARENT.into(),
        }),
        border: Border {
            color: if enabled {
                border_col
            } else {
                color(t.palette.border)
            },
            width: 1.0,
            radius: t.button_radius(8.0).into(),
        },
        text_color: if enabled {
            text_col
        } else {
            color(t.palette.text3)
        },
        ..button::Style::default()
    });
    if enabled {
        b = b.on_press(on_press);
    }
    b.into()
}

fn admin_chip_btn<'a>(
    t: Skin,
    label: String,
    active: bool,
    on_press: Action,
) -> Element<'a, Action> {
    let text_col = if active {
        color(t.palette.on_accent)
    } else {
        color(t.palette.text2)
    };
    button(
        text(label)
            .size(12)
            .color(text_col)
            .wrapping(Wrapping::None),
    )
    .padding(Padding::from([4.0, 10.0]))
    .style(move |_, status| {
        let bg = if active {
            color(fluent_primary_fill(&t, status).unwrap_or(t.palette.accent_strong))
        } else if matches!(status, button::Status::Hovered) {
            color(t.palette.control_hover)
        } else {
            color(t.palette.surface)
        };
        let bd = if active {
            color(t.palette.accent_strong)
        } else {
            color(t.palette.border2)
        };
        button::Style {
            background: Some(bg.into()),
            border: Border {
                color: bd,
                width: 1.0,
                radius: t.button_radius(6.0).into(),
            },
            text_color: text_col,
            ..button::Style::default()
        }
    })
    .on_press(on_press)
    .into()
}

fn admin_users_panel<'a>(
    t: Skin,
    state: &'a crate::cards::v049::AdminTokensPageState,
) -> Element<'a, Action> {
    let warn = admin_warning_color(&t);
    let header = row![
        text(Key::AdminUsersSectionTitle)
            .size(14)
            .font(semibold())
            .color(color(t.palette.text)),
        Space::new().width(Fill),
        admin_outline_btn(
            t,
            crate::i18n::t(Key::AdminCreateUserBtn).to_string(),
            color(t.palette.text),
            color(t.palette.border2),
            state.create_user.can_open(),
            Action::AdminOpenCreateUser,
        ),
    ]
    .align_y(Alignment::Center)
    .width(Fill);

    let mut col = column![header].spacing(10).width(Fill);

    if state.create_user.open {
        let name_input = text_input(
            Key::AdminCreateUserNamePlaceholder.as_str(),
            &state.create_user.name,
        )
        .on_input(Action::AdminCreateUserName)
        .padding(Padding::from([6.0, 10.0]))
        .size(13)
        .style({
            let base = field_input_style(t);
            let taken = state.create_user.name_taken;
            move |theme: &IcedTheme, status| {
                let mut style = base(theme, status);
                if taken {
                    style.border.color = admin_warning_banner_bg();
                    style.border.width = style.border.width.max(1.0);
                }
                style
            }
        });
        let mut name_field = column![name_input].spacing(3).width(Fill);
        if let Some(err) = &state.create_user.error {
            name_field = name_field.push(text(err.as_str()).size(12).color(warn));
        }

        let role_row = row![
            text(Key::AdminCreateUserRoleLabel)
                .size(12)
                .color(color(t.palette.text2)),
            admin_chip_btn(
                t,
                crate::i18n::t(Key::AdminRoleMember).to_string(),
                state.create_user.role == robroz_contract::UserRole::Member,
                Action::AdminCreateUserRole(robroz_contract::UserRole::Member),
            ),
            admin_chip_btn(
                t,
                crate::i18n::t(Key::AdminRoleAdmin).to_string(),
                state.create_user.role == robroz_contract::UserRole::Admin,
                Action::AdminCreateUserRole(robroz_contract::UserRole::Admin),
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let mut form_col = column![
            text(Key::AdminCreateUserNameLabel)
                .size(12)
                .color(color(t.palette.text2)),
            name_field,
            role_row,
        ]
        .spacing(8)
        .width(Fill);

        let submit_label = if state.create_user.submitting {
            crate::i18n::t(Key::AdminCreateUserSubmitting).to_string()
        } else {
            crate::i18n::t(Key::AdminCreateUserSubmit).to_string()
        };
        form_col = form_col.push(
            row![
                Space::new().width(Fill),
                admin_outline_btn(
                    t,
                    crate::i18n::t(Key::AdminCreateUserCancel).to_string(),
                    color(t.palette.text2),
                    color(t.palette.border2),
                    !state.create_user.submitting,
                    Action::AdminCloseCreateUser,
                ),
                admin_primary_btn(
                    t,
                    submit_label,
                    state.create_user.can_submit(),
                    Action::AdminSubmitCreateUser,
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );

        col = col.push(
            container(form_col)
                .width(Fill)
                .padding(Padding::from([10.0, 12.0]))
                .style(move |_| container::Style {
                    background: Some(color(t.palette.sunken).into()),
                    border: Border {
                        color: color(t.palette.border2),
                        width: 1.0,
                        radius: t.radii.card.into(),
                    },
                    ..container::Style::default()
                }),
        );
    }

    if let Some(err) = &state.users_error {
        col = col.push(text(err.as_str()).size(12.5).color(warn));
    }

    if state.users.is_empty() && !state.users_loading {
        col = col.push(
            text(Key::AdminUsersEmpty)
                .size(13)
                .color(color(t.palette.text3)),
        );
    } else {
        let mut list = column![].spacing(4).width(Fill);
        for user in &state.users {
            let selected = state.selected_user_id.as_deref() == Some(user.id.as_str());
            let role_text = match user.role {
                robroz_contract::UserRole::Admin => crate::i18n::t(Key::AdminRoleAdmin),
                robroz_contract::UserRole::Member => crate::i18n::t(Key::AdminRoleMember),
            };
            let role_pill = container(
                text(role_text)
                    .size(11)
                    .color(color(if user.role == robroz_contract::UserRole::Admin {
                        t.palette.accent_strong
                    } else {
                        t.palette.text2
                    }))
                    .wrapping(Wrapping::None),
            )
            .padding(Padding::from([2.0, 6.0]))
            .style(move |_| container::Style {
                background: Some(color(t.palette.sunken).into()),
                border: Border {
                    color: color(t.palette.border),
                    width: 1.0,
                    radius: t.control_radius(4.0).into(),
                },
                ..container::Style::default()
            });

            let mut inner = row![].spacing(8).align_y(Alignment::Center).width(Fill);
            if selected && t.chrome.and_then(|c| c.selected_pill).is_some() {
                inner = inner.push(
                    container(
                        Space::new()
                            .width(Length::Fixed(3.0))
                            .height(Length::Fixed(16.0)),
                    )
                    .style(move |_| container::Style {
                        background: Some(color(t.palette.accent_strong).into()),
                        border: Border {
                            radius: 1.5.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }),
                );
            }
            inner = inner
                .push(
                    text(user.name.as_str())
                        .size(13.5)
                        .font(if selected { semibold() } else { regular() })
                        .color(color(t.palette.text)),
                )
                .push(Space::new().width(Fill))
                .push(role_pill);

            let row_btn = button(inner)
                .width(Fill)
                .padding(Padding::from([8.0, 10.0]))
                .style(move |_, status| {
                    let bg = if selected {
                        color(t.palette.sunken)
                    } else if matches!(status, button::Status::Hovered) {
                        color(t.palette.control_hover)
                    } else {
                        Color::TRANSPARENT
                    };
                    button::Style {
                        background: Some(bg.into()),
                        border: Border {
                            color: if selected {
                                color(t.palette.border)
                            } else {
                                Color::TRANSPARENT
                            },
                            width: if selected { 1.0 } else { 0.0 },
                            radius: t.button_radius(8.0).into(),
                        },
                        text_color: color(t.palette.text),
                        ..button::Style::default()
                    }
                })
                .on_press(Action::AdminSelectUser(user.id.clone()));
            list = list.push(row_btn);
        }
        col = col.push(list);
    }

    container(col)
        .width(Fill)
        .padding(Padding::from([12.0, 14.0]))
        .style(move |_| container::Style {
            background: Some(color(t.palette.surface).into()),
            border: Border {
                color: color(t.palette.border),
                width: 1.0,
                radius: t.radii.card.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// Reusable per-user token row widget (not tied to admin/user-id state).
/// Active rows show label, monospace `••••last4`, created/expiry times, and an
/// outline `#9f4217` revoke button; revoked rows are greyed out with 「已吊销」
/// and never render a revoke button.
pub fn token_row<'a, M: Clone + 'a>(
    t: Skin,
    tok: &'a robroz_contract::UserToken,
    narrow: bool,
    on_revoke: impl Fn(String) -> M,
) -> Element<'a, M> {
    token_row_with_current(t, tok, narrow, false, on_revoke)
}

fn token_row_with_current<'a, M: Clone + 'a>(
    t: Skin,
    tok: &'a robroz_contract::UserToken,
    narrow: bool,
    current: bool,
    on_revoke: impl Fn(String) -> M,
) -> Element<'a, M> {
    let revoked = crate::cards::v049::is_revoked(tok);
    let warn = admin_warning_color(&t);
    let label_text: String = tok
        .label
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| crate::i18n::t(Key::AdminTokenUnnamed).to_string());
    let masked = crate::cards::v049::masked_last4(&tok.last4);
    let created =
        Key::AdminTokenCreatedAt.fill(&[&crate::cards::v049::format_timestamp(&tok.created_at)]);
    let expires = match tok.expires_at.as_deref() {
        Some(exp) => Key::AdminTokenExpiresAt.fill(&[&crate::cards::v049::format_timestamp(exp)]),
        None => crate::i18n::t(Key::AdminTokenNeverExpires).to_string(),
    };

    let title_col = color(if revoked {
        t.palette.text3
    } else {
        t.palette.text
    });
    let meta_col = color(if revoked {
        t.palette.text3
    } else {
        t.palette.text2
    });
    let mono_col = color(if revoked {
        t.palette.text3
    } else {
        t.palette.text2
    });

    let masked_badge = container(
        text(masked)
            .size(12.5)
            .font(monospace_font())
            .color(mono_col)
            .wrapping(Wrapping::None),
    )
    .padding(Padding::from([2.0, 6.0]))
    .style(move |_| container::Style {
        background: Some(color(t.palette.sunken).into()),
        border: Border {
            color: color(t.palette.border),
            width: 1.0,
            radius: t.control_radius(4.0).into(),
        },
        ..container::Style::default()
    });

    let mut head_left = row![
        text(label_text).size(14).font(semibold()).color(title_col),
        masked_badge,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if current {
        let current_pill = container(
            text(Key::MyTokensCurrentDevice)
                .size(11.5)
                .color(color(t.palette.text2))
                .wrapping(Wrapping::None),
        )
        .padding(Padding::from([2.0, 7.0]))
        .style(move |_| container::Style {
            background: Some(color(t.palette.sunken).into()),
            border: Border {
                color: color(t.palette.border),
                width: 1.0,
                radius: t.control_radius(4.0).into(),
            },
            ..container::Style::default()
        });
        head_left = head_left.push(current_pill);
    }

    if revoked {
        let revoked_pill = container(
            text(Key::AdminTokenRevokedBadge)
                .size(11.5)
                .color(color(t.palette.text3))
                .wrapping(Wrapping::None),
        )
        .padding(Padding::from([2.0, 7.0]))
        .style(move |_| container::Style {
            background: Some(color(t.palette.sunken).into()),
            border: Border {
                color: color(t.palette.border),
                width: 1.0,
                radius: t.control_radius(4.0).into(),
            },
            ..container::Style::default()
        });
        head_left = head_left.push(revoked_pill);
    }

    let top_row: Element<'a, M> = if crate::cards::v049::shows_revoke_button(tok) {
        let revoke_btn = admin_outline_btn(
            t,
            crate::i18n::t(Key::AdminTokenRevokeBtn).to_string(),
            warn,
            warn,
            true,
            on_revoke(tok.id.clone()),
        );
        row![head_left, Space::new().width(Fill), revoke_btn]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Fill)
            .into()
    } else {
        head_left.width(Fill).into()
    };

    let meta_row: Element<'a, M> = if narrow {
        column![
            text(created).size(12).color(meta_col),
            text(expires).size(12).color(meta_col),
        ]
        .spacing(2)
        .into()
    } else {
        row![
            text(created).size(12).color(meta_col),
            text("·").size(12).color(color(t.palette.text3)),
            text(expires).size(12).color(meta_col),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    };

    container(column![top_row, meta_row].spacing(6).width(Fill))
        .width(Fill)
        .padding(Padding::from([10.0, 12.0]))
        .style(move |_| container::Style {
            background: Some(
                color(if revoked {
                    t.palette.sunken
                } else {
                    t.palette.surface
                })
                .into(),
            ),
            border: Border {
                color: color(t.palette.border),
                width: 1.0,
                radius: t.radii.card.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn admin_tokens_panel<'a>(
    t: Skin,
    state: &'a crate::cards::v049::AdminTokensPageState,
    narrow: bool,
) -> Element<'a, Action> {
    let warn = admin_warning_color(&t);
    let Some(user) = state.selected_user() else {
        return container(
            text(Key::AdminSelectUserHint)
                .size(13.5)
                .color(color(t.palette.text3)),
        )
        .width(Fill)
        .padding(Padding::from([24.0, 16.0]))
        .into();
    };

    let heading = format!(
        "{} · {}",
        user.name,
        crate::i18n::t(Key::AdminTokensSectionTitle)
    );
    let mut header = row![
        text(heading)
            .size(14.5)
            .font(semibold())
            .color(color(t.palette.text)),
        Space::new().width(Fill),
    ]
    .align_y(Alignment::Center)
    .width(Fill);

    if !state.tokens.is_empty() && !state.create_token.open {
        header = header.push(admin_primary_btn(
            t,
            crate::i18n::t(Key::AdminNewTokenBtn).to_string(),
            true,
            Action::AdminOpenCreateToken,
        ));
    }

    let mut col = column![header].spacing(12).width(Fill);

    if state.create_token.open {
        use crate::cards::v049::ExpiryPreset;
        let label_input = text_input(
            Key::AdminCreateTokenLabelPlaceholder.as_str(),
            &state.create_token.label,
        )
        .on_input(Action::AdminCreateTokenLabel)
        .padding(Padding::from([6.0, 10.0]))
        .size(13)
        .style(field_input_style(t));

        let expiry_chips = row![
            admin_chip_btn(
                t,
                crate::i18n::t(Key::AdminCreateTokenExpiryNever).to_string(),
                state.create_token.expiry == ExpiryPreset::Never,
                Action::AdminCreateTokenExpiry(ExpiryPreset::Never),
            ),
            admin_chip_btn(
                t,
                crate::i18n::t(Key::AdminCreateTokenExpiry30d).to_string(),
                state.create_token.expiry == ExpiryPreset::Days30,
                Action::AdminCreateTokenExpiry(ExpiryPreset::Days30),
            ),
            admin_chip_btn(
                t,
                crate::i18n::t(Key::AdminCreateTokenExpiry90d).to_string(),
                state.create_token.expiry == ExpiryPreset::Days90,
                Action::AdminCreateTokenExpiry(ExpiryPreset::Days90),
            ),
            admin_chip_btn(
                t,
                crate::i18n::t(Key::AdminCreateTokenExpiryCustom).to_string(),
                state.create_token.expiry == ExpiryPreset::Custom,
                Action::AdminCreateTokenExpiry(ExpiryPreset::Custom),
            ),
        ]
        .spacing(6)
        .wrap();

        let mut form_col = column![
            text(Key::AdminCreateTokenLabel)
                .size(12)
                .color(color(t.palette.text2)),
            label_input,
            text(Key::AdminCreateTokenExpiry)
                .size(12)
                .color(color(t.palette.text2)),
            expiry_chips,
        ]
        .spacing(8)
        .width(Fill);

        if state.create_token.expiry == ExpiryPreset::Custom {
            let custom_input = text_input(
                Key::AdminCreateTokenExpiryPlaceholder.as_str(),
                &state.create_token.custom_expires_at,
            )
            .on_input(Action::AdminCreateTokenCustomExpiry)
            .padding(Padding::from([6.0, 10.0]))
            .size(13)
            .style(field_input_style(t));
            form_col = form_col.push(custom_input);
        }

        if let Some(err) = &state.create_token.error {
            form_col = form_col.push(text(err.as_str()).size(12).color(warn));
        }

        let submit_label = if state.create_token.submitting {
            crate::i18n::t(Key::AdminCreateTokenSubmitting).to_string()
        } else {
            crate::i18n::t(Key::AdminCreateTokenSubmit).to_string()
        };
        form_col = form_col.push(
            row![
                Space::new().width(Fill),
                admin_outline_btn(
                    t,
                    crate::i18n::t(Key::AdminCreateUserCancel).to_string(),
                    color(t.palette.text2),
                    color(t.palette.border2),
                    !state.create_token.submitting,
                    Action::AdminCloseCreateToken,
                ),
                admin_primary_btn(
                    t,
                    submit_label,
                    !state.create_token.submitting,
                    Action::AdminSubmitCreateToken,
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );

        col = col.push(
            container(form_col)
                .width(Fill)
                .padding(Padding::from([12.0, 14.0]))
                .style(move |_| container::Style {
                    background: Some(color(t.palette.surface).into()),
                    border: Border {
                        color: color(t.palette.border2),
                        width: 1.0,
                        radius: t.radii.card.into(),
                    },
                    ..container::Style::default()
                }),
        );
    }

    if let Some(err) = &state.tokens_error {
        col = col.push(text(err.as_str()).size(12.5).color(warn));
    }

    if state.tokens.is_empty() && !state.tokens_loading {
        // Rule #4: empty state = one sentence + 「新建令牌」 primary button, no illustration.
        let empty = container(
            column![
                text(Key::AdminTokenEmptyHint)
                    .size(13.5)
                    .color(color(t.palette.text2)),
                admin_primary_btn(
                    t,
                    crate::i18n::t(Key::AdminNewTokenBtn).to_string(),
                    !state.create_token.open,
                    Action::AdminOpenCreateToken,
                ),
            ]
            .spacing(12)
            .align_x(Alignment::Center)
            .width(Fill),
        )
        .width(Fill)
        .padding(Padding::from([28.0, 16.0]))
        .style(move |_| container::Style {
            background: Some(color(t.palette.surface).into()),
            border: Border {
                color: color(t.palette.border),
                width: 1.0,
                radius: t.radii.card.into(),
            },
            ..container::Style::default()
        });
        col = col.push(empty);
    } else {
        let mut list = column![].spacing(8).width(Fill);
        for tok in &state.tokens {
            list = list.push(token_row(t, tok, narrow, Action::AdminAskRevokeToken));
        }
        col = col.push(list);
    }

    col.into()
}

/// Rule #2: Reusable secondary confirmation modal before revoking a token
/// (not tied to admin/user-id state).
pub fn revoke_confirm_modal<'a, M: Clone + 'a>(
    t: Skin,
    dlg: &'a crate::cards::v049::RevokeConfirmDialog,
    on_cancel: M,
    on_confirm: M,
) -> Element<'a, M> {
    let warn = admin_warning_color(&t);
    let label_text: String = dlg
        .label
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| crate::i18n::t(Key::AdminTokenUnnamed).to_string());
    let masked = crate::cards::v049::masked_last4(&dlg.last4);

    let mut body = column![
        text(Key::AdminTokenRevokeConfirmTitle)
            .size(16)
            .font(semibold())
            .color(color(t.palette.text)),
        row![
            text(label_text)
                .size(13.5)
                .font(semibold())
                .color(color(t.palette.text)),
            text(masked)
                .size(13)
                .font(monospace_font())
                .color(color(t.palette.text2)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text(dlg.body_key()).size(13).color(if dlg.warn_current {
            admin_warning_banner_bg()
        } else {
            color(t.palette.text2)
        }),
    ]
    .spacing(10)
    .width(Fill);

    if let Some(err) = &dlg.error {
        body = body.push(text(err.as_str()).size(12.5).color(warn));
    }

    let confirm_label = crate::i18n::t(dlg.confirm_key()).to_string();
    let mut confirm_btn = button(
        text(confirm_label)
            .size(13)
            .font(semibold())
            .color(Color::WHITE)
            .wrapping(Wrapping::None),
    )
    .padding(Padding::from([6.0, 14.0]))
    .style(move |_, _| button::Style {
        background: Some(admin_warning_banner_bg().into()),
        border: Border {
            color: admin_warning_banner_bg(),
            width: 1.0,
            radius: t.button_radius(8.0).into(),
        },
        text_color: Color::WHITE,
        ..button::Style::default()
    });
    if !dlg.revoking {
        confirm_btn = confirm_btn.on_press(on_confirm);
    }

    body = body.push(
        row![
            Space::new().width(Fill),
            admin_outline_btn(
                t,
                crate::i18n::t(Key::AdminCreateUserCancel).to_string(),
                color(t.palette.text2),
                color(t.palette.border2),
                !dlg.revoking,
                on_cancel,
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
            background: Some(color(t.palette.surface).into()),
            border: Border {
                color: color(t.palette.border2),
                width: 1.0,
                radius: t.radii.card.into(),
            },
            ..container::Style::default()
        });

    iced::widget::opaque(
        container(card)
            .width(Fill)
            .height(Fill)
            .padding(16)
            .center_x(Fill)
            .center_y(Fill)
            .style(|_| container::Style {
                background: Some(Color::from_rgba8(0, 0, 0, 0.45).into()),
                ..container::Style::default()
            }),
    )
}

/// Rule #3: Reusable one-time plaintext token modal dialog
/// (not tied to admin/user-id state; reusable by future self-service token views).
/// - Top banner in #9f4217: 「关掉后再也看不到」.
/// - Plaintext token in monospace read-only field + primary 「复制」 button (2s 「已复制」).
/// - Close button 「我已保存」 only; NO ×; clicking backdrop does NOT close.
pub fn plaintext_token_modal<'a, M: Clone + 'a>(
    t: Skin,
    dlg: &'a crate::cards::v049::PlaintextTokenDialog,
    on_copy: M,
    on_dismiss: M,
) -> Element<'a, M> {
    let banner = container(
        text(Key::AdminTokenDialogBanner)
            .size(13)
            .font(semibold())
            .color(Color::WHITE),
    )
    .width(Fill)
    .padding(Padding::from([8.0, 14.0]))
    .style(move |_| container::Style {
        background: Some(admin_warning_banner_bg().into()),
        border: Border {
            radius: iced::border::Radius {
                top_left: t.radii.card,
                top_right: t.radii.card,
                bottom_left: 0.0,
                bottom_right: 0.0,
            },
            ..Border::default()
        },
        ..container::Style::default()
    });

    let token_field = container(
        text(dlg.plaintext())
            .size(12.5)
            .font(monospace_font())
            .color(color(t.palette.text))
            .wrapping(Wrapping::WordOrGlyph),
    )
    .width(Fill)
    .padding(Padding::from([8.0, 10.0]))
    .style(move |_| container::Style {
        background: Some(color(t.palette.sunken).into()),
        border: Border {
            color: color(t.palette.border2),
            width: 1.0,
            radius: t.control_radius(6.0).into(),
        },
        ..container::Style::default()
    });

    let copy_label = if dlg.copied {
        crate::i18n::t(Key::AdminTokenDialogCopied).to_string()
    } else {
        crate::i18n::t(Key::AdminTokenDialogCopy).to_string()
    };
    let copy_btn = admin_primary_btn(t, copy_label, true, on_copy);

    let token_row = row![token_field, copy_btn]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Fill);

    let mut inner = column![text(Key::AdminTokenDialogTitle)
        .size(16)
        .font(semibold())
        .color(color(t.palette.text)),]
    .spacing(12)
    .width(Fill);

    if let Some(lbl) = dlg.label.as_deref().filter(|s| !s.trim().is_empty()) {
        inner = inner.push(text(lbl).size(13).color(color(t.palette.text2)));
    }

    inner = inner.push(token_row);

    let saved_btn = admin_outline_btn(
        t,
        crate::i18n::t(Key::AdminTokenDialogSaved).to_string(),
        color(t.palette.text),
        color(t.palette.border2),
        true,
        on_dismiss,
    );
    inner = inner.push(row![Space::new().width(Fill), saved_btn].align_y(Alignment::Center));

    let card = container(
        column![
            banner,
            container(inner)
                .width(Fill)
                .padding(Padding::from([16.0, 18.0])),
        ]
        .width(Fill),
    )
    .max_width(480.0)
    .width(Fill)
    .style(move |_| container::Style {
        background: Some(color(t.palette.surface).into()),
        border: Border {
            color: color(t.palette.border2),
            width: 1.0,
            radius: t.radii.card.into(),
        },
        ..container::Style::default()
    });

    // Opaque full-window backdrop: clicking outside does NOT close the dialog.
    iced::widget::opaque(
        container(card)
            .width(Fill)
            .height(Fill)
            .padding(16)
            .center_x(Fill)
            .center_y(Fill)
            .style(|_| container::Style {
                background: Some(Color::from_rgba8(0, 0, 0, 0.55).into()),
                ..container::Style::default()
            }),
    )
}

/// Wave 6 (`contract-v0.4.9`): Admin Users & Tokens management page.
/// Inline banner shown above the composer when an action hits 409 `bro_paused`.
pub fn paused_prompt_banner<'a>(
    t: &Skin,
    group_id: String,
    prompt: &'a crate::cards::v0411::PausedPrompt,
) -> Element<'a, Action> {
    let t_copy = *t;
    let warn = admin_warning_color(&t_copy);
    let mut line = row![
        text(Key::HostBroPaused)
            .size(13.0)
            .font(semibold())
            .color(warn),
        Space::new().width(Fill),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .width(Fill);
    if prompt.can_resume {
        if let Some(bot_id) = prompt.bot_id.clone() {
            line = line.push(admin_primary_btn(
                t_copy,
                crate::i18n::t(Key::BroResumeBtn).to_string(),
                !prompt.resuming,
                Action::PausedPromptResume {
                    group_id: group_id.clone(),
                    bot_id,
                },
            ));
        }
    }
    line = line.push(admin_outline_btn(
        t_copy,
        crate::i18n::t(Key::AdminCreateUserCancel).to_string(),
        color(t_copy.palette.text2),
        color(t_copy.palette.border2),
        true,
        Action::PausedPromptDismiss(group_id),
    ));
    let mut body = column![line].spacing(4).width(Fill);
    if let Some(err) = prompt.error.as_deref() {
        body = body.push(text(err.to_string()).size(12.0).color(warn));
    }
    container(body)
        .width(Fill)
        .padding(Padding::from([8.0, 12.0]))
        .style(move |_| container::Style {
            background: Some(color(t_copy.palette.surface).into()),
            border: Border {
                color: warn,
                width: 1.0,
                radius: t_copy.radii.card.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// 「我的令牌」 self-service page (`contract-v0.4.10`). Reuses the admin
/// page's token row, create form layout, revoke confirmation and one-time
/// plaintext dialog.
pub fn my_tokens_page<'a>(
    t: &Skin,
    state: &'a crate::cards::v0410::MyTokensPageState,
    narrow: bool,
) -> Element<'a, Action> {
    let t_copy = *t;
    let warn = admin_warning_color(&t_copy);
    let mut col = column![].spacing(12).width(Fill);

    if state.unavailable {
        col = col.push(
            container(
                text(Key::MyTokensUnavailable)
                    .size(13.5)
                    .color(color(t_copy.palette.text2)),
            )
            .width(Fill)
            .padding(Padding::from([24.0, 16.0]))
            .style(move |_| container::Style {
                background: Some(color(t_copy.palette.surface).into()),
                border: Border {
                    color: color(t_copy.palette.border),
                    width: 1.0,
                    radius: t_copy.radii.card.into(),
                },
                ..container::Style::default()
            }),
        );
    } else {
        let now = chrono::Utc::now();
        let mut header = row![Space::new().width(Fill)]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Fill);
        if !state.tokens.is_empty() {
            header = header.push(text(state.active_count_label(now)).size(12.5).color(
                if state.at_limit(now) {
                    admin_warning_banner_bg()
                } else {
                    color(t_copy.palette.text2)
                },
            ));
        }
        if !state.tokens.is_empty() && !state.create.open {
            header = header.push(admin_primary_btn(
                t_copy,
                crate::i18n::t(Key::AdminNewTokenBtn).to_string(),
                state.can_open_create(now),
                Action::MyOpenCreateToken,
            ));
        }
        if !state.tokens.is_empty() || state.create.open {
            col = col.push(header);
        }

        if state.create.open {
            use crate::cards::v049::ExpiryPreset;
            let label_input = text_input(
                Key::AdminCreateTokenLabelPlaceholder.as_str(),
                &state.create.label,
            )
            .on_input(Action::MyCreateTokenLabel)
            .padding(Padding::from([6.0, 10.0]))
            .size(13)
            .style(field_input_style(t_copy));

            let expiry_chips = row![
                admin_chip_btn(
                    t_copy,
                    crate::i18n::t(Key::AdminCreateTokenExpiryNever).to_string(),
                    state.create.expiry == ExpiryPreset::Never,
                    Action::MyCreateTokenExpiry(ExpiryPreset::Never),
                ),
                admin_chip_btn(
                    t_copy,
                    crate::i18n::t(Key::AdminCreateTokenExpiry30d).to_string(),
                    state.create.expiry == ExpiryPreset::Days30,
                    Action::MyCreateTokenExpiry(ExpiryPreset::Days30),
                ),
                admin_chip_btn(
                    t_copy,
                    crate::i18n::t(Key::AdminCreateTokenExpiry90d).to_string(),
                    state.create.expiry == ExpiryPreset::Days90,
                    Action::MyCreateTokenExpiry(ExpiryPreset::Days90),
                ),
                admin_chip_btn(
                    t_copy,
                    crate::i18n::t(Key::AdminCreateTokenExpiryCustom).to_string(),
                    state.create.expiry == ExpiryPreset::Custom,
                    Action::MyCreateTokenExpiry(ExpiryPreset::Custom),
                ),
            ]
            .spacing(6)
            .wrap();

            let mut form_col = column![
                text(Key::AdminCreateTokenLabel)
                    .size(12)
                    .color(color(t_copy.palette.text2)),
                label_input,
                text(Key::AdminCreateTokenExpiry)
                    .size(12)
                    .color(color(t_copy.palette.text2)),
                expiry_chips,
            ]
            .spacing(8)
            .width(Fill);

            if state.create.expiry == ExpiryPreset::Custom {
                let custom_input = text_input(
                    Key::AdminCreateTokenExpiryPlaceholder.as_str(),
                    &state.create.custom_expires_at,
                )
                .on_input(Action::MyCreateTokenCustomExpiry)
                .padding(Padding::from([6.0, 10.0]))
                .size(13)
                .style(field_input_style(t_copy));
                form_col = form_col.push(custom_input);
            }

            if let Some(err) = &state.create.error {
                form_col = form_col.push(text(err.as_str()).size(12).color(warn));
            }

            let submit_label = if state.create.submitting {
                crate::i18n::t(Key::AdminCreateTokenSubmitting).to_string()
            } else {
                crate::i18n::t(Key::AdminCreateTokenSubmit).to_string()
            };
            form_col = form_col.push(
                row![
                    Space::new().width(Fill),
                    admin_outline_btn(
                        t_copy,
                        crate::i18n::t(Key::AdminCreateUserCancel).to_string(),
                        color(t_copy.palette.text2),
                        color(t_copy.palette.border2),
                        !state.create.submitting,
                        Action::MyCloseCreateToken,
                    ),
                    admin_primary_btn(
                        t_copy,
                        submit_label,
                        state.can_submit_create(now),
                        Action::MySubmitCreateToken,
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );

            col = col.push(
                container(form_col)
                    .width(Fill)
                    .padding(Padding::from([12.0, 14.0]))
                    .style(move |_| container::Style {
                        background: Some(color(t_copy.palette.surface).into()),
                        border: Border {
                            color: color(t_copy.palette.border2),
                            width: 1.0,
                            radius: t_copy.radii.card.into(),
                        },
                        ..container::Style::default()
                    }),
            );
        }

        if let Some(err) = &state.error {
            col = col.push(text(err.as_str()).size(12.5).color(warn));
        }

        if state.tokens.is_empty() && !state.loading && state.loaded {
            if !state.create.open {
                let empty = container(
                    column![
                        text(Key::MyTokensEmptyHint)
                            .size(13.5)
                            .color(color(t_copy.palette.text2)),
                        admin_primary_btn(
                            t_copy,
                            crate::i18n::t(Key::AdminNewTokenBtn).to_string(),
                            true,
                            Action::MyOpenCreateToken,
                        ),
                    ]
                    .spacing(12)
                    .align_x(Alignment::Center)
                    .width(Fill),
                )
                .width(Fill)
                .padding(Padding::from([28.0, 16.0]))
                .style(move |_| container::Style {
                    background: Some(color(t_copy.palette.surface).into()),
                    border: Border {
                        color: color(t_copy.palette.border),
                        width: 1.0,
                        radius: t_copy.radii.card.into(),
                    },
                    ..container::Style::default()
                });
                col = col.push(empty);
            }
        } else {
            let mut list = column![].spacing(8).width(Fill);
            for tok in &state.tokens {
                list = list.push(token_row_with_current(
                    t_copy,
                    tok,
                    narrow,
                    state.shows_current_tag(tok, now),
                    Action::MyAskRevokeToken,
                ));
            }
            col = col.push(list);
        }
    }

    let base = settings_sub_page(
        t,
        crate::i18n::t(Key::MyTokensTitle).to_string(),
        Action::SettingsBack,
        col.into(),
        |a| a,
    );

    if let Some(dlg) = &state.plaintext_dialog {
        return iced::widget::stack![
            base,
            plaintext_token_modal(
                t_copy,
                dlg,
                Action::MyCopyPlaintextToken,
                Action::MyDismissPlaintextToken,
            )
        ]
        .into();
    }
    if let Some(confirm) = &state.revoke_confirm {
        return iced::widget::stack![
            base,
            revoke_confirm_modal(
                t_copy,
                confirm,
                Action::MyCancelRevokeToken,
                Action::MyConfirmRevokeToken,
            )
        ]
        .into();
    }
    base
}

pub fn admin_tokens_page<'a>(
    t: &Skin,
    state: &'a crate::cards::v049::AdminTokensPageState,
    narrow: bool,
) -> Element<'a, Action> {
    let t_copy = *t;
    let body: Element<'a, Action> = if narrow {
        column![
            admin_users_panel(t_copy, state),
            admin_tokens_panel(t_copy, state, true),
        ]
        .spacing(16)
        .width(Fill)
        .into()
    } else {
        row![
            container(admin_users_panel(t_copy, state)).width(Length::Fixed(270.0)),
            container(admin_tokens_panel(t_copy, state, false)).width(Fill),
        ]
        .spacing(16)
        .align_y(Alignment::Start)
        .width(Fill)
        .into()
    };

    let base = settings_sub_page(
        t,
        crate::i18n::t(Key::AdminUsersTokensTitle).to_string(),
        Action::SettingsBack,
        body,
        |a| a,
    );

    if let Some(dlg) = &state.plaintext_dialog {
        return iced::widget::stack![
            base,
            plaintext_token_modal(
                t_copy,
                dlg,
                Action::AdminCopyPlaintextToken,
                Action::AdminDismissPlaintextToken,
            )
        ]
        .into();
    }
    if let Some(confirm) = &state.revoke_confirm {
        return iced::widget::stack![
            base,
            revoke_confirm_modal(
                t_copy,
                confirm,
                Action::AdminCancelRevokeToken,
                Action::AdminConfirmRevokeToken,
            )
        ]
        .into();
    }
    base
}

#[cfg(test)]
mod boxed_routine_layout_tests {
    use super::*;
    use iced::advanced::layout::{self, Layout};
    use iced::advanced::widget::{Id, Operation, Tree};
    use iced::{Rectangle, Size};

    #[derive(Default)]
    struct Collected {
        rows: Vec<Rectangle>,
        texts: Vec<(String, Rectangle)>,
    }

    impl Operation for Collected {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &str) {
            self.texts.push((text.to_string(), bounds));
        }
        fn custom(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn std::any::Any) {
            if state.is::<crate::content_height::ContentHeightMarker>() {
                self.rows.push(bounds);
            }
        }
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        let waker = std::task::Waker::noop();
        let mut cx = std::task::Context::from_waker(waker);
        let mut future = std::pin::pin!(future);
        loop {
            match future.as_mut().poll(&mut cx) {
                std::task::Poll::Ready(v) => return v,
                std::task::Poll::Pending => std::thread::yield_now(),
            }
        }
    }

    fn contains(outer: Rectangle, inner: Rectangle) -> bool {
        inner.width > 0.0
            && inner.height > 0.0
            && inner.y >= outer.y - 0.01
            && inner.y + inner.height <= outer.y + outer.height + 0.01
    }

    #[test]
    fn boxed_routine_rows_fit_title_subtitle_and_actions() {
        use iced::advanced::renderer::Headless;
        let chrome = crate::theme::Chrome {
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
            dismiss_fill: None,
            selected_pill: None,
            content_card: None,
            control_radius: Some(6.0),
            primary_colors: Some(crate::theme::PrimaryColors {
                fill: [0xb8, 0x4d, 0x1b],
                hover: [0x9f, 0x42, 0x17],
                pressed: [0x8f, 0x3c, 0x17],
            }),
            pending_tag: None,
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
        };

        let mut t = Skin::light();
        t.chrome = Some(chrome);
        t.controls.switch_w = 46.0;
        t.controls.switch_h = 24.0;

        let routines = Routines {
            rows: (0..3)
                .map(|i| routines::RoutineRow {
                    id: i.to_string(),
                    name: format!("Routine {i}"),
                    cron: format!("0 {} * * *", i + 8),
                    next_run_at: None,
                    paused: false,
                    group_id: String::new(),
                    assignee_bot_id: "bot-dee".into(),
                })
                .collect(),
            loaded: true,
            ..Default::default()
        };
        let mut state = crate::cards::v047::RoutinesWave4State::default();
        state.run_now.insert(
            "0".into(),
            crate::cards::v047::RunNowState {
                conflict_inline: true,
                ..Default::default()
            },
        );
        let triggers = crate::cards::v047::TriggersState::default();

        let renderer = block_on(<iced::Renderer as Headless>::new(
            Font::DEFAULT,
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless renderer");

        for width in [760.0, 390.0] {
            // A short viewport must not compress rows or hide their subtitles.
            for available_height in [1200.0, 180.0] {
                let mut panel = routines_wave4_panel(
                    &t,
                    &routines,
                    &state,
                    &triggers,
                    Vec::new(),
                    None,
                    0,
                    width < 480.0,
                );
                let mut tree = Tree::new(&panel);
                let limits = layout::Limits::new(Size::ZERO, Size::new(width, available_height));
                let node = panel.as_widget_mut().layout(&mut tree, &renderer, &limits);
                let mut out = Collected::default();
                panel
                    .as_widget_mut()
                    .operate(&mut tree, Layout::new(&node), &renderer, &mut out);
                assert_eq!(out.rows.len(), 3);
                let find = |label: &str| {
                    out.texts
                        .iter()
                        .find(|(s, _)| s == label)
                        .unwrap_or_else(|| panic!("missing text {label}"))
                        .1
                };
                for (i, row) in out.rows.iter().enumerate() {
                    let title = find(&format!("Routine {i}"));
                    let subtitle = find(&format!("0 {} * * *", i + 8));
                    assert!(
                        contains(*row, title),
                        "title outside row {i}: {row:?} {title:?}"
                    );
                    assert!(
                        contains(*row, subtitle),
                        "subtitle outside row {i}: {row:?} {subtitle:?}"
                    );
                    assert!(subtitle.y >= title.y + title.height - 0.01);
                    let actions: Vec<_> = out
                        .texts
                        .iter()
                        .filter(|(s, b)| s == crate::i18n::t(Key::RoutineRunNow) && b.y >= title.y)
                        .map(|(_, b)| *b)
                        .collect();
                    let action = *actions.first().expect("run-now action");
                    assert!(contains(*row, action), "action outside row {i}");
                    assert!(action.y >= subtitle.y + subtitle.height - 0.01);
                    assert!(row.y + row.height >= action.y + action.height + 11.0);
                    if i > 0 {
                        let prev = out.rows[i - 1];
                        assert!(row.y >= prev.y + prev.height);
                    }
                }
            }
        }
    }
}

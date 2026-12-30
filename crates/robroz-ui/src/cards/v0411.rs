//! Wave 6 (`contract-v0.4.11` & `contract-v0.4.12`): manage bros as contacts.
//!
//! Pure UI state and helpers for:
//! - Bot detail page (`GET /api/bros/{id}`, `PATCH /api/bros/{id}`)
//! - Per-user pin/hide preferences (`GET /api/bros/prefs`, `PATCH /api/bros/{id}/prefs`)
//! - Pause / resume / pause-all / resume-all and 409 `bro_paused` resume prompt
//! - Copy and soft-delete confirmation modals (409 `bro_has_active_tasks`)
//! - `canceledReason == "bro_deleted"` task label and `bot_paused` routine skip label

use std::collections::{HashMap, HashSet};

use robroz_contract::{
    BroDetail, BroPrefs, BroPrefsList, BRO_DESCRIPTION_MAX, SCHEDULE_RUN_SKIP_BOT_PAUSED,
    TASK_CANCELED_BRO_DELETED,
};

use crate::conversations::Conversation;
use crate::i18n::{self, Key};

/// Which mutating action is currently in flight on the bot detail page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BroActionBusy {
    Pause,
    Resume,
    PauseAll,
    ResumeAll,
    Copy,
    Delete,
    Prefs,
}

/// State of the bot detail page for one bro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BroDetailState {
    pub bot_id: String,
    pub detail: Option<BroDetail>,
    pub loading: bool,
    pub error: Option<String>,
    pub desc_editing: bool,
    pub desc_draft: String,
    pub desc_saving: bool,
    pub desc_error: Option<String>,
    pub busy: Option<BroActionBusy>,
    pub action_error: Option<String>,
    pub copy_confirm: bool,
    pub delete_confirm: bool,
    pub delete_error: Option<String>,
    /// Fake screenshot knob: start this page scrolled to the bottom.
    pub screenshot_bottom: bool,
}

impl BroDetailState {
    pub fn loading(bot_id: String) -> Self {
        Self {
            bot_id,
            detail: None,
            loading: true,
            error: None,
            desc_editing: false,
            desc_draft: String::new(),
            desc_saving: false,
            desc_error: None,
            busy: None,
            action_error: None,
            copy_confirm: false,
            delete_confirm: false,
            delete_error: None,
            screenshot_bottom: false,
        }
    }

    pub fn on_loaded(&mut self, detail: BroDetail) {
        self.bot_id = detail.bro.id.clone();
        if !self.desc_editing {
            self.desc_draft = detail.description.clone().unwrap_or_default();
        }
        self.detail = Some(detail);
        self.loading = false;
        self.error = None;
    }

    pub fn start_edit_description(&mut self, is_owner: bool) {
        if !is_owner {
            return;
        }
        self.desc_editing = true;
        self.desc_draft = self
            .detail
            .as_ref()
            .and_then(|d| d.description.clone())
            .unwrap_or_default();
        self.desc_saving = false;
        self.desc_error = None;
    }

    pub fn edit_description(&mut self, text: String) {
        self.desc_draft = text;
        if self.desc_draft.chars().count() > BRO_DESCRIPTION_MAX {
            self.desc_error = Some(i18n::t(Key::HostBroDescriptionTooLong).to_string());
        } else {
            self.desc_error = None;
        }
    }

    pub fn cancel_edit_description(&mut self) {
        self.desc_editing = false;
        self.desc_saving = false;
        self.desc_error = None;
        self.desc_draft = self
            .detail
            .as_ref()
            .and_then(|d| d.description.clone())
            .unwrap_or_default();
    }

    /// Validate `desc_draft` before `PATCH /api/bros/{id}`.
    /// Empty/whitespace clears the description (`Ok(None)`).
    pub fn validate_description(&self) -> Result<Option<String>, Key> {
        validate_bro_description(&self.desc_draft)
    }

    pub fn on_description_saved(&mut self, detail: BroDetail) {
        self.desc_editing = false;
        self.desc_saving = false;
        self.desc_error = None;
        self.desc_draft = detail.description.clone().unwrap_or_default();
        self.detail = Some(detail);
    }

    pub fn on_description_too_long(&mut self) {
        self.desc_saving = false;
        self.desc_error = Some(i18n::t(Key::HostBroDescriptionTooLong).to_string());
    }

    pub fn open_copy_confirm(&mut self, is_owner: bool) {
        if !is_owner {
            return;
        }
        self.copy_confirm = true;
        self.action_error = None;
    }

    pub fn open_delete_confirm(&mut self, is_owner: bool) {
        if !is_owner {
            return;
        }
        self.delete_confirm = true;
        self.delete_error = None;
    }

    pub fn on_delete_active_tasks(&mut self) {
        self.busy = None;
        self.delete_confirm = true;
        self.delete_error = Some(i18n::t(Key::HostBroHasActiveTasks).to_string());
    }
}

/// Inline banner shown in a chat when an action returns 409 `bro_paused`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PausedPrompt {
    pub bot_id: Option<String>,
    pub can_resume: bool,
    pub resuming: bool,
    pub error: Option<String>,
}

/// Workspace-wide bro contact state (sidebar prefs, paused flags, detail page,
/// and per-group 409 `bro_paused` prompts).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BroContactsState {
    /// Per-user pin/hide preferences keyed by `bot_id`.
    pub prefs: HashMap<String, BroPrefs>,
    /// Whether hidden DM rows are temporarily revealed in the sidebar.
    pub show_hidden: bool,
    /// Known paused `bot_id`s (updated from detail / pause / resume / 409).
    pub paused_bots: HashSet<String>,
    /// Currently open bot detail page, if any.
    pub detail: Option<BroDetailState>,
    /// Per-group 409 `bro_paused` prompt shown above the composer.
    pub paused_prompts: HashMap<String, PausedPrompt>,
}

impl BroContactsState {
    pub fn reset_for_session(&mut self) {
        *self = Self::default();
    }

    pub fn apply_prefs_list(&mut self, list: BroPrefsList) {
        self.prefs.clear();
        for entry in list.prefs {
            self.prefs.insert(
                entry.bro_id.clone(),
                BroPrefs {
                    bot_id: entry.bro_id,
                    pinned: entry.pinned,
                    hidden: entry.hidden,
                },
            );
        }
    }

    pub fn apply_prefs(&mut self, p: BroPrefs) {
        if let Some(d) = self.detail.as_mut() {
            if let Some(det) = d.detail.as_mut() {
                if det.bro.id == p.bot_id {
                    det.pinned = p.pinned;
                    det.hidden = p.hidden;
                }
            }
            if d.bot_id == p.bot_id && d.busy == Some(BroActionBusy::Prefs) {
                d.busy = None;
            }
        }
        self.prefs.insert(p.bot_id.clone(), p);
    }

    pub fn is_pinned(&self, bot_id: &str) -> bool {
        self.prefs.get(bot_id).is_some_and(|p| p.pinned)
    }

    pub fn is_hidden(&self, bot_id: &str) -> bool {
        self.prefs.get(bot_id).is_some_and(|p| p.hidden)
    }

    pub fn is_paused(&self, bot_id: &str) -> bool {
        self.paused_bots.contains(bot_id)
    }

    pub fn set_paused(&mut self, bot_id: &str, paused: bool) {
        if paused {
            self.paused_bots.insert(bot_id.to_string());
        } else {
            self.paused_bots.remove(bot_id);
            self.paused_prompts
                .retain(|_, p| p.bot_id.as_deref() != Some(bot_id));
        }
        if let Some(d) = self.detail.as_mut() {
            if let Some(det) = d.detail.as_mut() {
                if det.bro.id == bot_id {
                    det.paused = paused;
                    if !paused {
                        det.paused_at = None;
                    }
                }
            }
        }
    }

    pub fn on_bro_paused_409(&mut self, group_id: String, bot_id: Option<String>, is_owner: bool) {
        if let Some(ref bid) = bot_id {
            self.set_paused(bid, true);
        }
        self.paused_prompts.insert(
            group_id,
            PausedPrompt {
                bot_id,
                can_resume: is_owner,
                resuming: false,
                error: None,
            },
        );
    }

    pub fn remove_bro(&mut self, bot_id: &str) {
        self.prefs.remove(bot_id);
        self.paused_bots.remove(bot_id);
        self.paused_prompts
            .retain(|_, p| p.bot_id.as_deref() != Some(bot_id));
        if self.detail.as_ref().is_some_and(|d| d.bot_id == bot_id) {
            self.detail = None;
        }
    }
}

pub const DELETE_RED: [u8; 3] = [0xb3, 0x26, 0x1e];
pub const DELETE_RED_HOVER: [u8; 3] = [0x9a, 0x1f, 0x18];

pub fn pin_button_label(pinned: bool) -> Key {
    if pinned {
        Key::BroUnpinBtn
    } else {
        Key::BroPinBtn
    }
}

pub fn hide_button_label(hidden: bool) -> Key {
    if hidden {
        Key::BroUnhideBtn
    } else {
        Key::BroHideBtn
    }
}

/// Validate a bro description: at most `BRO_DESCRIPTION_MAX` (500) chars.
pub fn validate_bro_description(draft: &str) -> Result<Option<String>, Key> {
    if draft.chars().count() > BRO_DESCRIPTION_MAX {
        return Err(Key::HostBroDescriptionTooLong);
    }
    if draft.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(draft.to_string()))
    }
}

/// Whether owner-only bro controls (edit description, pause/resume, copy,
/// delete, resume button on 409) should be visible.
pub fn shows_owner_controls(is_owner: bool) -> bool {
    is_owner
}

/// Whether a task's `canceledReason` indicates it was cancelled because its
/// bro was soft-deleted (`contract-v0.4.12`).
pub fn is_bro_deleted_canceled(reason: Option<&str>) -> bool {
    reason == Some(TASK_CANCELED_BRO_DELETED)
}

/// Readable label for a cancelled task, if `canceled_reason` is recognized.
pub fn canceled_task_label(reason: Option<&str>) -> Option<&'static str> {
    if is_bro_deleted_canceled(reason) {
        Some(i18n::t(Key::TaskCanceledBroDeleted))
    } else {
        None
    }
}

/// Readable label for a skipped routine run's `skip_reason`.
pub fn routine_skip_reason_label(reason: Option<&str>) -> Option<&'static str> {
    match reason {
        Some(SCHEDULE_RUN_SKIP_BOT_PAUSED) => Some(i18n::t(Key::RoutineRunSkipBotPaused)),
        _ => None,
    }
}

/// Filter hidden bros (unless `show_hidden` is true) and sort pinned bros to
/// the top while preserving relative activity order within each bucket.
///
/// Returns `(visible_rows, hidden_count)`.
pub fn filter_and_sort_sidebar<'a, 'b, F>(
    rows: Vec<&'a Conversation>,
    dm_bot_id: F,
    prefs: &HashMap<String, BroPrefs>,
    show_hidden: bool,
) -> (Vec<&'a Conversation>, usize)
where
    F: Fn(&str) -> Option<&'b str>,
{
    let mut hidden_count = 0usize;
    let mut pinned = Vec::new();
    let mut normal = Vec::new();

    for c in rows {
        let pref = if c.dm {
            dm_bot_id(&c.group_id).and_then(|bid| prefs.get(bid))
        } else {
            None
        };
        if pref.is_some_and(|p| p.hidden) {
            hidden_count += 1;
            if !show_hidden {
                continue;
            }
        }
        if pref.is_some_and(|p| p.pinned) {
            pinned.push(c);
        } else {
            normal.push(c);
        }
    }
    pinned.extend(normal);
    (pinned, hidden_count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(id: &str, name: &str, dm: bool) -> Conversation {
        Conversation {
            group_id: id.into(),
            name: name.into(),
            dm,
            ..Default::default()
        }
    }

    #[test]
    fn bro_paused_409_creates_prompt_with_owner_only_resume() {
        let _zh = i18n::scoped(i18n::Locale::Zh);
        let mut s = BroContactsState::default();
        s.on_bro_paused_409("g-dm".into(), Some("bot-a".into()), true);
        assert!(s.is_paused("bot-a"));
        let p = s.paused_prompts.get("g-dm").unwrap();
        assert!(p.can_resume);
        assert_eq!(i18n::t(Key::HostBroPaused), "这个 bot 已暂停");

        // Non-owner gets the notice without a resume button.
        s.on_bro_paused_409("g-other".into(), Some("bot-b".into()), false);
        assert!(!s.paused_prompts.get("g-other").unwrap().can_resume);

        // Resuming clears paused flag and prompt.
        s.set_paused("bot-a", false);
        assert!(!s.is_paused("bot-a"));
        assert!(!s.paused_prompts.contains_key("g-dm"));
    }

    #[test]
    fn bro_deleted_canceled_label() {
        let _zh = i18n::scoped(i18n::Locale::Zh);
        assert!(is_bro_deleted_canceled(Some("bro_deleted")));
        assert!(!is_bro_deleted_canceled(None));
        assert!(!is_bro_deleted_canceled(Some("other")));
        assert_eq!(
            canceled_task_label(Some("bro_deleted")),
            Some("已取消（bot 已删除）")
        );
        assert_eq!(canceled_task_label(None), None);
    }

    #[test]
    fn bot_paused_skip_reason_label() {
        let _zh = i18n::scoped(i18n::Locale::Zh);
        assert_eq!(
            routine_skip_reason_label(Some("bot_paused")),
            Some("bot 已暂停，已跳过")
        );
        assert_eq!(routine_skip_reason_label(Some("quiet_hours")), None);
        assert_eq!(routine_skip_reason_label(None), None);
    }

    #[test]
    fn sidebar_prefs_pin_to_top_and_filter_hidden() {
        let c1 = conv("g-group", "Team", false);
        let c2 = conv("dm-a", "Alpha", true);
        let c3 = conv("dm-b", "Beta", true);
        let c4 = conv("dm-c", "Gamma", true);
        let all = vec![&c1, &c2, &c3, &c4];
        let mut prefs = HashMap::new();
        prefs.insert(
            "bot-b".into(),
            BroPrefs {
                bot_id: "bot-b".into(),
                pinned: true,
                hidden: false,
            },
        );
        prefs.insert(
            "bot-c".into(),
            BroPrefs {
                bot_id: "bot-c".into(),
                pinned: false,
                hidden: true,
            },
        );
        let lookup = |gid: &str| match gid {
            "dm-a" => Some("bot-a"),
            "dm-b" => Some("bot-b"),
            "dm-c" => Some("bot-c"),
            _ => None,
        };

        let (shown, hidden_count) = filter_and_sort_sidebar(all.clone(), lookup, &prefs, false);
        assert_eq!(hidden_count, 1);
        let ids: Vec<&str> = shown.iter().map(|c| c.group_id.as_str()).collect();
        assert_eq!(ids, vec!["dm-b", "g-group", "dm-a"]);

        let (shown_all, hidden_count2) = filter_and_sort_sidebar(all, lookup, &prefs, true);
        assert_eq!(hidden_count2, 1);
        let ids2: Vec<&str> = shown_all.iter().map(|c| c.group_id.as_str()).collect();
        assert_eq!(ids2, vec!["dm-b", "g-group", "dm-a", "dm-c"]);
    }

    #[test]
    fn owner_only_visibility_and_guards() {
        assert!(shows_owner_controls(true));
        assert!(!shows_owner_controls(false));

        let mut d = BroDetailState::loading("bot-1".into());
        d.start_edit_description(false);
        assert!(!d.desc_editing);
        d.open_copy_confirm(false);
        assert!(!d.copy_confirm);
        d.open_delete_confirm(false);
        assert!(!d.delete_confirm);

        d.start_edit_description(true);
        assert!(d.desc_editing);
        d.open_copy_confirm(true);
        assert!(d.copy_confirm);
        d.open_delete_confirm(true);
        assert!(d.delete_confirm);
    }

    #[test]
    fn description_length_limit_500_chars() {
        let _zh = i18n::scoped(i18n::Locale::Zh);
        assert_eq!(validate_bro_description("   "), Ok(None));
        let exact = "中".repeat(BRO_DESCRIPTION_MAX);
        assert_eq!(validate_bro_description(&exact), Ok(Some(exact)));
        let over = "中".repeat(BRO_DESCRIPTION_MAX + 1);
        assert_eq!(
            validate_bro_description(&over),
            Err(Key::HostBroDescriptionTooLong)
        );

        let mut d = BroDetailState::loading("bot-1".into());
        d.start_edit_description(true);
        d.edit_description(over);
        assert_eq!(d.desc_error.as_deref(), Some("简介不能超过 500 个字符"));
    }
    #[test]
    fn detail_buttons_toggle_pinned_and_hidden_labels() {
        let _zh = i18n::scoped(i18n::Locale::Zh);
        let mut s = BroContactsState::default();
        assert_eq!(i18n::t(pin_button_label(s.is_pinned("bot-a"))), "置顶");
        assert_eq!(i18n::t(hide_button_label(s.is_hidden("bot-a"))), "隐藏");
        s.apply_prefs(BroPrefs {
            bot_id: "bot-a".into(),
            pinned: true,
            hidden: true,
        });
        assert_eq!(i18n::t(pin_button_label(s.is_pinned("bot-a"))), "取消置顶");
        assert_eq!(i18n::t(hide_button_label(s.is_hidden("bot-a"))), "取消隐藏");
        s.apply_prefs(BroPrefs {
            bot_id: "bot-a".into(),
            pinned: false,
            hidden: false,
        });
        assert_eq!(i18n::t(pin_button_label(s.is_pinned("bot-a"))), "置顶");
        assert_eq!(i18n::t(hide_button_label(s.is_hidden("bot-a"))), "隐藏");
    }

    #[test]
    fn delete_confirmation_white_text_has_sufficient_contrast() {
        for bg in [DELETE_RED, DELETE_RED_HOVER] {
            assert!(super::super::status::contrast([255, 255, 255], bg) >= 4.5);
        }
    }

    #[test]
    fn chinese_labels_use_full_width_parentheses_without_inner_spaces() {
        let _zh = i18n::scoped(i18n::Locale::Zh);
        for value in [
            i18n::t(Key::TaskCanceledBroDeleted).to_string(),
            Key::SidebarShowHidden.fill(&[&1]),
        ] {
            assert!(value.contains('（') && value.ends_with('）'), "{value}");
            assert!(!value.contains('(') && !value.contains(')'), "{value}");
            assert!(!value.contains("（ ") && !value.contains(" ）"), "{value}");
        }
        assert_eq!(Key::SidebarShowHidden.fill(&[&1]), "显示已隐藏（1）");
        assert_eq!(i18n::t(Key::SidebarHideHidden), "收起已隐藏");
        assert_eq!(i18n::t(Key::BroPauseAllBtn), "暂停我的全部 bot");
        assert_eq!(i18n::t(Key::BroResumeAllBtn), "恢复我的全部 bot");
        assert_eq!(
            i18n::text_in(i18n::Locale::En, Key::BroPauseAllBtn),
            "Pause all my bots"
        );
        assert_eq!(
            i18n::text_in(i18n::Locale::En, Key::BroResumeAllBtn),
            "Resume all my bots"
        );
        assert_eq!(Key::BroRoutinesCount.fill(&[&0]), "0 个");
        assert_eq!(i18n::t(Key::BroRoutinesTitle), "定时任务");
    }
}

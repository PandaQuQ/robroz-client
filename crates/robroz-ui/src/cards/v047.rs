//! Wave 4 (`contract-v0.4.7`) pure UI state models and formatting helpers:
//! - P3-1: routine run history (list + Load more), run-now (queuing + inline 409),
//!   routine edit (`PatchSchedule`), task rerun visibility (`is_task_rerunnable`),
//!   and editable routine proposal cards (revision, superseded, 409 stale banner).
//! - P3-2: triggers list (toggle, quiet hours copy, owner-only controls) and
//!   inline one-time webhook secret card (explicit "I've saved it" dismiss only).

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Local};
use robroz_contract::{
    is_task_rerunnable, CreateTrigger, EditRoutineProposalBody, PatchSchedule, QuietHours,
    RoutineProposalCard, RoutineProposalStatus, ScheduleRun, ScheduleRunStatus, TaskState, Trigger,
    TriggerKind,
};

use super::routines::RoutineRow;
use super::status::Dot;
use crate::i18n::Key;

/// Which tab is active on the Routines / Triggers page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RoutinesTab {
    #[default]
    Routines,
    Triggers,
}

/// Per-schedule run history list state (`GET /api/schedules/{id}/runs`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunHistoryState {
    pub expanded: bool,
    pub runs: Vec<ScheduleRun>,
    pub next_cursor: Option<String>,
    pub loading: bool,
    pub error: Option<String>,
}

impl RunHistoryState {
    /// Replace with the first page of runs (newest first).
    pub fn set_first_page(&mut self, runs: Vec<ScheduleRun>, next_cursor: Option<String>) {
        self.runs = runs;
        self.next_cursor = next_cursor;
        self.loading = false;
        self.error = None;
    }

    /// Append a subsequent page from 「加载更多」 / "Load more", deduplicating by run id.
    pub fn append_page(&mut self, runs: Vec<ScheduleRun>, next_cursor: Option<String>) {
        for r in runs {
            if !self.runs.iter().any(|existing| existing.id == r.id) {
                self.runs.push(r);
            }
        }
        self.next_cursor = next_cursor;
        self.loading = false;
        self.error = None;
    }

    /// Prepend a freshly triggered manual run so the user sees it immediately.
    pub fn prepend_run(&mut self, run: ScheduleRun) {
        self.runs.retain(|existing| existing.id != run.id);
        self.runs.insert(0, run);
    }
}

/// Per-schedule "Run now" button state (`POST /api/schedules/{id}/run`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunNowState {
    /// True immediately on click; disables button and shows 「排队中」 / "Queuing".
    pub queuing: bool,
    /// True on 409 `schedule_run_in_progress`; shows one line of small text next
    /// to the button (「上一次还在运行」), never a dialog.
    pub conflict_inline: bool,
    pub error: Option<String>,
}

impl RunNowState {
    pub fn begin(&mut self) {
        self.queuing = true;
        self.conflict_inline = false;
        self.error = None;
    }

    pub fn succeeded(&mut self) {
        self.queuing = false;
        self.conflict_inline = false;
        self.error = None;
    }

    pub fn conflict_in_progress(&mut self) {
        self.queuing = false;
        self.conflict_inline = true;
        self.error = None;
    }

    pub fn failed(&mut self, message: String) {
        self.queuing = false;
        self.conflict_inline = false;
        self.error = Some(message);
    }
}

/// Inline edit form for a routine (`PATCH /api/schedules/{id}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleEditForm {
    pub cron: String,
    pub prompt: String,
    pub assignee_bot_id: String,
    pub saving: bool,
    pub error: Option<String>,
}

impl ScheduleEditForm {
    pub fn from_row(row: &RoutineRow) -> Self {
        Self {
            cron: row.cron.clone(),
            prompt: row.name.clone(),
            assignee_bot_id: row.assignee_bot_id.clone(),
            saving: false,
            error: None,
        }
    }

    /// Build a minimal `PatchSchedule` containing only changed fields.
    /// Returns `None` when nothing changed (avoiding `400 nothing_to_change`).
    pub fn build_patch(&self, original: &RoutineRow) -> Option<PatchSchedule> {
        let mut patch = PatchSchedule::default();
        let cron = self.cron.trim();
        let prompt = self.prompt.trim();
        if !cron.is_empty() && cron != original.cron {
            patch.cron = Some(cron.to_string());
        }
        if !prompt.is_empty() && prompt != original.name {
            patch.prompt = Some(prompt.to_string());
        }
        if !self.assignee_bot_id.is_empty() && self.assignee_bot_id != original.assignee_bot_id {
            patch.assignee_bot_id = Some(self.assignee_bot_id.clone());
        }
        if patch == PatchSchedule::default() {
            None
        } else {
            Some(patch)
        }
    }
}

/// Aggregate Wave 4 state attached to the Routines panel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoutinesWave4State {
    pub tab: RoutinesTab,
    pub histories: HashMap<String, RunHistoryState>,
    pub run_now: HashMap<String, RunNowState>,
    pub editing: HashMap<String, ScheduleEditForm>,
}

/// Per-card UI state for an in-chat `RoutineProposalCard`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoutineProposalFormState {
    /// Revision shown when editing began.
    pub edit_revision: Option<u32>,
    pub editing: bool,
    pub cron: String,
    pub prompt: String,
    pub assignee_bot_id: String,
    pub submitting: bool,
    /// True after 409 `routine_proposal_stale`: renders top banner
    /// 「内容已更新，请查看新卡」 / "Content updated — view the newer card".
    pub stale: bool,
    pub error: Option<String>,
}

impl RoutineProposalFormState {
    pub fn start_edit(&mut self, card: &RoutineProposalCard) {
        self.editing = true;
        self.edit_revision = Some(card.revision);
        self.cron = card.draft.cron.clone();
        self.prompt = card.draft.prompt.clone();
        self.assignee_bot_id = card.draft.assignee_bot_id.clone();
        self.error = None;
    }

    pub fn cancel_edit(&mut self) {
        self.editing = false;
        self.error = None;
    }

    pub fn build_edit(&self, card: &RoutineProposalCard) -> Option<EditRoutineProposalBody> {
        let mut body = EditRoutineProposalBody {
            revision: Some(self.edit_revision.unwrap_or(card.revision)),
            ..Default::default()
        };
        let cron = self.cron.trim();
        let prompt = self.prompt.trim();
        let mut changed = false;
        if !cron.is_empty() && cron != card.draft.cron {
            body.cron = Some(cron.to_string());
            changed = true;
        }
        if !prompt.is_empty() && prompt != card.draft.prompt {
            body.prompt = Some(prompt.to_string());
            changed = true;
        }
        if !self.assignee_bot_id.is_empty() && self.assignee_bot_id != card.draft.assignee_bot_id {
            body.assignee_bot_id = Some(self.assignee_bot_id.clone());
            changed = true;
        }
        changed.then_some(body)
    }

    pub fn mark_stale(&mut self) {
        self.submitting = false;
        self.editing = false;
        self.stale = true;
        self.error = None;
    }
}

/// Whether a routine proposal card is interactive (pending and not superseded).
pub fn proposal_is_actionable(card: &RoutineProposalCard) -> bool {
    card.status == RoutineProposalStatus::Pending
}

/// Inline one-time webhook secret card shown immediately after `POST /api/triggers`.
///
/// Security & UI invariants:
/// - Shown inline in place (never a toast, never a backdrop-dismissable modal).
/// - Closed ONLY when the user clicks 「我已保存」 / "I've saved it".
/// - `secret` is never logged, never persisted, and cleared on dismiss.
#[derive(Clone, PartialEq, Eq)]
pub struct OneTimeSecretCard {
    pub trigger_id: String,
    pub webhook_path: String,
    pub secret: String,
    /// True for 2 seconds after clicking 「复制」 / "Copy".
    pub copied: bool,
    pub copy_gen: u64,
}

impl std::fmt::Debug for OneTimeSecretCard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OneTimeSecretCard")
            .field("trigger_id", &self.trigger_id)
            .field("secret", &"<redacted>")
            .finish_non_exhaustive()
    }
}

impl OneTimeSecretCard {
    pub fn new(trigger_id: String, webhook_path: String, secret: String) -> Self {
        Self {
            trigger_id,
            webhook_path,
            secret,
            copied: false,
            copy_gen: 0,
        }
    }

    pub fn mark_copied(&mut self) -> u64 {
        self.copied = true;
        self.copy_gen = self.copy_gen.wrapping_add(1);
        self.copy_gen
    }

    pub fn clear_copied_if(&mut self, gen: u64) {
        if self.copy_gen == gen {
            self.copied = false;
        }
    }
}

/// Inline create-trigger form state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreateTriggerForm {
    pub group_id: String,
    pub assignee_bot_id: String,
    pub name: String,
    pub prompt: String,
    pub quiet_start: String,
    pub quiet_end: String,
    pub quiet_timezone: String,
    pub submitting: bool,
    pub error: Option<String>,
}

impl CreateTriggerForm {
    pub fn with_defaults(group_id: String, assignee_bot_id: String) -> Self {
        Self {
            group_id,
            assignee_bot_id,
            name: String::new(),
            prompt: String::new(),
            quiet_start: "23:00".into(),
            quiet_end: "07:00".into(),
            quiet_timezone: "Europe/London".into(),
            submitting: false,
            error: None,
        }
    }

    pub fn can_submit(&self) -> bool {
        !self.submitting
            && !self.group_id.trim().is_empty()
            && !self.assignee_bot_id.trim().is_empty()
            && !self.prompt.trim().is_empty()
    }

    pub fn build_request(&self) -> CreateTrigger {
        let name = self.name.trim();
        let qs = self.quiet_start.trim();
        let qe = self.quiet_end.trim();
        let qtz = self.quiet_timezone.trim();
        let quiet_hours = if !qs.is_empty() || !qe.is_empty() {
            Some(QuietHours {
                start: qs.to_string(),
                end: qe.to_string(),
                timezone: if qtz.is_empty() {
                    "UTC".to_string()
                } else {
                    qtz.to_string()
                },
            })
        } else {
            None
        };
        CreateTrigger {
            group_id: self.group_id.trim().to_string(),
            assignee_bot_id: self.assignee_bot_id.trim().to_string(),
            kind: TriggerKind::Webhook,
            prompt: self.prompt.trim().to_string(),
            name: (!name.is_empty()).then(|| name.to_string()),
            schedule_id: None,
            quiet_hours,
        }
    }
}

/// Full Triggers section state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TriggersState {
    pub base_url: Option<String>,
    pub denied_bots: HashSet<String>,
    pub triggers: Vec<Trigger>,
    pub loading: bool,
    pub error: Option<String>,
    pub creating: bool,
    pub form: CreateTriggerForm,
    pub one_time_secret: Option<OneTimeSecretCard>,
    pub toggling: HashSet<String>,
    pub deleting: HashSet<String>,
}

impl TriggersState {
    pub fn webhook_url(&self, path: &str) -> String {
        if path.starts_with("http://") || path.starts_with("https://") {
            return path.to_string();
        }
        match self.base_url.as_deref() {
            Some(base) if !base.is_empty() => format!("{}{}", base.trim_end_matches('/'), path),
            _ => path.to_string(),
        }
    }
    pub fn dismiss_secret(&mut self) {
        if let Some(mut card) = self.one_time_secret.take() {
            card.secret.clear();
        }
    }

    pub fn upsert(&mut self, trigger: Trigger) {
        if let Some(slot) = self.triggers.iter_mut().find(|t| t.id == trigger.id) {
            *slot = trigger;
        } else {
            self.triggers.push(trigger);
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.triggers.retain(|t| t.id != id);
    }
}

/// True iff the current user owns the bro that a trigger belongs to.
/// Non-owners get a strictly read-only list (no toggle, no delete, no edit).
pub fn can_manage_trigger(me_id: Option<&str>, bro_owner_id: Option<&str>) -> bool {
    matches!((me_id, bro_owner_id), (Some(m), Some(o)) if !m.is_empty() && m == o)
}

/// True iff the task card should render the 「重跑」 / "Rerun" button.
/// Delegates directly to the contract helper: strictly `running && !containerUp`.
pub fn should_render_rerun(state: TaskState, container_up: bool) -> bool {
    is_task_rerunnable(state, container_up)
}

/// Status dot for a `ScheduleRun` row.
pub fn run_status_dot(status: ScheduleRunStatus) -> Dot {
    match status {
        ScheduleRunStatus::Started => Dot::Waiting,
        ScheduleRunStatus::Succeeded => Dot::Done,
        ScheduleRunStatus::Failed => Dot::Stuck,
        ScheduleRunStatus::Skipped => Dot::Void,
    }
}

/// Localized label for a `ScheduleRunStatus`.
pub fn run_status_label(status: ScheduleRunStatus) -> &'static str {
    match status {
        ScheduleRunStatus::Started => Key::RoutineRunStatusStarted.as_str(),
        ScheduleRunStatus::Succeeded => Key::RoutineRunStatusSucceeded.as_str(),
        ScheduleRunStatus::Failed => Key::RoutineRunStatusFailed.as_str(),
        ScheduleRunStatus::Skipped => Key::RoutineRunStatusSkipped.as_str(),
    }
}

/// Relative start time for a run history row (e.g. 「3 分钟前」 / "3m ago").
pub fn format_relative_time(iso: &str, now_unix: i64) -> String {
    let Ok(dt) = DateTime::parse_from_rfc3339(iso) else {
        return iso.to_string();
    };
    let diff = (now_unix - dt.timestamp()).max(0);
    if diff < 60 {
        Key::RoutineRunJustNow.into()
    } else if diff < 3600 {
        Key::RoutineRunMinsAgo.fill(&[&(diff / 60)])
    } else if diff < 86_400 {
        Key::RoutineRunHoursAgo.fill(&[&(diff / 3600)])
    } else {
        Key::RoutineRunDaysAgo.fill(&[&(diff / 86_400)])
    }
}

/// Full local timestamp shown on hover/tooltip for a run history row.
pub fn format_full_timestamp(iso: &str) -> String {
    DateTime::parse_from_rfc3339(iso)
        .map(|dt| {
            dt.with_timezone(&Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|_| iso.to_string())
}

/// Human-readable duration for a run history row.
pub fn format_run_duration(started_at: &str, finished_at: Option<&str>, now_unix: i64) -> String {
    let Ok(start) = DateTime::parse_from_rfc3339(started_at) else {
        return "—".into();
    };
    let end_ts = match finished_at {
        Some(f) => match DateTime::parse_from_rfc3339(f) {
            Ok(dt) => dt.timestamp(),
            Err(_) => return "—".into(),
        },
        None => now_unix,
    };
    let secs = (end_ts - start.timestamp()).max(0);
    if secs < 60 {
        Key::ProcessSecs.fill(&[&secs])
    } else if secs < 3600 {
        Key::ProcessMins.fill(&[&(secs / 60), &(secs % 60)])
    } else {
        Key::ProcessHours.fill(&[&(secs / 3600), &((secs % 3600) / 60)])
    }
}

/// Duration shown for a run. A skipped run did not execute, so it has none.
pub fn format_run_duration_for(run: &ScheduleRun, now_unix: i64) -> String {
    if run.status == ScheduleRunStatus::Skipped {
        return "—".into();
    }
    format_run_duration(&run.started_at, run.finished_at.as_deref(), now_unix)
}

/// Quiet hours text formatted per UI spec: 「23:00–07:00 静默（Europe/London）」.
pub fn format_quiet_hours(qh: &QuietHours) -> String {
    Key::TriggersQuietHours.fill(&[&qh.start, &qh.end, &qh.timezone])
}

#[cfg(test)]
mod tests {
    use super::*;
    use robroz_contract::{RoutineProposalDraft, Schedule, ScheduleEntry, ScheduleRunSource};

    fn sample_row() -> RoutineRow {
        let entry = ScheduleEntry {
            schedule: Schedule {
                id: "s-1".into(),
                group_id: "g-1".into(),
                assignee_bot_id: "bot-ada".into(),
                cron: "0 9 * * 1-5".into(),
                prompt: "Daily standup".into(),
                next_run_at: "2026-12-30T09:00:00Z".into(),
                last_task_id: None,
            },
            paused: false,
        };
        RoutineRow::from_entry(&entry)
    }

    #[test]
    fn rerun_renders_only_for_running_without_container() {
        assert!(should_render_rerun(TaskState::Running, false));
        assert!(!should_render_rerun(TaskState::Running, true));
        assert!(!should_render_rerun(TaskState::Queued, false));
        assert!(!should_render_rerun(TaskState::Blocked, false));
        assert!(!should_render_rerun(TaskState::Done, false));
    }

    #[test]
    fn run_now_state_transitions_and_inline_conflict() {
        let mut s = RunNowState::default();
        s.begin();
        assert!(s.queuing);
        assert!(!s.conflict_inline);
        s.conflict_in_progress();
        assert!(!s.queuing);
        assert!(s.conflict_inline);
        s.begin();
        assert!(s.queuing);
        assert!(!s.conflict_inline);
        s.succeeded();
        assert!(!s.queuing);
        assert!(!s.conflict_inline);
    }

    #[test]
    fn schedule_edit_builds_minimal_patch() {
        let row = sample_row();
        let mut form = ScheduleEditForm::from_row(&row);
        assert_eq!(form.build_patch(&row), None);
        form.cron = "30 9 * * 1-5".into();
        let patch = form.build_patch(&row).expect("cron changed");
        assert_eq!(patch.cron.as_deref(), Some("30 9 * * 1-5"));
        assert_eq!(patch.prompt, None);
        assert_eq!(patch.assignee_bot_id, None);
        assert_eq!(patch.paused, None);
    }

    #[test]
    fn proposal_edit_carries_revision_and_handles_stale() {
        let card = RoutineProposalCard {
            id: "rp-1".into(),
            group_id: "g-1".into(),
            bot_id: "bot-ada".into(),
            bot_name: "Ada".into(),
            draft: RoutineProposalDraft {
                assignee_bot_id: "bot-ada".into(),
                cron: "0 9 * * 1".into(),
                prompt: "Weekly summary".into(),
            },
            status: RoutineProposalStatus::Pending,
            revision: 2,
            supersedes_card_id: None,
            superseded_by_card_id: None,
            schedule_id: None,
            owner_user_id: Some("u-1".into()),
            owner_name: Some("PandaQuQ".into()),
            created_at: "2026-12-29T08:00:00Z".into(),
            answered_at: None,
            expires_at: None,
        };
        assert!(proposal_is_actionable(&card));
        let mut form = RoutineProposalFormState::default();
        form.start_edit(&card);
        assert_eq!(form.build_edit(&card), None);
        form.prompt = "Weekly release summary".into();
        let edit = form.build_edit(&card).expect("prompt changed");
        assert_eq!(edit.revision, Some(2));
        assert_eq!(edit.prompt.as_deref(), Some("Weekly release summary"));
        form.mark_stale();
        assert!(form.stale);
        assert!(!form.editing);
    }

    #[test]
    fn one_time_secret_copy_and_dismiss_clears() {
        let mut st = TriggersState {
            one_time_secret: Some(OneTimeSecretCard::new(
                "trg-1".into(),
                "/api/hooks/trg-1".into(),
                "whsec_demo_placeholder_1234".into(),
            )),
            ..TriggersState::default()
        };
        let gen = st.one_time_secret.as_mut().unwrap().mark_copied();
        assert!(st.one_time_secret.as_ref().unwrap().copied);
        st.one_time_secret
            .as_mut()
            .unwrap()
            .clear_copied_if(gen + 1);
        assert!(st.one_time_secret.as_ref().unwrap().copied);
        st.one_time_secret.as_mut().unwrap().clear_copied_if(gen);
        assert!(!st.one_time_secret.as_ref().unwrap().copied);
        st.dismiss_secret();
        assert!(st.one_time_secret.is_none());
    }

    #[test]
    fn trigger_owner_gate_and_quiet_hours_copy() {
        assert!(can_manage_trigger(Some("u-1"), Some("u-1")));
        assert!(!can_manage_trigger(Some("u-1"), Some("u-2")));
        assert!(!can_manage_trigger(Some("u-1"), None));
        assert!(!can_manage_trigger(None, Some("u-1")));

        let qh = QuietHours {
            start: "23:00".into(),
            end: "07:00".into(),
            timezone: "Europe/London".into(),
        };
        let zh = {
            let _g = crate::i18n::scoped(crate::i18n::Locale::Zh);
            format_quiet_hours(&qh)
        };
        assert_eq!(zh, "23:00–07:00 静默（Europe/London）");
        let en = {
            let _g = crate::i18n::scoped(crate::i18n::Locale::En);
            format_quiet_hours(&qh)
        };
        assert_eq!(en, "23:00–07:00 quiet (Europe/London)");
    }

    #[test]
    fn run_history_append_dedupes_and_formats_duration() {
        let mut h = RunHistoryState::default();
        let r1 = ScheduleRun {
            id: "run-1".into(),
            schedule_id: "s-1".into(),
            task_id: Some("t-1".into()),
            source: ScheduleRunSource::Schedule,
            status: ScheduleRunStatus::Succeeded,
            started_at: "2026-12-29T09:00:00Z".into(),
            finished_at: Some("2026-12-29T09:02:15Z".into()),
            failure_code: None,
            skip_reason: None,
            trigger_id: None,
        };
        h.set_first_page(vec![r1.clone()], Some("cur-2".into()));
        h.append_page(vec![r1], None);
        assert_eq!(h.runs.len(), 1);
        assert_eq!(h.next_cursor, None);

        let dur = {
            let _g = crate::i18n::scoped(crate::i18n::Locale::En);
            format_run_duration("2026-12-29T09:00:00Z", Some("2026-12-29T09:02:15Z"), 0)
        };
        assert_eq!(dur, "2m 15s");
    }
}

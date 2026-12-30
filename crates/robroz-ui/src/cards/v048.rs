//! Wave 5 (`contract-v0.4.8`) view models:
//! - P4-1: Group / channel settings (`GroupSettingsState`).
//! - P4-2: Draft cards for external sends (`DraftCardFormState`).
//! - P4-3: Per-bot runtime isolation (`BroRuntimeState`).

use robroz_contract::{
    validate_relative_workdir, BroDelegationSettings, BroRuntime, BroRuntimeSettings, DraftCard,
    DraftChannel, DraftStatus, GroupSettings, PatchBroDelegationSettings, PatchBroRuntime,
    PatchDraft, PatchGroupSettings, ReplyPolicy, RuntimeIsolation, GROUP_INSTRUCTIONS_MAX_CHARS,
};

use crate::i18n::Key;

// ---------------------------------------------------------------------------
// P4-1: Group / channel settings
// ---------------------------------------------------------------------------

/// Client state for the channel settings card on `GroupProfile`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupSettingsState {
    pub loaded: Option<GroupSettings>,
    pub instructions_draft: String,
    pub workdir_draft: String,
    pub reply_policy_draft: ReplyPolicy,
    pub loading: bool,
    pub saving: bool,
    pub saved: bool,
    pub error: Option<String>,
}

impl GroupSettingsState {
    /// Populate or refresh from a host `GroupSettings` response.
    pub fn apply_loaded(&mut self, settings: GroupSettings) {
        self.instructions_draft = settings.instructions.clone().unwrap_or_default();
        self.workdir_draft = settings.workdir.clone().unwrap_or_default();
        self.reply_policy_draft = settings.reply_policy;
        self.loaded = Some(settings);
        self.loading = false;
        self.saving = false;
        self.error = None;
    }

    /// Unicode scalar count of `instructions_draft`, matching the contract's
    /// `GROUP_INSTRUCTIONS_MAX_CHARS` (8000) check.
    pub fn instructions_char_count(&self) -> usize {
        self.instructions_draft.trim().chars().count()
    }

    pub fn instructions_over_limit(&self) -> bool {
        self.instructions_char_count() > GROUP_INSTRUCTIONS_MAX_CHARS
    }

    /// True when `workdir_draft` is blank (clears to `null`) or passes
    /// `robroz_contract::validate_relative_workdir`.
    pub fn workdir_valid(&self) -> bool {
        let trimmed = self.workdir_draft.trim();
        trimmed.is_empty() || validate_relative_workdir(trimmed)
    }

    /// Build a minimal `PatchGroupSettings` containing only changed fields.
    /// Returns `None` if nothing differs from `self.loaded` (so we never send
    /// an empty `{}` that would trigger `400 nothing_to_change`).
    pub fn build_patch(&self) -> Option<PatchGroupSettings> {
        let current = self.loaded.as_ref();
        let next_instructions = {
            let t = self.instructions_draft.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        };
        let next_workdir = {
            let t = self.workdir_draft.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        };
        let cur_instructions = current.and_then(|s| s.instructions.as_deref());
        let cur_workdir = current.and_then(|s| s.workdir.as_deref());
        let cur_policy = current.map(|s| s.reply_policy).unwrap_or_default();

        let instructions = if next_instructions.as_deref() != cur_instructions {
            Some(next_instructions)
        } else {
            None
        };
        let workdir = if next_workdir.as_deref() != cur_workdir {
            Some(next_workdir)
        } else {
            None
        };
        let reply_policy = if self.reply_policy_draft != cur_policy {
            Some(self.reply_policy_draft)
        } else {
            None
        };

        if instructions.is_none() && workdir.is_none() && reply_policy.is_none() {
            None
        } else {
            Some(PatchGroupSettings {
                instructions,
                workdir,
                reply_policy,
            })
        }
    }

    /// Whether the Save button should be enabled (for creators/admins).
    pub fn can_save(&self, can_manage: bool) -> bool {
        can_manage
            && !self.loading
            && !self.saving
            && !self.instructions_over_limit()
            && self.workdir_valid()
            && self.build_patch().is_some()
    }
}

/// Ordered list of reply policies for the 3-option radio group.
pub const REPLY_POLICIES: [ReplyPolicy; 3] = [
    ReplyPolicy::AutoRoute,
    ReplyPolicy::LeaderFirst,
    ReplyPolicy::MentionOnly,
];

/// Label + one-line plain-language description for a `ReplyPolicy`.
pub fn reply_policy_copy(policy: ReplyPolicy) -> (Key, Key) {
    match policy {
        ReplyPolicy::AutoRoute => (
            Key::GroupSettingsPolicyAutoRoute,
            Key::GroupSettingsPolicyAutoRouteDesc,
        ),
        ReplyPolicy::LeaderFirst => (
            Key::GroupSettingsPolicyLeaderFirst,
            Key::GroupSettingsPolicyLeaderFirstDesc,
        ),
        ReplyPolicy::MentionOnly => (
            Key::GroupSettingsPolicyMentionOnly,
            Key::GroupSettingsPolicyMentionOnlyDesc,
        ),
    }
}

// ---------------------------------------------------------------------------
// P4-2: Draft cards
// ---------------------------------------------------------------------------

/// Per-card inline edit / send / stale state for a `DraftCard`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DraftCardFormState {
    pub editing: bool,
    pub recipients_input: String,
    pub subject_input: String,
    pub body_input: String,
    /// True while a one-shot `/send` request is in flight. Disabled
    /// immediately on click; never auto-retried on failure.
    pub sending: bool,
    pub saving: bool,
    pub discarding: bool,
    /// True after `409 draft_stale`: renders a dark vermilion (#9f4217)
    /// banner at the top of the card with a Refresh button.
    pub stale: bool,
    /// A refresh was requested; send and edit stay disabled until it completes.
    pub refreshing: bool,
    /// Localized inline error message (never raw host text or requestId).
    pub error: Option<String>,
}

impl DraftCardFormState {
    pub fn is_busy(&self) -> bool {
        self.sending || self.saving || self.discarding
    }

    /// Sending and editing wait until a stale draft has been refreshed.
    pub fn can_send_or_edit(&self, card: &DraftCard) -> bool {
        !card.status.is_final() && !self.is_busy() && !self.stale
    }

    /// Discarding remains available while the stale banner is shown.
    pub fn can_discard(&self, card: &DraftCard) -> bool {
        !card.status.is_final() && !self.is_busy()
    }

    pub fn request_refresh(&mut self) {
        if self.stale {
            self.refreshing = true;
            self.error = None;
        }
    }

    pub fn finish_refresh(&mut self) {
        if self.refreshing {
            self.refreshing = false;
            self.clear_stale();
            self.editing = false;
        }
    }

    pub fn start_edit(&mut self, card: &DraftCard) {
        if !self.can_send_or_edit(card) {
            return;
        }
        self.editing = true;
        self.recipients_input = card.content.recipients.join(", ");
        self.subject_input = card.content.subject.clone().unwrap_or_default();
        self.body_input = card.content.body.clone();
        self.error = None;
    }

    pub fn cancel_edit(&mut self) {
        self.editing = false;
        self.error = None;
    }

    /// Parse comma- or newline-separated recipients, trimmed and non-empty.
    pub fn parsed_recipients(&self) -> Vec<String> {
        self.recipients_input
            .split([',', '\n', '，'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect()
    }

    /// Build a `PatchDraft` carrying `card.revision` and only modified fields.
    /// Returns `None` if recipients or body are empty, or if nothing changed.
    pub fn build_patch(&self, card: &DraftCard) -> Option<PatchDraft> {
        let recipients = self.parsed_recipients();
        let body = self.body_input.trim().to_string();
        if recipients.is_empty() || body.is_empty() {
            return None;
        }
        let next_subject = {
            let s = self.subject_input.trim();
            if s.is_empty() {
                None
            } else {
                Some(s.to_string())
            }
        };

        let recipients_opt = if recipients != card.content.recipients {
            Some(recipients)
        } else {
            None
        };
        let subject_opt = if next_subject != card.content.subject {
            Some(next_subject)
        } else {
            None
        };
        let body_opt = if body != card.content.body {
            Some(body)
        } else {
            None
        };

        if recipients_opt.is_none() && subject_opt.is_none() && body_opt.is_none() {
            return None;
        }
        Some(PatchDraft {
            revision: card.revision,
            channel: None,
            recipients: recipients_opt,
            subject: subject_opt,
            body: body_opt,
        })
    }

    pub fn mark_stale(&mut self) {
        self.sending = false;
        self.saving = false;
        self.discarding = false;
        self.editing = false;
        self.refreshing = false;
        self.stale = true;
        self.error = None;
    }

    pub fn clear_stale(&mut self) {
        self.stale = false;
        self.error = None;
    }
}

pub fn draft_channel_key(channel: DraftChannel) -> Key {
    match channel {
        DraftChannel::Email => Key::DraftChannelEmail,
        DraftChannel::Slack => Key::DraftChannelSlack,
        DraftChannel::Message => Key::DraftChannelMessage,
        DraftChannel::Webhook => Key::DraftChannelWebhook,
    }
}

pub fn draft_status_key(status: DraftStatus) -> Key {
    match status {
        DraftStatus::Pending => Key::DraftCardStatusPending,
        DraftStatus::Sent => Key::DraftCardStatusSent,
        DraftStatus::Discarded => Key::DraftCardStatusDiscarded,
    }
}

// ---------------------------------------------------------------------------
// P4-3: Per-bot runtime isolation
// ---------------------------------------------------------------------------

/// Client state for a bro's runtime isolation and delegation settings on its
/// profile page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BroRuntimeState {
    pub isolation: RuntimeIsolation,
    pub loading: bool,
    pub saving: bool,
    pub saved: bool,
    pub error: Option<String>,
    /// `contract-v0.4.13`: whether bros of other owners may delegate to this
    /// bro. Default false.
    pub accept_delegations_from_others: bool,
    pub delegation_saving: bool,
    pub delegation_saved: bool,
    pub delegation_error: Option<String>,
}

impl BroRuntimeState {
    pub fn apply_loaded(&mut self, runtime: &BroRuntime) {
        self.isolation = runtime.isolation;
        self.loading = false;
        self.saving = false;
        self.error = None;
    }

    pub fn apply_loaded_settings(&mut self, settings: &BroRuntimeSettings) {
        self.apply_loaded(&settings.runtime);
        self.accept_delegations_from_others = settings.accepts_delegations_from_others();
        self.delegation_saving = false;
        self.delegation_error = None;
    }

    pub fn apply_delegation_saved(&mut self, settings: &BroDelegationSettings) {
        self.accept_delegations_from_others = settings.accept_delegations_from_others;
        self.delegation_saving = false;
        self.delegation_saved = true;
        self.delegation_error = None;
    }

    pub fn patch_body(target: RuntimeIsolation) -> PatchBroRuntime {
        PatchBroRuntime { isolation: target }
    }

    pub fn delegation_patch_body(accept: bool) -> PatchBroDelegationSettings {
        PatchBroDelegationSettings {
            accept_delegations_from_others: accept,
        }
    }
}

/// Ordered list of runtime isolation choices.
pub const RUNTIME_ISOLATIONS: [RuntimeIsolation; 2] =
    [RuntimeIsolation::GroupShared, RuntimeIsolation::PerBot];

/// Label + one-line difference description for a `RuntimeIsolation`.
pub fn runtime_isolation_copy(iso: RuntimeIsolation) -> (Key, Key) {
    match iso {
        RuntimeIsolation::GroupShared => {
            (Key::BroRuntimeGroupShared, Key::BroRuntimeGroupSharedDesc)
        }
        RuntimeIsolation::PerBot => (Key::BroRuntimePerBot, Key::BroRuntimePerBotDesc),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use robroz_contract::DraftContent;

    fn sample_draft(status: DraftStatus, revision: u32) -> DraftCard {
        DraftCard {
            id: "d-1".into(),
            group_id: "g-1".into(),
            bot_id: "bot-ada".into(),
            bot_name: "Ada".into(),
            content: DraftContent {
                channel: DraftChannel::Email,
                recipients: vec!["ops@example.com".into()],
                subject: Some("Release".into()),
                body: "Hello [click](https://example.com)".into(),
            },
            status,
            revision,
            owner_user_id: Some("u-1".into()),
            owner_name: Some("Panda".into()),
            created_at: "2026-12-29T10:00:00Z".into(),
            updated_at: "2026-12-29T10:00:00Z".into(),
            finalized_at: if status.is_final() {
                Some("2026-12-29T10:05:00Z".into())
            } else {
                None
            },
        }
    }

    #[test]
    fn group_settings_build_patch_only_sends_changed_fields() {
        let mut st = GroupSettingsState::default();
        st.apply_loaded(GroupSettings {
            group_id: "g-1".into(),
            instructions: Some("Keep it brief".into()),
            workdir: Some("docs".into()),
            reply_policy: ReplyPolicy::AutoRoute,
        });
        assert_eq!(st.build_patch(), None);
        assert!(!st.can_save(true));

        st.workdir_draft = "   ".into();
        let patch = st.build_patch().expect("workdir cleared");
        assert_eq!(patch.instructions, None);
        assert_eq!(patch.workdir, Some(None));
        assert_eq!(patch.reply_policy, None);
        assert!(st.can_save(true));
        assert!(!st.can_save(false));
    }

    #[test]
    fn group_settings_rejects_invalid_workdir_and_long_instructions() {
        let mut st = GroupSettingsState::default();
        st.apply_loaded(GroupSettings::defaults("g-1"));

        st.workdir_draft = "../secret".into();
        assert!(!st.workdir_valid());
        assert!(!st.can_save(true));

        st.workdir_draft = "/abs/path".into();
        assert!(!st.workdir_valid());

        st.workdir_draft = "projects/site".into();
        assert!(st.workdir_valid());
        assert!(st.can_save(true));

        st.instructions_draft = "a".repeat(GROUP_INSTRUCTIONS_MAX_CHARS + 1);
        assert!(st.instructions_over_limit());
        assert!(!st.can_save(true));
    }

    #[test]
    fn draft_form_builds_patch_with_revision_and_handles_stale() {
        let card = sample_draft(DraftStatus::Pending, 2);
        let mut form = DraftCardFormState::default();
        form.start_edit(&card);
        assert!(form.editing);
        assert_eq!(form.build_patch(&card), None);

        form.body_input = "Updated body".into();
        form.subject_input = "   ".into();
        let patch = form
            .build_patch(&card)
            .expect("changed body & cleared subject");
        assert_eq!(patch.revision, 2);
        assert_eq!(patch.body.as_deref(), Some("Updated body"));
        assert_eq!(patch.subject, Some(None));
        assert_eq!(patch.recipients, None);

        form.sending = true;
        form.mark_stale();
        assert!(form.stale);
        assert!(!form.sending);
    }

    #[test]
    fn finalized_draft_cannot_start_edit() {
        let sent = sample_draft(DraftStatus::Sent, 1);
        let mut form = DraftCardFormState::default();
        form.start_edit(&sent);
        assert!(!form.editing);
    }

    #[test]
    fn bro_runtime_state_applies_loaded_and_builds_patch() {
        let mut st = BroRuntimeState::default();
        assert_eq!(st.isolation, RuntimeIsolation::GroupShared);
        st.apply_loaded(&BroRuntime {
            bot_id: "bot-ada".into(),
            isolation: RuntimeIsolation::PerBot,
        });
        assert_eq!(st.isolation, RuntimeIsolation::PerBot);
        assert_eq!(
            BroRuntimeState::patch_body(RuntimeIsolation::GroupShared),
            PatchBroRuntime {
                isolation: RuntimeIsolation::GroupShared
            }
        );
    }
}

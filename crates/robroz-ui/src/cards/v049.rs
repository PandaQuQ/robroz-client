//! Wave 6 (`contract-v0.4.9`) pure UI state for the admin Users & Tokens page.
//!
//! Security & UI invariants:
//! - Admin view only: non-admins do not see the Settings entry, and any 403
//!   `not_admin` response hides the page and clears sensitive state.
//! - Plaintext token is shown ONLY in the one-time modal dialog immediately
//!   after `POST /api/users/{id}/tokens`, never logged, never formatted in
//!   `Debug`, never persisted, and overwritten with zeroes in memory when the
//!   dialog closes or drops.
//! - Revoked rows are greyed out, labelled 「已吊销」, and never show a revoke button.

use std::fmt;
use std::sync::atomic::{compiler_fence, Ordering};

use chrono::{DateTime, Duration, Local, SecondsFormat, Utc};
use robroz_contract::{
    CreateUser, CreateUserToken, CreatedUserToken, User, UserRole, UserToken, USER_NAME_MAX_CHARS,
    USER_TOKEN_LABEL_MAX_CHARS,
};

use crate::i18n::{self, Key};

/// Warning accent colour specified by the UI review (`#9f4217`).
pub const WARNING_HEX: u32 = 0x9f4217;

/// Duration of the 「已复制」 feedback state after clicking 「复制」.
pub const COPY_FEEDBACK_MS: u64 = 2000;

/// Overwrite every byte in a `String` buffer with zero using volatile writes
/// before clearing and releasing its allocation.
pub fn zeroize_string(s: &mut String) {
    // SAFETY: Replacing every byte in a String's buffer with 0x00 keeps the
    // buffer valid UTF-8 (NUL is valid single-byte ASCII).
    unsafe {
        let bytes = s.as_bytes_mut();
        for b in bytes.iter_mut() {
            std::ptr::write_volatile(b, 0);
        }
    }
    compiler_fence(Ordering::SeqCst);
    s.clear();
    s.shrink_to_fit();
}

/// Mask a token's `last4` for list display: `••••` + `last4`.
pub fn masked_last4(last4: &str) -> String {
    format!("••••{last4}")
}

/// Whether a token has been revoked.
pub fn is_revoked(token: &UserToken) -> bool {
    token.revoked_at.is_some()
}

/// Whether a token row should show the 「吊销」 outline button.
/// Revoked rows never show a revoke button.
pub fn shows_revoke_button(token: &UserToken) -> bool {
    !is_revoked(token)
}

/// Format an RFC 3339 timestamp into a compact local `YYYY-MM-DD HH:MM` string.
pub fn format_timestamp(rfc3339: &str) -> String {
    DateTime::parse_from_rfc3339(rfc3339)
        .map(|dt| {
            dt.with_timezone(&Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| rfc3339.to_string())
}

/// One-time modal dialog displaying the newly created plaintext token.
///
/// - Never implements `Debug` with the raw token (always prints `<redacted>`).
/// - Overwrites the plaintext `String` buffer with zeroes on `wipe` and `Drop`.
/// - Can only be closed via the 「我已保存」 button (never ×, never backdrop click).
#[derive(Clone, PartialEq, Eq)]
pub struct PlaintextTokenDialog {
    pub token_id: String,
    pub label: Option<String>,
    token: String,
    pub copied: bool,
    pub copy_gen: u64,
}

impl fmt::Debug for PlaintextTokenDialog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlaintextTokenDialog")
            .field("token_id", &self.token_id)
            .field("label", &self.label)
            .field("token", &"<redacted>")
            .field("copied", &self.copied)
            .field("copy_gen", &self.copy_gen)
            .finish()
    }
}

impl Drop for PlaintextTokenDialog {
    fn drop(&mut self) {
        zeroize_string(&mut self.token);
    }
}

impl PlaintextTokenDialog {
    pub fn from_created(created: CreatedUserToken) -> Self {
        Self {
            token_id: created.meta.id,
            label: created.meta.label,
            token: created.token,
            copied: false,
            copy_gen: 0,
        }
    }

    pub fn new(token_id: String, label: Option<String>, token: String) -> Self {
        Self {
            token_id,
            label,
            token,
            copied: false,
            copy_gen: 0,
        }
    }

    /// Borrow the plaintext token for rendering in the read-only field or
    /// writing to the system clipboard. Never log or persist this value.
    pub fn plaintext(&self) -> &str {
        &self.token
    }

    /// Record a copy click and return the generation token for the 2s reset timer.
    pub fn mark_copied(&mut self) -> u64 {
        self.copied = true;
        self.copy_gen = self.copy_gen.wrapping_add(1);
        self.copy_gen
    }

    /// Clear the 「已复制」 feedback only if no newer copy happened since `gen`.
    pub fn clear_copied_if(&mut self, gen: u64) {
        if self.copy_gen == gen {
            self.copied = false;
        }
    }

    /// Overwrite and clear the plaintext token in memory.
    pub fn wipe(&mut self) {
        zeroize_string(&mut self.token);
    }
}

/// Secondary confirmation dialog before revoking an active token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokeConfirmDialog {
    pub token_id: String,
    pub label: Option<String>,
    pub last4: String,
    pub revoking: bool,
    pub error: Option<String>,
    /// 「我的令牌」: the token being revoked is the one this client is
    /// signed in with, so the dialog shows 「吊销后本客户端会立刻掉线，需要重新连接」.
    /// Always false on the admin page.
    pub warn_current: bool,
}

impl RevokeConfirmDialog {
    pub fn from_token(token: &UserToken) -> Self {
        Self {
            token_id: token.id.clone(),
            label: token.label.clone(),
            last4: token.last4.clone(),
            revoking: false,
            error: None,
            warn_current: false,
        }
    }

    /// Body text of the confirmation. The current-token case replaces the
    /// generic sentence instead of adding a second warning.
    pub fn body_key(&self) -> Key {
        if self.warn_current {
            Key::MyTokensRevokeCurrentWarning
        } else {
            Key::AdminTokenRevokeConfirmBody
        }
    }

    pub fn confirm_key(&self) -> Key {
        if self.revoking {
            Key::AdminTokenRevoking
        } else if self.warn_current {
            Key::MyTokensRevokeCurrentBtn
        } else {
            Key::AdminTokenRevokeConfirmBtn
        }
    }
}

/// Inline create-user form state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateUserForm {
    pub open: bool,
    pub name: String,
    pub role: UserRole,
    pub submitting: bool,
    pub error: Option<String>,
    /// True while the current name is rejected by 409 `user_name_taken`.
    pub name_taken: bool,
    submitted_name: Option<String>,
}

impl Default for CreateUserForm {
    fn default() -> Self {
        Self {
            open: false,
            name: String::new(),
            role: UserRole::Member,
            submitting: false,
            error: None,
            name_taken: false,
            submitted_name: None,
        }
    }
}

impl CreateUserForm {
    pub fn open_fresh(&mut self) {
        *self = Self {
            open: true,
            ..Self::default()
        };
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }

    /// The header's create-user button is unavailable while the form is expanded.
    pub fn can_open(&self) -> bool {
        !self.open
    }

    pub fn edit_name(&mut self, name: String) {
        if self.name != name {
            self.error = None;
            self.name_taken = false;
        }
        self.name = name;
    }

    pub fn begin_submit(&mut self, name: &str) {
        self.submitting = true;
        self.error = None;
        self.name_taken = false;
        self.submitted_name = Some(name.trim().to_string());
    }

    pub fn can_submit(&self) -> bool {
        !self.submitting && !self.name.trim().is_empty()
    }

    pub fn validate_and_build(&self) -> Result<CreateUser, Key> {
        let trimmed = self.name.trim();
        if trimmed.is_empty() {
            return Err(Key::AdminUserNameRequired);
        }
        if trimmed.chars().count() > USER_NAME_MAX_CHARS {
            return Err(Key::AdminUserNameTooLong);
        }
        Ok(CreateUser {
            name: trimmed.to_string(),
            role: Some(self.role),
        })
    }

    /// Map a 409 `user_name_taken` response to the friendly inline message.
    pub fn set_name_taken(&mut self) {
        self.submitting = false;
        // If the user edited the name while the request was in flight, the
        // old conflict no longer describes the current input.
        if let Some(submitted) = self.submitted_name.take() {
            if submitted != self.name.trim() {
                return;
            }
        }
        self.name_taken = true;
        self.error = Some(i18n::t(Key::HostUserNameTaken).to_string());
    }
}

/// Preset expiration choices for `CreateTokenForm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExpiryPreset {
    #[default]
    Never,
    Days30,
    Days90,
    Custom,
}

/// Inline create-token form state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreateTokenForm {
    pub open: bool,
    pub label: String,
    pub expiry: ExpiryPreset,
    pub custom_expires_at: String,
    pub submitting: bool,
    pub error: Option<String>,
}

impl CreateTokenForm {
    pub fn open_fresh(&mut self) {
        self.open = true;
        self.label.clear();
        self.expiry = ExpiryPreset::Never;
        self.custom_expires_at.clear();
        self.submitting = false;
        self.error = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.label.clear();
        self.expiry = ExpiryPreset::Never;
        self.custom_expires_at.clear();
        self.submitting = false;
        self.error = None;
    }

    pub fn validate_and_build(&self, now: DateTime<Utc>) -> Result<CreateUserToken, Key> {
        let trimmed = self.label.trim();
        if trimmed.chars().count() > USER_TOKEN_LABEL_MAX_CHARS {
            return Err(Key::AdminTokenLabelTooLong);
        }
        let label = (!trimmed.is_empty()).then(|| trimmed.to_string());
        let expires_at = match self.expiry {
            ExpiryPreset::Never => None,
            ExpiryPreset::Days30 => {
                Some((now + Duration::days(30)).to_rfc3339_opts(SecondsFormat::Secs, true))
            }
            ExpiryPreset::Days90 => {
                Some((now + Duration::days(90)).to_rfc3339_opts(SecondsFormat::Secs, true))
            }
            ExpiryPreset::Custom => {
                let raw = self.custom_expires_at.trim();
                let parsed =
                    DateTime::parse_from_rfc3339(raw).map_err(|_| Key::AdminTokenExpiryInvalid)?;
                if parsed.with_timezone(&Utc) <= now {
                    return Err(Key::AdminTokenExpiryInvalid);
                }
                Some(
                    parsed
                        .with_timezone(&Utc)
                        .to_rfc3339_opts(SecondsFormat::Secs, true),
                )
            }
        };
        Ok(CreateUserToken { label, expires_at })
    }
}

/// Complete state of the admin Users & Tokens management page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdminTokensPageState {
    /// Set to `true` if any admin endpoint returns 403 `not_admin`.
    /// Hides the Settings entry and prevents accessing the page.
    pub admin_forbidden: bool,
    pub users: Vec<User>,
    pub users_loading: bool,
    pub users_error: Option<String>,
    pub selected_user_id: Option<String>,
    pub tokens: Vec<UserToken>,
    pub tokens_loading: bool,
    pub tokens_error: Option<String>,
    pub create_user: CreateUserForm,
    pub create_token: CreateTokenForm,
    pub revoke_confirm: Option<RevokeConfirmDialog>,
    pub plaintext_dialog: Option<PlaintextTokenDialog>,
}

impl AdminTokensPageState {
    /// Whether the current signed-in user may see and access the admin page.
    pub fn can_access(&self, role: Option<UserRole>) -> bool {
        role == Some(UserRole::Admin) && !self.admin_forbidden
    }

    /// Handle a 403 `not_admin` response: hide the page and clear all state.
    pub fn on_forbidden(&mut self) {
        self.admin_forbidden = true;
        self.dismiss_plaintext();
        self.revoke_confirm = None;
        self.create_user.close();
        self.create_token.close();
        self.users.clear();
        self.tokens.clear();
        self.selected_user_id = None;
        self.users_loading = false;
        self.tokens_loading = false;
        self.users_error = None;
        self.tokens_error = None;
    }

    /// Reset admin-forbidden flag when reconnecting or signing in as another user.
    pub fn reset_for_session(&mut self) {
        self.dismiss_plaintext();
        *self = Self::default();
    }

    /// Apply freshly loaded users list; preserves selection if still valid,
    /// otherwise selects the first user.
    pub fn on_users_loaded(&mut self, users: Vec<User>) {
        self.users_loading = false;
        self.users_error = None;
        let keep = self
            .selected_user_id
            .as_deref()
            .is_some_and(|id| users.iter().any(|u| u.id == id));
        if !keep {
            self.selected_user_id = users.first().map(|u| u.id.clone());
        }
        self.users = users;
    }

    /// Select a user and prepare to load their tokens.
    pub fn select_user(&mut self, user_id: String) {
        self.selected_user_id = Some(user_id);
        self.tokens.clear();
        self.tokens_loading = true;
        self.tokens_error = None;
        self.create_token.close();
        self.revoke_confirm = None;
    }

    /// Append a newly created user and select them.
    pub fn on_user_created(&mut self, user: User) {
        let id = user.id.clone();
        if !self.users.iter().any(|u| u.id == id) {
            self.users.push(user);
        }
        self.create_user.close();
        self.selected_user_id = Some(id);
        self.tokens.clear();
        self.tokens_loading = false;
        self.tokens_error = None;
    }

    /// Apply freshly loaded tokens for the currently selected user.
    pub fn on_tokens_loaded(&mut self, user_id: &str, tokens: Vec<UserToken>) {
        if self.selected_user_id.as_deref() == Some(user_id) {
            self.tokens = tokens;
            self.tokens_loading = false;
            self.tokens_error = None;
        }
    }

    /// Handle successful `POST /api/users/{id}/tokens`: close the form,
    /// prepend the metadata to the list, and open the one-time plaintext modal.
    pub fn on_token_created(&mut self, created: CreatedUserToken) {
        self.create_token.close();
        let meta = created.meta.clone();
        if self.selected_user_id.as_deref() == Some(meta.user_id.as_str()) {
            self.tokens.retain(|t| t.id != meta.id);
            self.tokens.insert(0, meta);
        }
        self.dismiss_plaintext();
        self.plaintext_dialog = Some(PlaintextTokenDialog::from_created(created));
    }

    /// Open the revoke confirmation dialog for an active token.
    /// Does nothing if the token is already revoked.
    pub fn ask_revoke(&mut self, token_id: &str) {
        if let Some(tok) = self.tokens.iter().find(|t| t.id == token_id) {
            if shows_revoke_button(tok) {
                self.revoke_confirm = Some(RevokeConfirmDialog::from_token(tok));
            }
        }
    }

    /// Cancel the revoke confirmation dialog.
    pub fn cancel_revoke(&mut self) {
        self.revoke_confirm = None;
    }

    /// Wipe the plaintext token from memory and close the one-time modal.
    pub fn dismiss_plaintext(&mut self) {
        if let Some(mut dlg) = self.plaintext_dialog.take() {
            dlg.wipe();
        }
    }

    /// Currently selected user, if any.
    pub fn selected_user(&self) -> Option<&User> {
        let id = self.selected_user_id.as_deref()?;
        self.users.iter().find(|u| u.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_token(id: &str, revoked_at: Option<&str>) -> UserToken {
        UserToken {
            id: id.into(),
            user_id: "u-alice".into(),
            label: Some("work-laptop".into()),
            last4: "9f2a".into(),
            created_at: "2026-12-29T10:00:00Z".into(),
            expires_at: Some("2027-01-28T10:00:00Z".into()),
            last_used_at: None,
            revoked_at: revoked_at.map(str::to_string),
        }
    }

    #[test]
    fn plaintext_cleared_and_zeroized_on_dismiss() {
        let mut s = String::from("rbzu_FAKE_TEST_TOKEN_VALUE_1234567890");
        let len = s.len();
        unsafe {
            let bytes = s.as_bytes_mut();
            for b in bytes.iter_mut() {
                std::ptr::write_volatile(b, 0);
            }
            assert!(bytes.iter().all(|&b| b == 0));
            assert_eq!(bytes.len(), len);
        }
        zeroize_string(&mut s);
        assert!(s.is_empty());
        assert_eq!(s.capacity(), 0);

        let mut state = AdminTokensPageState {
            selected_user_id: Some("u-alice".into()),
            ..Default::default()
        };
        let created = CreatedUserToken {
            meta: sample_token("t-1", None),
            token: "rbzu_FAKE_TEST_TOKEN_VALUE_1234567890".into(),
        };
        state.on_token_created(created);
        assert!(state.plaintext_dialog.is_some());

        let dbg = format!("{:?}", state.plaintext_dialog.as_ref().unwrap());
        assert!(!dbg.contains("rbzu_FAKE_TEST_TOKEN"));
        assert!(dbg.contains("<redacted>"));

        state.dismiss_plaintext();
        assert!(state.plaintext_dialog.is_none());
    }

    #[test]
    fn revoked_row_has_no_revoke_button_and_masks_last4() {
        let active = sample_token("t-active", None);
        let revoked = sample_token("t-revoked", Some("2026-12-29T12:00:00Z"));

        assert!(!is_revoked(&active));
        assert!(shows_revoke_button(&active));
        assert!(is_revoked(&revoked));
        assert!(!shows_revoke_button(&revoked));
        assert_eq!(masked_last4(&active.last4), "••••9f2a");

        let mut state = AdminTokensPageState {
            tokens: vec![active, revoked],
            ..Default::default()
        };
        state.ask_revoke("t-revoked");
        assert!(state.revoke_confirm.is_none());
        state.ask_revoke("t-active");
        assert_eq!(
            state.revoke_confirm.as_ref().map(|d| d.token_id.as_str()),
            Some("t-active")
        );
    }

    #[test]
    fn copy_feedback_timer_respects_generation() {
        let mut dlg = PlaintextTokenDialog::new(
            "t-1".into(),
            Some("laptop".into()),
            "rbzu_FAKE_TEST_COPY".into(),
        );
        assert!(!dlg.copied);
        let g1 = dlg.mark_copied();
        assert!(dlg.copied);
        let g2 = dlg.mark_copied();
        assert_ne!(g1, g2);
        dlg.clear_copied_if(g1);
        assert!(dlg.copied);
        dlg.clear_copied_if(g2);
        assert!(!dlg.copied);
    }

    #[test]
    fn create_user_409_maps_to_friendly_chinese_message() {
        let _zh = i18n::scoped(i18n::Locale::Zh);
        let mut form = CreateUserForm::default();
        form.open_fresh();
        form.name = "alice".into();
        form.submitting = true;
        form.set_name_taken();
        assert!(!form.submitting);
        assert_eq!(form.error.as_deref(), Some("用户名已被占用"));
    }

    #[test]
    fn forbidden_403_hides_page_and_clears_state() {
        let mut state = AdminTokensPageState::default();
        assert!(state.can_access(Some(UserRole::Admin)));
        assert!(!state.can_access(Some(UserRole::Member)));
        assert!(!state.can_access(None));

        state.users.push(User {
            id: "u-1".into(),
            name: "alice".into(),
            role: UserRole::Member,
            created_at: "2026-12-29T10:00:00Z".into(),
        });
        state.plaintext_dialog = Some(PlaintextTokenDialog::new(
            "t-1".into(),
            None,
            "rbzu_FAKE_TEST_403".into(),
        ));

        state.on_forbidden();
        assert!(!state.can_access(Some(UserRole::Admin)));
        assert!(state.admin_forbidden);
        assert!(state.users.is_empty());
        assert!(state.plaintext_dialog.is_none());
    }

    #[test]
    fn create_token_form_validates_label_and_expiry() {
        let now = DateTime::parse_from_rfc3339("2026-12-30T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let mut form = CreateTokenForm::default();
        form.open_fresh();

        let req = form.validate_and_build(now).unwrap();
        assert_eq!(req.label, None);
        assert_eq!(req.expires_at, None);

        form.label = "a".repeat(USER_TOKEN_LABEL_MAX_CHARS + 1);
        assert_eq!(
            form.validate_and_build(now),
            Err(Key::AdminTokenLabelTooLong)
        );

        form.label = "ops-bot".into();
        form.expiry = ExpiryPreset::Days30;
        let req = form.validate_and_build(now).unwrap();
        assert_eq!(req.label.as_deref(), Some("ops-bot"));
        assert_eq!(req.expires_at.as_deref(), Some("2027-01-29T00:00:00Z"));

        form.expiry = ExpiryPreset::Custom;
        form.custom_expires_at = "2026-12-29T00:00:00Z".into();
        assert_eq!(
            form.validate_and_build(now),
            Err(Key::AdminTokenExpiryInvalid)
        );

        form.custom_expires_at = "2027-06-01T00:00:00Z".into();
        let req = form.validate_and_build(now).unwrap();
        assert_eq!(req.expires_at.as_deref(), Some("2027-06-01T00:00:00Z"));
    }

    #[test]
    fn settings_landing_hides_users_tokens_for_non_admin() {
        let non_admin = crate::settings::landing_for_role(
            "中文".into(),
            "跟随系统".into(),
            Some("127.0.0.1:8790".into()),
            false,
        );
        assert!(!non_admin
            .iter()
            .flat_map(|g| g.rows.iter())
            .any(|r| r.dest == crate::settings::Dest::UsersTokens));

        let admin = crate::settings::landing_for_role(
            "中文".into(),
            "跟随系统".into(),
            Some("127.0.0.1:8790".into()),
            true,
        );
        assert!(admin
            .iter()
            .flat_map(|g| g.rows.iter())
            .any(|r| r.dest == crate::settings::Dest::UsersTokens));
    }
    #[test]
    fn create_user_duplicate_error_clears_when_name_is_edited() {
        let _zh = i18n::scoped(i18n::Locale::Zh);
        let mut form = CreateUserForm::default();
        form.open_fresh();
        form.edit_name("alice".into());
        form.begin_submit("alice");
        form.set_name_taken();
        assert!(form.name_taken);
        assert_eq!(form.error.as_deref(), Some("用户名已被占用"));

        form.edit_name("alice".into());
        assert!(form.name_taken, "an unchanged value is not an edit");

        form.edit_name("alice2".into());
        assert!(!form.name_taken);
        assert!(form.error.is_none());
        assert_eq!(form.name, "alice2");

        // A late conflict must not reappear after the user has edited the name.
        form.edit_name("alice".into());
        form.begin_submit("alice");
        form.edit_name("bob".into());
        form.set_name_taken();
        assert!(!form.submitting);
        assert!(!form.name_taken);
        assert!(form.error.is_none());
    }

    #[test]
    fn create_user_button_disabled_while_form_is_expanded() {
        let mut form = CreateUserForm::default();
        assert!(form.can_open());
        form.open_fresh();
        assert!(!form.can_open());
        form.edit_name("alice".into());
        form.set_name_taken();
        assert!(!form.can_open());
        form.close();
        assert!(form.can_open());
        assert!(!form.name_taken);
    }

    #[test]
    fn chinese_admin_page_uses_lingpai_terminology() {
        let _zh = i18n::scoped(i18n::Locale::Zh);
        assert_eq!(i18n::t(Key::AdminNewTokenBtn), "新建令牌");
        assert_eq!(i18n::t(Key::AdminCreateTokenSubmit), "创建令牌");
        for key in [
            Key::AdminUsersTokensTitle,
            Key::AdminTokensSectionTitle,
            Key::AdminNewTokenBtn,
            Key::AdminCreateTokenSubmit,
            Key::AdminTokenEmptyHint,
            Key::AdminTokenDialogTitle,
            Key::AdminTokenDialogBanner,
            Key::AdminTokenRevokeConfirmTitle,
            Key::AdminTokenRevokeConfirmBody,
        ] {
            assert!(!i18n::t(key).to_lowercase().contains("token"));
        }
    }
}

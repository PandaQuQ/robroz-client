//! 「我的令牌」 self-service page state (`contract-v0.4.10`).
//!
//! Reuses the token row, revoke confirmation and one-time plaintext dialog
//! from the admin page (`v049`). Nothing here holds a plaintext token except
//! the dialog, which is wiped when it closes.

use robroz_contract::UserToken;

use crate::cards::v049::{
    shows_revoke_button, CreateTokenForm, PlaintextTokenDialog, RevokeConfirmDialog,
};
use crate::i18n::Key;

/// What the client knows about the token it is signed in with.
/// Never contains the plaintext.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CurrentTokenHint {
    /// Last four characters, only when the configured token is a per-user
    /// token (`rbzu_…`). The env admin token is not a stored token.
    pub last4: Option<String>,
    /// Id of the current token when a stronger local check identified it:
    /// a token created in this session whose plaintext equals the
    /// configured token (compared locally, never displayed or logged).
    pub known_id: Option<String>,
}

/// Whether `tok` is the token this client is signed in with.
///
/// A known id decides exactly. Otherwise the list only exposes `last4`,
/// so a row whose `last4` equals the configured token's last four
/// characters is treated as current (conservative: a collision only adds
/// the disconnect warning).
pub fn is_current_token(tok: &UserToken, hint: &CurrentTokenHint) -> bool {
    if let Some(id) = hint.known_id.as_deref() {
        return id == tok.id;
    }
    match hint.last4.as_deref() {
        Some(last4) if !last4.is_empty() => tok.last4 == last4,
        _ => false,
    }
}

/// State of the 「我的令牌」 page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MyTokensPageState {
    pub tokens: Vec<UserToken>,
    pub loading: bool,
    pub loaded: bool,
    pub error: Option<String>,
    /// 403 `not_token_owner` on list or create: the caller has no user
    /// record (env admin token / open loopback without `local-admin`).
    pub unavailable: bool,
    pub create: CreateTokenForm,
    pub revoke_confirm: Option<RevokeConfirmDialog>,
    pub plaintext_dialog: Option<PlaintextTokenDialog>,
    pub current: CurrentTokenHint,
}

impl MyTokensPageState {
    pub fn reset_for_session(&mut self) {
        self.dismiss_plaintext();
        *self = Self::default();
    }

    pub fn on_loaded(&mut self, tokens: Vec<UserToken>) {
        self.tokens = tokens;
        self.loading = false;
        self.loaded = true;
        self.error = None;
        self.unavailable = false;
    }

    pub fn on_unavailable(&mut self) {
        self.loading = false;
        self.loaded = true;
        self.unavailable = true;
        self.error = None;
        self.create.close();
        self.revoke_confirm = None;
        self.dismiss_plaintext();
        self.tokens.clear();
    }

    pub fn on_created(&mut self, created: robroz_contract::CreatedUserToken) {
        self.create.close();
        let meta = created.meta.clone();
        self.tokens.retain(|t| t.id != meta.id);
        self.tokens.insert(0, meta);
        self.dismiss_plaintext();
        self.plaintext_dialog = Some(PlaintextTokenDialog::from_created(created));
    }

    /// 409 `token_limit_reached`: inline 「最多 20 个有效令牌」.
    pub fn on_limit_reached(&mut self) {
        self.create.submitting = false;
        self.create.open = true;
        self.create.error = Some(crate::i18n::t(Key::MyTokensLimitReached).to_string());
    }

    pub fn ask_revoke(&mut self, token_id: &str) {
        if let Some(tok) = self.tokens.iter().find(|t| t.id == token_id) {
            if shows_revoke_button(tok) {
                let mut dlg = RevokeConfirmDialog::from_token(tok);
                dlg.warn_current = is_current_token(tok, &self.current);
                self.revoke_confirm = Some(dlg);
            }
        }
    }

    pub fn cancel_revoke(&mut self) {
        self.revoke_confirm = None;
    }

    /// Whether the pending revoke targets the token this client uses.
    pub fn revoke_targets_current(&self) -> bool {
        let Some(dlg) = self.revoke_confirm.as_ref() else {
            return false;
        };
        self.tokens
            .iter()
            .find(|t| t.id == dlg.token_id)
            .is_some_and(|t| is_current_token(t, &self.current))
            || dlg.warn_current
    }

    pub fn dismiss_plaintext(&mut self) {
        if let Some(mut dlg) = self.plaintext_dialog.take() {
            dlg.wipe();
        }
    }

    /// Remember that a token created in this session is the one in use.
    pub fn note_created_is_current(&mut self, token_id: String) {
        self.current.known_id = Some(token_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tok(id: &str, last4: &str, revoked: bool) -> UserToken {
        UserToken {
            id: id.into(),
            user_id: "u-b".into(),
            label: Some("笔记本".into()),
            last4: last4.into(),
            created_at: "2026-12-28T09:15:00Z".into(),
            expires_at: None,
            last_used_at: None,
            revoked_at: revoked.then(|| "2026-12-29T00:00:00Z".to_string()),
        }
    }

    #[test]
    fn limit_reached_maps_to_inline_message() {
        let _zh = crate::i18n::scoped(crate::i18n::Locale::Zh);
        let mut s = MyTokensPageState::default();
        s.create.open = true;
        s.create.submitting = true;
        s.on_limit_reached();
        assert!(!s.create.submitting);
        assert!(s.create.open);
        assert_eq!(s.create.error.as_deref(), Some("最多 20 个有效令牌"));
    }

    #[test]
    fn revoking_current_token_warns_about_disconnect() {
        let mut s = MyTokensPageState::default();
        s.current.last4 = Some("9f2a".into());
        s.on_loaded(vec![tok("t1", "9f2a", false), tok("t2", "3c8e", false)]);
        s.ask_revoke("t1");
        let dlg = s.revoke_confirm.as_ref().unwrap();
        assert!(dlg.warn_current);
        assert!(s.revoke_targets_current());
        s.ask_revoke("t2");
        assert!(!s.revoke_confirm.as_ref().unwrap().warn_current);
        assert!(!s.revoke_targets_current());
    }

    #[test]
    fn known_current_id_overrides_last4_collision() {
        let mut s = MyTokensPageState::default();
        s.current.last4 = Some("9f2a".into());
        s.note_created_is_current("t2".into());
        s.on_loaded(vec![tok("t1", "9f2a", false), tok("t2", "9f2a", false)]);
        s.ask_revoke("t1");
        assert!(!s.revoke_confirm.as_ref().unwrap().warn_current);
        s.ask_revoke("t2");
        assert!(s.revoke_confirm.as_ref().unwrap().warn_current);
    }

    #[test]
    fn no_configured_user_token_never_marks_current() {
        let mut s = MyTokensPageState::default();
        s.on_loaded(vec![tok("t1", "9f2a", false)]);
        s.ask_revoke("t1");
        assert!(!s.revoke_confirm.as_ref().unwrap().warn_current);
    }

    #[test]
    fn not_token_owner_shows_unavailable_and_clears_list() {
        let mut s = MyTokensPageState::default();
        s.on_loaded(vec![tok("t1", "9f2a", false)]);
        s.create.open = true;
        s.on_unavailable();
        assert!(s.unavailable);
        assert!(s.tokens.is_empty());
        assert!(!s.create.open);
        assert!(s.error.is_none());
    }

    #[test]
    fn plaintext_cleared_when_dialog_closes() {
        let mut s = MyTokensPageState::default();
        let created = robroz_contract::CreatedUserToken {
            meta: tok("t9", "0001", false),
            token: "rbzu_FAKE_DO_NOT_USE_DEMO_0001".into(),
        };
        s.on_created(created);
        assert!(s.plaintext_dialog.is_some());
        s.dismiss_plaintext();
        assert!(s.plaintext_dialog.is_none());
        s.reset_for_session();
        assert!(s.plaintext_dialog.is_none());
    }
}

//! Wave 3 (`contract-v0.4.6`) pure UI state models:
//! - P2-1: `SecretRequestFormState` (in-chat secret request card; never retains plaintext after submit/cancel)
//! - P2-1: `McpProposalFormState` (in-chat custom MCP proposal card with explicit stdio confirmation)
//! - P2-2: `VoiceRecorderState` (mobile voice recording, timer formatting, clip validation, draft insertion)
//! - P2-2: `ApprovalDensityState` (compact approval card below 640px with per-card expand toggle)

use std::collections::HashMap;

use robroz_contract::{
    is_allowed_voice_mime, ApprovalCardDensity, McpProposalCard, McpSecretInput,
    VOICE_ATTACHMENT_MAX_BYTES, VOICE_DURATION_MAX_MS,
};

/// Viewport width threshold (in logical pixels) below which approval cards
/// default to `ApprovalCardDensity::Compact`.
pub const COMPACT_APPROVAL_BREAKPOINT_PX: f32 = 640.0;

/// Per-card form state for an in-chat `SecretRequestCard`.
/// Security invariant: `draft` is cleared immediately on submit or cancel and
/// is never logged or persisted in chat history.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SecretRequestFormState {
    pub draft: String,
    pub revealed: bool,
    pub submitting: bool,
    pub error: Option<String>,
}

impl SecretRequestFormState {
    /// True when the draft contains a non-empty secret and no request is in flight.
    pub fn can_submit(&self) -> bool {
        !self.submitting && !self.draft.trim().is_empty()
    }

    /// Clear the in-memory secret buffer immediately after submit or cancel.
    pub fn clear_secret(&mut self) {
        self.draft.clear();
        self.revealed = false;
        self.submitting = false;
        self.error = None;
    }
}

/// Per-card form state for an in-chat `McpProposalCard`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpProposalFormState {
    /// Secret values keyed by `McpProposalSecretSpec::name`.
    pub secrets: HashMap<String, String>,
    /// Explicit confirmation required when `proposal.transport == "stdio"`.
    /// Defaults to `false` (unchecked).
    pub approve_stdio_command: bool,
    /// Whether to attach the newly installed server to the current group.
    pub attach_to_group: bool,
    pub submitting: bool,
    pub error: Option<String>,
}

impl Default for McpProposalFormState {
    fn default() -> Self {
        Self {
            secrets: HashMap::new(),
            approve_stdio_command: false,
            attach_to_group: true,
            submitting: false,
            error: None,
        }
    }
}

impl McpProposalFormState {
    /// True when the proposal can be accepted:
    /// - not already submitting
    /// - if `transport == "stdio"`, user explicitly checked `approve_stdio_command`
    /// - every `required` secret spec has a non-empty value
    pub fn can_accept(&self, card: &McpProposalCard) -> bool {
        if self.submitting {
            return false;
        }
        if card.transport.eq_ignore_ascii_case("stdio") && !self.approve_stdio_command {
            return false;
        }
        for spec in &card.secret_specs {
            if spec.required {
                let val = self.secrets.get(&spec.name).map(|s| s.trim()).unwrap_or("");
                if val.is_empty() {
                    return false;
                }
            }
        }
        true
    }

    /// Build the `McpSecretInput` payload for `POST /api/mcp-proposals/{id}/accept`.
    pub fn build_secret_inputs(&self, card: &McpProposalCard) -> Option<Vec<McpSecretInput>> {
        if card.secret_specs.is_empty() {
            return None;
        }
        let mut out = Vec::new();
        for spec in &card.secret_specs {
            let val = self.secrets.get(&spec.name).map(|s| s.trim()).unwrap_or("");
            if !val.is_empty() {
                out.push(McpSecretInput {
                    name: spec.name.clone(),
                    placement: Some(spec.placement),
                    key: Some(Some(val.to_string())),
                });
            }
        }
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    }

    /// Clear all entered secret values after accept or dismiss.
    pub fn clear_secrets(&mut self) {
        self.secrets.clear();
        self.submitting = false;
        self.error = None;
    }
}

/// Recording & transcription lifecycle for P2-2 mobile voice input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoicePhase {
    Idle,
    Recording { elapsed_ms: u32 },
    Transcribing,
}

impl Default for VoicePhase {
    fn default() -> Self {
        Self::Idle
    }
}

/// Validation failure before uploading a voice clip to `/api/groups/{id}/voice/transcribe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceClipError {
    UnsupportedMime,
    TooLarge,
    TooLong,
}

impl VoiceClipError {
    pub fn code(self) -> &'static str {
        match self {
            Self::UnsupportedMime => "unsupported_audio_type",
            Self::TooLarge => "audio_too_large",
            Self::TooLong => "audio_too_long",
        }
    }
}

/// Composer voice input state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VoiceRecorderState {
    pub phase: VoicePhase,
    pub error: Option<String>,
}

impl VoiceRecorderState {
    pub fn is_idle(&self) -> bool {
        matches!(self.phase, VoicePhase::Idle)
    }

    pub fn start_recording(&mut self) {
        self.phase = VoicePhase::Recording { elapsed_ms: 0 };
        self.error = None;
    }

    pub fn tick_recording(&mut self, elapsed_ms: u32) {
        if matches!(self.phase, VoicePhase::Recording { .. }) {
            self.phase = VoicePhase::Recording {
                elapsed_ms: elapsed_ms.min(VOICE_DURATION_MAX_MS),
            };
        }
    }

    pub fn begin_transcribing(&mut self) {
        self.phase = VoicePhase::Transcribing;
        self.error = None;
    }

    pub fn finish_ok(&mut self) {
        self.phase = VoicePhase::Idle;
        self.error = None;
    }

    pub fn finish_err(&mut self, msg: impl Into<String>) {
        self.phase = VoicePhase::Idle;
        self.error = Some(msg.into());
    }

    pub fn cancel(&mut self) {
        self.phase = VoicePhase::Idle;
        self.error = None;
    }
}

/// Format elapsed recording time against the 5-minute ceiling (`MM:SS / 05:00`).
pub fn format_voice_timer(elapsed_ms: u32) -> String {
    let clamped = elapsed_ms.min(VOICE_DURATION_MAX_MS);
    let secs = clamped / 1000;
    let mins = secs / 60;
    let rem = secs % 60;
    let max_secs = VOICE_DURATION_MAX_MS / 1000;
    let max_mins = max_secs / 60;
    let max_rem = max_secs % 60;
    format!("{mins:02}:{rem:02} / {max_mins:02}:{max_rem:02}")
}

/// Validate a voice clip against `contract-v0.4.6` limits before uploading.
pub fn validate_voice_clip(
    mime: &str,
    size_bytes: usize,
    duration_ms: Option<u32>,
) -> Result<(), VoiceClipError> {
    if !is_allowed_voice_mime(mime) {
        return Err(VoiceClipError::UnsupportedMime);
    }
    if size_bytes > VOICE_ATTACHMENT_MAX_BYTES {
        return Err(VoiceClipError::TooLarge);
    }
    if let Some(ms) = duration_ms {
        if ms > VOICE_DURATION_MAX_MS {
            return Err(VoiceClipError::TooLong);
        }
    }
    Ok(())
}

/// Append a transcribed voice snippet into the existing composer draft without
/// auto-sending and without overwriting what the user already typed.
pub fn append_transcript_to_draft(current_draft: &str, transcript: &str) -> String {
    let clean = transcript.trim();
    if clean.is_empty() {
        return current_draft.to_string();
    }
    let existing = current_draft.trim_end();
    if existing.is_empty() {
        clean.to_string()
    } else {
        format!("{existing} {clean}")
    }
}

/// Tracks per-approval-card density overrides (P2-2 compact approval cards).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApprovalDensityState {
    overrides: HashMap<String, ApprovalCardDensity>,
}

impl ApprovalDensityState {
    /// Effective density for `approval_id` at `viewport_width`:
    /// defaults to `Compact` below `640px` and `Expanded` at `>= 640px`.
    pub fn density_for(&self, approval_id: &str, viewport_width: f32) -> ApprovalCardDensity {
        if let Some(d) = self.overrides.get(approval_id) {
            return *d;
        }
        if viewport_width < COMPACT_APPROVAL_BREAKPOINT_PX {
            ApprovalCardDensity::Compact
        } else {
            ApprovalCardDensity::Expanded
        }
    }

    /// Flip between `Compact` and `Expanded` for a single approval card.
    pub fn toggle(&mut self, approval_id: &str, viewport_width: f32) -> ApprovalCardDensity {
        let next = match self.density_for(approval_id, viewport_width) {
            ApprovalCardDensity::Compact => ApprovalCardDensity::Expanded,
            ApprovalCardDensity::Expanded => ApprovalCardDensity::Compact,
        };
        self.overrides.insert(approval_id.to_string(), next);
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use robroz_contract::{McpProposalSecretSpec, McpProposalStatus, McpSecretIn};

    fn sample_mcp_proposal(transport: &str, required_secret: bool) -> McpProposalCard {
        McpProposalCard {
            id: "mp-1".into(),
            group_id: "g-1".into(),
            bot_id: "b-1".into(),
            bot_name: "Helper".into(),
            name: "Local Tool".into(),
            transport: transport.into(),
            command: if transport == "stdio" {
                Some("npx".into())
            } else {
                None
            },
            args: if transport == "stdio" {
                Some(vec!["-y".into(), "demo-mcp".into()])
            } else {
                None
            },
            url: if transport == "http" {
                Some("https://example.com/mcp".into())
            } else {
                None
            },
            secret_specs: if required_secret {
                vec![McpProposalSecretSpec {
                    name: "API_TOKEN".into(),
                    placement: McpSecretIn::Env,
                    required: true,
                    description: Some("Service token".into()),
                }]
            } else {
                vec![]
            },
            summary: Some("Demo server".into()),
            status: McpProposalStatus::Pending,
            server_id: None,
            owner_user_id: None,
            owner_name: None,
            created_at: "2026-12-24T21:00:00Z".into(),
            answered_at: None,
        }
    }

    #[test]
    fn secret_form_disables_empty_and_clears_plaintext() {
        let mut form = SecretRequestFormState::default();
        assert!(!form.can_submit());
        form.draft = "   ".into();
        assert!(!form.can_submit());
        form.draft = "sk-test-1234".into();
        assert!(form.can_submit());
        form.revealed = true;
        form.clear_secret();
        assert!(form.draft.is_empty());
        assert!(!form.revealed);
        assert!(!form.can_submit());
    }

    #[test]
    fn mcp_proposal_requires_stdio_confirm_and_required_secrets() {
        let card = sample_mcp_proposal("stdio", true);
        let mut form = McpProposalFormState::default();
        assert!(!form.can_accept(&card));
        form.secrets.insert("API_TOKEN".into(), "tok-9999".into());
        // Still blocked until stdio confirmation is explicitly checked.
        assert!(!form.can_accept(&card));
        form.approve_stdio_command = true;
        assert!(form.can_accept(&card));

        let inputs = form.build_secret_inputs(&card).unwrap();
        assert_eq!(inputs.len(), 1);
        assert_eq!(inputs[0].name, "API_TOKEN");

        let http_card = sample_mcp_proposal("http", false);
        let http_form = McpProposalFormState::default();
        assert!(http_form.can_accept(&http_card));
    }

    #[test]
    fn voice_timer_validation_and_draft_append() {
        assert_eq!(format_voice_timer(12_000), "00:12 / 05:00");
        assert_eq!(format_voice_timer(999_999), "05:00 / 05:00");

        assert!(validate_voice_clip("audio/webm; codecs=opus", 1024, Some(10_000)).is_ok());
        assert_eq!(
            validate_voice_clip("video/mp4", 1024, Some(10_000)),
            Err(VoiceClipError::UnsupportedMime)
        );
        assert_eq!(
            validate_voice_clip("audio/wav", VOICE_ATTACHMENT_MAX_BYTES + 1, Some(10_000)),
            Err(VoiceClipError::TooLarge)
        );
        assert_eq!(
            validate_voice_clip("audio/wav", 1024, Some(VOICE_DURATION_MAX_MS + 1)),
            Err(VoiceClipError::TooLong)
        );

        assert_eq!(append_transcript_to_draft("", "hello world"), "hello world");
        assert_eq!(
            append_transcript_to_draft("existing draft", "more words"),
            "existing draft more words"
        );
        assert_eq!(append_transcript_to_draft("keep me", "   "), "keep me");
    }

    #[test]
    fn approval_density_defaults_compact_below_640_and_toggles() {
        let mut st = ApprovalDensityState::default();
        assert_eq!(st.density_for("a1", 390.0), ApprovalCardDensity::Compact);
        assert_eq!(st.density_for("a1", 800.0), ApprovalCardDensity::Expanded);
        assert_eq!(st.toggle("a1", 390.0), ApprovalCardDensity::Expanded);
        assert_eq!(st.density_for("a1", 390.0), ApprovalCardDensity::Expanded);
        assert_eq!(st.toggle("a1", 390.0), ApprovalCardDensity::Compact);
    }
}

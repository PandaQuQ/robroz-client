//! Group protocol status view models & pure display helpers (P1-3).
//!
//! Consumes `GET /api/groups/{id}/protocol-status` and
//! `PATCH /api/groups/{id}/leader` (robroz#266) without touching DM rooms.

use robroz_contract::{GroupMemberBro, GroupMembers};
use serde::{Deserialize, Serialize};

use crate::i18n::Key;

/// Per-participant read-cursor and execution state from
/// `GET /api/groups/{id}/protocol-status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticipantStatusRow {
    pub role: String,
    pub state: String,
    pub read_seq: u64,
    pub head_seq: u64,
    pub unread_count: u64,
    pub last_turn_seq: Option<u64>,
}

/// Shared room protocol status snapshot from `GET /api/groups/{id}/protocol-status`
/// and `PATCH /api/groups/{id}/leader`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupProtocolStatusView {
    pub group_id: String,
    pub leader_bot_id: Option<String>,
    pub head_seq: u64,
    pub participants: Vec<ParticipantStatusRow>,
    pub compact: String,
}

/// Request body for `PATCH /api/groups/{id}/leader`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetGroupLeaderRequest {
    pub leader_bot_id: Option<String>,
}

/// Visual tone for a participant's state dot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticipantTone {
    Running,
    Blocked,
    Idle,
    Dormant,
}

/// Map a backend participant state string to its visual dot tone.
pub fn state_tone(state: &str) -> ParticipantTone {
    match state.trim().to_ascii_lowercase().as_str() {
        "running" | "active" => ParticipantTone::Running,
        "blocked" => ParticipantTone::Blocked,
        "dormant" => ParticipantTone::Dormant,
        _ => ParticipantTone::Idle,
    }
}

/// Map a backend participant state string to its localized short label key.
pub fn state_label_key(state: &str) -> Key {
    match state_tone(state) {
        ParticipantTone::Running => Key::ParticipantStateRunning,
        ParticipantTone::Blocked => Key::ParticipantStateBlocked,
        ParticipantTone::Idle => Key::ParticipantStateIdle,
        ParticipantTone::Dormant => Key::ParticipantStateDormant,
    }
}

/// Return the group's bros ordered with the current leader pinned first,
/// preserving original order for all other bros.
pub fn ordered_bros<'a>(
    members: &'a GroupMembers,
    status: Option<&GroupProtocolStatusView>,
) -> Vec<&'a GroupMemberBro> {
    let leader = status.and_then(|s| s.leader_bot_id.as_deref());
    let mut out: Vec<&'a GroupMemberBro> = Vec::with_capacity(members.bros.len());
    if let Some(lid) = leader {
        for b in &members.bros {
            if b.bot_id == lid {
                out.push(b);
            }
        }
    }
    for b in &members.bros {
        if leader != Some(b.bot_id.as_str()) {
            out.push(b);
        }
    }
    out
}

/// Find the matching participant row for a bro (`participants[].role == bro.bot_id`).
pub fn participant_for<'a>(
    status: Option<&'a GroupProtocolStatusView>,
    bot_id: &str,
) -> Option<&'a ParticipantStatusRow> {
    status?.participants.iter().find(|p| p.role == bot_id)
}

/// Format the monotonic watermark (`readSeq / headSeq`), or `no_watermark` when `headSeq == 0`.
pub fn watermark_text(head_seq: u64, read_seq: u64, no_watermark: &str) -> String {
    if head_seq == 0 {
        no_watermark.to_string()
    } else {
        format!("{read_seq} / {head_seq}")
    }
}

/// Resolve the top routing summary line for a group's members panel.
pub fn leader_summary(
    members: &GroupMembers,
    status: Option<&GroupProtocolStatusView>,
    prefix: &str,
    suffix: &str,
    no_leader: &str,
) -> String {
    let Some(lid) = status.and_then(|s| s.leader_bot_id.as_deref()) else {
        return no_leader.to_string();
    };
    let name = members
        .bros
        .iter()
        .find(|b| b.bot_id == lid)
        .map(|b| b.name.as_str())
        .unwrap_or(lid);
    format!("{prefix}{name}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use robroz_contract::GroupMemberUser;

    fn sample_members() -> GroupMembers {
        GroupMembers {
            group_id: "g1".into(),
            created_by: Some("u1".into()),
            bros: vec![
                GroupMemberBro {
                    bot_id: "b1".into(),
                    name: "Frontend".into(),
                    owner_user_id: Some("u1".into()),
                    owner_name: Some("Panda".into()),
                },
                GroupMemberBro {
                    bot_id: "b2".into(),
                    name: "PM".into(),
                    owner_user_id: Some("u1".into()),
                    owner_name: Some("Panda".into()),
                },
            ],
            users: vec![GroupMemberUser {
                user_id: "u1".into(),
                name: Some("Panda".into()),
                creator: true,
                bro_ids: vec!["b1".into(), "b2".into()],
            }],
        }
    }

    #[test]
    fn deserializes_camel_case_host_payload() {
        let json = r#"{
            "groupId": "g1",
            "leaderBotId": "b2",
            "headSeq": 42,
            "participants": [
                {
                    "role": "b2",
                    "state": "running",
                    "readSeq": 42,
                    "headSeq": 42,
                    "unreadCount": 0,
                    "lastTurnSeq": 40
                },
                {
                    "role": "b1",
                    "state": "blocked",
                    "readSeq": 38,
                    "headSeq": 42,
                    "unreadCount": 4,
                    "lastTurnSeq": null
                }
            ],
            "compact": "b2:42/42 b1:38/42"
        }"#;
        let parsed: GroupProtocolStatusView = serde_json::from_str(json).expect("parse view");
        assert_eq!(parsed.group_id, "g1");
        assert_eq!(parsed.leader_bot_id.as_deref(), Some("b2"));
        assert_eq!(parsed.head_seq, 42);
        assert_eq!(parsed.participants.len(), 2);
        assert_eq!(parsed.participants[1].unread_count, 4);
    }

    #[test]
    fn leader_is_pinned_first_and_summary_uses_leader_name() {
        let members = sample_members();
        let status = GroupProtocolStatusView {
            group_id: "g1".into(),
            leader_bot_id: Some("b2".into()),
            head_seq: 10,
            participants: vec![],
            compact: String::new(),
        };
        let ordered = ordered_bros(&members, Some(&status));
        assert_eq!(
            ordered
                .iter()
                .map(|b| b.bot_id.as_str())
                .collect::<Vec<_>>(),
            vec!["b2", "b1"]
        );
        assert_eq!(
            leader_summary(
                &members,
                Some(&status),
                "未 @ 时默认由「",
                "」响应",
                "未指定群主"
            ),
            "未 @ 时默认由「PM」响应"
        );
        assert_eq!(
            leader_summary(&members, None, "未 @ 时默认由「", "」响应", "未指定群主"),
            "未指定群主"
        );
    }

    #[test]
    fn watermark_and_state_tone_match_ui_spec() {
        assert_eq!(watermark_text(0, 0, "暂无水位"), "暂无水位");
        assert_eq!(watermark_text(12, 9, "暂无水位"), "9 / 12");
        assert_eq!(state_tone("running"), ParticipantTone::Running);
        assert_eq!(state_tone("active"), ParticipantTone::Running);
        assert_eq!(state_tone("blocked"), ParticipantTone::Blocked);
        assert_eq!(state_tone("idle"), ParticipantTone::Idle);
        assert_eq!(state_tone("dormant"), ParticipantTone::Dormant);
    }
}

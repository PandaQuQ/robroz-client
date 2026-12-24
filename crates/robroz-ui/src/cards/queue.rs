//! v0.3 (#227) busy-time queue capsule row.
//!
//! Renders `Event::Queue` as a single neutral capsule:
//! - `queued`: `{botName} 排队中 · 第 {position} 位` + 「撤销」 button
//! - `dequeued`: `已交给 {botName} 处理` (clickable to jump to `taskId`)
//! - `removed`: `已撤销排队`
//! - `unknown`: `排队状态更新`

use chrono::TimeZone;
use robroz_contract::{Event, QueuedMessageState};

use super::status::clock_in;

/// Notice shown when `POST /api/groups/{id}/say` with `appendToTaskId` fails
/// with `409 append_target_closed`.
pub const APPEND_CLOSED_NOTICE: &str = "该任务已结束，改为新消息发送或重新选择";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueRow {
    /// `queue:{messageId}`; the feed updates the row in place by it.
    pub id: String,
    pub bot_id: String,
    pub bot_name: String,
    pub message_id: String,
    pub state: QueuedMessageState,
    pub position: Option<u32>,
    pub task_id: Option<String>,
    /// `createdAt`, unix seconds.
    pub created_at: i64,
    /// `resolvedAt` once dequeued or removed, unix seconds.
    pub resolved_at: Option<i64>,
}

fn unix(iso: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(iso)
        .ok()
        .map(|t| t.timestamp())
}

impl QueueRow {
    /// Build from `Event::Queue`; returns `None` for any other variant.
    pub fn from_event(event: &Event) -> Option<Self> {
        let Event::Queue {
            id,
            bot_id,
            bot_name,
            message_id,
            state,
            position,
            task_id,
            created_at,
            resolved_at,
            ..
        } = event
        else {
            return None;
        };
        Some(Self {
            id: id.clone(),
            bot_id: bot_id.clone(),
            bot_name: bot_name.clone(),
            message_id: message_id.clone(),
            state: *state,
            position: *position,
            task_id: task_id.clone(),
            created_at: unix(created_at).unwrap_or(0),
            resolved_at: resolved_at.as_deref().and_then(unix),
        })
    }

    pub fn text(&self) -> String {
        match self.state {
            QueuedMessageState::Queued => match self.position {
                Some(pos) => format!("{} 排队中 · 第 {} 位", self.bot_name, pos),
                None => format!("{} 排队中", self.bot_name),
            },
            QueuedMessageState::Dequeued => format!("已交给 {} 处理", self.bot_name),
            QueuedMessageState::Removed => "已撤销排队".to_string(),
            QueuedMessageState::Unknown => "排队状态更新".to_string(),
        }
    }

    pub fn can_remove(&self) -> bool {
        self.state == QueuedMessageState::Queued
    }

    pub fn jump_task_id(&self) -> Option<&str> {
        if self.state == QueuedMessageState::Dequeued {
            self.task_id.as_deref().filter(|id| !id.is_empty())
        } else {
            None
        }
    }

    pub fn time<Tz: TimeZone>(&self, tz: &Tz) -> Option<String>
    where
        Tz::Offset: std::fmt::Display,
    {
        let at = match self.state {
            QueuedMessageState::Queued => self.created_at,
            QueuedMessageState::Dequeued
            | QueuedMessageState::Removed
            | QueuedMessageState::Unknown => self.resolved_at.unwrap_or(self.created_at),
        };
        Some(clock_in(at, tz)).filter(|t| !t.is_empty())
    }
}

/// Reply-bar label shown above the composer when appending to an active task.
pub fn append_bar_label(bot_name: &str) -> String {
    format!("追加到 {bot_name} 当前任务")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue_event(
        state: QueuedMessageState,
        position: Option<u32>,
        task_id: Option<&str>,
    ) -> Event {
        Event::Queue {
            id: "queue:m1".into(),
            bot_id: "b1".into(),
            bot_name: "文档哥".into(),
            message_id: "m1".into(),
            state,
            position,
            task_id: task_id.map(str::to_string),
            created_at: "2026-12-24T12:00:00Z".into(),
            updated_at: "2026-12-24T12:00:05Z".into(),
            resolved_at: None,
        }
    }

    #[test]
    fn queued_state_shows_position_and_allows_remove() {
        let q = QueueRow::from_event(&queue_event(QueuedMessageState::Queued, Some(2), None))
            .expect("queue row");
        assert_eq!(q.text(), "文档哥 排队中 · 第 2 位");
        assert!(q.can_remove());
        assert_eq!(q.jump_task_id(), None);
    }

    #[test]
    fn dequeued_state_shows_handoff_and_jump_target() {
        let q = QueueRow::from_event(&queue_event(
            QueuedMessageState::Dequeued,
            None,
            Some("task-42"),
        ))
        .expect("queue row");
        assert_eq!(q.text(), "已交给 文档哥 处理");
        assert!(!q.can_remove());
        assert_eq!(q.jump_task_id(), Some("task-42"));
    }

    #[test]
    fn removed_and_unknown_states_are_neutral() {
        let rem =
            QueueRow::from_event(&queue_event(QueuedMessageState::Removed, None, None)).unwrap();
        assert_eq!(rem.text(), "已撤销排队");
        assert!(!rem.can_remove());

        let unk =
            QueueRow::from_event(&queue_event(QueuedMessageState::Unknown, None, None)).unwrap();
        assert_eq!(unk.text(), "排队状态更新");
        assert!(!unk.can_remove());
    }

    #[test]
    fn append_bar_copy_matches_spec() {
        assert_eq!(append_bar_label("文档哥"), "追加到 文档哥 当前任务");
        assert_eq!(
            APPEND_CLOSED_NOTICE,
            "该任务已结束，改为新消息发送或重新选择"
        );
    }
}

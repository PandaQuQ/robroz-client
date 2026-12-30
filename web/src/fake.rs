//! Offline demo data for the web client (`?demo=1`, `?demo=connect`, etc.).
//!
//! Uses only fake token `rbzu_FAKE_WEB_DEMO_TOKEN` and synthetic group/task data.

use robroz_ui::cards::{ActionKind, ApprovalCard, ApprovalState};

use crate::protocol::GroupSummary;

pub const FAKE_TOKEN: &str = "rbzu_FAKE_WEB_DEMO_TOKEN";
pub const FAKE_HOST: &str = "https://host.example.invalid";

/// One item rendered in the web chat stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedItem {
    UserMessage {
        id: String,
        sender: String,
        text: String,
        time: String,
    },
    BotMessage {
        id: String,
        bot: String,
        text: String,
        time: String,
    },
    TaskCard {
        id: String,
        bot: String,
        title: String,
        status: TaskStatus,
        detail: String,
        elapsed: String,
    },
    Approval(ApprovalCard),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskStatus {
    Queued,
    Running,
    AwaitingApproval,
    Done,
    Failed,
}

pub fn demo_groups() -> Vec<GroupSummary> {
    vec![
        GroupSummary {
            id: String::from("g-launch"),
            name: String::from("Product Launch"),
            dm: false,
            unread: 2,
        },
        GroupSummary {
            id: String::from("dm-ada"),
            name: String::from("Ada"),
            dm: true,
            unread: 0,
        },
        GroupSummary {
            id: String::from("g-design"),
            name: String::from("Design Review"),
            dm: false,
            unread: 1,
        },
    ]
}

pub fn demo_feed(group_id: &str) -> Vec<FeedItem> {
    match group_id {
        "dm-ada" => vec![
            FeedItem::UserMessage {
                id: String::from("m-dm-1"),
                sender: String::from("Me"),
                text: String::from("Summarize open PRs for robroz-client."),
                time: String::from("09:12"),
            },
            FeedItem::BotMessage {
                id: String::from("m-dm-2"),
                bot: String::from("Ada"),
                text: String::from("All phase-2 delegation PRs are merged. Next up: web client and robroz-skin-web."),
                time: String::from("09:12"),
            },
        ],
        "g-design" => vec![FeedItem::BotMessage {
            id: String::from("m-des-1"),
            bot: String::from("Bea"),
            text: String::from("Web skin contrast ratios are verified >= 4.5:1 in both Light and Dark."),
            time: String::from("09:30"),
        }],
        _ => vec![
            FeedItem::UserMessage {
                id: String::from("m-1"),
                sender: String::from("Me"),
                text: String::from("@Ada run the staging preflight check and prepare release notes."),
                time: String::from("09:41"),
            },
            FeedItem::TaskCard {
                id: String::from("t-1"),
                bot: String::from("Ada"),
                title: String::from("Staging preflight & release notes"),
                status: TaskStatus::AwaitingApproval,
                detail: String::from("Checked 6 CI jobs, ready to execute deploy/preflight.sh."),
                elapsed: String::from("12s"),
            },
            FeedItem::Approval(ApprovalCard {
                id: String::from("apr-demo-1"),
                bot: String::from("Ada"),
                kind: ActionKind::Call,
                summary: String::from("Run deploy/preflight.sh against staging"),
                path: Some(String::from("deploy/preflight.sh")),
                state: ApprovalState::Pending,
                mcp_server: Some(String::from("ops")),
                mcp_tool: Some(String::from("run_preflight")),
                reason: None,
                reason_code: None,
                owner_id: Some(String::from("u-me")),
                owner_name: Some(String::from("Me")),
                task_id: Some(String::from("t-1")),
            }),
        ],
    }
}

//! Offline demo data for the web client (`?demo=1`, `?demo=connect`, etc.).
//!
//! Uses only fake token `rbzu_FAKE_WEB_DEMO_TOKEN` and synthetic group/task data.
//! Demo content follows the UI language so the zh screenshots read in Chinese.

use robroz_ui::cards::{ActionKind, ApprovalCard, ApprovalState};
use robroz_ui::i18n::Locale;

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
    /// Choice, approval, draft or confirm card, drawn by `robroz_ui::view::card`.
    Card(robroz_ui::cards::Card),
    /// v0.4.14 gallery or option board.
    Component(robroz_ui::cards::v0414::ComponentCard),
}

impl FeedItem {
    pub fn approval(card: ApprovalCard) -> Self {
        FeedItem::Card(robroz_ui::cards::Card::Approval(card))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskStatus {
    Queued,
    Running,
    AwaitingApproval,
    Done,
    Failed,
}

fn pick(locale: Locale, zh: &str, en: &str) -> String {
    match locale {
        Locale::Zh => zh.to_owned(),
        Locale::En => en.to_owned(),
    }
}

/// The demo user's display name.
pub fn me_name(locale: Locale) -> String {
    pick(locale, "我", "Me")
}

/// Composer text pre-filled for the `?demo=send` / `?demo=sent` shots.
pub fn demo_composer(locale: Locale) -> String {
    pick(
        locale,
        "@Ada 检查网页构建并汇报状态",
        "@Ada verify the web bundle and report status",
    )
}

pub fn demo_groups(locale: Locale) -> Vec<GroupSummary> {
    vec![
        GroupSummary {
            id: String::from("g-launch"),
            name: pick(locale, "产品发布", "Product Launch"),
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
            name: pick(locale, "设计评审", "Design Review"),
            dm: false,
            unread: 1,
        },
    ]
}

pub fn demo_feed(group_id: &str, locale: Locale) -> Vec<FeedItem> {
    let me = me_name(locale);
    match group_id {
        "dm-ada" => vec![
            FeedItem::UserMessage {
                id: String::from("m-dm-1"),
                sender: me,
                text: pick(
                    locale,
                    "总结一下 robroz-client 还没合并的 PR。",
                    "Summarize open PRs for robroz-client.",
                ),
                time: String::from("09:12"),
            },
            FeedItem::BotMessage {
                id: String::from("m-dm-2"),
                bot: String::from("Ada"),
                text: pick(
                    locale,
                    "第二阶段委派相关的 PR 都已合并。接下来是网页客户端和 robroz-skin-web。",
                    "All phase-2 delegation PRs are merged. Next up: web client and robroz-skin-web.",
                ),
                time: String::from("09:12"),
            },
        ],
        "g-design" => vec![FeedItem::BotMessage {
            id: String::from("m-des-1"),
            bot: String::from("Bea"),
            text: pick(
                locale,
                "网页皮肤的对比度已在浅色和深色下验证，均不低于 4.5:1。",
                "Web skin contrast ratios are verified >= 4.5:1 in both Light and Dark.",
            ),
            time: String::from("09:30"),
        }],
        _ => vec![
            FeedItem::UserMessage {
                id: String::from("m-1"),
                sender: me.clone(),
                text: pick(
                    locale,
                    "@Ada 跑一遍预发布环境检查，并准备发布说明。",
                    "@Ada run the staging preflight check and prepare release notes.",
                ),
                time: String::from("09:41"),
            },
            FeedItem::TaskCard {
                id: String::from("t-1"),
                bot: String::from("Ada"),
                title: pick(
                    locale,
                    "预发布检查与发布说明",
                    "Staging preflight & release notes",
                ),
                status: TaskStatus::AwaitingApproval,
                detail: pick(
                    locale,
                    "已检查 6 个 CI 任务，准备执行 deploy/preflight.sh。",
                    "Checked 6 CI jobs, ready to execute deploy/preflight.sh.",
                ),
                elapsed: String::from("12s"),
            },
            FeedItem::approval(ApprovalCard {
                id: String::from("apr-demo-1"),
                bot: String::from("Ada"),
                kind: ActionKind::Call,
                summary: pick(
                    locale,
                    "在预发布环境运行 deploy/preflight.sh",
                    "Run deploy/preflight.sh against staging",
                ),
                path: Some(String::from("deploy/preflight.sh")),
                state: ApprovalState::Pending,
                mcp_server: Some(String::from("ops")),
                mcp_tool: Some(String::from("run_preflight")),
                reason: None,
                reason_code: None,
                owner_id: Some(String::from("u-me")),
                owner_name: Some(me.clone()),
                task_id: Some(String::from("t-1")),
            }),
        ],
    }
}

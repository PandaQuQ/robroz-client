//! robroz shared UI layer.
//!
//! - [`avatar`]: bro avatar shapes, palette and the id-based default,
//!   shared by the desktop and mobile clients.
//! - [`cards`]: view models and pure rules for the phase-1 cards (`choice`,
//!   `approval`, `draft`) and the routines list (UI SPEC §4–§8).
//! - [`conversations`]: the IM conversation list (groups and bro DMs,
//!   unread counts, previews), as pure data.
//! - [`theme`]: the skin struct every component reads; the default solid
//!   skin is filled from `robroz-tokens`.
//! - [`view`]: iced widgets for the above. They emit [`view::Action`] and
//!   never do I/O, so the same layer can later run in a web build.

pub mod avatar;
#[cfg(feature = "gui")]
pub mod avatar_view;
pub mod cards;
#[cfg(feature = "gui")]
mod content_height;
pub mod conversations;
#[cfg(feature = "gui")]
pub mod disabled_button;
pub mod home;
pub mod i18n;
#[cfg(feature = "gui")]
pub mod icons;
#[cfg(feature = "gui")]
mod paused_row;
#[cfg(feature = "gui")]
mod press_visual;
pub mod process;
pub mod protocol_status;
pub mod runs;
pub mod settings;
pub mod storage;
pub mod theme;
#[cfg(feature = "gui")]
pub mod view;
#[cfg(feature = "gui")]
mod widgets;

pub use theme::{Mode, Skin, SkinId, CHAT_COMPACT_WIDTH};
#[cfg(feature = "gui")]
pub use view::Action;

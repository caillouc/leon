//! Leon's application services.
//!
//! The core owns the application state and is its only writer. It applies
//! [`Intent`]s from the UI and events from the CLIs, persists what must
//! survive a restart, and publishes [`Snapshot`]s the UI renders.
//!
//! Must not: know a concrete CLI, git, HTTP or database library, or the UI
//! framework. Runs on tokio (P8).

mod agents;
mod app;
mod asked;
mod baseline;
mod cli_update;
mod doctor;
mod editor;
mod events;
pub mod files;
mod folders;
mod fresh;
mod given;
mod held;
mod hosts;
mod idle;
mod intent;
pub mod ipc;
mod jobs;
mod latest;
mod link_list;
mod links;
mod login;
mod model_pick;
mod models;
mod names;
pub mod perf;
pub mod ports;
pub mod programs;
mod remember;
mod repo;
mod repositories;
mod reviewed;
mod settings;
mod snapshot;
mod state;
mod stats;
mod todos;
mod tools;
mod touched;
mod update;
mod usage;
mod waiting;
mod workspaces;

pub use app::{CoreHandle, Detached, Ports, detached, start};
pub use baseline::{Baseline, announce};
pub use doctor::About;
pub use given::{Budget, MAP_LINES, budget};
pub use intent::{Intent, MemberChange};
pub use latest::latest_models;
pub use model_pick::settings_for_agent;
pub use snapshot::{
    Acting, Checkout, Cloning, ConversationView, Detail, FlowView, GitView, KnownText, Leon, Login,
    Notification, PrDiff, Question, Snapshot, Subagents, TranscriptView,
};
pub use stats::project_stats;
pub use touched::Touch;

#[cfg(test)]
mod tests;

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
mod doctor;
mod editor;
mod events;
mod folders;
mod fresh;
mod held;
mod hosts;
mod idle;
mod intent;
pub mod ipc;
mod jobs;
mod latest;
mod link_list;
mod links;
mod model_pick;
mod models;
pub mod ports;
pub mod programs;
mod repo;
mod repositories;
mod reviewed;
mod settings;
mod snapshot;
mod state;
mod todos;
mod tools;
mod update;
mod usage;
mod waiting;

pub use app::{CoreHandle, Detached, Ports, detached, start};
pub use doctor::About;
pub use intent::Intent;
pub use latest::latest_models;
pub use model_pick::settings_for_agent;
pub use snapshot::{
    Acting, Cloning, ConversationView, Detail, FlowView, GitView, Leon, Notification, PrDiff,
    Question, Snapshot, Subagents, TranscriptView,
};

#[cfg(test)]
mod tests;

//! Pure types and rules shared by every Leon crate.
//!
//! Must not: do I/O, use async, or depend on a framework. Words follow the
//! glossary in `AGENTS.md`.

mod account;
mod agent_file;
mod asked;
mod backend;
mod cli_update;
mod connectors;
mod date;
mod diff;
mod doctor;
mod flow;
mod frontmatter;
mod github;
mod host;
mod known;
mod limits;
mod mcp;
mod merge_rail;
mod noted;
mod path_part;
mod plan;
mod profile;
mod project;
mod review;
mod reviewed;
mod rewind;
mod settings;
mod shortcuts;
mod sprint;
mod stats;
mod todo;
mod tool_runs;
mod transcript;
mod unified_diff;
mod update;
mod workspace;

pub use account::{Account, LoginSaid, Logins, TokenSource, hide_secrets, server_name};
pub use agent_file::{Capability, capabilities, cli_for_model, full_cli_order};
pub use asked::{AskedQuestion, NOT_SURE, QuestionAnswer, answers_message};
pub use backend::BackendKind;
pub use cli_update::{CliAction, CliUpdate};
pub use connectors::{
    CliConnectors, Connector, ConnectorKind, ConnectorRow, ConnectorState, connector_key,
    connector_table,
};
pub use date::{Day, unix_ms};
pub use diff::{
    DiffLine, FileDiff, FileStatus, FoldPattern, Hunk, LineKind, fold_reason, in_review_order,
};
pub use doctor::{DoctorCheck, DoctorSection, Health, version_check, version_in, version_word};
pub use flow::{
    ARCHIVE_KEPT_DAYS, ARCHIVE_KEPT_MS, Attention, Conversation, ConversationId,
    ConversationSettings, Flow, FlowId, Status,
};
pub use frontmatter::frontmatter;
pub use github::{
    BoardOption, Check, CheckState, Comment, GhKind, GhRef, Issue, Label, PrState, PullRequest,
    ReviewThread, by_repo, issues_by_status, prs_by_repo, repo_name,
};
pub use host::{
    Host, Repository, address_of, clone_folder, known_repo, named_gitlab, repo_address,
    repo_of_address, repo_of_remote, repo_path,
};
pub use known::{Item, ItemKind, item_file, may_save, profile_file, rename_about, retired};
pub use limits::{LimitWindow, PlanUsage, window_name, with_model_windows};
pub use mcp::{McpServer, mcp_servers_map, split_command};
pub use merge_rail::{LinkAfter, Rail, RailState, RailStep, Refused, merge_rail, set_after};
pub use noted::{
    Keep, Note, NoteKind, Noted, NotedId, add_learned, fact_profile, keep, remove_learned,
};
pub use path_part::is_one_path_part;
pub use plan::{PlanStep, StepStatus};
pub use profile::{Profile, Section};
pub use project::{Project, ProjectId};
pub use review::{ReviewComment, review_message};
pub use reviewed::{DiffTab, Reviewed, is_reviewed};
pub use rewind::{REPLACES, Rewind, dropped};
pub use settings::{CompanionPower, ConversationDefaults, Editor, OpenOn, Settings, Zoom};
pub use shortcuts::{LeonScope, Shortcut};
pub use sprint::{Iteration, current_sprint};
pub use stats::{Figures, FlowStats, MonthStats, STATS_HEADER, by_month, stats_text};
pub use todo::{Todo, TodoId, open_todos, todo_flows};
pub use tool_runs::{RunSummary, Shown, fold_turns, run_summary};
pub use transcript::{
    Entry, NO_RESULT, RunningTool, TimedEntry, Usage, answers_to, end_unfinished, running_tools,
    talks_with_user,
};
pub use unified_diff::parse_diff;
pub use update::{Release, Update, is_newer};
pub use workspace::{
    Binding, Member, ProjectWorkspace, Unreadable, bind_by_origin, folder_of, free_name,
    is_machine_path,
};

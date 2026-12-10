//! A Project workspace's baseline (PW-7, PW-8, I42): "Import what exists"
//! and "Discover the projects", and "Tidy what is known" (PW-14), each a
//! prompt Leon ships, sent as the first message of an ordinary flow in the
//! Project workspace's folder, only on the user's click. Discover's first
//! agent starts the others with `start_agent` (P15).

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

use leon_domain::{
    BackendKind, Binding, ConversationId, ConversationSettings, Day, Member, ProjectId,
    ProjectWorkspace, Section, Settings,
};

use crate::Snapshot;
use crate::app::Core;
use crate::ports::{BackendOptions, PortError};

const IMPORT: &str = include_str!("baseline/import.md");
const DISCOVER: &str = include_str!("baseline/discover.md");
const TIDY: &str = include_str!("baseline/tidy.md");
/// How the agents keep what they find: the profiles they write
/// themselves, the rest with `remember` (PW-13).
const KEEP: &str = include_str!("baseline/keep.md");

/// A baseline the user starts, or "Tidy what is known", started the same
/// way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Baseline {
    /// "Import what exists" (PW-7).
    Import,
    /// "Discover the projects" (PW-8): every member on this machine, or the
    /// one named alone.
    Discover(Option<String>),
    /// "Tidy what is known" (PW-14): lessons merged, learned facts folded
    /// into the profiles, what is stale retired.
    Tidy,
}

impl Core {
    /// The user starts `baseline` in Project workspace `id`: an ordinary
    /// flow in its folder, the baseline's prompt its first message.
    pub(crate) fn start_baseline(
        &mut self,
        id: ProjectId,
        baseline: &Baseline,
    ) -> Result<ConversationId, PortError> {
        let (Some(project), Some(w)) = (self.state.project(id), self.state.workspaces.get(&id))
        else {
            return Err(PortError::new(
                "starting a baseline",
                "not a Project workspace",
            ));
        };
        let name = w.name_or(&project.name).to_owned();
        let today = Day::from_unix_ms(self.now_ms());
        let Some(text) = prompt(baseline, (&name, w), (&self.state.bindings, id), today) else {
            return Err(PortError::new(
                "starting a baseline",
                format!(
                    "no member of {name} to discover is on this machine: choose its folder first"
                ),
            ));
        };
        let settings = baseline_settings(&self.state.settings, &self.state.options);
        self.new_flow(id, settings, (&text, &[]), None)
    }
}

/// What baseline `baseline` will run in Project workspace `id`, said
/// before it starts (PW-8): how many agents, on which CLI and model.
/// `None` when it cannot start: no member to discover on this machine.
pub fn announce(snapshot: &Snapshot, id: ProjectId, baseline: &Baseline) -> Option<String> {
    let w = snapshot.workspaces.get(&id)?;
    let named = members(baseline, w, (&snapshot.bindings, id));
    let settings = baseline_settings(&snapshot.settings, &snapshot.options);
    let model = match (&settings.model, snapshot.options.get(&settings.backend)) {
        (Some(model), Some(options)) => options.model_label(model),
        (Some(model), None) => model.clone(),
        (None, _) => "its default model".to_owned(),
    };
    let on = format!("{}, {model}", settings.backend.display_name());
    let one = match baseline {
        Baseline::Import => {
            return Some(format!(
                "1 agent on {on}, in this folder, reads what it and its members already hold."
            ));
        }
        Baseline::Tidy => {
            return Some(format!(
                "1 agent on {on}, in this folder, merges lessons, folds learned facts into \
                 the profiles and retires what is stale."
            ));
        }
        Baseline::Discover(one) => one,
    };
    if named.is_empty() {
        return None;
    }
    let agents = named.len() + 1;
    if let Some(member) = one {
        return Some(format!(
            "{agents} agents on {on}: one in this folder, then one in {member}."
        ));
    }
    let mut text =
        format!("{agents} agents on {on}: one in this folder, then one per member, ten at a time.");
    let left: Vec<&str> = w
        .members
        .iter()
        .filter(|m| !named.iter().any(|(n, _)| n.name == m.name))
        .map(|m| m.name.as_str())
        .collect();
    if !left.is_empty() {
        let _ = write!(text, " Not on this machine, left out: {}.", left.join(", "));
    }
    Some(text)
}

/// The CLI and model a baseline runs on: the user's defaults for a new
/// conversation, with the CLI's default model when none is set (CONV-4).
fn baseline_settings(
    settings: &Settings,
    options: &HashMap<BackendKind, BackendOptions>,
) -> ConversationSettings {
    let mut chosen = settings.defaults.settings();
    if let Some(options) = options.get(&chosen.backend) {
        options.complete(&mut chosen);
    }
    chosen
}

/// The first message of `baseline`'s flow in Project workspace `w`, called
/// `name`, on day `today`; `None` when there is no member to discover.
fn prompt(
    baseline: &Baseline,
    (name, w): (&str, &ProjectWorkspace),
    (bindings, id): (&[Binding], ProjectId),
    today: Day,
) -> Option<String> {
    let named = members(baseline, w, (bindings, id));
    let template = match baseline {
        Baseline::Import => IMPORT,
        Baseline::Tidy => TIDY,
        Baseline::Discover(_) if named.is_empty() => return None,
        Baseline::Discover(_) => DISCOVER,
    };
    let mut list = String::new();
    for (member, folder) in &named {
        let _ = write!(list, "- {}: ", member.name);
        match folder {
            Some(folder) => _ = write!(list, "{}", folder.display()),
            None => list.push_str("not on this machine"),
        }
        let about: Vec<String> = [
            member.role.clone(),
            member.group.as_ref().map(|g| format!("group {g}")),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !about.is_empty() {
            let _ = write!(list, " ({})", about.join("; "));
        }
        list.push('\n');
    }
    if named.is_empty() {
        list.push_str("- none yet\n");
    }
    // What the user wrote goes in last, so none of it is taken for a slot.
    Some(
        template
            .replace("{keep}", KEEP)
            .replace("{shape}", &shape())
            .replace("{today}", &today.to_string())
            .replace("{name}", name)
            .replace("{members}", list.trim_end()),
    )
}

/// The members `baseline` names, each with its folder here (`None`: not
/// on this machine): every member for Import and Tidy; for Discover those
/// on this machine, or the one named.
fn members<'a>(
    baseline: &Baseline,
    w: &'a ProjectWorkspace,
    (bindings, id): (&'a [Binding], ProjectId),
) -> Vec<(&'a Member, Option<&'a Path>)> {
    w.members
        .iter()
        .map(|m| (m, leon_domain::folder_of((bindings, id), &m.name)))
        .filter(|(m, folder)| match baseline {
            Baseline::Import | Baseline::Tidy => true,
            Baseline::Discover(one) => {
                folder.is_some() && one.as_ref().is_none_or(|one| *one == m.name)
            }
        })
        .collect()
}

/// A profile's shape (PW-6), each part with what it holds: what agents
/// answer in.
fn shape() -> String {
    let mut text = String::from(
        "<what it is, in one line>\n\
         Called: <the words people use for it>\n\
         Owns: <what it is responsible for: data, features, events>\n\
         Uses: <the members it calls or reads>\n",
    );
    for section in Section::ALL {
        let holds = match section {
            Section::WhereThingsAre => "each main part, with its path",
            Section::Contracts => {
                "the files other members depend on: interface descriptions, events, schemas"
            }
            Section::Uses => "each member it uses, with the file where the call is",
            Section::BuildAndTest => "the commands, and what they need",
            Section::Runs => "where it runs, when it does: which branch goes to which environment",
            Section::Guides => "its own guides, for agents and people",
            // What later work learns, not what discovery finds.
            Section::Learned => continue,
        };
        let _ = write!(text, "\n## {}\n<{holds}>\n", section.title());
    }
    text.trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use leon_domain::{BackendKind, Binding, Day, Member, ProjectId, ProjectWorkspace, Settings};

    use super::{Baseline, announce, prompt};
    use crate::Snapshot;
    use crate::ports::{BackendOptions, ModelOption};

    /// League lists atlas (bound, with a role and group), hermes (bound)
    /// and stats (not on this machine).
    fn league() -> (ProjectWorkspace, Vec<Binding>) {
        let member = |name: &str| Member {
            name: name.into(),
            ..Member::default()
        };
        let w = ProjectWorkspace {
            name: "League".into(),
            members: vec![
                Member {
                    role: Some("Match results API".into()),
                    group: Some("core".into()),
                    ..member("atlas")
                },
                member("hermes"),
                member("stats"),
            ],
            ..ProjectWorkspace::default()
        };
        let bind = |member: &str, folder: &str| Binding {
            workspace: ProjectId(1),
            member: member.into(),
            folder: folder.into(),
        };
        (
            w,
            vec![bind("atlas", "/src/atlas"), bind("hermes", "/src/hermes")],
        )
    }

    fn text(baseline: &Baseline) -> Option<String> {
        let (w, bindings) = league();
        let today = Day::parse("2026-12-05").unwrap();
        prompt(baseline, ("League", &w), (&bindings, ProjectId(1)), today)
    }

    /// Before it starts, Leon says how many agents run, on which CLI and
    /// model: the user's defaults for a new conversation.
    #[test]
    fn the_announcement_names_the_agents_the_cli_and_the_model() {
        let (w, bindings) = league();
        let codex = BackendOptions {
            models: vec![ModelOption {
                id: "gpt-6-luna".into(),
                label: "GPT-6 Luna".into(),
                aliases: Vec::new(),
                efforts: Vec::new(),
            }],
            ..BackendOptions::default()
        };
        let mut settings = Settings::default();
        settings.defaults.backend = BackendKind::Codex;
        let mut snapshot = Snapshot {
            workspaces: Arc::new(HashMap::from([(ProjectId(1), w)])),
            bindings: Arc::new(bindings),
            settings,
            options: Arc::new(HashMap::from([(BackendKind::Codex, codex)])),
            ..Snapshot::default()
        };
        let cases = [
            (
                Baseline::Discover(None),
                Some(
                    "3 agents on Codex, GPT-6 Luna: one in this folder, then one per member, \
                     ten at a time. Not on this machine, left out: stats.",
                ),
            ),
            (
                Baseline::Discover(Some("atlas".into())),
                Some("2 agents on Codex, GPT-6 Luna: one in this folder, then one in atlas."),
            ),
            (Baseline::Discover(Some("stats".into())), None),
            (
                Baseline::Import,
                Some(
                    "1 agent on Codex, GPT-6 Luna, in this folder, reads what it and its \
                     members already hold.",
                ),
            ),
            (
                Baseline::Tidy,
                Some(
                    "1 agent on Codex, GPT-6 Luna, in this folder, merges lessons, folds \
                     learned facts into the profiles and retires what is stale.",
                ),
            ),
        ];
        for (baseline, said) in cases {
            assert_eq!(
                announce(&snapshot, ProjectId(1), &baseline).as_deref(),
                said,
                "{baseline:?}"
            );
        }
        // A CLI whose models are not known yet: its own default.
        snapshot.settings.defaults.backend = BackendKind::ClaudeCode;
        let said = announce(&snapshot, ProjectId(1), &Baseline::Import).unwrap();
        assert!(
            said.starts_with("1 agent on Claude Code, its default model,"),
            "{said}"
        );
    }

    #[test]
    fn discover_starts_one_agent_per_member_here_ten_at_a_time() {
        let text = text(&Baseline::Discover(None)).unwrap();
        let atlas = format!(
            "- atlas: {} (Match results API; group core)\n- hermes: {}\n",
            std::path::Path::new("/src/atlas").display(),
            std::path::Path::new("/src/hermes").display()
        );
        assert!(text.contains(&atlas), "{text}");
        assert!(!text.contains("stats"), "{text}");
        for asked in [
            "Discover the projects of the Project workspace League",
            "one agent per member above with `start_agent`",
            "ten at a time",
            "with a path for each claim, and \"unknown\" in place of a guess",
            "a profile, not an audit",
            "compare the answers",
            "a lesson for each word that misleads",
            "as questions for the user",
        ] {
            assert!(text.contains(asked), "{asked}");
        }
        assert!(!text.contains('{'), "every slot is filled: {text}");
    }

    /// The profile's shape: its summary and its sections but Learned.
    #[test]
    fn both_prompts_give_the_profiles_shape_and_how_to_keep_it() {
        for baseline in [Baseline::Import, Baseline::Discover(None)] {
            let text = text(&baseline).unwrap();
            for part in [
                "Called: <",
                "Owns: <",
                "Uses: <",
                "## Where things are",
                "## Contracts",
                "## Uses\n<each member it uses, with the file where the call is>",
                "## Build and test",
                "## Runs\n<where it runs",
                "## Guides",
                "date: 2026-12-05",
                "Leon's `remember` tool",
                "## Options considered",
            ] {
                assert!(text.contains(part), "{baseline:?}: {part}");
            }
            assert!(!text.contains("## Learned"), "{baseline:?}");
        }
    }

    #[test]
    fn discover_on_one_member_names_it_alone() {
        let hermes = text(&Baseline::Discover(Some("hermes".into()))).unwrap();
        assert!(hermes.contains("- hermes: "), "{hermes}");
        assert!(!hermes.contains("atlas"), "{hermes}");
        // Not on this machine: nothing to discover.
        assert_eq!(text(&Baseline::Discover(Some("stats".into()))), None);
    }

    /// Import names every member, those not here too, and asks for the
    /// rules that should become skills.
    #[test]
    fn import_turns_what_exists_into_the_folders_files() {
        let text = text(&Baseline::Import).unwrap();
        assert!(text.contains("- stats: not on this machine"), "{text}");
        assert!(text.contains("- hermes: "), "{text}");
        for asked in [
            "Import what exists into the Project workspace League",
            "maps, registries and guides",
            "should become skills",
            "Change nothing in the members' folders",
        ] {
            assert!(text.contains(asked), "{asked}");
        }
    }

    /// Tidy names every member and asks to merge, fold and retire, never
    /// to delete (PW-14).
    #[test]
    fn tidy_merges_folds_and_retires() {
        let text = text(&Baseline::Tidy).unwrap();
        assert!(text.contains("- stats: not on this machine"), "{text}");
        for asked in [
            "Tidy what is known in the Project workspace League",
            "Merge the lessons that say the same thing",
            "Fold each profile's `## Learned` lines",
            "`status: retired`",
            "do not delete it",
            "Change nothing in the members' folders",
        ] {
            assert!(text.contains(asked), "{asked}");
        }
        assert!(!text.contains('{'), "every slot is filled: {text}");
    }
}

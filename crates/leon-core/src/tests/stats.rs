//! A project's flow stats (USE-2): "Copy stats" hands the UI what
//! `leon stats` prints, and a Project workspace's page gets the same
//! figures (PW-15).

use super::*;
use crate::project_stats;

/// Only the project's flows, each with every conversation's transcript,
/// read from the store whether the flow was opened or not.
#[tokio::test(flavor = "multi_thread")]
async fn copy_stats_gives_what_the_command_prints() {
    let storage = Arc::new(FakeStorage::default());
    let [api, web] = [("api", "/code/api"), ("web", "/code/web")]
        .map(|(name, path)| storage.add_project(name, Path::new(path), 0).unwrap().id);
    let fix = storage.create_flow(api, "Fix retry", 0).unwrap();
    storage.create_flow(web, "Elsewhere", 0).unwrap();
    storage.create_flow(api, "Empty", 0).unwrap();
    let conversation = storage
        .create_conversation(&NewConversation {
            flow: fix.id,
            started_by: None,
            continues: None,
            settings: settings(BackendKind::ClaudeCode),
            working_dir: "/code/api".into(),
        })
        .unwrap();
    for entry in [
        Entry::User {
            text: "Fix the retry".into(),
        },
        Entry::Tool {
            id: "t".into(),
            name: "Ran".into(),
            detail: "cargo test".into(),
            purpose: None,
            output: None,
            failed: false,
        },
        Entry::TurnEnd {
            usage: Some(leon_domain::Usage {
                input_tokens: 100,
                output_tokens: 20,
                cost_usd: Some(0.1),
            }),
        },
    ] {
        storage
            .append_entry(conversation.id, &TimedEntry { at: 1_000, entry })
            .unwrap();
    }
    let core = start(
        &tokio::runtime::Handle::current(),
        ports(
            Arc::clone(&storage) as Arc<dyn Storage>,
            Arc::new(FakeBackends::default()) as Arc<dyn Backends>,
        ),
        Settings::default(),
    );
    until(&core, "loaded", |s| s.loaded).await;
    core.send(Intent::CopyStats(api));
    let s = until(&core, "the stats", |s| s.copy.is_some()).await;
    let (id, copied) = s.copy.clone().unwrap();
    assert_eq!(s.flash, Some((id, "Copied the stats of 2 flows".into())));
    let (files, git) = (
        super::workspaces::FakeFiles::default(),
        super::repo::FakeGit::default(),
    );
    let printed = project_stats(&*storage, &files, &git, api).unwrap();
    assert_eq!(&*copied, printed);
    assert_eq!(
        printed,
        format!(
            "{}\n\
             Fix retry\t1970-01-01\tclaude\tno\t1\t0\t1\t1\t100\t20\t0.10\t0\t0\n\
             Empty\t\t\tno\t0\t0\t0\t0\t0\t0\t0.00\t0\t0\n",
            leon_domain::STATS_HEADER
        )
    );

    // The page's numbers: the same flows, the same totals.
    core.send(Intent::ReadNumbers(api));
    let s = until(&core, "the numbers", |s| s.numbers.contains_key(&api)).await;
    let numbers = s.numbers[&api].as_ref().unwrap();
    assert_eq!(leon_domain::stats_text(numbers), printed);
    let months = leon_domain::by_month(numbers);
    assert_eq!(months.len(), 1, "the flow never started is in no month");
    assert_eq!(
        (
            months[0].month,
            months[0].flows,
            months[0].figures.usage.input_tokens
        ),
        ((1970, 1), 1, 100)
    );
}

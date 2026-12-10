//! What a Project workspace knows, read, written and removed on disk.

use std::path::Path;

use leon_core::ports::WorkspaceFiles;
use leon_domain::{Item, ItemKind, Profile, Section, Unreadable};

use crate::WorkspaceToml;

/// A Project workspace's folder holding one file of each kind, one with
/// a header field Leon does not know, and one it cannot read.
const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/known-v1");

#[test]
fn each_kind_is_read_and_a_bad_file_reported() {
    let read = WorkspaceToml.read(Path::new(FIXTURE)).unwrap().unwrap();
    let files: Vec<(&str, ItemKind)> = read
        .items
        .iter()
        .map(|i| (i.file.as_str(), i.kind))
        .collect();
    assert_eq!(
        files,
        [
            ("projects/atlas.md", ItemKind::Profile),
            (
                "lessons/2026-12-05-start-the-local-database-before-the-tests.md",
                ItemKind::Lesson
            ),
            (
                "decisions/2026-12-04-results-are-final-once-published.md",
                ItemKind::Decision
            ),
            ("features/2026-12-03-match-results.md", ItemKind::Feature),
            (
                "records/2026-12-04-retry-time-released.md",
                ItemKind::Record
            ),
        ]
    );
    assert_eq!(
        read.unreadable,
        [Unreadable {
            file: "lessons/2026-12-06-no-header.md".to_owned(),
            why: "it has no header".to_owned(),
            bytes: std::fs::read(Path::new(FIXTURE).join("lessons/2026-12-06-no-header.md")).ok(),
        }]
    );

    let lesson = &read.items[1];
    assert_eq!(lesson.about.as_deref(), Some("atlas"));
    assert_eq!(lesson.date.as_deref(), Some("2026-12-05"));
    assert_eq!(
        lesson.source.as_deref(),
        Some("user, flow \"Retry time on the alert\"")
    );
    assert_eq!(lesson.status.as_deref(), Some("kept"));
    assert_eq!(lesson.line, "Start the local database before the tests.");
    assert!(lesson.detail.starts_with("Why: the tests read its schema"));
    assert_eq!(
        read.items[3].other,
        [("reviewer".to_owned(), "hermes".to_owned())]
    );

    let atlas = read.profile("atlas").unwrap();
    let profile = Profile::of(atlas);
    assert_eq!(profile.what, "Match results API.");
    assert_eq!(
        profile.uses.as_deref(),
        Some("stats, mercury, hermes (worker/results.py).")
    );
    assert_eq!(
        profile.section(Section::Runs),
        Some("production from main, staging from staging")
    );
    assert_eq!(
        profile
            .sections
            .iter()
            .map(|(t, _)| t.as_str())
            .collect::<Vec<_>>(),
        Section::ALL.map(Section::title)
    );
}

/// Each file comes back as it was, an unknown header field included,
/// written anew through the port; a profile through its sections too.
#[test]
fn each_kind_round_trips() {
    let read = WorkspaceToml.read(Path::new(FIXTURE)).unwrap().unwrap();
    let dir = tempfile::tempdir().unwrap();
    for item in &read.items {
        let text = std::fs::read_to_string(Path::new(FIXTURE).join(&item.file)).unwrap();
        assert_eq!(item.render(), text, "{}", item.file);
        let mut again = item.clone();
        if item.kind == ItemKind::Profile {
            Profile::of(item).write_into(&mut again);
        }
        WorkspaceToml.write_item(dir.path(), &again).unwrap();
    }
    assert_eq!(super::read_items(dir.path()).0, read.items);
}

#[test]
fn an_item_is_written_only_in_its_kinds_folder() {
    let dir = tempfile::tempdir().unwrap();
    let item = |file: &str| Item {
        file: file.into(),
        ..Item::parse("lessons/a.md", "---\nkind: lesson\n---\nA line.\n").unwrap()
    };
    for bad in [
        "projects/a.md",
        "lessons/../a.md",
        "lessons/sub/a.md",
        "lessons/",
    ] {
        assert!(
            WorkspaceToml.write_item(dir.path(), &item(bad)).is_err(),
            "{bad}"
        );
    }
    WorkspaceToml
        .write_item(dir.path(), &item("lessons/a.md"))
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.path().join("lessons/a.md")).unwrap(),
        "---\nkind: lesson\n---\nA line.\n"
    );

    // A file there already, readable or not, is never replaced (PW-14).
    std::fs::write(dir.path().join("lessons/b.md"), "The user's.\n").unwrap();
    for there in ["lessons/a.md", "lessons/b.md"] {
        let refused = WorkspaceToml
            .write_item(dir.path(), &item(there))
            .unwrap_err();
        assert!(refused.to_string().contains("there already"), "{refused}");
    }
    assert_eq!(
        std::fs::read_to_string(dir.path().join("lessons/b.md")).unwrap(),
        "The user's.\n"
    );
}

/// An item is removed, a skill read and written, only inside what the
/// Project workspace keeps (PW-14).
#[test]
fn an_item_is_removed_and_a_skill_written_only_in_their_place() {
    let dir = tempfile::tempdir().unwrap();
    let lesson = Item::parse("lessons/a.md", "---\nkind: lesson\n---\nA line.\n").unwrap();
    WorkspaceToml.write_item(dir.path(), &lesson).unwrap();
    for bad in ["AGENTS.md", "lessons/../AGENTS.md", ".leon/workspace.toml"] {
        assert!(WorkspaceToml.remove_item(dir.path(), bad).is_err(), "{bad}");
    }
    WorkspaceToml
        .remove_item(dir.path(), "lessons/a.md")
        .unwrap();
    assert!(!dir.path().join("lessons/a.md").exists());
    // Gone already: nothing to do.
    WorkspaceToml
        .remove_item(dir.path(), "lessons/a.md")
        .unwrap();

    let skill = ".agents/skills/release/SKILL.md";
    std::fs::create_dir_all(dir.path().join(".agents/skills/release")).unwrap();
    std::fs::write(dir.path().join(skill), "Tag it.\r\n").unwrap();
    WorkspaceToml
        .write_text(dir.path(), skill, "Tag it.\r\nOnce.\r\n")
        .unwrap();
    assert_eq!(
        WorkspaceToml.read_text(dir.path(), skill).unwrap(),
        "Tag it.\r\nOnce.\r\n"
    );
    std::fs::create_dir_all(dir.path().join("projects")).unwrap();
    std::fs::write(dir.path().join("projects/atlas.md"), "x").unwrap();
    assert_eq!(
        WorkspaceToml
            .read_text(dir.path(), "projects/atlas.md")
            .unwrap(),
        "x"
    );
    for bad in [
        "AGENTS.md",
        ".agents/skills/../../AGENTS.md",
        ".agents/skills/a.txt",
        "notes/a.md",
        "projects/../AGENTS.md",
    ] {
        assert!(
            WorkspaceToml.write_text(dir.path(), bad, "x").is_err(),
            "{bad}"
        );
        assert!(WorkspaceToml.read_text(dir.path(), bad).is_err(), "{bad}");
    }
}

/// A profile is renamed in `projects/`, never over one that exists, and
/// nothing else is renamed (PW-3).
#[test]
fn a_profile_is_renamed_only_to_a_free_name() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("projects")).unwrap();
    std::fs::write(dir.path().join("projects/atlas.md"), "atlas\r\n").unwrap();
    std::fs::write(dir.path().join("projects/stats.md"), "stats").unwrap();
    let refused = WorkspaceToml
        .rename_profile(dir.path(), "projects/atlas.md", "projects/stats.md")
        .unwrap_err();
    assert!(refused.to_string().contains("exists already"), "{refused}");
    for (from, to) in [
        ("projects/atlas.md", "lessons/atlas.md"),
        ("projects/atlas.md", "projects/../atlas.md"),
    ] {
        assert!(
            WorkspaceToml.rename_profile(dir.path(), from, to).is_err(),
            "{to}"
        );
    }
    WorkspaceToml
        .rename_profile(dir.path(), "projects/atlas.md", "projects/results.md")
        .unwrap();
    assert!(!dir.path().join("projects/atlas.md").exists());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("projects/results.md")).unwrap(),
        "atlas\r\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("projects/stats.md")).unwrap(),
        "stats"
    );

    // A new case only: the profile follows, whether the file system
    // ignores case or not.
    WorkspaceToml
        .rename_profile(dir.path(), "projects/results.md", "projects/Results.md")
        .unwrap();
    let mut names: Vec<String> = std::fs::read_dir(dir.path().join("projects"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["Results.md", "stats.md"]);
}

/// A link to a file, made where the system lets this run make one:
/// `false` when it does not (Windows without the right).
fn link(target: &Path, at: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, at);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, at);
    made.is_ok()
}

/// A skill linked from outside the folder is refused, the file outside
/// left as it was; one linked from inside is written through its link,
/// which stays a link (PW-14).
#[test]
fn a_linked_skill_is_written_through_and_only_inside() {
    let dir = tempfile::tempdir().unwrap();
    let (folder, outside) = (dir.path().join("league"), dir.path().join("shared.md"));
    std::fs::create_dir_all(folder.join(".agents/skills/release")).unwrap();
    std::fs::create_dir_all(folder.join("notes")).unwrap();
    std::fs::write(&outside, "Shared.\n").unwrap();
    let inside = folder.join("notes/release.md");
    std::fs::write(&inside, "Tag it.\n").unwrap();
    let (out_link, in_link) = (
        ".agents/skills/release/SKILL.md",
        ".agents/skills/release/more.md",
    );
    if !link(&outside, &folder.join(out_link)) || !link(&inside, &folder.join(in_link)) {
        // This system does not let the test make a link.
        return;
    }
    let refused = WorkspaceToml
        .write_text(&folder, out_link, "x")
        .unwrap_err();
    assert!(refused.to_string().contains("outside"), "{refused}");
    assert!(WorkspaceToml.read_text(&folder, out_link).is_err());
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "Shared.\n");

    WorkspaceToml
        .write_text(&folder, in_link, "Tag it.\nOnce.\n")
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&inside).unwrap(),
        "Tag it.\nOnce.\n"
    );
    let kept = std::fs::symlink_metadata(folder.join(in_link)).unwrap();
    assert!(kept.file_type().is_symlink());
}

/// A link to a folder: a symbolic one, or on Windows a junction, which
/// needs no right; `false` when the system does not let this run make it.
fn link_folder(target: &Path, at: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, at).is_ok();
    #[cfg(windows)]
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(at)
        .arg(target)
        .output()
        .is_ok_and(|o| o.status.success());
    made
}

/// Through a kind's folder linked from outside, nothing is read, written
/// or removed; an item that is a link is removed itself, what it points
/// to kept (PW-20).
#[test]
fn an_item_is_read_written_and_removed_only_inside_never_through_a_link() {
    let dir = tempfile::tempdir().unwrap();
    let (folder, elsewhere) = (dir.path().join("league"), dir.path().join("elsewhere"));
    std::fs::create_dir_all(elsewhere.join("lessons")).unwrap();
    std::fs::create_dir_all(folder.join("records")).unwrap();
    std::fs::write(elsewhere.join("lessons/a.md"), "Theirs.\n").unwrap();
    assert!(
        link_folder(&elsewhere.join("lessons"), &folder.join("lessons")),
        "a folder link (a junction on Windows) could not be made"
    );
    let refused = WorkspaceToml
        .remove_item(&folder, "lessons/a.md")
        .unwrap_err();
    assert!(refused.to_string().contains("outside"), "{refused}");
    assert_eq!(
        std::fs::read_to_string(elsewhere.join("lessons/a.md")).unwrap(),
        "Theirs.\n"
    );
    let new = Item::parse("lessons/b.md", "---\nkind: lesson\n---\nA line.\n").unwrap();
    let refused = WorkspaceToml.write_item(&folder, &new).unwrap_err();
    assert!(refused.to_string().contains("outside"), "{refused}");
    assert!(!elsewhere.join("lessons/b.md").exists());
    let (items, unreadable) = super::read_items(&folder);
    assert_eq!(items, []);
    assert_eq!(
        unreadable
            .iter()
            .map(|u| u.file.as_str())
            .collect::<Vec<_>>(),
        ["lessons"]
    );

    let target = elsewhere.join("b.md");
    std::fs::write(&target, "Kept.\n").unwrap();
    if !link(&target, &folder.join("records/b.md")) {
        // This system does not let the test make a file link.
        return;
    }
    WorkspaceToml.remove_item(&folder, "records/b.md").unwrap();
    assert!(std::fs::symlink_metadata(folder.join("records/b.md")).is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "Kept.\n");
}

/// An item that is a link is read through it while it resolves inside the
/// folder, so it is given and listed; one resolving outside is reported,
/// not read (PW-5, PW-20).
#[test]
fn a_linked_item_is_read_only_inside() {
    let dir = tempfile::tempdir().unwrap();
    let (folder, outside) = (dir.path().join("league"), dir.path().join("theirs.md"));
    std::fs::create_dir_all(folder.join("lessons")).unwrap();
    std::fs::create_dir_all(folder.join("notes")).unwrap();
    let lesson = "---\nkind: lesson\n---\nA line.\n";
    std::fs::write(folder.join("notes/a.md"), lesson).unwrap();
    std::fs::write(&outside, lesson).unwrap();
    if !link(&folder.join("notes/a.md"), &folder.join("lessons/a.md"))
        || !link(&outside, &folder.join("lessons/b.md"))
    {
        // This system does not let the test make a file link.
        return;
    }
    let (items, unreadable) = super::read_items(&folder);
    assert_eq!(
        items.iter().map(|i| i.file.as_str()).collect::<Vec<_>>(),
        ["lessons/a.md"]
    );
    assert_eq!(items[0].line, "A line.");
    assert_eq!(unreadable.len(), 1);
    assert_eq!(unreadable[0].file, "lessons/b.md");
    assert!(unreadable[0].why.contains("outside"), "{:?}", unreadable[0]);
}

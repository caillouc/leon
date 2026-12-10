//! Files marked reviewed in a diff (GIT-8): each keeps the fingerprint of
//! its diff when marked, so a new edit, which changes the diff, takes the
//! mark away on its own.

use std::path::{Path, PathBuf};

use crate::{FileDiff, FileStatus, LineKind};

/// The diff tab a file is reviewed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiffTab {
    /// Uncommitted changes against `HEAD`.
    Changes,
    /// The branch against its base.
    Branch,
}

impl DiffTab {
    /// As saved.
    pub fn key(self) -> &'static str {
        match self {
            Self::Changes => "changes",
            Self::Branch => "branch",
        }
    }

    /// From [`Self::key`]; `None` for another.
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "changes" => Some(Self::Changes),
            "branch" => Some(Self::Branch),
            _ => None,
        }
    }
}

/// A file marked reviewed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reviewed {
    /// The folder whose diff it is in.
    pub folder: PathBuf,
    /// The tab.
    pub tab: DiffTab,
    /// Its path in the folder.
    pub path: String,
    /// Its diff's [`FileDiff::fingerprint`] when marked.
    pub fingerprint: u64,
}

impl Reviewed {
    /// `file` of `tab` in `folder`, as it is now.
    pub fn of(folder: &Path, tab: DiffTab, file: &FileDiff) -> Self {
        Self {
            folder: folder.to_owned(),
            tab,
            path: file.path.clone(),
            fingerprint: file.fingerprint(),
        }
    }
}

impl FileDiff {
    /// A fingerprint of the diff, the same from one run of Leon to the next
    /// (64-bit FNV-1a over its status, hunk headers and lines).
    pub fn fingerprint(&self) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |bytes: &[u8]| {
            for byte in bytes {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
        };
        let status = match self.status {
            FileStatus::Added => b'A',
            FileStatus::Modified => b'M',
            FileStatus::Deleted => b'D',
            FileStatus::Renamed => b'R',
            FileStatus::Untracked => b'U',
        };
        eat(&[status, u8::from(self.binary)]);
        for hunk in &self.hunks {
            eat(hunk.header.as_bytes());
            for line in &hunk.lines {
                let sign = match line.kind {
                    LineKind::Context => b' ',
                    LineKind::Added => b'+',
                    LineKind::Removed => b'-',
                };
                eat(&[b'\n', sign]);
                eat(line.text.as_bytes());
            }
            eat(b"\n");
        }
        hash
    }
}

/// Whether `file`, in `tab` of `folder`, is marked reviewed and its diff
/// unchanged since.
pub fn is_reviewed(all: &[Reviewed], folder: &Path, tab: DiffTab, file: &FileDiff) -> bool {
    all.iter()
        .find(|r| r.tab == tab && r.path == file.path && r.folder == folder)
        .is_some_and(|r| r.fingerprint == file.fingerprint())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{DiffTab, Reviewed, is_reviewed};
    use crate::{DiffLine, FileDiff, FileStatus, Hunk, LineKind};

    fn file(path: &str, added: &str) -> FileDiff {
        FileDiff {
            path: path.into(),
            status: FileStatus::Modified,
            added: 1,
            removed: 0,
            binary: false,
            hunks: vec![Hunk {
                header: "@@ -1 +1,2 @@".into(),
                lines: vec![
                    DiffLine {
                        kind: LineKind::Context,
                        old: Some(1),
                        new: Some(1),
                        text: "fn main() {".into(),
                    },
                    DiffLine {
                        kind: LineKind::Added,
                        old: None,
                        new: Some(2),
                        text: added.into(),
                    },
                ],
            }],
        }
    }

    #[test]
    fn a_new_edit_takes_the_mark_away() {
        let folder = Path::new("/r");
        let marked = [Reviewed::of(folder, DiffTab::Changes, &file("a.rs", "x"))];
        let cases = [
            (folder, DiffTab::Changes, file("a.rs", "x"), true),
            // Edited since.
            (folder, DiffTab::Changes, file("a.rs", "y"), false),
            // Marked in the other tab only.
            (folder, DiffTab::Branch, file("a.rs", "x"), false),
            (
                Path::new("/other"),
                DiffTab::Changes,
                file("a.rs", "x"),
                false,
            ),
            (folder, DiffTab::Changes, file("b.rs", "x"), false),
        ];
        for (folder, tab, file, expected) in cases {
            let got = is_reviewed(&marked, folder, tab, &file);
            assert_eq!(got, expected, "{folder:?} {tab:?} {}", file.path);
        }
    }

    /// Saved, it must read back the same after an update of Leon: pinned.
    #[test]
    fn the_fingerprint_is_stable() {
        assert_eq!(file("a.rs", "x").fingerprint(), 0xb067_a12a_3da4_96b0);
        for key in [DiffTab::Changes, DiffTab::Branch] {
            assert_eq!(DiffTab::from_key(key.key()), Some(key));
        }
        assert_eq!(DiffTab::from_key("pr"), None);
    }

    #[test]
    fn fingerprints_include_file_status_and_line_kind() {
        let base = file("a.rs", "x");
        for status in [
            FileStatus::Added,
            FileStatus::Deleted,
            FileStatus::Renamed,
            FileStatus::Untracked,
        ] {
            let changed = FileDiff {
                status,
                ..base.clone()
            };
            assert_ne!(changed.fingerprint(), base.fingerprint(), "{status:?}");
        }
        let removed = FileDiff {
            hunks: vec![crate::Hunk {
                header: "@@ -1 +0,0 @@".into(),
                lines: vec![crate::DiffLine {
                    kind: LineKind::Removed,
                    old: Some(1),
                    new: None,
                    text: "fn main() {}".into(),
                }],
            }],
            ..base
        };
        assert_ne!(removed.fingerprint(), file("a.rs", "x").fingerprint());
    }
}

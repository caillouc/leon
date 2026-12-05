use std::path::{Path, PathBuf};

/// Identifier of a project in Leon's store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProjectId(pub i64);

/// A folder registered in Leon, usually a git repository. Groups
/// flows in the left pane (NAV-2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// Store id.
    pub id: ProjectId,
    /// Name shown in the left pane.
    pub name: String,
    /// Absolute path of the folder.
    pub path: PathBuf,
    /// Its flows are folded away in the left pane (NAV-2).
    pub collapsed: bool,
}

impl Project {
    /// The project whose folder holds `dir`, the innermost when one sits
    /// inside another.
    pub fn holding<'a>(projects: &'a [Self], dir: &Path) -> Option<&'a Self> {
        projects
            .iter()
            .filter(|p| dir.starts_with(&p.path))
            .max_by_key(|p| p.path.components().count())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Project, ProjectId};

    #[test]
    fn the_innermost_project_holds_a_folder() {
        let project = |id, path: &str| Project {
            id: ProjectId(id),
            name: String::new(),
            path: path.into(),
            collapsed: false,
        };
        let projects = [
            project(1, "/code/platform"),
            project(2, "/code/platform/api"),
            project(3, "/code/web"),
        ];
        let cases = [
            ("/code/platform", Some(1)),
            ("/code/platform/docs", Some(1)),
            ("/code/platform/api/src", Some(2)),
            ("/code/web", Some(3)),
            // A folder whose name only starts the same.
            ("/code/website", None),
            ("/code", None),
        ];
        for (dir, expected) in cases {
            let found = Project::holding(&projects, Path::new(dir)).map(|p| p.id.0);
            assert_eq!(found, expected, "{dir}");
        }
    }
}

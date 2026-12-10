//! What a Project workspace knows (PW-5): its item files read from the
//! folders of their kinds, one written whole or removed, and its skills'
//! files read and written for what agents noted (PW-14).
//!
//! Must not: stop at a file it cannot read (it is reported, the others
//! read), or write outside the Project workspace's folder.

use std::path::{Path, PathBuf};

use leon_core::files::write_atomic;
use leon_core::ports::PortError;
use leon_domain::{Item, ItemKind, Unreadable, is_machine_path};

/// Where a Project workspace's own skills are (EXT-5).
const SKILLS: &str = ".agents/skills/";

/// Why nothing is read, written or removed through a link.
const OUTSIDE: &str = "it resolves outside the Project workspace's folder";

/// The items of the Project workspace in `folder`, each kind's in its
/// folder's file order, and the files that cannot be read, with their
/// bytes. A missing folder holds nothing; a file other than Markdown is
/// not an item; a kind's folder resolving outside `folder` is reported,
/// nothing read through it.
pub(crate) fn read_items(folder: &Path) -> (Vec<Item>, Vec<Unreadable>) {
    let (mut items, mut unreadable) = (Vec::new(), Vec::new());
    for kind in ItemKind::ALL {
        let dir = match real_kind_folder(folder, kind.folder()) {
            Ok(Some(dir)) => dir,
            Ok(None) => continue,
            Err(why) => {
                unreadable.push(Unreadable {
                    file: kind.folder().to_owned(),
                    why,
                    bytes: None,
                });
                continue;
            }
        };
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut names: Vec<(String, bool)> = entries
            .filter_map(Result::ok)
            .filter(|e| is_markdown(&e.path()))
            .filter_map(|e| {
                let t = e.file_type().ok()?;
                let name = e.file_name().to_string_lossy().into_owned();
                (t.is_file() || t.is_symlink()).then_some((name, t.is_symlink()))
            })
            .collect();
        names.sort();
        for (name, linked) in names {
            let file = format!("{}/{name}", kind.folder());
            // A link is read through, checked as every file Leon edits is.
            let at = if linked {
                real_text_path(folder, &file)
            } else {
                Ok(dir.join(&name))
            };
            let bytes = at.and_then(|at| std::fs::read(at).map_err(|e| e.to_string()));
            let read = bytes.as_ref().map_err(ToString::to_string).and_then(|b| {
                let text = std::str::from_utf8(b).map_err(|e| e.to_string())?;
                Item::parse(&file, text)
            });
            match read {
                Ok(item) => items.push(item),
                Err(why) => unreadable.push(Unreadable {
                    file,
                    why,
                    bytes: bytes.ok(),
                }),
            }
        }
    }
    (items, unreadable)
}

/// Writes new item `item` at its file in `folder`. Refused when a file is
/// there already, readable or not, whatever its case, so the user's is
/// never replaced, and when its kind's folder resolves outside `folder`.
pub(crate) fn write_item(folder: &Path, item: &Item) -> Result<(), PortError> {
    let fail = |e: &dyn std::fmt::Display| {
        PortError::new(
            "writing what a Project workspace knows",
            format!("{}: {e}", item.file),
        )
    };
    let kind_folder = item.kind.folder();
    let name = (item.file.strip_prefix(kind_folder))
        .and_then(|rest| rest.strip_prefix('/'))
        .filter(|_| in_folder(&item.file, kind_folder));
    let Some(name) = name else {
        return Err(fail(&format!("not a file of {kind_folder}/")));
    };
    let dir = real_kind_folder(folder, kind_folder)
        .map_err(|e| fail(&e))?
        .unwrap_or_else(|| folder.join(kind_folder));
    let at = dir.join(name);
    if std::fs::symlink_metadata(&at).is_ok() {
        return Err(fail(&"a file is there already"));
    }
    write_atomic(&at, item.render().as_bytes()).map_err(|e| fail(&e))
}

/// Removes item `file` from `folder`; nothing when it is gone already.
/// Its kind's folder is resolved through its links, refused when it is
/// outside `folder`; the file itself is removed, a link and not what it
/// points to (PW-14, PW-20).
pub(crate) fn remove_item(folder: &Path, file: &str) -> Result<(), PortError> {
    let fail = |e: &dyn std::fmt::Display| {
        PortError::new(
            "removing what a Project workspace knows",
            format!("{file}: {e}"),
        )
    };
    let parts = (file.split_once('/'))
        .filter(|_| ItemKind::ALL.iter().any(|k| in_folder(file, k.folder())));
    let Some((kind_folder, name)) = parts else {
        return Err(fail(&"not a file of what it knows"));
    };
    let Some(dir) = real_kind_folder(folder, kind_folder).map_err(|e| fail(&e))? else {
        return Ok(());
    };
    match std::fs::remove_file(dir.join(name)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(fail(&e)),
        _ => Ok(()),
    }
}

/// Kind folder `kind_folder` (`lessons`…) of `folder`, resolved through
/// its links: `None` when it is not there; refused when it resolves
/// outside `folder`, so nothing is read, written or removed through it.
fn real_kind_folder(folder: &Path, kind_folder: &str) -> Result<Option<PathBuf>, String> {
    let real = match folder.join(kind_folder).canonicalize() {
        Ok(real) => real,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let root = folder.canonicalize().map_err(|e| e.to_string())?;
    if real.starts_with(&root) {
        Ok(Some(real))
    } else {
        Err(OUTSIDE.to_owned())
    }
}

/// The file on disk of `file` of `folder` whose text Leon edits a line of:
/// an item (`projects/<name>.md`, `lessons/….md`…) or a Markdown file
/// under `.agents/skills/`. Links are followed, so a linked file is
/// written through, never replaced; one that resolves outside the folder
/// is refused (PW-14, PW-3).
pub(crate) fn text_path(folder: &Path, file: &str) -> Result<PathBuf, PortError> {
    real_text_path(folder, file)
        .map_err(|why| PortError::new("a Project workspace's file", format!("{file}: {why}")))
}

/// The same, why not as text.
fn real_text_path(folder: &Path, file: &str) -> Result<PathBuf, String> {
    let skill = file
        .strip_prefix(SKILLS)
        .is_some_and(|rest| is_markdown(Path::new(rest)) && !is_machine_path(rest));
    if !skill && !ItemKind::ALL.iter().any(|k| in_folder(file, k.folder())) {
        return Err(format!("not a file of what it knows nor of {SKILLS}"));
    }
    let root = folder.canonicalize().map_err(|e| e.to_string())?;
    let real = path(folder, file)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if real.starts_with(&root) {
        Ok(real)
    } else {
        Err(OUTSIDE.to_owned())
    }
}

/// Renames profile `from` of `folder` to `to`, both `projects/<name>.md`;
/// refused when `to` exists, unless it is `from` itself, named in another
/// case on a file system that ignores case. A link is renamed itself,
/// still pointing where it did (PW-3).
pub(crate) fn rename_profile(folder: &Path, from: &str, to: &str) -> Result<(), PortError> {
    let fail = |why: &dyn std::fmt::Display| {
        PortError::new("renaming a profile", format!("{from} to {to}: {why}"))
    };
    let profiles = ItemKind::Profile.folder();
    if !in_folder(to, profiles) || !in_folder(from, profiles) {
        return Err(fail(&format!("not a file of {profiles}/")));
    }
    let real = text_path(folder, from)?;
    let target = path(folder, to);
    if std::fs::symlink_metadata(&target).is_ok() && target.canonicalize().ok() != Some(real) {
        return Err(fail(&format!("{to} exists already")));
    }
    std::fs::rename(path(folder, from), target).map_err(|e| fail(&e))
}

/// Whether `file` is a Markdown file right in `kind_folder`.
fn in_folder(file: &str, kind_folder: &str) -> bool {
    file.strip_prefix(kind_folder)
        .and_then(|name| name.strip_prefix('/'))
        .is_some_and(|name| {
            is_markdown(Path::new(name)) && !name.contains(['/', '\\']) && !is_machine_path(name)
        })
}

/// `file`, `/`-separated, in `folder`.
fn path(folder: &Path, file: &str) -> PathBuf {
    file.split('/')
        .fold(folder.to_owned(), |p, part| p.join(part))
}

fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "md")
}

#[cfg(test)]
mod tests;

//! A member's profile (PW-6, I40, I46): what it is, what the user calls it,
//! what it owns and which members it uses (its summary), then its sections.
//! Read from and written to its item's line and detail (PW-5).

use std::fmt::Write as _;

use crate::Item;

/// A section of a profile, under its `## ` title.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    /// Where its main parts are, each with its path.
    WhereThingsAre,
    /// The files other members depend on.
    Contracts,
    /// Each member it uses, with the file where the call is.
    Uses,
    /// How to build and test it.
    BuildAndTest,
    /// Where it runs, when it does: which branch goes to which environment.
    Runs,
    /// Its own guides.
    Guides,
    /// What was learned since it was written (PW-14).
    Learned,
}

impl Section {
    /// Every section, in a profile's order.
    pub const ALL: [Self; 7] = [
        Self::WhereThingsAre,
        Self::Contracts,
        Self::Uses,
        Self::BuildAndTest,
        Self::Runs,
        Self::Guides,
        Self::Learned,
    ];

    /// Its title.
    pub fn title(self) -> &'static str {
        match self {
            Self::WhereThingsAre => "Where things are",
            Self::Contracts => "Contracts",
            Self::Uses => "Uses",
            Self::BuildAndTest => "Build and test",
            Self::Runs => "Runs",
            Self::Guides => "Guides",
            Self::Learned => "Learned",
        }
    }
}

/// A member's profile.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Profile {
    /// What it is: the profile's line.
    pub what: String,
    /// What the user calls it (`Called:`).
    pub called: Option<String>,
    /// What it owns (`Owns:`).
    pub owns: Option<String>,
    /// Which members it uses (`Uses:`).
    pub uses: Option<String>,
    /// Lines of the summary that are none of those: kept.
    pub notes: Vec<String>,
    /// Its sections, `(title, text)` in the file's order; titles Leon does
    /// not know are kept.
    pub sections: Vec<(String, String)>,
}

/// The summary's labelled lines.
const LABELS: [&str; 3] = ["Called:", "Owns:", "Uses:"];

impl Profile {
    /// The profile `item` holds.
    pub fn of(item: &Item) -> Self {
        let mut profile = Self {
            what: item.line.clone(),
            ..Self::default()
        };
        let mut lines = item.detail.lines().peekable();
        while let Some(line) = lines.next_if(|l| !l.starts_with("## ")) {
            let line = line.trim();
            let labelled = LABELS
                .iter()
                .find_map(|label| Some((*label, line.strip_prefix(label)?.trim())));
            match labelled {
                Some(("Called:", text)) => profile.called = Some(text.to_owned()),
                Some(("Owns:", text)) => profile.owns = Some(text.to_owned()),
                Some((_, text)) => profile.uses = Some(text.to_owned()),
                None if line.is_empty() => {}
                None => profile.notes.push(line.to_owned()),
            }
        }
        while let Some(head) = lines.next() {
            let title = head.trim_start_matches('#').trim().to_owned();
            let mut text = Vec::new();
            while let Some(line) = lines.next_if(|l| !l.starts_with("## ")) {
                text.push(line);
            }
            profile
                .sections
                .push((title, text.join("\n").trim().to_owned()));
        }
        profile
    }

    /// Its text in `item`: the line and the detail.
    pub fn write_into(&self, item: &mut Item) {
        item.line.clone_from(&self.what);
        let mut detail = String::new();
        let labelled = [&self.called, &self.owns, &self.uses];
        for (label, text) in LABELS.iter().zip(labelled) {
            if let Some(text) = text {
                let _ = writeln!(detail, "{label} {text}");
            }
        }
        for note in &self.notes {
            let _ = writeln!(detail, "{note}");
        }
        for (title, text) in &self.sections {
            let _ = write!(detail, "\n## {title}\n");
            if !text.is_empty() {
                let _ = writeln!(detail, "{text}");
            }
        }
        detail.trim().clone_into(&mut item.detail);
    }

    /// The text of `section`, when it has one.
    pub fn section(&self, section: Section) -> Option<&str> {
        self.sections
            .iter()
            .find(|(title, _)| title == section.title())
            .map(|(_, text)| text.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::{Profile, Section};
    use crate::Item;

    fn item(detail: &str) -> Item {
        Item::parse(
            "projects/atlas.md",
            &format!("---\nkind: profile\n---\nMatch results API.\n\n{detail}\n"),
        )
        .unwrap()
    }

    #[test]
    fn the_summary_and_sections_are_read() {
        let profile = Profile::of(&item(
            "Called: \"the API\", \"results\".\nOwns: matches.\nA note.\n\n## Where things are\n- Match lifecycle: services/match.go\n\n## Runs\nproduction from main\n\n## Pets\nA cat.",
        ));
        assert_eq!(profile.what, "Match results API.");
        assert_eq!(profile.called.as_deref(), Some("\"the API\", \"results\"."));
        assert_eq!(profile.owns.as_deref(), Some("matches."));
        assert_eq!(profile.uses, None);
        assert_eq!(profile.notes, ["A note."]);
        assert_eq!(
            profile.section(Section::WhereThingsAre),
            Some("- Match lifecycle: services/match.go")
        );
        assert_eq!(profile.section(Section::Runs), Some("production from main"));
        assert_eq!(profile.section(Section::Contracts), None);
        assert_eq!(profile.sections[2], ("Pets".into(), "A cat.".into()));
    }

    #[test]
    fn a_profile_without_sections_is_its_line() {
        let profile = Profile::of(&item(""));
        assert_eq!(
            profile,
            Profile {
                what: "Match results API.".into(),
                ..Profile::default()
            }
        );
    }
}

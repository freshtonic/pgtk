//! The PostgreSQL versions that pgtk-sql can target.

use std::fmt;

/// The oldest version that pgtk-sql can target.
const OLDEST: u8 = 14;
/// The newest version that pgtk-sql can target.
const NEWEST: u8 = 19;

/// One Target Version of pgtk-sql.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Version(u8);

impl Version {
    /// Returns the version that a Cargo feature of pgtk-sql selects, such as `pg18`.
    pub fn from_feature(feature: &str) -> Option<Self> {
        Self::through(Self(NEWEST)).find(|version| version.feature() == feature)
    }

    /// Returns every version from the oldest to `last`.
    pub fn through(last: Self) -> impl Iterator<Item = Self> {
        (OLDEST..=last.0).map(Self)
    }

    /// Returns the Cargo feature that selects this version.
    pub fn feature(self) -> String {
        format!("pg{}", self.0)
    }

    /// Returns the features that Cargo turns on for this version.
    pub fn features(self) -> Vec<String> {
        std::iter::once(self.feature())
            .chain((OLDEST + 1..=self.0).map(|version| format!("since-pg{version}")))
            .collect()
    }

    /// Returns the major version number, such as `18`.
    pub fn number(self) -> String {
        self.0.to_string()
    }

    /// Returns whether pgtk-sql knows no earlier version.
    pub fn is_oldest(self) -> bool {
        self.0 == OLDEST
    }

    /// Returns the version as a page states the origin of a node. pgtk-sql does not know when a
    /// node of the oldest version came to PostgreSQL.
    pub fn since(self) -> String {
        if self.is_oldest() {
            format!("{self} or earlier")
        } else {
            self.to_string()
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "PostgreSQL {}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keeps the versions and their features the same as the manifest of the grammar.
    #[test]
    fn the_features_are_those_of_the_grammar() {
        let manifest = include_str!("../../pgtk-sql-grammar/Cargo.toml");
        let declared = manifest
            .lines()
            .filter(|line| line.starts_with("pg") && line.contains(" = ["))
            .collect::<Vec<_>>();
        let expected = Version::through(Version(NEWEST))
            .map(|version| {
                let implied = version.features()[1..]
                    .iter()
                    .map(|feature| format!("\"{feature}\""))
                    .collect::<Vec<_>>();
                format!("{} = [{}]", version.feature(), implied.join(", "))
            })
            .collect::<Vec<_>>();
        assert_eq!(declared, expected);
    }
}

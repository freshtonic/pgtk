//! The names near a misspelled one, for the help of an Explanation.

/// The largest edit distance at which a name is near another, as
/// `MAX_FUZZY_DISTANCE` in PostgreSQL's `parse_relation.c`.
const MAX_DISTANCE: usize = 3;

/// The Levenshtein distance between two names, in characters.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0; b.len() + 1];
    for (i, ca) in a.chars().enumerate() {
        current[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(ca != *cb);
            current[j + 1] = substitution.min(previous[j + 1] + 1).min(current[j] + 1);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

/// The candidates nearest to `name`, in the order they come, each once.
///
/// A candidate is near when at most [`MAX_DISTANCE`] edits and at most half
/// the characters of `name` separate them, as PostgreSQL's
/// `updateFuzzyAttrMatchState` decides. Only the candidates at the smallest
/// distance are kept. `name` itself is never a candidate.
pub(crate) fn nearest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let limit = MAX_DISTANCE.min(name.chars().count() / 2);
    let mut best = limit + 1;
    let mut found: Vec<&'a str> = Vec::new();
    for candidate in candidates {
        if candidate.is_empty() || candidate == name {
            continue;
        }
        let d = distance(name, candidate);
        if d < best {
            best = d;
            found.clear();
        }
        if d == best && !found.contains(&candidate) {
            found.push(candidate);
        }
    }
    found
}

/// A list of names, each in backticks, joined as English joins them.
pub(crate) fn names_in_words(names: &[&str], conjunction: &str) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.as_slice() {
        [] => String::new(),
        [only] => only.clone(),
        [init @ .., last] => format!("{} {conjunction} {last}", init.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_counts_edits() {
        assert_eq!(distance("relname", "relname"), 0);
        assert_eq!(distance("relnmae", "relname"), 2);
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("kitten", "sitting"), 3);
    }

    #[test]
    fn nearest_keeps_the_closest_names() {
        let names = ["relname", "relnamespace", "relkind", "oid"];
        assert_eq!(nearest("relnmae", names), ["relname"]);
        assert_eq!(nearest("relkinds", names), ["relkind"]);
        // Too far from any name.
        assert!(nearest("xyz", names).is_empty());
        // Two names at the same distance.
        assert_eq!(nearest("ab", ["aa", "bb", "abc"]), ["aa", "bb", "abc"]);
    }

    #[test]
    fn names_join_as_english() {
        assert_eq!(names_in_words(&["a"], "or"), "`a`");
        assert_eq!(names_in_words(&["a", "b"], "or"), "`a` or `b`");
        assert_eq!(names_in_words(&["a", "b", "c"], "and"), "`a`, `b` and `c`");
    }
}

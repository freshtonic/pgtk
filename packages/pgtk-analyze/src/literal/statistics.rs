//! The input functions of `pg_ndistinct` and `pg_dependencies`, the values of
//! extended statistics. Before 19 these types have no input.

use pgtk_sql::TargetVersion;

use super::LiteralError;
use super::builtin::{Checked, Context, FloatKind, INVALID_TEXT, Refusal, float, integer};
use super::json::{self, Reader};

/// `STATS_MAX_DIMENSIONS`.
const COLUMNS_MAX: usize = 8;

const ATTRIBUTES: &str = "attributes";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Statistics {
    Distinct,
    Dependencies,
}

impl Statistics {
    fn name(self) -> &'static str {
        match self {
            Self::Distinct => "pg_ndistinct",
            Self::Dependencies => "pg_dependencies",
        }
    }

    /// The keys of an item, in the order in which PostgreSQL looks for them.
    fn keys(self) -> &'static [&'static str] {
        match self {
            Self::Distinct => &[ATTRIBUTES, "ndistinct"],
            Self::Dependencies => &[ATTRIBUTES, "dependency", "degree"],
        }
    }
}

/// `pg_ndistinct_in` and `pg_dependencies_in`.
pub(super) fn check(context: &Context<'_>, statistics: Statistics, text: &str) -> Checked {
    if context.version < TargetVersion::Pg19 {
        return Err(no_input(statistics.name()));
    }
    let mut items = Items {
        statistics,
        version: context.version,
        text,
        place: Place::Start,
        item: Item::default(),
        items: Vec::new(),
        refused: false,
    };
    let parsed = json::parse(text, context.is_utf8(), context.version, &mut items);
    match parsed {
        Err(Refusal::Error(_)) if !items.refused => {
            Err(items.malformed("Input data must be valid JSON."))
        }
        Err(refusal) => Err(refusal),
        Ok(()) => items.compare(),
    }
}

/// The error of a type that accepts no text.
pub(super) fn no_input(ty: &str) -> Refusal {
    LiteralError::new("0A000", format!("cannot accept a value of type {ty}")).into()
}

/// What the text needs next.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Start,
    Item,
    Key,
    /// The value of `attributes`.
    Attributes,
    Attribute,
    /// The value of another key.
    Value(&'static str),
    End,
}

#[derive(Default)]
struct Item {
    keys: Vec<&'static str>,
    attributes: Vec<i128>,
    dependency: i128,
}

/// The items of a text, as its parser finds them.
struct Items<'t> {
    statistics: Statistics,
    version: TargetVersion,
    text: &'t str,
    place: Place,
    item: Item,
    items: Vec<Item>,
    /// Whether an error is from here and not from the JSON parser.
    refused: bool,
}

impl Items<'_> {
    fn malformed(&self, detail: impl Into<String>) -> Refusal {
        let mut error = LiteralError::new(
            INVALID_TEXT,
            format!("malformed {}: \"{}\"", self.statistics.name(), self.text),
        );
        error.detail = Some(detail.into());
        error.into()
    }

    fn refuse(&mut self, detail: impl Into<String>) -> Checked {
        self.refused = true;
        Err(self.malformed(detail))
    }

    fn incorrect(&mut self, key: &str) -> Checked {
        self.refuse(format!("Key \"{key}\" has an incorrect value."))
    }

    fn attribute(&mut self, value: &str) -> Checked {
        let Some(number) = known(integer(value, "smallint", 15, self.version))? else {
            return self.incorrect(ATTRIBUTES);
        };
        if !is_column(number) {
            return self.refuse(format!(
                "Invalid \"{ATTRIBUTES}\" element has been found: {number}."
            ));
        }
        // The columns come first, and then the expressions as -1, -2 and so on.
        if let Some(previous) = self.item.attributes.last().copied()
            && !(number < previous && number < 0 || previous > 0 && number > previous)
        {
            return self.refuse(format!(
                "Invalid \"{ATTRIBUTES}\" element has been found: {number} cannot follow {previous}."
            ));
        }
        self.item.attributes.push(number);
        Ok(())
    }

    /// `build_mvndistinct` and `build_mvdependencies`: compare the items with
    /// each other.
    fn compare(&self) -> Checked {
        for (index, item) in self.items.iter().enumerate() {
            let is_same = |other: &Item| {
                other.attributes == item.attributes && other.dependency == item.dependency
            };
            if self.items[..index].iter().any(is_same) {
                let list = list(&item.attributes);
                let start = format!("Duplicated \"{ATTRIBUTES}\" array has been found: [{list}]");
                return Err(self.malformed(match self.statistics {
                    Statistics::Distinct => format!("{start}."),
                    Statistics::Dependencies => format!(
                        "{start} for key \"dependency\" and value {}.",
                        item.dependency
                    ),
                }));
            }
        }
        if self.statistics == Statistics::Dependencies {
            return Ok(());
        }
        let Some(most) = self.items.iter().map(|item| item.attributes.len()).max() else {
            return Ok(());
        };
        let Some(longest) = self.items.iter().find(|item| item.attributes.len() == most) else {
            return Ok(());
        };
        let outside = self.items.iter().find(|item| {
            let mut attributes = item.attributes.iter();
            !attributes.all(|number| longest.attributes.contains(number))
        });
        match outside {
            Some(item) => Err(self.malformed(format!(
                "\"{ATTRIBUTES}\" array [{}] must be a subset of array [{}].",
                list(&item.attributes),
                list(&longest.attributes)
            ))),
            None => Ok(()),
        }
    }
}

/// Whether a number can be a column, or an expression as a negative number.
fn is_column(number: i128) -> bool {
    number != 0 && number >= -(COLUMNS_MAX as i128)
}

/// The value of a number, or `None` when the input function refuses it.
fn known<T>(answer: Checked<T>) -> Checked<Option<T>> {
    match answer {
        Ok(value) => Ok(Some(value)),
        Err(Refusal::Error(_)) => Ok(None),
        Err(Refusal::NotSure) => Err(Refusal::NotSure),
    }
}

fn list(numbers: &[i128]) -> String {
    let numbers = numbers.iter().map(ToString::to_string).collect::<Vec<_>>();
    numbers.join(", ")
}

impl Reader for Items<'_> {
    const DECODES: bool = true;

    fn object_start(&mut self) -> Checked {
        match self.place {
            Place::Item => {
                self.place = Place::Key;
                Ok(())
            }
            Place::Start => self.refuse("Initial element must be an array."),
            Place::Attributes => self.refuse(format!(
                "Value of \"{ATTRIBUTES}\" must be an array of attribute numbers."
            )),
            Place::Attribute => self.refuse("Attribute lists can only contain attribute numbers."),
            Place::Value(key) => self.refuse(format!("Value of \"{key}\" must be an integer.")),
            // The parser of JSON does not find an object here.
            Place::Key | Place::End => Err(Refusal::NotSure),
        }
    }

    fn object_end(&mut self) -> Checked {
        let keys = self.statistics.keys();
        if let Some(key) = keys.iter().find(|key| !self.item.keys.contains(key)) {
            return self.refuse(format!("Item must contain \"{key}\" key."));
        }
        let (least, most, what) = match self.statistics {
            Statistics::Distinct => (2, COLUMNS_MAX, "attributes"),
            Statistics::Dependencies => (1, COLUMNS_MAX - 1, "elements"),
        };
        if !(least..=most).contains(&self.item.attributes.len()) {
            return self.refuse(format!(
                "The \"{ATTRIBUTES}\" key must contain an array of at least {least} and no more than {most} {what}."
            ));
        }
        let item = std::mem::take(&mut self.item);
        if item.attributes.contains(&item.dependency) {
            return self.refuse(format!(
                "Item \"dependency\" with value {} has been found in the \"{ATTRIBUTES}\" list.",
                item.dependency
            ));
        }
        self.items.push(item);
        self.place = Place::Item;
        Ok(())
    }

    fn array_start(&mut self) -> Checked {
        self.place = match self.place {
            Place::Start => Place::Item,
            Place::Attributes => Place::Attribute,
            _ => return self.refuse("Array has been found at an unexpected location."),
        };
        Ok(())
    }

    fn array_end(&mut self) -> Checked {
        if self.place == Place::Attribute {
            if self.item.attributes.is_empty() {
                return self.refuse(format!(
                    "The \"{ATTRIBUTES}\" key must be a non-empty array."
                ));
            }
            self.place = Place::Key;
        } else {
            if self.items.is_empty() {
                return self.refuse("Item array cannot be empty.");
            }
            self.place = Place::End;
        }
        Ok(())
    }

    fn field(&mut self, name: &str) -> Checked {
        let keys = self.statistics.keys();
        let Some(key) = keys.iter().copied().find(|key| *key == name) else {
            return self.refuse(match self.statistics {
                Statistics::Distinct => "Only allowed keys are \"attributes\" and \"ndistinct\".",
                Statistics::Dependencies => {
                    "Only allowed keys are \"attributes\", \"dependency\", and \"degree\"."
                }
            });
        };
        if self.item.keys.contains(&key) {
            return self.refuse(format!("Multiple \"{key}\" keys are not allowed."));
        }
        self.item.keys.push(key);
        self.place = if key == ATTRIBUTES {
            Place::Attributes
        } else {
            Place::Value(key)
        };
        Ok(())
    }

    fn element(&mut self, is_null: bool) -> Checked {
        if !is_null {
            Ok(())
        } else if self.place == Place::Attribute {
            self.refuse("Attribute number array cannot be null.")
        } else {
            self.refuse("Item list elements cannot be null.")
        }
    }

    fn scalar(&mut self, value: &str, _is_number: bool) -> Checked {
        let key = match self.place {
            Place::Attribute => return self.attribute(value),
            Place::Value(key) => key,
            _ => return self.refuse("Unexpected scalar has been found."),
        };
        let accepted = match key {
            "degree" => known(float(value, FloatKind::Double, self.version))?.is_some(),
            "ndistinct" => known(integer(value, "integer", 31, self.version))?.is_some(),
            _ => match known(integer(value, "smallint", 15, self.version))? {
                Some(number) if !is_column(number) => {
                    return self.refuse(format!("Key \"{key}\" has an incorrect value: {number}."));
                }
                Some(number) => {
                    self.item.dependency = number;
                    true
                }
                None => false,
            },
        };
        if !accepted {
            return self.incorrect(key);
        }
        self.place = Place::Key;
        Ok(())
    }
}

//! Reads the keys of one table and reports every problem with its position.

use std::collections::BTreeMap;
use std::ops::{Range, RangeInclusive};

use toml::{Spanned, Value};

/// A table whose allowed keys depend on another key.
pub(super) type RawTable = BTreeMap<Spanned<String>, Spanned<Value>>;

/// The table that describes a port or a parameter: `"midi"` stands for
/// `{ type = "midi" }`. Its keys are all reported at the position of `value`.
pub(super) fn table(
    value: Spanned<Value>,
    owner: &str,
    problems: &mut Problems,
) -> Option<RawTable> {
    let span = value.span();
    let entry = |(key, value)| {
        (
            Spanned::new(span.clone(), key),
            Spanned::new(span.clone(), value),
        )
    };
    match value.into_inner() {
        Value::Table(table) => Some(table.into_iter().map(entry).collect()),
        text @ Value::String(_) => Some(RawTable::from([entry(("type".into(), text))])),
        _ => {
            let reason = format!("{owner}: expected a type such as \"midi\", or a table");
            problems.add(span, reason);
            None
        }
    }
}

/// Whether it can be shown as a title: something on a single line.
pub(super) fn is_title(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains(char::is_control)
}

/// Removes a key from the table and returns its value.
pub(super) fn take(table: &mut RawTable, key: &str) -> Option<Spanned<Value>> {
    let found = table.keys().find(|k| k.get_ref() == key)?.clone();
    table.remove(&found)
}

/// A problem and the byte range it comes from.
#[derive(Debug)]
pub(super) struct Problem {
    pub span: Option<Range<usize>>,
    pub reason: String,
}

#[derive(Default)]
pub(super) struct Problems {
    pub errors: Vec<Problem>,
    /// Probable mistakes that do not prevent running.
    pub warnings: Vec<Problem>,
}

impl Problems {
    pub fn add(&mut self, span: Range<usize>, reason: impl Into<String>) {
        self.errors.push(Problem {
            span: Some(span),
            reason: reason.into(),
        });
    }

    pub fn warn(&mut self, span: Range<usize>, reason: impl Into<String>) {
        self.warnings.push(Problem {
            span: Some(span),
            reason: reason.into(),
        });
    }
}

pub(super) struct Fields<'a> {
    table: RawTable,
    /// Where to report a missing key.
    span: Range<usize>,
    owner: String,
    problems: &'a mut Problems,
}

impl<'a> Fields<'a> {
    pub fn new(
        table: RawTable,
        span: Range<usize>,
        owner: String,
        problems: &'a mut Problems,
    ) -> Self {
        Self {
            table,
            span,
            owner,
            problems,
        }
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub fn problems(&mut self) -> &mut Problems {
        self.problems
    }

    pub fn set_owner(&mut self, owner: String) {
        self.owner = owner;
    }

    pub fn error(&mut self, span: Range<usize>, reason: impl AsRef<str>) {
        let reason = format!("{}: {}", self.owner, reason.as_ref());
        self.problems.add(span, reason);
    }

    pub fn warn(&mut self, span: Range<usize>, reason: &str) {
        self.problems
            .warn(span, format!("{}: {reason}", self.owner));
    }

    pub fn optional(&mut self, key: &str) -> Option<Spanned<Value>> {
        take(&mut self.table, key)
    }

    pub fn span_of(&self, key: &str) -> Option<Range<usize>> {
        let (_, value) = self.table.iter().find(|(k, _)| k.get_ref() == key)?;
        Some(value.span())
    }

    pub fn required(&mut self, key: &str) -> Option<Spanned<Value>> {
        let value = self.optional(key);
        if value.is_none() {
            self.error(self.span.clone(), format!("missing key `{key}`"));
        }
        value
    }

    /// Reports the keys that nothing asked for.
    pub fn finish(mut self) -> &'a mut Problems {
        for (key, _) in std::mem::take(&mut self.table) {
            self.error(key.span(), format!("unknown key `{}`", key.get_ref()));
        }
        self.problems
    }

    pub fn string(&mut self, key: &str, value: Option<Spanned<Value>>) -> Option<Spanned<String>> {
        let value = value?;
        let span = value.span();
        match value.into_inner() {
            Value::String(text) if !text.trim().is_empty() => Some(Spanned::new(span, text)),
            _ => {
                self.error(span, format!("`{key}` must be a non-empty string"));
                None
            }
        }
    }

    /// The optional key `names` of a selector: one for each of its positions,
    /// which the key `counted` gives. They are only shown.
    pub fn check_names(&mut self, count: usize, counted: &str) {
        let Some(names) = self.optional("names") else {
            return;
        };
        let Some(list) = names.get_ref().as_array() else {
            self.error(names.span(), "`names` must be a list of texts");
            return;
        };
        if !list.iter().all(|name| name.as_str().is_some_and(is_title)) {
            self.error(
                names.span(),
                "each of the `names` must be a text of one line",
            );
        } else if list.len() != count {
            let reason = format!(
                "`names` must have as many elements as {counted}, {count}, not {}",
                list.len()
            );
            self.error(names.span(), reason);
        }
    }

    pub fn integer<T: TryFrom<i64>>(
        &mut self,
        key: &str,
        value: Option<Spanned<Value>>,
        range: RangeInclusive<i64>,
    ) -> Option<T> {
        let value = value?;
        let number = in_range(value.get_ref(), &range);
        if number.is_none() {
            self.error(
                value.span(),
                format!(
                    "`{key}` must be an integer from {} to {}",
                    range.start(),
                    range.end()
                ),
            );
        }
        number
    }

    /// A list with at least one element.
    pub fn integers<T: TryFrom<i64>>(
        &mut self,
        key: &str,
        value: Option<Spanned<Value>>,
        range: RangeInclusive<i64>,
    ) -> Option<Vec<T>> {
        let value = value?;
        let list = value.get_ref().as_array().and_then(|items| {
            items
                .iter()
                .map(|item| in_range(item, &range))
                .collect::<Option<Vec<T>>>()
        });
        let reason = match &list {
            Some(list) if list.is_empty() => format!("`{key}` must not be empty"),
            Some(_) => return list,
            None => format!(
                "`{key}` must be a list of integers from {} to {}",
                range.start(),
                range.end()
            ),
        };
        self.error(value.span(), reason);
        None
    }
}

fn in_range<T: TryFrom<i64>>(value: &Value, range: &RangeInclusive<i64>) -> Option<T> {
    let number = value.as_integer().filter(|n| range.contains(n))?;
    T::try_from(number).ok()
}

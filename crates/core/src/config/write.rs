//! Puts what a person has changed elsewhere, such as in a web page, into the
//! text of a file, with the fewest changes: its comments stay.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt;

use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde::ser::{Serialize, Serializer};
use toml_edit::{
    Array, ArrayOfTables, Decor, DocumentMut, InlineTable, Item, Key, RawString, Table, TableLike,
    Value,
};

/// The content that a file must have. It is read from JSON, for example.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft(Entries);

/// The content of some files, or `None` for one that is not there.
type Drafts = BTreeMap<String, Option<Draft>>;

/// The changes that a page makes to the files. The order of the keys counts for
/// what is new: it is written in the same one.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct Edit {
    /// The new content of some files.
    pub files: Drafts,
    /// What they said when the changes were begun.
    pub from: Drafts,
    /// The new text of some files, in place of the one that they have. What is
    /// also in `files` changes this text.
    pub texts: BTreeMap<String, String>,
    /// For each of them, its text when it was begun.
    pub read: BTreeMap<String, Option<String>>,
    /// For a new file, which other one it was made from: it keeps its comments.
    pub like: BTreeMap<String, String>,
}

impl Draft {
    /// The content of a file, in its order.
    ///
    /// # Errors
    /// Says why `text` cannot be read.
    pub fn read(text: &str) -> Result<Self, String> {
        Ok(Self(entries(parse(text)?.as_table())))
    }

    /// Whether `text` says the same, whatever its comments.
    ///
    /// # Errors
    /// Says why `text` cannot be read.
    pub fn is_same(&self, text: &str) -> Result<bool, String> {
        Ok(is_same_table(parse(text)?.as_table(), &self.0))
    }
}

fn entries(table: &dyn TableLike) -> Entries {
    let entries = table.iter();
    entries
        .map(|(key, item)| (key.to_owned(), data(item)))
        .collect()
}

fn data(item: &Item) -> Data {
    match item {
        Item::Value(value) => data_of(value),
        Item::Table(table) => Data::Table(entries(table)),
        Item::ArrayOfTables(tables) => Data::List(
            tables
                .iter()
                .map(|table| Data::Table(entries(table)))
                .collect(),
        ),
        Item::None => Data::Table(Entries::new()),
    }
}

fn data_of(value: &Value) -> Data {
    match value {
        Value::Boolean(value) => Data::Bool(*value.value()),
        Value::Integer(value) => Data::Integer(*value.value()),
        Value::Float(value) => Data::Float(*value.value()),
        Value::String(value) => Data::Text(value.value().clone()),
        // No key takes one.
        Value::Datetime(value) => Data::Text(value.value().to_string()),
        Value::Array(array) => Data::List(array.iter().map(data_of).collect()),
        Value::InlineTable(table) => Data::Table(entries(table)),
    }
}

/// In the order in which they are given.
type Entries = Vec<(String, Data)>;

#[derive(Clone, Debug, PartialEq)]
enum Data {
    Bool(bool),
    Integer(i64),
    Float(f64),
    Text(String),
    List(Vec<Data>),
    Table(Entries),
}

/// Changes `text`, the content of a TOML file, until it holds what `draft`
/// says. What does not change keeps its text, with its comments; what moves or
/// takes another name takes them along. An empty text makes a new file.
///
/// The order of the keys means nothing in a draft: new ones come last, but the
/// tables of a patch come before its flows.
///
/// # Errors
/// Says why `text` cannot be read.
pub fn merge(text: &str, draft: &Draft) -> Result<String, String> {
    let (head, body) = split_head(text);
    // As if something came first: each table stays apart from what is added
    // before it.
    let mut document = parse(&format!("\n{body}"))?;
    if is_same_table(document.as_table(), &draft.0) {
        return Ok(text.into());
    }
    update_table(document.as_table_mut(), &draft.0, Place::Root);
    place_before_flows(document.as_table_mut());
    let result = document.to_string();
    let mut result = format!("{head}{}", result.trim_start_matches('\n'));
    if body.is_empty() {
        // What was put before it is after it, now that it has tables.
        result.truncate(result.trim_end().len());
        result.push('\n');
    }
    // The text must never say anything else than the draft.
    if is_same_table(parse(&result)?.as_table(), &draft.0) {
        Ok(result)
    } else {
        Err("this change can only be made in the text of the file".into())
    }
}

fn parse(text: &str) -> Result<DocumentMut, String> {
    text.parse()
        .map_err(|error: toml_edit::TomlError| error.message().to_owned())
}

/// Separates the comments that open a file, up to an empty line: they are about
/// the whole file.
fn split_head(text: &str) -> (&str, &str) {
    let mut end = 0;
    let mut position = 0;
    for line in text.split_inclusive('\n') {
        position += line.len();
        match line.trim() {
            "" => end = position,
            line if line.starts_with('#') => {}
            _ => break,
        }
    }
    text.split_at(end)
}

/// Where a table is, which tells how to write what is added to it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Root,
    /// A table that holds others, each with its header, such as `inputs`.
    Family,
    /// Another table with a header.
    Header,
    /// Between braces.
    Inline,
}

impl Place {
    /// The place of a table with a header, from that of its parent.
    fn of(self, key: &str) -> Self {
        let family = matches!(key, "inputs" | "outputs" | "scenes");
        if self == Self::Root && family {
            Self::Family
        } else {
            Self::Header
        }
    }
}

/// Lists that are written with one `[[header]]` for each table.
const REPEATED: [&str; 3] = ["flows", "routes", "send"];

/// Gives `table` these entries. Returns whether some came or went.
fn update_table(table: &mut dyn TableLike, entries: &Entries, place: Place) -> bool {
    let gone = table.iter().map(|(key, _)| key.to_owned());
    let gone: Vec<String> = gone
        .filter(|key| entries.iter().all(|(name, _)| name != key))
        .collect();
    let mut gone: Vec<(Decor, Item)> = gone
        .iter()
        .filter_map(|key| {
            let decor = table.key(key)?.leaf_decor().clone();
            Some((decor, table.remove(key)?))
        })
        .collect();
    let mut resized = !gone.is_empty();
    for (key, data) in entries {
        if let Some(item) = table.get_mut(key) {
            if update(item, data, key, place) {
                continue;
            }
            // Of another kind.
            table.remove(key);
        }
        resized = true;
        // One that only changes its name.
        let same = gone.iter().position(|(_, item)| is_same(item, data));
        if let Some((decor, item)) = same.map(|position| gone.remove(position)) {
            table.insert(key, item);
            if let Some(mut key) = table.key_mut(key) {
                *key.leaf_decor_mut() = decor;
            }
        } else {
            let place = match place {
                // Like its neighbours: `keys = "midi"` has no header.
                Place::Family if table.iter().any(|(_, item)| item.is_value()) => Place::Header,
                place => place,
            };
            table.insert(key, create(data, key, place));
        }
    }
    resized
}

/// Gives `item`, the value of `key`, this content. Returns whether it could:
/// a value cannot become a table with a header, or the other way round.
fn update(item: &mut Item, data: &Data, key: &str, place: Place) -> bool {
    if is_same(item, data) {
        return true;
    }
    match (item, data) {
        (Item::Table(table), Data::Table(entries)) => {
            update_table(table, entries, place.of(key));
            if entries.is_empty() {
                // It would be left out.
                table.set_implicit(false);
                table.set_dotted(false);
            }
        }
        (Item::ArrayOfTables(tables), Data::List(list)) if is_tables(list) => {
            update_tables(tables, list);
        }
        (Item::Value(old), _) => update_value(old, data),
        _ => return false,
    }
    true
}

fn update_value(old: &mut Value, data: &Data) {
    match (old, data) {
        (Value::InlineTable(table), Data::Table(entries)) => {
            if update_table(table, entries, Place::Inline) && is_on_a_line(table) {
                table.fmt();
            }
            if entries.is_empty() {
                table.set_dotted(false);
            }
        }
        (Value::Array(array), Data::List(list)) if !array.is_empty() => update_array(array, list),
        (old, data) if !is_same_value(old, data) => {
            let decor = old.decor().clone();
            *old = value(data);
            *old.decor_mut() = decor;
        }
        _ => {}
    }
}

/// Whether nothing would be lost by writing it with the usual spaces.
fn is_on_a_line(table: &InlineTable) -> bool {
    let decors = table.iter().flat_map(|(key, value)| {
        let key = table.key(key).map(Key::leaf_decor);
        key.into_iter().chain([value.decor()])
    });
    let mut around = decors.flat_map(|decor| [decor.prefix(), decor.suffix()]);
    let is_plain = |raw: &RawString| !text(Some(raw)).contains(['\n', '#']);
    is_plain(table.trailing()) && around.all(|raw| raw.is_none_or(is_plain))
}

fn text(raw: Option<&RawString>) -> &str {
    raw.and_then(RawString::as_str).unwrap_or_default()
}

fn update_tables(tables: &mut ArrayOfTables, list: &[Data]) {
    let pairs = pair(&tables.iter().collect::<Vec<_>>(), list, |table, data| {
        likeness(*table, data)
    });
    let mut old: Vec<Option<Table>> = tables.iter().cloned().map(Some).collect();
    tables.clear();
    for (data, from) in list.iter().zip(&pairs) {
        let Data::Table(entries) = data else { continue };
        let kept = from.and_then(|from| old[from].take());
        tables.push(match kept {
            Some(mut table) => {
                update_table(&mut table, entries, Place::Header);
                table
            }
            None => create_table(entries, Place::Header),
        });
    }
    let order: Vec<usize> = pairs.into_iter().flatten().collect();
    if !order.is_sorted() {
        // Tables are written in the order of their positions, and then in that
        // of the list.
        let first = tables.iter().filter_map(Table::position).min();
        tables.iter_mut().for_each(|table| place_at(table, first));
    }
}

/// What a patch declares is read before the flows that use it, also when it is
/// new.
fn place_before_flows(root: &mut Table) {
    let flows = root.get("flows").and_then(Item::as_array_of_tables);
    let first = flows.and_then(|flows| flows.iter().filter_map(Table::position).min());
    let Some(first) = first else { return };
    for (_, item) in root.iter_mut() {
        if let Item::Table(table) = item
            && table.position().is_none()
        {
            place_at(table, Some(first - 1));
        }
    }
}

fn place_at(table: &mut Table, position: Option<isize>) {
    table.set_position(position);
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(table) => place_at(table, position),
            Item::ArrayOfTables(tables) => {
                tables
                    .iter_mut()
                    .for_each(|table| place_at(table, position));
            }
            _ => {}
        }
    }
}

/// A value of an array, with the comments that go with it.
struct Element {
    /// The lines above, and the indentation.
    before: String,
    value: Value,
    /// After the comma, on the same line.
    after: String,
}

fn update_array(array: &mut Array, list: &[Data]) {
    let pairs = pair(&array.iter().collect::<Vec<_>>(), list, |value, data| {
        value
            .as_inline_table()
            .map_or(0, |table| likeness(table, data))
    });
    // The comment after a comma is stored with what follows it.
    let mut elements: Vec<Element> = Vec::new();
    for value in array.iter() {
        let prefix = text(value.decor().prefix());
        let (after, before) = split_line(prefix);
        if let Some(previous) = elements.last_mut() {
            previous.after = after.into();
        }
        elements.push(Element {
            before: if elements.is_empty() { prefix } else { before }.into(),
            value: value.clone(),
            after: String::new(),
        });
    }
    let end = text(Some(array.trailing())).to_owned();
    let (after, end) = split_line(&end);
    let mut end = end.to_owned();
    match elements.last_mut() {
        Some(last) if array.trailing_comma() => last.after = after.into(),
        _ => end.insert_str(0, after),
    }

    let first = elements[0].before.clone();
    // A new line, with the same indentation.
    let line = elements.iter().find_map(|element| {
        let start = element.before.rfind('\n')?;
        Some(element.before[start..].to_owned())
    });
    let mut old: Vec<Option<Element>> = elements.into_iter().map(Some).collect();
    array.clear();
    let mut after = String::new();
    for (position, (data, from)) in list.iter().zip(&pairs).enumerate() {
        let kept = from.and_then(|from| old[from].take());
        let mut element = match kept {
            Some(mut element) => {
                update_value(&mut element.value, data);
                element
            }
            None => Element {
                before: line.clone().unwrap_or_default(),
                value: value(data),
                after: String::new(),
            },
        };
        if !element.before.contains('\n') {
            element.before = match (&line, position) {
                (Some(line), _) if position > 0 || !after.is_empty() => line.clone(),
                (_, 0) => first.clone(),
                _ => " ".into(),
            };
        }
        let before = format!("{after}{}", element.before);
        element.value.decor_mut().set_prefix(before);
        array.push_formatted(element.value);
        after = element.after;
    }
    if array.is_empty() {
        array.set_trailing_comma(false);
        array.set_trailing("");
    } else {
        array.set_trailing(format!("{after}{end}"));
    }
}

/// Separates what is on the first line if it has a comment.
fn split_line(text: &str) -> (&str, &str) {
    let line = text.find('\n').unwrap_or(text.len());
    if text[..line].contains('#') {
        text.split_at(line)
    } else {
        ("", text)
    }
}

/// How many entries of `table` stay for 100 entries. 0 if they are less than a
/// half.
fn likeness(table: &dyn TableLike, data: &Data) -> usize {
    let Data::Table(entries) = data else { return 0 };
    let same = entries.iter().filter(|(key, data)| {
        let item = table.get(key);
        item.is_some_and(|item| is_same(item, data))
    });
    let same = same.count() * 100 / table.len().max(entries.len()).max(1);
    if same >= 50 { same } else { 0 }
}

/// Finds which element of `old` each one of `new` comes from: first those that
/// have not changed, even if they have moved, then those that look the same. If
/// only a half is the same, they must also be at the same place among the first.
fn pair<T: Same>(
    old: &[T],
    new: &[Data],
    likeness: impl Fn(&T, &Data) -> usize,
) -> Vec<Option<usize>> {
    let mut free = vec![true; old.len()];
    let exact: Vec<Option<usize>> = new
        .iter()
        .map(|data| {
            let found = (0..old.len()).find(|&i| free[i] && old[i].is_same(data))?;
            free[found] = false;
            Some(found)
        })
        .collect();
    let mut pairs = exact.clone();
    for (position, data) in new.iter().enumerate() {
        if pairs[position].is_some() {
            continue;
        }
        let start = exact[..position].iter().flatten().max();
        let start = start.map_or(0, |last| last + 1);
        let end = exact[position..].iter().flatten().min();
        let end = end.map_or(old.len(), |first| *first);
        let here = |i: usize| (start..end).contains(&i);
        let found = (0..old.len())
            .filter(|&i| free[i])
            .map(|i| (likeness(&old[i], data), here(i), i))
            .filter(|&(likeness, here, _)| likeness > 50 || likeness > 0 && here)
            .max_by_key(|&(likeness, here, i)| (likeness, here, Reverse(i.abs_diff(position))))
            .map(|(_, _, i)| i)
            // Replaced, where it is.
            .or_else(|| {
                let same_place = old.len() == new.len() && here(position);
                (same_place && free[position]).then_some(position)
            });
        if let Some(found) = found {
            free[found] = false;
            pairs[position] = Some(found);
        }
    }
    pairs
}

/// Something that can hold what a draft says.
trait Same {
    fn is_same(&self, data: &Data) -> bool;
}

impl Same for &Table {
    fn is_same(&self, data: &Data) -> bool {
        matches!(data, Data::Table(entries) if is_same_table(*self, entries))
    }
}

impl Same for &Value {
    fn is_same(&self, data: &Data) -> bool {
        is_same_value(self, data)
    }
}

fn is_same_table(table: &dyn TableLike, entries: &Entries) -> bool {
    let is_entry = |(key, data): &(String, Data)| {
        let item = table.get(key);
        item.is_some_and(|item| is_same(item, data))
    };
    table.len() == entries.len() && entries.iter().all(is_entry)
}

fn is_same(item: &Item, data: &Data) -> bool {
    match (item, data) {
        (Item::Value(value), _) => is_same_value(value, data),
        (Item::Table(table), _) => table.is_same(data),
        (Item::ArrayOfTables(tables), Data::List(list)) => {
            tables.len() == list.len()
                && tables
                    .iter()
                    .zip(list)
                    .all(|(table, data)| table.is_same(data))
        }
        _ => false,
    }
}

/// `1` is the same as `1.0`, which JSON does not tell apart.
#[expect(clippy::cast_precision_loss, clippy::float_cmp)]
fn is_same_value(value: &Value, data: &Data) -> bool {
    match (value, data) {
        (Value::Boolean(value), Data::Bool(data)) => value.value() == data,
        (Value::Integer(value), Data::Integer(data)) => value.value() == data,
        (Value::Integer(value), Data::Float(data)) => *value.value() as f64 == *data,
        (Value::Float(value), Data::Integer(data)) => *value.value() == *data as f64,
        (Value::Float(value), Data::Float(data)) => value.value() == data,
        (Value::String(value), Data::Text(data)) => value.value() == data,
        (Value::Array(array), Data::List(list)) => {
            let mut pairs = array.iter().zip(list);
            array.len() == list.len() && pairs.all(|(value, data)| is_same_value(value, data))
        }
        (Value::InlineTable(table), Data::Table(entries)) => is_same_table(table, entries),
        _ => false,
    }
}

fn is_tables(list: &[Data]) -> bool {
    !list.is_empty() && list.iter().all(|data| matches!(data, Data::Table(_)))
}

/// Something new in a table at `place`.
fn create(data: &Data, key: &str, place: Place) -> Item {
    match data {
        Data::Table(entries) if matches!(place, Place::Root | Place::Family) => {
            Item::Table(create_table(entries, place.of(key)))
        }
        Data::List(list)
            if place != Place::Inline && is_tables(list) && REPEATED.contains(&key) =>
        {
            let tables = list.iter().filter_map(|data| match data {
                Data::Table(entries) => Some(create_table(entries, Place::Header)),
                _ => None,
            });
            Item::ArrayOfTables(tables.collect())
        }
        _ => Item::Value(value(data)),
    }
}

fn create_table(entries: &Entries, place: Place) -> Table {
    let place = match place {
        Place::Family
            if !entries
                .iter()
                .all(|(_, data)| matches!(data, Data::Table(_))) =>
        {
            Place::Header
        }
        place => place,
    };
    let mut table = Table::new();
    for (key, data) in entries {
        table.insert(key, create(data, key, place));
    }
    // A header that would have nothing under it.
    table.set_implicit(!entries.is_empty() && table.iter().all(|(_, item)| !item.is_value()));
    table
}

fn value(data: &Data) -> Value {
    match data {
        Data::Bool(value) => (*value).into(),
        Data::Integer(value) => (*value).into(),
        Data::Float(value) => (*value).into(),
        Data::Text(value) => value.into(),
        Data::List(list) => {
            let mut array: Array = list.iter().map(value).collect();
            if list.len() > 1 && is_tables(list) {
                for value in array.iter_mut() {
                    value.decor_mut().set_prefix("\n  ");
                }
                array.set_trailing_comma(true);
                array.set_trailing("\n");
            }
            array.into()
        }
        Data::Table(entries) => {
            let entries = entries.iter().map(|(key, data)| (key, value(data)));
            entries.collect::<InlineTable>().into()
        }
    }
}

impl Serialize for Draft {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let entries = self.0.iter().map(|(key, data)| (key, data));
        serializer.collect_map(entries)
    }
}

impl Serialize for Data {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Bool(value) => serializer.serialize_bool(*value),
            Self::Integer(value) => serializer.serialize_i64(*value),
            Self::Float(value) => serializer.serialize_f64(*value),
            Self::Text(value) => serializer.serialize_str(value),
            Self::List(list) => serializer.collect_seq(list),
            Self::Table(entries) => {
                serializer.collect_map(entries.iter().map(|(key, data)| (key, data)))
            }
        }
    }
}

impl<'de> Deserialize<'de> for Draft {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Data::deserialize(deserializer)? {
            Data::Table(entries) => Ok(Self(entries)),
            _ => Err(D::Error::custom("a file must be a table")),
        }
    }
}

impl<'de> Deserialize<'de> for Data {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(DataVisitor)
    }
}

struct DataVisitor;

impl<'de> Visitor<'de> for DataVisitor {
    type Value = Data;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value of a TOML file")
    }

    fn visit_bool<E: Error>(self, value: bool) -> Result<Data, E> {
        Ok(Data::Bool(value))
    }

    fn visit_i64<E: Error>(self, value: i64) -> Result<Data, E> {
        Ok(Data::Integer(value))
    }

    fn visit_u64<E: Error>(self, value: u64) -> Result<Data, E> {
        let value = value.try_into();
        value
            .map(Data::Integer)
            .map_err(|_| E::custom("this number is too large"))
    }

    fn visit_f64<E: Error>(self, value: f64) -> Result<Data, E> {
        Ok(Data::Float(value))
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<Data, E> {
        Ok(Data::Text(value.into()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut values: A) -> Result<Data, A::Error> {
        let mut list = Vec::new();
        while let Some(value) = values.next_element()? {
            list.push(value);
        }
        Ok(Data::List(list))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut values: A) -> Result<Data, A::Error> {
        let mut entries = Entries::new();
        while let Some((key, value)) = values.next_entry::<String, _>()? {
            if entries.iter().any(|(name, _)| *name == key) {
                return Err(A::Error::custom(format!("`{key}` is there twice")));
            }
            entries.push((key, value));
        }
        Ok(Data::Table(entries))
    }
}

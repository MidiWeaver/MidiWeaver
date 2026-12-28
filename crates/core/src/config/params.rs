//! The parameters of a patch: their types, and their use in nodes as `"$name"`.

use std::collections::{BTreeMap, BTreeSet};

use toml::{Spanned, Value};

use super::fields::{Fields, Problems, RawTable, table};

/// The type of a value that a node or a parameter takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Numeric,
    Channel,
    Note,
    Cc,
    Intervals,
}

impl Kind {
    const ALL: [Self; 5] = [
        Self::Numeric,
        Self::Channel,
        Self::Note,
        Self::Cc,
        Self::Intervals,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::Numeric => "numeric",
            Self::Channel => "channel",
            Self::Note => "note",
            Self::Cc => "cc",
            Self::Intervals => "intervals",
        }
    }

    const fn expected(self) -> &'static str {
        match self {
            Self::Numeric => "a number from 0 to 1",
            Self::Channel => "an integer from 1 to 16",
            Self::Note | Self::Cc => "an integer from 0 to 127",
            Self::Intervals => "a list of different integers from -127 to 127",
        }
    }

    fn accepts(self, value: &Value) -> bool {
        let integer = |value: &Value, min, max| {
            value
                .as_integer()
                .is_some_and(|number| (min..=max).contains(&number))
        };
        match self {
            Self::Numeric => unit(value).is_some(),
            Self::Channel => integer(value, 1, 16),
            Self::Note | Self::Cc => integer(value, 0, 127),
            Self::Intervals => value.as_array().is_some_and(|items| {
                !items.is_empty()
                    && items.iter().all(|item| integer(item, -127, 127))
                    && (1..items.len()).all(|i| !items[..i].contains(&items[i]))
            }),
        }
    }

    /// What `key` of a node takes.
    fn of(key: &str) -> Option<Self> {
        Some(match key {
            "channel" => Self::Channel,
            "note" => Self::Note,
            "cc" => Self::Cc,
            "velocity" => Self::Numeric,
            "intervals" => Self::Intervals,
            _ => return None,
        })
    }

    /// What the list `key` of a node contains.
    fn of_items(key: &str) -> Option<Self> {
        Some(match key {
            "channels" => Self::Channel,
            "cc" | "except_cc" => Self::Cc,
            "out" => Self::Numeric,
            _ => return None,
        })
    }
}

/// A number from 0 to 1.
pub(super) fn unit(value: &Value) -> Option<f64> {
    #[allow(clippy::cast_precision_loss)]
    let number = value
        .as_float()
        .or(value.as_integer().map(|number| number as f64))?;
    (0.0..=1.0).contains(&number).then_some(number)
}

#[derive(Debug)]
enum Type {
    Plain(Kind),
    /// The value is a position in this list, from 0.
    Selector(Vec<Value>),
}

#[derive(Debug)]
pub(super) struct Param {
    kind: Type,
    pub default: Option<Value>,
}

impl Param {
    pub fn parse(name: &str, value: Spanned<Value>, problems: &mut Problems) -> Option<Self> {
        let owner = format!("parameter `{name}`");
        let span = value.span();
        let mut fields = Fields::new(table(value, &owner, problems)?, span, owner, problems);
        let name = fields.required("type");
        let name = fields.string("type", name)?;
        let (name_span, name) = (name.span(), name.into_inner());

        let kind = if name == "selector" {
            let options = fields.required("options")?;
            match options.get_ref().as_array() {
                Some(list) if !list.is_empty() => Type::Selector(list.clone()),
                _ => {
                    fields.error(options.span(), "`options` must be a non-empty list");
                    return None;
                }
            }
        } else if let Some(kind) = Kind::ALL.into_iter().find(|kind| kind.name() == name) {
            Type::Plain(kind)
        } else {
            let reason = format!(
                "unknown type `{name}` (expected numeric, selector, channel, note, cc or intervals)"
            );
            fields.error(name_span, reason);
            return None;
        };

        let default = fields.optional("default");
        let param = Self {
            kind,
            default: default.as_ref().map(|value| value.get_ref().clone()),
        };
        match default {
            Some(value) => {
                if let Err(expected) = param.check(value.get_ref()) {
                    fields.error(value.span(), format!("`default` must be {expected}"));
                }
            }
            // These types will be able to follow a control, whose position
            // may be unknown at startup.
            None if matches!(param.kind, Type::Plain(Kind::Numeric) | Type::Selector(_)) => {
                fields.error(name_span, format!("type `{name}` needs a `default`"));
            }
            None => {}
        }
        fields.finish();
        Some(param)
    }

    /// What the value should have been, if it is wrong.
    pub fn check(&self, value: &Value) -> Result<(), String> {
        match &self.kind {
            Type::Plain(kind) if !kind.accepts(value) => Err(kind.expected().into()),
            Type::Selector(options) if self.option(value).is_none() => {
                Err(format!("an integer from 0 to {}", options.len() - 1))
            }
            _ => Ok(()),
        }
    }

    /// Any valid value, to check a patch on its own.
    pub fn sample(&self) -> Value {
        match (&self.default, &self.kind) {
            (Some(value), _) => value.clone(),
            (None, Type::Plain(Kind::Channel)) => Value::Integer(1),
            (None, Type::Plain(Kind::Intervals)) => Value::Array(vec![Value::Integer(0)]),
            (None, _) => Value::Integer(0),
        }
    }

    fn option(&self, position: &Value) -> Option<&Value> {
        let Type::Selector(options) = &self.kind else {
            return None;
        };
        options.get(usize::try_from(position.as_integer()?).ok()?)
    }

    /// The value for a node that takes a `kind`; `None` if it does not fit.
    fn value(&self, kind: Kind, value: &Value) -> Option<Value> {
        match &self.kind {
            Type::Plain(own) => (*own == kind).then(|| value.clone()),
            // Every option must fit, not only the one selected now.
            Type::Selector(options) => options
                .iter()
                .all(|option| kind.accepts(option))
                .then(|| self.option(value).cloned())?,
        }
    }

    const fn type_name(&self) -> &'static str {
        match &self.kind {
            Type::Plain(kind) => kind.name(),
            Type::Selector(_) => "selector",
        }
    }
}

/// The parameters of a patch with the values of one route.
pub(super) struct Scope<'a> {
    pub params: &'a BTreeMap<String, Param>,
    pub values: &'a BTreeMap<String, Value>,
    /// Names that a node has used.
    pub used: BTreeSet<String>,
}

impl Scope<'_> {
    /// Replaces each `"$name"` in the table of a node. `None` if one is wrong.
    pub fn resolve(&mut self, node: &mut RawTable, problems: &mut Problems) -> Option<()> {
        let owner = node
            .iter()
            .find(|(key, _)| key.get_ref() == "node")
            .and_then(|(_, name)| name.get_ref().as_str())
            .map_or_else(|| "node".into(), |name| format!("node `{name}`"));
        let mut valid = Some(());
        for (key, value) in node.iter_mut() {
            let span = value.span();
            if let Err(reason) = self.resolve_value(key.get_ref(), value.get_mut()) {
                problems.add(span, format!("{owner}: {reason}"));
                valid = None;
            }
        }
        valid
    }

    fn resolve_value(&mut self, key: &str, value: &mut Value) -> Result<(), String> {
        if let Some(name) = reference(value) {
            *value = self.lookup(key, Kind::of(key), name)?;
        } else if let Value::Array(items) = value {
            let kind = Kind::of_items(key);
            let mut replaced = false;
            for item in items.iter_mut() {
                if let Some(name) = reference(item) {
                    *item = self.lookup(key, kind, name)?;
                    replaced = true;
                }
            }
            // Two parameters may have the same value: harmless in a filter.
            if replaced && kind != Some(Kind::Numeric) {
                let mut unique: Vec<Value> = Vec::new();
                for item in items.drain(..) {
                    if !unique.contains(&item) {
                        unique.push(item);
                    }
                }
                *items = unique;
            }
        }
        Ok(())
    }

    fn lookup(&mut self, key: &str, kind: Option<Kind>, name: &str) -> Result<Value, String> {
        let param = self
            .params
            .get(name)
            .ok_or_else(|| format!("unknown parameter `${name}`"))?;
        self.used.insert(name.into());
        let kind = kind.ok_or_else(|| format!("`{key}` cannot take a parameter"))?;
        self.values
            .get(name)
            .and_then(|value| param.value(kind, value))
            .ok_or_else(|| {
                format!(
                    "`{key}` expects {}, which `${name}` ({}) does not give",
                    kind.name(),
                    param.type_name()
                )
            })
    }
}

fn reference(value: &Value) -> Option<&str> {
    value.as_str()?.strip_prefix('$')
}

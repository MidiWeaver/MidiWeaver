//! Changes in the text of a file keep its comments.

use std::fs;
use std::path::{Path, PathBuf};

use midiweaver_core::config::{Draft, merge};
use proptest::prelude::*;
use toml::{Table, Value};

/// The files of the examples.
fn files(kind: &str) -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut files = Vec::new();
    for example in fs::read_dir(root).unwrap() {
        let mut folder = example.unwrap().path();
        if kind == "patches" {
            folder.push(kind);
        }
        for file in fs::read_dir(folder).into_iter().flatten() {
            let file = file.unwrap().path();
            let name = file.file_name().unwrap().to_str().unwrap();
            if kind == name || kind == "patches" {
                let text = fs::read_to_string(&file).unwrap();
                files.push((file, text));
            }
        }
    }
    files.sort();
    assert!(files.len() > 5, "{kind}");
    files
}

const KINDS: [&str; 3] = ["hardware.toml", "setup.toml", "patches"];

fn draft(text: &str) -> Draft {
    toml::from_str(text).unwrap()
}

fn table(text: &str) -> Table {
    toml::from_str(text).unwrap_or_else(|error| panic!("{error}\n{text}"))
}

fn change(text: &str, wanted: &str) -> String {
    let result = merge(text, &draft(wanted)).unwrap();
    assert_eq!(table(&result), table(wanted), "{result}");
    result
}

fn draft_of(table: &Table) -> Draft {
    Value::Table(table.clone()).try_into().unwrap()
}

#[test]
fn without_a_change_the_text_stays() {
    for (file, text) in KINDS.into_iter().flat_map(files) {
        assert_eq!(change(&text, &text), text, "{}", file.display());
    }
}

/// The hardest changes: everything may be different.
#[test]
fn a_file_can_become_any_other_one() {
    for kind in KINDS {
        let files = files(kind);
        for (_, from) in files.iter().chain([&(PathBuf::new(), String::new())]) {
            for (_, to) in &files {
                change(from, to);
            }
        }
    }
}

#[test]
fn a_value_changes_alone() {
    let text = "\
# My synthesizer.

[inputs.knob] # the first one
type   = \"cc\"
cc = 0x10   # on the left
range = [ 0, 1.0 ]
";
    let wanted = "[inputs.knob]\ntype = \"cc\"\ncc = 17\nrange = [0, 1]\n";
    let result = merge(text, &draft(wanted)).unwrap();
    assert_eq!(result, text.replace("0x10", "17"));
}

const ROUTES: &str = "\
# The whole setup.

# The piano
[[routes]]
from = \"a\"
to = \"synth\"

# The bass
[[routes]]
from = \"b\"
use = \"low\"
to = \"synth\"
params = { x = 1 } # one

# The lead
[[routes]]
from = \"c\"
to = \"synth\"
";

#[test]
fn a_comment_goes_with_its_table() {
    let mut wanted = table(ROUTES);
    let Value::Array(routes) = &mut wanted["routes"] else {
        panic!()
    };
    let piano = routes.remove(0);
    let text = merge(ROUTES, &draft_of(&wanted)).unwrap();
    assert_eq!(
        text,
        ROUTES.replace(
            "# The piano\n[[routes]]\nfrom = \"a\"\nto = \"synth\"\n\n",
            ""
        )
    );

    // Moved to the end, while another one changes.
    let Value::Array(routes) = &mut wanted["routes"] else {
        panic!()
    };
    routes[0]["params"]["x"] = Value::Integer(2);
    routes.push(piano);
    let text = merge(ROUTES, &draft_of(&wanted)).unwrap();
    assert_eq!(
        text,
        "\
# The whole setup.

# The bass
[[routes]]
from = \"b\"
use = \"low\"
to = \"synth\"
params = { x = 2 } # one

# The lead
[[routes]]
from = \"c\"
to = \"synth\"

# The piano
[[routes]]
from = \"a\"
to = \"synth\"
"
    );
}

#[test]
fn what_is_new_looks_like_the_rest() {
    // In JSON, as from a web page.
    let wanted = r#"{
        "start": "verse",
        "clock": { "tempo": 90 },
        "routes": [
            { "from": "new", "to": "synth", "params": { "a": 1, "b": [1, 2] } },
            { "from": "a", "to": "synth" }
        ],
        "scenes": {
            "verse": { "name": "Verse", "routes": [{ "from": "b", "to": "synth" }] },
            "chorus": { "routes": [{ "from": "c", "to": "synth" }] }
        }
    }"#;
    let wanted: Draft = serde_json::from_str(wanted).unwrap();
    let text = "[[routes]]\nfrom = \"a\"\nto = \"synth\"\n";
    assert_eq!(
        merge(text, &wanted).unwrap(),
        r#"start = "verse"

[[routes]]
from = "new"
to = "synth"
params = { a = 1, b = [1, 2] }

[[routes]]
from = "a"
to = "synth"

[clock]
tempo = 90

[scenes.verse]
name = "Verse"

[[scenes.verse.routes]]
from = "b"
to = "synth"

[[scenes.chorus.routes]]
from = "c"
to = "synth"
"#
    );
}

#[test]
fn a_new_name_keeps_the_comments() {
    let text = "\
# Left hand
[inputs.a]
type = \"midi\" # USB

[inputs.b]
type = \"cc\"

[params]
# How much
x = 1 # percent
y = 2
";
    let wanted = text
        .replace("inputs.a", "inputs.left")
        .replace("x = 1", "amount = 1");
    let result = change(text, &wanted);
    for line in [
        "# Left hand\n[inputs.left]\ntype = \"midi\" # USB\n",
        "# How much\namount = 1 # percent\n",
    ] {
        assert!(result.contains(line), "{result}");
    }
}

#[test]
fn comments_follow_the_steps_of_a_list() {
    let text = "\
through = [
  # Only the notes
  { node = \"filter\", type = \"note\" }, # no pedal
  { node = \"transpose\", semitones = 12 }, # one octave
  # The end
]
";
    let filter = r#"{ node = "filter", type = "note" }"#;
    let transpose = r#"{ node = "transpose", semitones = 12 }"#;
    let delay = r#"{ node = "delay", time = "1/8" }"#;
    let change = |steps: &[&str]| change(text, &format!("through = [{}]", steps.join(", ")));
    assert_eq!(
        change(&[transpose, delay, filter]),
        "\
through = [
  { node = \"transpose\", semitones = 12 }, # one octave
  { node = \"delay\", time = \"1/8\" },
  # Only the notes
  { node = \"filter\", type = \"note\" }, # no pedal
  # The end
]
"
    );
    assert_eq!(
        change(&[&transpose.replace("12", "-12")]),
        "\
through = [
  { node = \"transpose\", semitones = -12 }, # one octave
  # The end
]
"
    );
}

#[test]
fn a_line_stays_a_line() {
    let text = "send = { cc = 1, values = [1, 2, 3], x = true } # c\n";
    let wanted = "send = { cc = 1, values = [2, 3, 4], y = 1.5 }";
    assert_eq!(
        change(text, wanted),
        "send = { cc = 1, values = [2, 3, 4], y = 1.5 } # c\n"
    );
}

#[test]
fn only_what_toml_can_hold_is_accepted() {
    let read = |text: &str| serde_json::from_str::<Draft>(text).map_err(|e| e.to_string());
    for (text, reason) in [
        ("[]", "a file must be a table"),
        (r#"{ "a": null }"#, "expected a value of a TOML file"),
        (r#"{ "a": 1, "a": 2 }"#, "`a` is there twice"),
        (r#"{ "a": 9223372036854775808 }"#, "too large"),
    ] {
        let error = read(text).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn a_file_is_compared_by_what_it_says() {
    let seen = draft("a = 1\nb = { c = [true, \"x\"] }");
    let same = |text| seen.is_same(text);
    assert_eq!(same("# Mine\nb = { c = [true, 'x'] }\na = 1.0"), Ok(true));
    assert_eq!(same("a = 1\n[b]\nc = [true, \"x\"]"), Ok(true));
    for other in [
        "a = 2\nb = { c = [true, \"x\"] }",
        "a = 1\nb = { c = [\"x\", true] }",
        "a = 1",
        "a = 1\nb = { c = [true, \"x\"] }\nd = 0",
    ] {
        assert_eq!(same(other), Ok(false), "{other}");
    }
    assert!(same("a = ").is_err());
}

#[test]
fn a_wrong_file_is_left_alone() {
    assert!(merge("a = ", &draft("a = 1")).is_err());
}

/// One change of a person, somewhere in the file.
fn edit(value: &mut Value, choice: &mut impl Iterator<Item = usize>) {
    let mut next = |count: usize| choice.next().unwrap_or(0) % count.max(1);
    match value {
        Value::Table(entries) if !entries.is_empty() => {
            let position = next(entries.len());
            let key = entries.keys().nth(position).unwrap().clone();
            match next(8) {
                0 => {
                    entries.remove(&key);
                }
                1 => {
                    let entry = entries.remove(&key).unwrap();
                    entries.insert(format!("{key} 2"), entry);
                }
                2 => {
                    let entry = entries[&key].clone();
                    entries.insert(format!("{key}_copy"), entry);
                }
                _ => edit(&mut entries[&key], choice),
            }
        }
        Value::Array(list) if !list.is_empty() => {
            let position = next(list.len());
            match next(6) {
                0 => {
                    list.remove(position);
                }
                1 => {
                    let copy = list[position].clone();
                    list.insert(next(list.len()), copy);
                }
                2 => {
                    let element = list.remove(position);
                    list.insert(next(list.len() + 1), element);
                }
                _ => edit(&mut list[position], choice),
            }
        }
        value => {
            *value = match next(4) {
                0 => Value::Integer(7),
                1 => Value::String("other".into()),
                2 => Value::Array(vec![Value::Float(0.5)]),
                _ => Value::Table(Table::from_iter([("a".into(), Value::Boolean(true))])),
            }
        }
    }
}

/// With comments wherever they can be.
const COMMENTED: &str = "\
# File

start = \"a\" # Start
# List
list = [ # Open
  # One
  1, # After one
  2 # Two
  , 3, [4, 5], { a = 1 }, # Last
  # Close
] # End
dotted.a.b = 1 # Dotted
dotted.a.c = { x.y = 1, z = [] }
table = { # Open
  a = 1, # A
  # B
  b = 2 # After b
}

[implicit.x.y] # Header
a = 1
# No table
[empty]
[[send]]
[[send.inner]] # First
a = 1
[send.inner.deep]
b = 2
[[send.inner]]
[[send]]
  # Indented
  cc = [ 1,
     2, 3 ]
# The end";

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    #[test]
    fn any_change_is_written(
        file in any::<prop::sample::Index>(),
        changes in prop::collection::vec(prop::collection::vec(any::<usize>(), 16), 1..5),
    ) {
        let mut files: Vec<_> = KINDS.into_iter().flat_map(files).collect();
        files.extend(vec![(PathBuf::new(), COMMENTED.into()); 20]);
        let (_, text) = file.get(&files);
        let mut text = text.clone();
        for change in changes {
            let mut wanted = Value::Table(table(&text));
            edit(&mut wanted, &mut change.into_iter());
            // Nothing was left.
            let Value::Table(wanted) = wanted else { continue };
            let result = merge(&text, &draft_of(&wanted));
            prop_assert!(result.is_ok(), "{:?}\n{}\n{:#?}", result, text, wanted);
            text = result.unwrap();
            prop_assert_eq!(table(&text), wanted);
        }
    }
}

/// One reads what a patch declares before the flows that use it.
#[test]
fn a_new_table_comes_before_the_flows() {
    let text = "# A patch.
[inputs]
knob = \"unipolar\"

[outputs]
out = \"midi\"

# The knob.
[[flows]]
from = \"knob\"
to = \"out\"
";
    let tables = "[params]\ncc = 1\n\n[signals]\nsweep = \"unipolar\"\n\n";
    let wanted = text.replace("# The knob", &format!("{tables}# The knob"));
    assert_eq!(change(text, &wanted), wanted);
}

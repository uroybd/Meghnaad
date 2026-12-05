//! Field transformations: the user's own rules (`appearance.transformations` in `settings.json`) run on a text field
//! before it is drawn as Markdown, so `BOR-23434` in a description can be shown as a link to the ticket, or `in_progress`
//! as `In Progress`.
//!
//! Display only. The task is never changed: commands, `export`, filters and sync see the text as it was typed. Every
//! front end draws through here (`cells::format` for tables, the `markdown` helper for a task's own page), so a rule
//! matches the same way everywhere.
//!
//! A rule names the fields it runs on (`description`, `annotations`, or a string UDA): there is no wildcard, so a field
//! no rule names is never looked at. Its `kind` says what it does ([`Kind`]); with none it is a find and replace.
//! Patterns are the `regex` crate's syntax read over the UTF-8 bytes with Unicode off, as [`crate::rx`] reads them
//! (`\w`, `\d`, `\b` are ASCII); inline flags such as `(?i)` work. A pattern written `/like this/`, as Taskwarrior writes
//! one, is what is inside the slashes. The replacement takes `$1` and `${name}`. A rule that
//! can't run (a pattern that does not compile, a case it does not know) is left out, and [`check`] says why.
//!
//! A rule may have a `condition`, a Taskwarrior filter (spec 0030): it then runs only on the tasks that match it. Which
//! those are is the front end's to ask (`task <condition> _uuids`, once per load), and it hands them over as the rule's
//! `tasks`; a rule with a condition and no `tasks` runs on nothing, as does any rule when the task is not known.

use crate::markdown::{self, Node};
use regex::bytes::{Regex, RegexBuilder};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::HashSet;

/// The field name a rule uses for the notes under a task (its annotations).
pub const ANNOTATIONS: &str = "annotations";
/// The field name a rule uses for the description.
pub const DESCRIPTION: &str = "description";

/// What a rule does, by the word `kind` holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `regex` (or no kind): `match` replaced by `replace`.
    Regex,
    /// `case`: the words written in the `from` style rewritten in the `to` one.
    Case,
    /// `trim`: no space at either end, and a run of spaces inside a line made one.
    Trim,
    /// `truncate`: at most `length` characters, then `…`.
    Truncate,
    /// `affix`: `prefix` before the text and `suffix` after it.
    Affix,
}

impl Kind {
    /// Every kind, by its word, in the order a form offers them.
    pub const ALL: [(&'static str, Kind); 5] = [
        ("regex", Kind::Regex),
        ("case", Kind::Case),
        ("trim", Kind::Trim),
        ("truncate", Kind::Truncate),
        ("affix", Kind::Affix),
    ];

    /// The kind `word` names; an empty word is `regex`.
    pub fn parse(word: &str) -> Option<Kind> {
        if word.is_empty() {
            return Some(Kind::Regex);
        }
        Kind::ALL.iter().find(|(w, _)| *w == word).map(|(_, k)| *k)
    }
}

/// How the words a case rule rewrites are written now (`from`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    /// The whole text is one phrase, its words split by spaces.
    Words,
    /// Any word written as one of the four below.
    Any,
    Camel,
    Pascal,
    Snake,
    Kebab,
}

/// The `from` words with what each means, in the order a form offers them; an empty one is `any`.
const STYLES: [(&str, Style); 6] = [
    ("any", Style::Any),
    ("words", Style::Words),
    ("camel", Style::Camel),
    ("pascal", Style::Pascal),
    ("snake", Style::Snake),
    ("kebab", Style::Kebab),
];

fn style(word: &str) -> Option<Style> {
    let word = if word.is_empty() { "any" } else { word };
    STYLES.iter().find(|(w, _)| *w == word).map(|(_, s)| *s)
}

/// How a case rule writes the words (`to`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Lower,
    Upper,
    Title,
    Sentence,
    Camel,
    Pascal,
    Snake,
    Kebab,
    Constant,
}

/// The `to` words with what each means, in the order a form offers them.
const TARGETS: [(&str, Target); 9] = [
    ("lower", Target::Lower),
    ("upper", Target::Upper),
    ("title", Target::Title),
    ("sentence", Target::Sentence),
    ("camel", Target::Camel),
    ("pascal", Target::Pascal),
    ("snake", Target::Snake),
    ("kebab", Target::Kebab),
    ("constant", Target::Constant),
];

fn target(word: &str) -> Option<Target> {
    TARGETS.iter().find(|(w, _)| *w == word).map(|(_, t)| *t)
}

/// The words of a table, joined for a message.
fn words_of<T>(table: &[(&str, T)]) -> String {
    table.iter().map(|(w, _)| *w).collect::<Vec<_>>().join(", ")
}

/// One rule as `settings.json` keeps it. Only the keys its kind uses mean anything.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Rule {
    /// [`Kind`], by its word; empty is `regex`.
    pub kind: String,
    #[serde(rename = "match")]
    pub pattern: String,
    pub replace: String,
    /// `case`: how the words are written now (`any`, `words`, `camel`, `pascal`, `snake` or `kebab`).
    pub from: String,
    /// `case`: how to write them (`lower`, `upper`, `title`, `sentence`, `camel`, `pascal`, `snake`, `kebab` or
    /// `constant`).
    pub to: String,
    /// `truncate`: the most characters to keep.
    pub length: Option<usize>,
    /// `affix`: put before the text.
    pub prefix: String,
    /// `affix`: put after the text.
    pub suffix: String,
    pub fields: Vec<String>,
    /// A Taskwarrior filter: the rule runs only on the tasks it matches. Empty is none.
    pub condition: Option<String>,
    /// With a condition: the UUIDs of the tasks it matches, as the front end found them. Never saved.
    pub tasks: Option<Vec<String>>,
}

impl Rule {
    /// The condition, when there is one (an empty or blank one is none).
    pub fn condition(&self) -> Option<&str> {
        self.condition.as_deref().map(str::trim).filter(|c| !c.is_empty())
    }

    /// The rule as `settings.json` keeps it: the keys its kind uses, the fields, and the condition when there is one.
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        let kind = Kind::parse(&self.kind);
        if kind != Some(Kind::Regex) {
            o.insert("kind".into(), self.kind.clone().into());
        }
        match kind {
            Some(Kind::Regex) | None => {
                o.insert("match".into(), self.pattern.clone().into());
                o.insert("replace".into(), self.replace.clone().into());
            }
            Some(Kind::Case) => {
                o.insert("from".into(), self.from.clone().into());
                o.insert("to".into(), self.to.clone().into());
            }
            Some(Kind::Trim) => {}
            Some(Kind::Truncate) => {
                o.insert("length".into(), self.length.into());
            }
            Some(Kind::Affix) => {
                o.insert("prefix".into(), self.prefix.clone().into());
                o.insert("suffix".into(), self.suffix.clone().into());
            }
        }
        o.insert("fields".into(), self.fields.clone().into());
        if let Some(c) = self.condition() {
            o.insert("condition".into(), c.into());
        }
        Value::Object(o)
    }
}

/// What a rule that can run does to a text.
#[derive(Debug)]
enum Op {
    Regex(Regex, String),
    Case(Style, Target),
    Trim,
    Truncate(usize),
    Affix(String, String),
}

/// Why `r` can't run, or what it does.
fn op(r: &Rule) -> Result<Op, String> {
    Ok(match Kind::parse(&r.kind) {
        None => {
            return Err(format!(
                "{} is not a kind of transformation ({})",
                r.kind,
                words_of(&Kind::ALL)
            ))
        }
        Some(Kind::Regex) => Op::Regex(compile(&r.pattern)?, r.replace.clone()),
        Some(Kind::Case) => {
            let from = style(&r.from).ok_or_else(|| format!("from must be one of {}", words_of(&STYLES)))?;
            let to = target(&r.to).ok_or_else(|| format!("to must be one of {}", words_of(&TARGETS)))?;
            Op::Case(from, to)
        }
        Some(Kind::Trim) => Op::Trim,
        Some(Kind::Truncate) => match r.length {
            Some(n) if n > 0 => Op::Truncate(n),
            _ => return Err("length must be a whole number, 1 or more".into()),
        },
        Some(Kind::Affix) => {
            if r.prefix.is_empty() && r.suffix.is_empty() {
                return Err("give a prefix, a suffix or both".into());
            }
            Op::Affix(r.prefix.clone(), r.suffix.clone())
        }
    })
}

impl Op {
    /// `text` with this done to it; borrowed when nothing changed.
    fn run<'a>(&self, text: Cow<'a, str>) -> Cow<'a, str> {
        let out = match self {
            Op::Regex(re, with) => match re.replace_all(text.as_bytes(), with.as_bytes()) {
                Cow::Owned(b) => String::from_utf8_lossy(&b).into_owned(),
                Cow::Borrowed(_) => return text,
            },
            Op::Case(from, to) => case(&text, *from, *to),
            Op::Trim => trim(&text),
            Op::Truncate(n) => match text.char_indices().nth(*n) {
                Some((at, _)) => format!("{}…", text[..at].trim_end()),
                None => return text,
            },
            Op::Affix(_, _) if text.is_empty() => return text,
            Op::Affix(before, after) => format!("{before}{text}{after}"),
        };
        if out == *text {
            text
        } else {
            Cow::Owned(out)
        }
    }
}

/// `text` with no space at either end, and each run of spaces or tabs inside a line (after its indent, which Markdown
/// reads) made one space.
fn trim(text: &str) -> String {
    text.trim()
        .lines()
        .map(|line| {
            let body = line.trim_start();
            let indent = &line[..line.len() - body.len()];
            let words: Vec<&str> = body.split([' ', '\t']).filter(|w| !w.is_empty()).collect();
            format!("{indent}{}", words.join(" "))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `word`'s first letter upper case and the rest lower.
fn capital(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect()
    })
}

/// `words` written as `to` says.
fn join(words: &[&str], to: Target) -> String {
    let each = |f: fn(&str) -> String, sep: &str| words.iter().map(|w| f(w)).collect::<Vec<_>>().join(sep);
    match to {
        Target::Lower => each(str::to_lowercase, " "),
        Target::Upper => each(str::to_uppercase, " "),
        Target::Title => each(capital, " "),
        Target::Sentence => {
            let lower = each(str::to_lowercase, " ");
            capital_first(&lower)
        }
        Target::Camel => {
            let pascal = each(capital, "");
            let mut chars = pascal.chars();
            chars
                .next()
                .map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect())
        }
        Target::Pascal => each(capital, ""),
        Target::Snake => each(str::to_lowercase, "_"),
        Target::Kebab => each(str::to_lowercase, "-"),
        Target::Constant => each(str::to_uppercase, "_"),
    }
}

/// `text` with its first letter upper case, the rest as it is.
fn capital_first(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// `word` split at its humps: `inProgress` → `in`, `Progress`; `HTTPServer` → `HTTP`, `Server`.
fn humps(word: &str) -> Vec<&str> {
    let chars: Vec<(usize, char)> = word.char_indices().collect();
    let mut out = Vec::new();
    let mut start = 0;
    for (i, pair) in chars.windows(2).enumerate() {
        let &[(_, prev), (at, c)] = pair else { continue };
        let next_lower = chars.get(i + 2).is_some_and(|(_, n)| n.is_lowercase());
        if c.is_uppercase() && (prev.is_lowercase() || prev.is_numeric() || (prev.is_uppercase() && next_lower)) {
            out.push(&word[start..at]);
            start = at;
        }
    }
    out.push(&word[start..]);
    out
}

/// The words of `token` when it is written in `style` (one of the four a word can have), else none.
fn parts(token: &str, style: Style) -> Option<Vec<&str>> {
    let split = |sep: char, other: char| {
        if !token.contains(sep) || token.contains(other) {
            return None;
        }
        let words: Vec<&str> = token.split(sep).collect();
        words
            .iter()
            .all(|w| w.chars().next().is_some_and(char::is_alphabetic) && w.chars().all(char::is_alphanumeric))
            .then_some(words)
    };
    let alnum = !token.is_empty() && token.chars().all(char::is_alphanumeric);
    let first = token.chars().next();
    match style {
        Style::Snake => split('_', '-'),
        Style::Kebab => split('-', '_'),
        Style::Camel if alnum && first.is_some_and(char::is_lowercase) => Some(humps(token)).filter(|w| w.len() > 1),
        Style::Pascal if alnum && first.is_some_and(char::is_uppercase) && token.chars().any(char::is_lowercase) => {
            Some(humps(token)).filter(|w| w.len() > 1)
        }
        Style::Any => [Style::Snake, Style::Kebab, Style::Camel, Style::Pascal]
            .into_iter()
            .find_map(|s| parts(token, s)),
        _ => None,
    }
}

/// `text` with each word written in `from` rewritten as `to` (with `from` `words`: the whole text, as one phrase).
fn case(text: &str, from: Style, to: Target) -> String {
    if from == Style::Words {
        return match to {
            // Only the letters change, so the spaces and lines stay as they were.
            Target::Lower => text.to_lowercase(),
            Target::Upper => text.to_uppercase(),
            Target::Title => words_in_place(text, capital),
            Target::Sentence => capital_first(&text.to_lowercase()),
            _ => join(&text.split_whitespace().collect::<Vec<_>>(), to),
        };
    }
    if one_word(text, from) {
        return join(&[text], to);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'))
            .unwrap_or(rest.len());
        if end == 0 {
            let len = rest.chars().next().map_or(1, char::len_utf8);
            out.push_str(&rest[..len]);
            rest = &rest[len..];
            continue;
        }
        let token = &rest[..end];
        match parts(token, from) {
            Some(words) => out.push_str(&join(&words, to)),
            None => out.push_str(token),
        }
        rest = &rest[end..];
    }
    out
}

/// Whether the whole of `text` is one word that `style` would write with no separator or hump: `review` in snake,
/// kebab or camel, `Review` in pascal. A field holding only that (a UDA's value) is that style's one-word form; the same
/// word inside longer text is plain prose and is left alone.
fn one_word(text: &str, style: Style) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else { return false };
    let rest_lower = chars.all(|c| c.is_lowercase() || c.is_numeric());
    let lower = first.is_lowercase() && rest_lower;
    let capital = first.is_uppercase() && rest_lower;
    match style {
        Style::Snake | Style::Kebab | Style::Camel => lower,
        Style::Pascal => capital,
        Style::Any => lower || capital,
        Style::Words => false,
    }
}

/// `text` with `f` run on each word between spaces, the spaces kept.
fn words_in_place(text: &str, f: fn(&str) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    for c in text.chars() {
        if c.is_whitespace() {
            out.push_str(&f(&word));
            word.clear();
            out.push(c);
        } else {
            word.push(c);
        }
    }
    out.push_str(&f(&word));
    out
}

/// One rule that can run: what it does, its fields, and the tasks it may run on (`None`: every task).
#[derive(Debug)]
struct Compiled {
    op: Op,
    fields: Vec<String>,
    tasks: Option<HashSet<String>>,
}

impl Compiled {
    fn runs(&self, field: &str, task: Option<&str>) -> bool {
        self.fields.iter().any(|x| x == field)
            && match &self.tasks {
                None => true,
                Some(set) => task.is_some_and(|u| set.contains(u)),
            }
    }
}

/// The rules that can run, in order.
#[derive(Debug, Default)]
pub struct Rules(Vec<Compiled>);

fn compile(pattern: &str) -> Result<Regex, String> {
    // `/pattern/`, as Taskwarrior writes a regex, is the pattern inside the slashes.
    let pattern = pattern
        .strip_prefix('/')
        .and_then(|p| p.strip_suffix('/'))
        .unwrap_or(pattern);
    if pattern.is_empty() {
        return Err("the pattern is empty".into());
    }
    RegexBuilder::new(pattern)
        .unicode(false)
        // A bounded program, so a pattern can't make a huge automaton.
        .size_limit(1 << 20)
        .build()
        .map_err(|e| match e {
            regex::Error::Syntax(s) => s.lines().last().unwrap_or_default().trim().to_owned(),
            other => other.to_string(),
        })
}

impl Rules {
    /// The rules that can run (one that can't, or has no fields: left out).
    pub fn new(rules: &[Rule]) -> Rules {
        Rules(
            rules
                .iter()
                .filter(|r| !r.fields.is_empty())
                .filter_map(|r| {
                    Some(Compiled {
                        op: op(r).ok()?,
                        fields: r.fields.clone(),
                        tasks: r.condition().map(|_| r.tasks.iter().flatten().cloned().collect()),
                    })
                })
                .collect(),
        )
    }

    /// Whether any rule runs on `field` of `task` (its UUID; `None` when it is not known).
    pub fn applies(&self, field: &str, task: Option<&str>) -> bool {
        self.0.iter().any(|r| r.runs(field, task))
    }

    /// `text`, `field` of `task`, with every rule for it applied, in order.
    pub fn apply<'a>(&self, field: &str, task: Option<&str>, text: &'a str) -> Cow<'a, str> {
        self.0
            .iter()
            .filter(|r| r.runs(field, task))
            .fold(Cow::Borrowed(text), |out, r| r.op.run(out))
    }

    /// `field`'s `text` once transformed, as words for a pill (a UDA's choice): what any Markdown a rule made of it reads
    /// as (`**In** [FUL-1](…)` is `In FUL-1`). Unchanged, it is the text as it is.
    pub fn words(&self, field: &str, task: Option<&str>, text: &str) -> String {
        match self.apply(field, task, text) {
            Cow::Owned(shown) => markdown::words(&markdown::parse(&shown)),
            Cow::Borrowed(same) => same.to_owned(),
        }
    }

    /// The Markdown tree of `field`'s `text` once transformed; none when it is only words. A description gets a tree
    /// only when a rule changed it, so one nobody transforms is shown as it always was. Where a rule changed how many
    /// lines there are, a checklist item's line no longer names a line of the stored text, so it is taken off and the
    /// box can't be ticked from here.
    pub fn tree(&self, field: Option<&str>, task: Option<&str>, text: &str) -> Option<Vec<Node>> {
        let shown = match field {
            Some(f) if self.applies(f, task) => self.apply(f, task, text),
            _ => Cow::Borrowed(text),
        };
        let changed = matches!(shown, Cow::Owned(ref s) if s != text);
        if field == Some(DESCRIPTION) && !changed {
            return None;
        }
        let mut tree = markdown::parse(&shown);
        if markdown::is_plain(&tree) {
            return None;
        }
        if changed && shown.lines().count() != text.lines().count() {
            unline(&mut tree);
        }
        Some(tree)
    }
}

fn unline(nodes: &mut [Node]) {
    for n in nodes {
        n.line = None;
        unline(&mut n.c);
    }
}

/// What is wrong with the rules, one line each (`transformation 2: …`). `fields` are the names a rule may use besides
/// `description` and `annotations`: the string UDAs.
pub fn check(rules: &[Rule], fields: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, r) in rules.iter().enumerate() {
        let at = format!("transformation {}", i + 1);
        if let Err(e) = op(r) {
            out.push(format!("{at}: {e}"));
        }
        if r.fields.is_empty() {
            out.push(format!("{at}: name at least one field"));
        }
        for f in &r.fields {
            if f != DESCRIPTION && f != ANNOTATIONS && !fields.contains(f) {
                out.push(format!(
                    "{at}: {f} is not a text field (description, annotations or a string UDA)"
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_between_slashes_is_what_is_inside_them() {
        assert_eq!(compile("/^a+$/").map(|r| r.as_str().to_owned()), Ok("^a+$".to_owned()));
        assert_eq!(compile("a/b").map(|r| r.as_str().to_owned()), Ok("a/b".to_owned()));
        assert!(compile("//").is_err());
    }

    fn jira(fields: &[&str]) -> Rule {
        Rule {
            pattern: r"\b(BOR-\d+)\b".into(),
            replace: "[$1](https://jira.host.com/boards/$1)".into(),
            fields: fields.iter().map(|f| (*f).to_owned()).collect(),
            ..Rule::default()
        }
    }

    #[test]
    fn a_rule_can_link_to_an_apps_own_address_with_spaces_in_it() {
        // An Obsidian note by its path: the link says the note's name and opens the vault at it.
        let obs = Rule {
            pattern: r":obs\[((?:[^\]]*/)?([^\]/]+?)(?:\.md)?)\]".into(),
            replace: "[$2](<obsidian://open?vault=The%20Codex&file=$1>)".into(),
            fields: vec!["description".into()],
            ..Rule::default()
        };
        let rules = Rules::new(&[obs]);
        let text = "read :obs[Work/Fulflld/Docs/Tech Specs/SaaS Billing.md] first";
        let tree = serde_json::to_value(rules.tree(Some("description"), None, text)).unwrap_or_default();
        let link = &tree[0]["c"][1];
        assert_eq!(
            link["href"],
            "obsidian://open?vault=The%20Codex&file=Work/Fulflld/Docs/Tech%20Specs/SaaS%20Billing.md"
        );
        assert_eq!(link["c"][0]["s"], "SaaS Billing");
    }

    #[test]
    fn a_rule_runs_only_on_the_fields_it_names() {
        let rules = Rules::new(&[jira(&["description"])]);
        assert_eq!(
            rules.apply("description", None, "fix BOR-23434 now"),
            "fix [BOR-23434](https://jira.host.com/boards/BOR-23434) now"
        );
        assert_eq!(rules.apply("annotations", None, "BOR-1"), "BOR-1");
        assert!(rules.applies("description", None));
        assert!(!rules.applies("annotations", None));
        assert!(matches!(
            rules.apply("description", None, "nothing here"),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn a_rule_with_a_condition_runs_only_on_the_tasks_it_matched() {
        let mut rule = jira(&["description"]);
        rule.condition = Some("project:BOR".into());
        rule.tasks = Some(vec!["u1".into()]);
        let rules = Rules::new(std::slice::from_ref(&rule));
        assert!(rules.apply("description", Some("u1"), "BOR-1").starts_with("[BOR-1]"));
        assert_eq!(rules.apply("description", Some("u2"), "BOR-1"), "BOR-1");
        // A task not known is not one it matched.
        assert_eq!(rules.apply("description", None, "BOR-1"), "BOR-1");
        assert!(rules.applies("description", Some("u1")) && !rules.applies("description", Some("u2")));
        // Not asked yet: it runs on nothing.
        rule.tasks = None;
        assert_eq!(
            Rules::new(std::slice::from_ref(&rule)).apply("description", Some("u1"), "BOR-1"),
            "BOR-1"
        );
        // A blank condition is none.
        rule.condition = Some("  ".into());
        assert!(Rules::new(&[rule])
            .apply("description", Some("u9"), "BOR-1")
            .starts_with("[BOR-1]"));
    }

    #[test]
    fn a_rule_is_read_with_its_condition() {
        let rule: Rule = serde_json::from_value(serde_json::json!({
            "match": "x", "replace": "y", "fields": ["description"], "condition": "+work", "tasks": ["u1"]
        }))
        .unwrap();
        assert_eq!(
            (rule.condition(), rule.tasks.as_deref()),
            (Some("+work"), Some(&["u1".to_owned()][..]))
        );
        let plain: Rule =
            serde_json::from_value(serde_json::json!({ "match": "x", "replace": "y", "fields": [] })).unwrap();
        assert_eq!((plain.condition(), plain.tasks.as_deref()), (None, None));
    }

    #[test]
    fn rules_run_in_order_on_each_others_output() {
        let rules = Rules::new(&[
            Rule {
                pattern: "a".into(),
                replace: "b".into(),
                fields: vec!["description".into()],
                ..Rule::default()
            },
            Rule {
                pattern: "b".into(),
                replace: "**c**".into(),
                fields: vec!["description".into()],
                ..Rule::default()
            },
        ]);
        assert_eq!(rules.apply("description", None, "a"), "**c**");
    }

    #[test]
    fn named_groups_and_inline_flags() {
        let rules = Rules::new(&[Rule {
            pattern: r"(?i)ticket (?P<n>\d+)".into(),
            replace: "#${n}".into(),
            fields: vec!["jira".into()],
            ..Rule::default()
        }]);
        assert_eq!(rules.apply("jira", None, "TICKET 7 and ticket 8"), "#7 and #8");
    }

    #[test]
    fn a_bad_rule_is_left_out_and_the_rest_still_run() {
        let rules = Rules::new(&[
            Rule {
                pattern: "(".into(),
                replace: "x".into(),
                fields: vec!["description".into()],
                ..Rule::default()
            },
            jira(&[]),
            jira(&["description"]),
        ]);
        assert_eq!(rules.0.len(), 1);
        assert!(rules.apply("description", None, "BOR-2").starts_with("[BOR-2]"));
    }

    #[test]
    fn check_says_what_is_wrong() {
        let rules = [
            jira(&["description", "jira"]),
            Rule {
                pattern: "(".into(),
                replace: String::new(),
                fields: vec![],
                ..Rule::default()
            },
            jira(&["project", "estimate"]),
        ];
        let problems = check(&rules, &["jira".into()]);
        assert_eq!(problems.len(), 4, "{problems:?}");
        assert!(problems[0].starts_with("transformation 2: "));
        assert_eq!(problems[1], "transformation 2: name at least one field");
        assert!(problems[2].starts_with("transformation 3: project is not a text field"));
        assert!(problems[3].starts_with("transformation 3: estimate"));
        assert!(check(&[], &[]).is_empty());
    }

    #[test]
    fn a_description_has_a_tree_only_when_a_rule_changed_it() {
        let rules = Rules::new(&[jira(&["description", "annotations"])]);
        let tree = rules.tree(Some("description"), None, "fix BOR-1").unwrap();
        assert_eq!(tree[0].c[1].t, "a");
        assert_eq!(tree[0].c[1].href.as_deref(), Some("https://jira.host.com/boards/BOR-1"));
        // Markdown typed in a description is shown as it is unless a rule changed it.
        assert_eq!(rules.tree(Some("description"), None, "**bold**"), None);
        // A note or a UDA is drawn as Markdown either way.
        assert!(rules.tree(Some("annotations"), None, "**bold**").is_some());
        assert!(rules.tree(None, None, "**bold**").is_some());
        assert_eq!(rules.tree(Some("annotations"), None, "plain"), None);
    }

    #[test]
    fn a_checklist_line_is_dropped_when_a_rule_changes_the_lines() {
        let keep = Rules::new(&[jira(&["jira"])]);
        let tree = keep.tree(Some("jira"), None, "- [ ] BOR-1\n- [ ] two").unwrap();
        assert_eq!(tree[0].c[1].line, Some(1));
        let split = Rules::new(&[Rule {
            pattern: "SPLIT".into(),
            replace: "\n\n".into(),
            fields: vec!["jira".into()],
            ..Rule::default()
        }]);
        let tree = split.tree(Some("jira"), None, "intro SPLIT- [ ] one").unwrap();
        assert!(tree.iter().all(|n| n.c.iter().all(|c| c.line.is_none())));
    }

    fn kind(json: serde_json::Value) -> Rules {
        Rules::new(&[serde_json::from_value(json).unwrap()])
    }

    #[test]
    fn a_case_rule_rewrites_only_the_words_written_in_its_style() {
        let snake = kind(serde_json::json!({ "kind": "case", "from": "snake", "to": "title", "fields": ["jira"] }));
        assert_eq!(
            snake.apply("jira", None, "in_progress, not done"),
            "In Progress, not done"
        );
        assert_eq!(snake.apply("jira", None, "BOR_12 and _x"), "BOR_12 and _x");
        let kebab =
            kind(serde_json::json!({ "kind": "case", "from": "snake", "to": "kebab", "fields": ["description"] }));
        assert_eq!(
            kebab.apply("description", None, "fix in_progress bug"),
            "fix in-progress bug"
        );
        let any = kind(serde_json::json!({ "kind": "case", "to": "snake", "fields": ["description"] }));
        assert_eq!(
            any.apply(
                "description",
                None,
                "inProgress HTTPServer wait-list BOR-23434 2026-11-30 Hello"
            ),
            "in_progress http_server wait_list BOR-23434 2026-11-30 Hello"
        );
        let camel = kind(serde_json::json!({ "kind": "case", "from": "kebab", "to": "camel", "fields": ["d"] }));
        assert_eq!(camel.apply("d", None, "wait-list"), "waitList");
        let constant = kind(serde_json::json!({ "kind": "case", "from": "pascal", "to": "constant", "fields": ["d"] }));
        assert_eq!(constant.apply("d", None, "InProgress iPhone"), "IN_PROGRESS iPhone");
        // A field that is one word is that word in the style; the same word in longer text is prose.
        assert_eq!(snake.apply("jira", None, "review"), "Review");
        assert_eq!(snake.apply("jira", None, "review it"), "review it");
        assert_eq!(snake.apply("jira", None, "Review"), "Review");
        assert_eq!(any.apply("description", None, "Hello"), "hello");
        assert_eq!(constant.apply("d", None, "Review"), "REVIEW");
        assert_eq!(constant.apply("d", None, "review"), "review");
        assert_eq!(camel.apply("d", None, "BOR"), "BOR");
        // Nothing to change: the text is lent back.
        assert!(matches!(snake.apply("jira", None, "plain words"), Cow::Borrowed(_)));
    }

    #[test]
    fn a_case_rule_from_words_takes_the_whole_text() {
        let to = |t: &str, text: &str| {
            kind(serde_json::json!({ "kind": "case", "from": "words", "to": t, "fields": ["d"] }))
                .apply("d", None, text)
                .into_owned()
        };
        assert_eq!(to("title", "fix the  BUG\nnow"), "Fix The  Bug\nNow");
        assert_eq!(to("sentence", "FIX the bug"), "Fix the bug");
        assert_eq!(to("upper", "fix it"), "FIX IT");
        assert_eq!(to("pascal", "fix the bug"), "FixTheBug");
        assert_eq!(to("snake", "Fix the bug"), "fix_the_bug");
    }

    #[test]
    fn trim_truncate_and_affix() {
        let trim = kind(serde_json::json!({ "kind": "trim", "fields": ["d"] }));
        assert_eq!(trim.apply("d", None, "  a   b\t c  \n  - x   y "), "a b c\n  - x y");
        let cut = kind(serde_json::json!({ "kind": "truncate", "length": 5, "fields": ["d"] }));
        assert_eq!(cut.apply("d", None, "fix the bug"), "fix t…");
        assert_eq!(cut.apply("d", None, "fix  the bug"), "fix…");
        assert_eq!(cut.apply("d", None, "héllo"), "héllo");
        assert_eq!(cut.apply("d", None, "héllo!"), "héllo…");
        let affix = kind(serde_json::json!({ "kind": "affix", "prefix": "**", "suffix": "** ↗", "fields": ["d"] }));
        assert_eq!(affix.apply("d", None, "x"), "**x** ↗");
        assert_eq!(affix.apply("d", None, ""), "");
    }

    #[test]
    fn check_says_what_is_wrong_with_each_kind() {
        let rules: Vec<Rule> = serde_json::from_value(serde_json::json!([
            { "kind": "case", "from": "shouty", "to": "title", "fields": ["description"] },
            { "kind": "case", "fields": ["description"] },
            { "kind": "truncate", "length": 0, "fields": ["description"] },
            { "kind": "affix", "fields": ["description"] },
            { "kind": "rot13", "fields": ["description"] },
            { "kind": "trim", "fields": ["description"] }
        ]))
        .unwrap();
        assert_eq!(
            check(&rules, &[]),
            [
                "transformation 1: from must be one of any, words, camel, pascal, snake, kebab",
                "transformation 2: to must be one of lower, upper, title, sentence, camel, pascal, snake, kebab, constant",
                "transformation 3: length must be a whole number, 1 or more",
                "transformation 4: give a prefix, a suffix or both",
                "transformation 5: rot13 is not a kind of transformation (regex, case, trim, truncate, affix)",
            ]
        );
        assert_eq!(Rules::new(&rules).0.len(), 1);
    }

    #[test]
    fn a_rule_is_saved_with_the_keys_its_kind_uses() {
        let rules: Vec<Rule> = serde_json::from_value(serde_json::json!([
            { "match": "a", "replace": "", "from": "snake", "fields": ["description"], "condition": " +work " },
            { "kind": "case", "from": "snake", "to": "title", "match": "x", "fields": ["jira"] },
            { "kind": "truncate", "length": 20, "fields": ["description"] },
            { "kind": "affix", "prefix": "> ", "fields": ["annotations"] },
            { "kind": "trim", "fields": ["description"], "condition": "" }
        ]))
        .unwrap();
        assert_eq!(
            rules.iter().map(Rule::to_json).collect::<Vec<_>>(),
            [
                serde_json::json!({ "match": "a", "replace": "", "fields": ["description"], "condition": "+work" }),
                serde_json::json!({ "kind": "case", "from": "snake", "to": "title", "fields": ["jira"] }),
                serde_json::json!({ "kind": "truncate", "length": 20, "fields": ["description"] }),
                serde_json::json!({ "kind": "affix", "prefix": "> ", "suffix": "", "fields": ["annotations"] }),
                serde_json::json!({ "kind": "trim", "fields": ["description"] }),
            ]
        );
    }
}

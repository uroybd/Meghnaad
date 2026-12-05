//! A Markdown tree from the engine (`tc_core::markdown`, what a cell's `blocks` hold: a string UDA, a note, or a
//! description one of the user's transformations changed) drawn as terminal lines, and its links made clickable.
//!
//! A link is drawn underlined in the accent, and its words and address are noted as it is drawn ([`lines`]). Once the
//! whole frame is drawn, [`hyperlinks`] finds those words in the buffer and wraps each of their cells in an OSC 8
//! hyperlink, with the width forced to the one column the cell takes, so ratatui's layout is not thrown off by the escape.
//! A terminal without OSC 8 ignores the sequence and shows the words.

use crate::theme;
use ratatui::buffer::{Buffer, CellDiffOption};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use std::cell::{Cell, RefCell};
use std::num::NonZeroU16;
use tc_core::markdown::Node;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

thread_local! {
    /// The links drawn this frame, in order: the words shown, and where they go.
    static LINKS: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    /// Whether an icon (`:icon[git-branch]`) is drawn as its Nerd Font glyph (`tui.nerdFont`), else as a symbol.
    static NERD: Cell<bool> = const { Cell::new(false) };
}

/// Forget the links of the frame before, and say how its icons are drawn (`nerd`: `tui.nerdFont`); called as a frame
/// starts.
pub fn begin(nerd: bool) {
    LINKS.with(|l| l.borrow_mut().clear());
    NERD.with(|n| n.set(nerd));
}

/// The first link in `task` as it is drawn ([`links`]).
pub fn first_link(task: &serde_json::Value, rules: &tc_core::transform::Rules, udas: &[&str]) -> Option<String> {
    links(task, rules, udas).into_iter().next().map(|(_, href)| href)
}

/// The links in `task` as it is drawn, with `rules` (the user's transformations) applied: in its description, then its
/// notes, then the string UDAs named in `udas`, in that order, each address once, with the words it is shown as. A rule's
/// Markdown link counts, as does an address written out (`https://…`), so `o` opens what the screen shows as a link.
pub fn links(task: &serde_json::Value, rules: &tc_core::transform::Rules, udas: &[&str]) -> Vec<(String, String)> {
    fn words(nodes: &[Node]) -> String {
        nodes
            .iter()
            .map(|n| n.s.clone().unwrap_or_else(|| words(&n.c)))
            .collect()
    }
    fn find(nodes: &[Node], out: &mut Vec<(String, String)>) {
        for n in nodes {
            match (n.t, &n.href) {
                ("a", Some(href)) => {
                    if !out.iter().any(|(_, h)| h == href) {
                        out.push((words(&n.c), href.clone()));
                    }
                }
                _ => find(&n.c, out),
            }
        }
    }
    let notes = task["annotations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["description"].as_str())
        .map(|t| ("annotations", t));
    let texts = std::iter::once(("description", task["description"].as_str().unwrap_or_default()))
        .chain(notes)
        .chain(udas.iter().filter_map(|u| task[*u].as_str().map(|t| (*u, t))));
    let uuid = task["uuid"].as_str();
    let mut out = Vec::new();
    for (field, text) in texts {
        find(&tc_core::markdown::parse(&rules.apply(field, uuid, text)), &mut out);
    }
    out
}

fn link_style() -> Style {
    theme::current().accent.add_modifier(Modifier::UNDERLINED)
}

/// A heading's number before it, by its level, as a Markdown viewer marks one.
const HEADING_MARKS: [&str; 6] = ["①", "②", "③", "④", "⑤", "⑥"];
/// A heading's colour, by its level: the terminal's own, so they follow its palette.
const HEADING_COLOURS: [Color; 6] = [
    Color::Blue,
    Color::Yellow,
    Color::Green,
    Color::Cyan,
    Color::Magenta,
    Color::LightBlue,
];
/// A bullet, by how deep its list is.
const BULLETS: [&str; 4] = ["●", "○", "◆", "◇"];

fn heading_style(level: usize) -> Style {
    let s = Style::new().add_modifier(Modifier::BOLD);
    if theme::current().mono {
        return s;
    }
    s.fg(HEADING_COLOURS[level.saturating_sub(1).min(5)])
}

/// The lines of a tree, each in `base` under what the tree adds, as long as they come (a table's cell).
pub fn lines(nodes: &[Node], base: Style) -> Vec<Line<'static>> {
    lines_in(nodes, base, None)
}

/// The lines of a tree `width` columns wide where one is given: each line wrapped at a space, its later lines indented
/// as the first is (under a bullet's text, beside a quote's bar), and a heading's and a code block's ground across it.
pub fn lines_in(nodes: &[Node], base: Style, width: Option<usize>) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    for n in nodes {
        // With room to spare (not a table's cell), a heading after something has a blank line before it.
        if n.t == "h" && width.is_some() && !out.is_empty() {
            out.push(Line::default());
        }
        block(n, base, 0, width, &mut out);
    }
    if out.is_empty() {
        out.push(Line::default());
    }
    out
}

fn block(n: &Node, base: Style, depth: usize, width: Option<usize>, out: &mut Vec<Line<'static>>) {
    match n.t {
        "p" => out.extend(wrapped(inline_rows(&n.c, base), width)),
        "h" => {
            let level = n.n.map_or(1, |l| usize::try_from(l).unwrap_or(1)).clamp(1, 6);
            let style = base.patch(heading_style(level));
            let indent = " ".repeat(level - 1);
            let mark = Span::styled(format!("{indent}{} ", HEADING_MARKS[level - 1]), style);
            let inner = width.map(|w| w.saturating_sub(mark.width()));
            let mut lines = Vec::new();
            prefixed(wrapped(inline_rows(&n.c, style), inner), mark, &mut lines);
            out.extend(lines.into_iter().map(|l| band(l, width)));
        }
        "ul" | "ol" => {
            for (i, item) in n.c.iter().enumerate() {
                let nerd = NERD.with(Cell::get);
                let marker = match (item.done, n.t) {
                    (Some(true), _) => Span::styled(if nerd { "\u{f0c52} " } else { "☑ " }, theme::ok()),
                    (Some(false), _) => Span::styled(if nerd { "\u{f0131} " } else { "☐ " }, theme::accent()),
                    (None, "ol") => {
                        Span::styled(format!("{}. ", u64::from(n.n.unwrap_or(1)) + i as u64), theme::accent())
                    }
                    (None, _) => Span::styled(format!("{} ", BULLETS[depth % BULLETS.len()]), theme::accent()),
                };
                let inner = width.map(|w| w.saturating_sub(marker.width()));
                let mut lines = Vec::new();
                for b in &item.c {
                    block(b, base, depth + 1, inner, &mut lines);
                }
                prefixed(lines, marker, out);
            }
        }
        "q" => {
            let mut inner = Vec::new();
            for b in &n.c {
                block(b, base, depth, width.map(|w| w.saturating_sub(2)), &mut inner);
            }
            for l in inner {
                let mut spans = vec![Span::styled("▌ ", theme::accent())];
                spans.extend(l.spans);
                out.push(Line::from(spans));
            }
        }
        "pre" => {
            let code = base.patch(theme::badge_value());
            if let Some(lang) = n.lang.as_deref().filter(|l| !l.is_empty()) {
                out.push(band(
                    Line::from(Span::styled(format!(" {lang}"), code.patch(theme::dim()))),
                    width,
                ));
            }
            for l in n.s.as_deref().unwrap_or_default().lines() {
                let rows = vec![vec![Span::styled(format!(" {l}"), code)]];
                out.extend(wrapped(rows, width).into_iter().map(|l| band(l, width)));
            }
        }
        "hr" => out.push(Line::styled("─".repeat(width.unwrap_or(3)), theme::border(false))),
        _ => out.extend(wrapped(inline_rows(std::slice::from_ref(n), base), width)),
    }
}

/// `inner` with `marker` before its first line and as many spaces before the rest.
fn prefixed(inner: Vec<Line<'static>>, marker: Span<'static>, out: &mut Vec<Line<'static>>) {
    let pad = " ".repeat(marker.width());
    let mut first = Some(marker);
    for l in inner {
        let mut spans = vec![first.take().unwrap_or_else(|| Span::raw(pad.clone()))];
        spans.extend(l.spans);
        out.push(Line::from(spans));
    }
}

/// `line` on a heading's or a code block's ground, across `width` where one is given.
fn band(line: Line<'static>, width: Option<usize>) -> Line<'static> {
    let ground = theme::badge_value();
    let used = line.width();
    let mut spans: Vec<Span<'static>> = line.spans.into_iter().map(|s| s.patch_style(ground)).collect();
    if let Some(w) = width.filter(|w| *w > used) {
        spans.push(Span::styled(" ".repeat(w - used), ground));
    }
    Line::from(spans)
}

/// The rows of inline nodes, a row for each line break in them.
fn inline_rows(nodes: &[Node], base: Style) -> Vec<Vec<Span<'static>>> {
    let mut rows = vec![Vec::new()];
    inlines(nodes, base, &mut rows);
    rows
}

/// `rows` as lines, each wrapped to `width` where one is given.
fn wrapped(rows: Vec<Vec<Span<'static>>>, width: Option<usize>) -> Vec<Line<'static>> {
    match width {
        Some(w) => rows.into_iter().flat_map(|r| wrap(r, w)).collect(),
        None => rows.into_iter().map(Line::from).collect(),
    }
}

/// `spans` as lines at most `width` columns wide, broken at a space (the space dropped), or inside a word longer than a
/// line. The spaces a line starts with are kept: they are its indent.
pub fn wrap(spans: Vec<Span<'static>>, width: usize) -> Vec<Line<'static>> {
    let width = width.max(1);
    let mut lines: Vec<Vec<Span<'static>>> = vec![Vec::new()];
    let mut used = 0;
    for span in spans {
        let style = span.style;
        let mut pieces: Vec<&str> = Vec::new();
        let mut start = 0;
        let content = span.content.as_ref();
        for (i, c) in content.char_indices().skip(1) {
            let prev = content[..i].chars().next_back().is_some_and(char::is_whitespace);
            if prev != c.is_whitespace() {
                pieces.push(&content[start..i]);
                start = i;
            }
        }
        if start < content.len() {
            pieces.push(&content[start..]);
        }
        for piece in pieces {
            let w = piece.width();
            let space = piece.chars().all(char::is_whitespace);
            // A line that wrapped does not start with the space it wrapped at.
            if space && used == 0 && lines.len() > 1 {
                continue;
            }
            if used + w <= width {
                push_piece(&mut lines, piece, style);
                used += w;
            } else if space {
                // A break: the space is dropped, and the next word starts the line after.
                lines.push(Vec::new());
                used = 0;
            } else {
                if used > 0 && w <= width {
                    trim_end(&mut lines);
                    lines.push(Vec::new());
                    used = 0;
                }
                for c in piece.chars() {
                    let cw = c.width().unwrap_or(0);
                    if used + cw > width && used > 0 {
                        lines.push(Vec::new());
                        used = 0;
                    }
                    push_piece(&mut lines, &c.to_string(), style);
                    used += cw;
                }
            }
        }
    }
    lines.into_iter().map(Line::from).collect()
}

fn push_piece(lines: &mut [Vec<Span<'static>>], piece: &str, style: Style) {
    let Some(last) = lines.last_mut() else { return };
    match last.last_mut() {
        Some(s) if s.style == style => s.content = format!("{}{piece}", s.content).into(),
        _ => last.push(Span::styled(piece.to_owned(), style)),
    }
}

/// The last line without the spaces it ends with.
fn trim_end(lines: &mut [Vec<Span<'static>>]) {
    let Some(last) = lines.last_mut() else { return };
    while let Some(s) = last.last_mut() {
        let kept = s.content.trim_end().to_owned();
        if kept.is_empty() {
            last.pop();
        } else {
            s.content = kept.into();
            break;
        }
    }
}

fn inlines(nodes: &[Node], style: Style, lines: &mut Vec<Vec<Span<'static>>>) {
    for n in nodes {
        match n.t {
            "text" => push(lines, Span::styled(n.s.clone().unwrap_or_default(), style)),
            "br" => lines.push(Vec::new()),
            // An icon by its Lucide name, as the cards draw a UDA's: one this app has no symbol for is left out.
            "icon" => {
                let nerd = NERD.with(Cell::get);
                if let Some(symbol) = n.s.as_deref().and_then(|name| crate::kanban::uda_icon(name, nerd)) {
                    push(lines, Span::styled(symbol, style));
                }
            }
            "b" => inlines(&n.c, style.add_modifier(Modifier::BOLD), lines),
            "i" => inlines(&n.c, style.add_modifier(Modifier::ITALIC), lines),
            "del" => inlines(&n.c, style.add_modifier(Modifier::CROSSED_OUT), lines),
            "code" => push(
                lines,
                Span::styled(n.s.clone().unwrap_or_default(), style.patch(theme::badge_value())),
            ),
            "a" => {
                let mut words = vec![Vec::new()];
                inlines(&n.c, style.patch(link_style()), &mut words);
                let shown: String = words.iter().flatten().map(|s| s.content.as_ref()).collect();
                if let Some(href) = &n.href {
                    // With a Nerd Font, a globe before a web address and a chain before any other.
                    if NERD.with(Cell::get) {
                        let web = href.starts_with("http://") || href.starts_with("https://");
                        let icon = if web { "\u{f059f} " } else { "\u{f0339} " };
                        push(lines, Span::styled(icon, style.patch(theme::accent())));
                    }
                    LINKS.with(|l| l.borrow_mut().push((shown, href.clone())));
                }
                for (i, w) in words.into_iter().enumerate() {
                    if i > 0 {
                        lines.push(Vec::new());
                    }
                    for s in w {
                        push(lines, s);
                    }
                }
            }
            _ => inlines(&n.c, style, lines),
        }
    }
}

fn push(lines: &mut Vec<Vec<Span<'static>>>, span: Span<'static>) {
    if let Some(last) = lines.last_mut() {
        last.push(span);
    } else {
        lines.push(vec![span]);
    }
}

fn is_link(buf: &Buffer, x: u16, y: u16) -> bool {
    buf.cell((x, y))
        .is_some_and(|c| c.modifier.contains(Modifier::UNDERLINED) && c.symbol().len() == 1)
}

/// Make the links drawn this frame clickable: each run of underlined cells whose words are a link's is wrapped, cell by
/// cell, in an OSC 8 hyperlink to its address. Words cut short by a narrow column still link, as their start matches, and so
/// does the rest of a link wrapped onto the next line.
pub fn hyperlinks(buf: &mut Buffer) {
    let links = LINKS.with(|l| std::mem::take(&mut *l.borrow_mut()));
    if links.is_empty() {
        return;
    }
    let area = buf.area;
    for y in area.top()..area.bottom() {
        let mut x = area.left();
        while x < area.right() {
            if !is_link(buf, x, y) {
                x += 1;
                continue;
            }
            let start = x;
            let mut words = String::new();
            while x < area.right() && is_link(buf, x, y) {
                words.push_str(buf.cell((x, y)).map_or("", |c| c.symbol()));
                x += 1;
            }
            let shown = words.trim_end();
            let href = links
                .iter()
                .find(|(w, _)| w == shown)
                .or_else(|| links.iter().find(|(w, _)| !shown.is_empty() && w.starts_with(shown)))
                // The rest of a link that wrapped onto the next line.
                .or_else(|| {
                    links
                        .iter()
                        .find(|(w, _)| shown.chars().count() >= 4 && w.contains(shown))
                })
                .map(|(_, h)| h);
            // An address with a control character in it could end the sequence early and write to the terminal.
            let Some(href) = href.filter(|h| !h.chars().any(char::is_control)) else {
                continue;
            };
            let end = start.saturating_add(u16::try_from(shown.len()).unwrap_or(u16::MAX));
            for cx in start..end {
                if let Some(cell) = buf.cell_mut((cx, y)) {
                    let wrapped = format!("\x1b]8;;{href}\x1b\\{}\x1b]8;;\x1b\\", cell.symbol());
                    cell.set_symbol(&wrapped)
                        .set_diff_option(CellDiffOption::ForcedWidth(NonZeroU16::MIN));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;
    use ratatui::widgets::{Paragraph, Widget};
    use tc_core::transform::{Rule, Rules};

    #[test]
    fn the_first_link_is_the_one_drawn_with_the_transformations_applied() {
        let rules = Rules::new(&[Rule {
            pattern: r"\b(FUL-\d+)\b".into(),
            replace: "[$1](https://jira.example/browse/$1)".into(),
            fields: vec!["jira".into()],
            ..Rule::default()
        }]);
        let task = serde_json::json!({ "description": "Answer how-to questions", "jira": "FUL-3586" });
        // The UDA's link, made by a rule: what `o` said "no link" to before.
        assert_eq!(
            first_link(&task, &rules, &["jira"]).as_deref(),
            Some("https://jira.example/browse/FUL-3586")
        );
        // A rule only runs on its own fields, and a UDA counts only when it is a string UDA named here.
        assert_eq!(first_link(&task, &rules, &[]), None);
        let elsewhere = serde_json::json!({ "description": "FUL-1 again" });
        assert_eq!(first_link(&elsewhere, &rules, &["jira"]), None);
        // An address written out still counts, and the description comes before its notes and the UDAs.
        let written = serde_json::json!({
            "description": "See https://a.example/x.",
            "annotations": [{ "description": "or https://b.example" }],
            "jira": "FUL-2",
        });
        assert_eq!(
            first_link(&written, &rules, &["jira"]).as_deref(),
            Some("https://a.example/x")
        );
        let noted = serde_json::json!({ "description": "plain", "annotations": [{ "description": "https://b.example" }], "jira": "FUL-2" });
        assert_eq!(
            first_link(&noted, &rules, &["jira"]).as_deref(),
            Some("https://b.example")
        );
        // Nothing that is not a web address is opened.
        let odd = serde_json::json!({ "description": "[x](javascript:alert(1)) and [y](file:///etc/passwd)" });
        assert_eq!(first_link(&odd, &Rules::new(&[]), &[]), None);
    }

    #[test]
    fn every_link_in_order_each_address_once_with_its_words() {
        let rules = Rules::new(&[Rule {
            pattern: r"\b(FUL-\d+)\b".into(),
            replace: "[$1](https://jira.example/browse/$1)".into(),
            fields: vec!["jira".into()],
            ..Rule::default()
        }]);
        let task = serde_json::json!({
            "description": "See [the doc](https://a.example/doc) and https://b.example",
            "annotations": [{ "description": "again https://b.example" }],
            "jira": "FUL-2",
        });
        assert_eq!(
            links(&task, &rules, &["jira"]),
            [
                ("the doc".to_owned(), "https://a.example/doc".to_owned()),
                ("https://b.example".to_owned(), "https://b.example".to_owned()),
                ("FUL-2".to_owned(), "https://jira.example/browse/FUL-2".to_owned()),
            ]
        );
    }

    fn tree(text: &str) -> Vec<Node> {
        let rules = Rules::new(&[Rule {
            pattern: r"\b(BOR-\d+)\b".into(),
            replace: "[$1](https://j.example/$1)".into(),
            fields: vec!["description".into()],
            ..Rule::default()
        }]);
        rules.tree(Some("description"), None, text).unwrap()
    }

    fn text(lines: &[Line<'_>]) -> Vec<String> {
        lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect()
    }

    #[test]
    fn an_icon_is_its_symbol_or_its_nerd_font_glyph() {
        let text = |nerd| {
            begin(nerd);
            lines(
                &tc_core::markdown::parse(":icon[git-branch] main :icon[not-one] x"),
                Style::new(),
            )[0]
            .to_string()
        };
        assert_eq!(text(false), "⤴ main  x");
        assert_eq!(text(true), "\u{f062c} main  x");
        begin(false);
    }

    #[test]
    fn a_tree_is_drawn_as_lines_with_its_link_underlined() {
        begin(false);
        let drawn = lines(&tree("fix BOR-7 **now**"), Style::new());
        assert_eq!(text(&drawn), ["fix BOR-7 now"]);
        let link = drawn[0].spans.iter().find(|s| s.content == "BOR-7").unwrap();
        assert!(link.style.add_modifier.contains(Modifier::UNDERLINED));
        let bold = drawn[0].spans.iter().find(|s| s.content == "now").unwrap();
        assert!(bold.style.add_modifier.contains(Modifier::BOLD));
        LINKS.with(|l| {
            assert_eq!(
                *l.borrow(),
                [("BOR-7".to_owned(), "https://j.example/BOR-7".to_owned())]
            );
        });
    }

    #[test]
    fn lists_quotes_and_checkboxes_keep_their_marks() {
        let nodes = tc_core::markdown::parse("- [ ] one\n- [x] two\n\n1. a\n2. b\n\n> said");
        assert_eq!(
            text(&lines(&nodes, Style::new())),
            ["☐ one", "☑ two", "1. a", "2. b", "▌ said"]
        );
        let nested = tc_core::markdown::parse("- a\n  - b\n    - c");
        assert_eq!(text(&lines(&nested, Style::new())), ["● a", "  ○ b", "    ◆ c"]);
    }

    #[test]
    fn a_width_wraps_each_line_under_its_own_start() {
        begin(false);
        let nodes = tc_core::markdown::parse("one two three four\n\n- five six seven\n\n> eight nine ten");
        assert_eq!(
            text(&lines_in(&nodes, Style::new(), Some(10))),
            [
                "one two",
                "three four",
                "● five six",
                "  seven",
                "▌ eight",
                "▌ nine ten"
            ]
        );
        // A word longer than the line is cut inside it; an indent is kept.
        assert_eq!(text(&wrap(vec![Span::raw("  abcdefghij")], 6)), ["  abcd", "efghij"]);
    }

    #[test]
    fn a_heading_is_marked_by_its_level_on_a_ground_across_the_width() {
        begin(false);
        let drawn = lines_in(
            &tc_core::markdown::parse("# One\n### Three\n\n---"),
            Style::new(),
            Some(12),
        );
        assert_eq!(text(&drawn), ["① One       ", "", "  ③ Three   ", "────────────"]);
        let ground = theme::badge_value().bg;
        assert!(drawn[0].spans.iter().all(|s| s.style.bg == ground));
        assert!(drawn[0].spans[0].style.add_modifier.contains(Modifier::BOLD));
        // Without a width (a table's cell), nothing is padded.
        assert_eq!(
            text(&lines(&tc_core::markdown::parse("# One"), Style::new())),
            ["① One"]
        );
    }

    #[test]
    fn a_link_drawn_in_the_frame_becomes_an_osc_8_hyperlink() {
        begin(false);
        let drawn = lines(&tree("see BOR-7"), Style::new());
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 1));
        Paragraph::new(drawn).render(buf.area, &mut buf);
        hyperlinks(&mut buf);
        let cell = |x: u16| buf.cell((x, 0)).unwrap();
        assert_eq!(cell(3).symbol(), " ");
        assert_eq!(cell(4).symbol(), "\x1b]8;;https://j.example/BOR-7\x1b\\B\x1b]8;;\x1b\\");
        assert_eq!(cell(8).symbol(), "\x1b]8;;https://j.example/BOR-7\x1b\\7\x1b]8;;\x1b\\");
        assert_eq!(cell(9).symbol(), " ");
        assert_eq!(cell(4).diff_option, CellDiffOption::ForcedWidth(NonZeroU16::MIN));
        // Taken for the frame: the next one starts with none.
        LINKS.with(|l| assert!(l.borrow().is_empty()));
    }
}

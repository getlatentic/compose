//! A Markdown table drawn with box characters, its columns narrowed to fit.

use super::spans::{width, wrap, Line, Span, Style, BREAK};

/// A cell's inline content.
pub type Cell = Vec<Span>;

/// A column may be narrowed to its longest word, or to this if the word is longer.
const LONGEST_KEPT_WORD: usize = 12;

/// `rows` (the first is the header) as a grid no wider than `limit`, or, when
/// its columns cannot all fit readably, as one `header: value` block a row.
pub fn draw(rows: &[Vec<Cell>], limit: usize, colour: bool) -> Vec<String> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    if columns == 0 {
        return Vec::new();
    }
    match column_widths(rows, columns, limit) {
        Some(widths) => grid(rows, &widths, colour),
        None => records(rows, limit, colour),
    }
}

fn grid(rows: &[Vec<Cell>], widths: &[usize], colour: bool) -> Vec<String> {
    let rule = |left: char, mid: char, right: char| {
        let parts: Vec<String> = widths.iter().map(|w| "─".repeat(w + 2)).collect();
        format!("{left}{}{right}", parts.join(&mid.to_string()))
    };
    let mut out = vec![rule('┌', '┬', '┐')];
    for (index, row) in rows.iter().enumerate() {
        out.extend(draw_row(row, widths, index == 0, colour));
        if index == 0 && rows.len() > 1 {
            out.push(rule('├', '┼', '┤'));
        }
    }
    out.push(rule('└', '┴', '┘'));
    out
}

fn records(rows: &[Vec<Cell>], limit: usize, colour: bool) -> Vec<String> {
    let Some((header, body)) = rows.split_first() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for row in body {
        if !out.is_empty() {
            out.push(String::new());
        }
        for (name, value) in header.iter().zip(row) {
            let mut spans: Vec<Span> = name.iter().map(bold).collect();
            spans.push(Span { text: ": ".to_owned(), style: Style::default() });
            spans.extend(value.iter().cloned());
            out.extend(wrap(&spans, limit).iter().map(|line| line.paint(colour)));
        }
    }
    out
}

fn bold(span: &Span) -> Span {
    Span { text: span.text.clone(), style: Style { bold: true, ..span.style } }
}

fn text_of(cell: &[Span]) -> String {
    cell.iter().map(|span| span.text.as_str()).collect()
}

/// Each column's natural width, the widest ones narrowed until the table fits;
/// none when that would mean cutting words apart.
fn column_widths(rows: &[Vec<Cell>], columns: usize, limit: usize) -> Option<Vec<usize>> {
    let mut widths = vec![1; columns];
    let mut floors = vec![1; columns];
    for row in rows {
        for (column, cell) in row.iter().enumerate() {
            let text = text_of(cell);
            let line = text.split(BREAK).map(width).max().unwrap_or(0);
            let word = text.split_whitespace().map(width).max().unwrap_or(0);
            widths[column] = widths[column].max(line);
            floors[column] = floors[column].max(word.min(LONGEST_KEPT_WORD));
        }
    }
    // Borders and padding: "│ " before each column, " " after it, "│" at the end.
    let room = limit.saturating_sub(columns * 3 + 1);
    if floors.iter().sum::<usize>() > room {
        return None;
    }
    let mut total: usize = widths.iter().sum();
    while total > room {
        let widest = (0..columns).filter(|&c| widths[c] > floors[c]).max_by_key(|&c| widths[c])?;
        widths[widest] -= 1;
        total -= 1;
    }
    Some(widths)
}

fn draw_row(row: &[Cell], widths: &[usize], header: bool, colour: bool) -> Vec<String> {
    let cells: Vec<Vec<Line>> = widths
        .iter()
        .enumerate()
        .map(|(column, &w)| {
            let mut spans = row.get(column).cloned().unwrap_or_default();
            if header {
                spans = spans.iter().map(bold).collect();
            }
            wrap(&spans, w)
        })
        .collect();
    let height = cells.iter().map(Vec::len).max().unwrap_or(1);
    (0..height)
        .map(|at| {
            let mut line = String::from("│");
            for (cell, &w) in cells.iter().zip(widths) {
                let (text, used) = cell.get(at).map_or((String::new(), 0), |l| (l.paint(colour), l.width));
                line.push_str(&format!(" {text}{} │", " ".repeat(w.saturating_sub(used))));
            }
            line
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(text: &str) -> Cell {
        vec![Span { text: text.to_owned(), style: Style::default() }]
    }

    #[test]
    fn columns_line_up_under_a_header_rule() {
        let rows = vec![vec![cell("Name"), cell("Qty")], vec![cell("Apples"), cell("3")]];
        assert_eq!(
            draw(&rows, 80, false),
            ["┌────────┬─────┐", "│ Name   │ Qty │", "├────────┼─────┤", "│ Apples │ 3   │", "└────────┴─────┘"]
        );
    }

    #[test]
    fn a_wide_table_is_narrowed_and_its_cells_wrap() {
        let rows = vec![vec![cell("k"), cell("a long description that will not fit on one line")]];
        let drawn = draw(&rows, 30, false);
        assert!(drawn.iter().all(|line| width(line) <= 30), "{drawn:?}");
        assert!(drawn.len() > 3);
    }

    #[test]
    fn a_table_too_wide_for_readable_columns_becomes_one_block_a_row() {
        let header = ["alpha", "bravo", "charlie", "delta", "echo"];
        let row = ["first", "second", "third", "fourth", "fifth"];
        let rows = vec![header.map(cell).to_vec(), row.map(cell).to_vec(), row.map(cell).to_vec()];
        let drawn = draw(&rows, 30, false);
        assert_eq!(drawn[..6], ["alpha: first", "bravo: second", "charlie: third", "delta: fourth", "echo: fifth", ""]);
    }

    #[test]
    fn a_column_is_as_wide_as_its_longest_line() {
        let broken = vec![Span { text: "ab".into(), style: Style::default() }, Span { text: BREAK.into(), style: Style::default() }, Span { text: "cd".into(), style: Style::default() }];
        assert_eq!(draw(&[vec![broken]], 40, false), ["┌────┐", "│ ab │", "│ cd │", "└────┘"]);
    }
}

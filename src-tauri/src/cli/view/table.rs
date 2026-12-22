//! A Markdown table drawn with box characters, its columns narrowed to fit.

use super::spans::{wrap, width, Line, Span, Style};

/// A cell's inline content.
pub type Cell = Vec<Span>;

/// Columns are never narrowed below this.
const MIN_COLUMN: usize = 4;

/// `rows` (the first is the header) no wider than `limit` where the column
/// count allows it.
pub fn draw(rows: &[Vec<Cell>], limit: usize, colour: bool) -> Vec<String> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    if columns == 0 {
        return Vec::new();
    }
    let widths = column_widths(rows, columns, limit);
    let rule = |left: char, mid: char, right: char| {
        let parts: Vec<String> = widths.iter().map(|w| "─".repeat(w + 2)).collect();
        format!("{left}{}{right}", parts.join(&mid.to_string()))
    };
    let mut out = vec![rule('┌', '┬', '┐')];
    for (index, row) in rows.iter().enumerate() {
        out.extend(draw_row(row, &widths, index == 0, colour));
        if index == 0 && rows.len() > 1 {
            out.push(rule('├', '┼', '┤'));
        }
    }
    out.push(rule('└', '┴', '┘'));
    out
}

/// Each column's natural width, the widest ones narrowed until the table fits.
fn column_widths(rows: &[Vec<Cell>], columns: usize, limit: usize) -> Vec<usize> {
    let mut widths = vec![1; columns];
    for row in rows {
        for (column, cell) in row.iter().enumerate() {
            let natural: usize = cell.iter().map(|span| width(&span.text)).sum();
            widths[column] = widths[column].max(natural);
        }
    }
    // Borders and padding: "│ " before each column, " " after it, "│" at the end.
    let room = limit.saturating_sub(columns * 3 + 1);
    let mut total: usize = widths.iter().sum();
    while total > room {
        let widest = (0..columns).max_by_key(|&column| widths[column]).expect("columns is not zero");
        if widths[widest] <= MIN_COLUMN {
            break;
        }
        widths[widest] -= 1;
        total -= 1;
    }
    widths
}

fn draw_row(row: &[Cell], widths: &[usize], header: bool, colour: bool) -> Vec<String> {
    let cells: Vec<Vec<Line>> = widths
        .iter()
        .enumerate()
        .map(|(column, &w)| {
            let mut spans = row.get(column).cloned().unwrap_or_default();
            if header {
                spans.iter_mut().for_each(|span| span.style = Style { bold: true, ..span.style });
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
}

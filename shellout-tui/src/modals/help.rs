use ratatui::{
    style::{Color, Style, Stylize},
    text::{Line, Span},
};

use super::scrollable_text::ScrollableTextModal;

pub fn keybindings_help() -> ScrollableTextModal {
    ScrollableTextModal::new(
        build_keybindings_lines(),
        " Keybindings ",
        50,
        35,
        " Esc/q/?: close",
    )
}

pub fn budget_help() -> ScrollableTextModal {
    ScrollableTextModal::new(
        build_budget_help_lines(),
        " Budget View Help ",
        60,
        35,
        " Esc/q/?: close | j/k: scroll",
    )
}

fn build_keybindings_lines() -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let header_style = Style::new().bold().fg(Color::Cyan);
    let key_style = Style::new().fg(Color::Yellow);
    let desc_style = Style::new().fg(Color::White);

    let add_header = |lines: &mut Vec<Line<'static>>, text: &'static str| {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(text, header_style)));
        lines.push(Line::from(Span::styled(
            "─".repeat(text.len()),
            Style::new().fg(Color::DarkGray),
        )));
    };

    let add_key = |lines: &mut Vec<Line<'static>>, key: &'static str, desc: &'static str| {
        lines.push(Line::from(vec![
            Span::styled(format!("{:>12}", key), key_style),
            Span::raw("  "),
            Span::styled(desc, desc_style),
        ]));
    };

    add_header(&mut lines, "Global");
    add_key(&mut lines, "Ctrl+Q", "Quit");
    add_key(&mut lines, "Esc", "Close panel/modal");
    add_key(&mut lines, "Tab", "Switch focus between panels");
    add_key(&mut lines, "Ctrl+e", "Toggle account panel");
    add_key(
        &mut lines,
        "Ctrl+1/2/3/4",
        "Switch to Budget/Transactions/Schedule/Settings",
    );
    add_key(&mut lines, "h/l", "Focus left/right panels");
    add_key(&mut lines, "?", "Show this help");
    add_key(&mut lines, "u", "Undo last change");
    add_key(&mut lines, "Ctrl+r", "Redo last undone change");
    add_key(&mut lines, ".", "Repeat last action (transactions only)");
    add_key(&mut lines, "Ctrl+o", "Jump back (navigation history)");
    add_key(&mut lines, "Ctrl+i", "Jump forward (navigation history)");

    add_header(&mut lines, "Account Panel");
    add_key(&mut lines, "j/k", "Navigate up/down");
    add_key(&mut lines, "J/K", "Move account up/down in list");
    add_key(&mut lines, "Enter", "Select account/budget/schedule");
    add_key(&mut lines, "a", "Archive/unarchive account");

    add_header(&mut lines, "Transaction View");
    add_key(&mut lines, "j/k", "Navigate up/down");
    add_key(&mut lines, "Ctrl+d/u", "Half-page down/up");
    add_key(&mut lines, "PgDn/PgUp", "Page down/up");
    add_key(&mut lines, "gg/G", "Go to first/last transaction");
    add_key(&mut lines, "Home/End", "Go to first/last transaction");
    add_key(&mut lines, "zz", "Center view on selection");
    add_key(&mut lines, "/ or -", "Search transactions");
    add_key(&mut lines, "s", "Find similar transactions");
    add_key(&mut lines, "S", "Make recurring (create schedule)");
    add_key(&mut lines, "c", "Change category");
    add_key(
        &mut lines,
        "1/2/3",
        "Approve suggestion #1/#2/#3 (uncategorized)",
    );
    add_key(&mut lines, "r", "Rename payee");
    add_key(&mut lines, "e", "Edit note");
    add_key(&mut lines, "Space", "Toggle approved status (✓)");
    add_key(&mut lines, "m", "Toggle next month (→)");
    add_key(&mut lines, "v", "Toggle visual selection mode");
    add_key(&mut lines, "H", "Hide/show approved transactions");

    add_header(&mut lines, "Budget View");
    add_key(&mut lines, "j/k", "Navigate up/down categories");
    add_key(&mut lines, "Ctrl+d/u", "Half-page down/up");
    add_key(&mut lines, "J/K", "Move category/header up/down");
    add_key(&mut lines, "←/→", "Navigate between months");
    add_key(&mut lines, ".", "Go to current month");
    add_key(&mut lines, "zz", "Center view on selection");
    add_key(&mut lines, "/", "Search categories");
    add_key(&mut lines, "F1", "Show budget column help");
    add_key(&mut lines, "b", "Set monthly budget");
    add_key(&mut lines, "B", "Bulk budget assignment");
    add_key(&mut lines, "t", "Set savings target");
    add_key(&mut lines, "n", "Add new category");
    add_key(&mut lines, "N", "Add new header");
    add_key(&mut lines, "r", "Rename category");
    add_key(&mut lines, "x", "Delete selected header/category");
    add_key(&mut lines, "H", "Toggle category hidden");
    add_key(&mut lines, "I", "Toggle category ignored");
    add_key(&mut lines, "O", "Toggle category rollover");
    add_key(&mut lines, "Enter", "Fold/unfold header or show details");

    add_header(&mut lines, "Schedule View");
    add_key(&mut lines, "j/k", "Navigate up/down");
    add_key(&mut lines, "zz", "Center view on selection");
    add_key(&mut lines, "n", "Add new scheduled transaction");
    add_key(&mut lines, "e", "Edit selected schedule");
    add_key(&mut lines, "x", "Delete selected schedule");
    add_key(&mut lines, "m", "Match transaction to schedule");
    add_key(&mut lines, "r", "Rename schedule payee");
    add_key(&mut lines, "Enter", "Create schedule from suggestion");
    add_key(&mut lines, "I", "Ignore suggestion");

    lines.push(Line::from(""));

    lines
}

fn build_budget_help_lines() -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let header_style = Style::new().bold().fg(Color::Cyan);
    let column_style = Style::new().bold().fg(Color::Yellow);
    let desc_style = Style::new().fg(Color::White);
    let dim_style = Style::new().fg(Color::DarkGray);

    let add_header = |lines: &mut Vec<Line<'static>>, text: &'static str| {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(text, header_style)));
        lines.push(Line::from(Span::styled("─".repeat(text.len()), dim_style)));
    };

    let add_column = |lines: &mut Vec<Line<'static>>, name: &'static str, desc: &'static str| {
        lines.push(Line::from(vec![
            Span::styled(format!("{:>12}", name), column_style),
            Span::styled("  ", desc_style),
            Span::styled(desc, desc_style),
        ]));
    };

    let add_text = |lines: &mut Vec<Line<'static>>, text: &'static str| {
        lines.push(Line::from(Span::styled(format!("  {}", text), desc_style)));
    };

    add_header(&mut lines, "Budget Columns");

    add_column(
        &mut lines,
        "Rollover",
        "Balance carried forward from prior months",
    );
    add_text(
        &mut lines,
        "Accumulates each month's balance (Net + Budget)",
    );
    add_text(
        &mut lines,
        "Negative balances reset to zero and move to Overspent",
    );

    lines.push(Line::from(""));
    add_column(
        &mut lines,
        "Inflow",
        "Sum of all income for the month (green)",
    );

    lines.push(Line::from(""));
    add_column(
        &mut lines,
        "Outflow",
        "Sum of all expenses for the month (red)",
    );

    lines.push(Line::from(""));
    add_column(&mut lines, "Net", "Inflow minus Outflow");

    lines.push(Line::from(""));
    add_column(
        &mut lines,
        "Obligations",
        "Amount reserved for scheduled payments/targets",
    );
    add_text(
        &mut lines,
        "Red: immediate shortfall (payment due this month)",
    );
    add_text(&mut lines, "Yellow: future shortfall (scheduled/targets)");
    add_text(&mut lines, "Green: fully covered");

    lines.push(Line::from(""));
    add_column(
        &mut lines,
        "Budget",
        "Amount budgeted for this category this month",
    );
    add_text(&mut lines, "Red: budget < Obligations");
    add_text(&mut lines, "White: budget = Obligations");
    add_text(&mut lines, "Green: budget > Obligations");

    lines.push(Line::from(""));
    add_column(&mut lines, "Balance", "Rollover + Net + Budget");
    add_text(
        &mut lines,
        "Red: negative or insufficient for scheduled payments",
    );
    add_text(&mut lines, "Yellow: insufficient for full Obligations");
    add_text(&mut lines, "Green: fully funded (balance >= Obligations)");

    add_header(&mut lines, "Stats Line");
    add_column(&mut lines, "Inflow", "Total income for the month");
    add_column(
        &mut lines,
        "Rollover",
        "Sum from categories with rollover disabled",
    );
    add_column(
        &mut lines,
        "Available",
        "Rollover + Inflow (funds to budget)",
    );
    add_column(
        &mut lines,
        "Budgeted",
        "Total budgeted across all categories",
    );
    add_column(
        &mut lines,
        "Overspent",
        "Cumulative historical overspending",
    );
    add_column(&mut lines, "Diff", "Inflow - Budgeted - Overspent");

    add_header(&mut lines, "Indicators");
    add_column(&mut lines, "✓", "All transactions approved");
    add_column(&mut lines, "Ø", "Rollover disabled for category");

    lines.push(Line::from(""));

    lines
}

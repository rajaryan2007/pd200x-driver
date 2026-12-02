//! Drawing the TUI.

use pd200x_driver::presets::PRESETS;
use pd200x_driver::protocol::{BAND_COUNT, Band, HPF_BAND, LPF_BAND, LightColor};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Cell, Gauge, Paragraph, Row, Table, TableState, Tabs};

use crate::app::{App, COLUMNS, Field, LIGHT_FIELDS, MIC_FIELDS, Page, Unit, Value, editable};

/// Bottom of the level meter.
const METER_FLOOR_DB: f64 = -60.0;
const BAR_WIDTH: usize = 20;
const UNKNOWN: &str = "…";

pub fn draw(f: &mut Frame, app: &App) {
    let [header, meter, tabs, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(3),
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(2),
    ])
    .areas(f.area());

    draw_header(f, header, app);
    draw_meter(f, meter, app);
    let selected = Page::ALL.iter().position(|&p| p == app.page).unwrap_or(0);
    let titles = Page::ALL
        .iter()
        .enumerate()
        .map(|(i, p)| format!(" {} {} ", i + 1, p.title()));
    f.render_widget(
        Tabs::new(titles)
            .select(selected)
            .highlight_style(Style::new().reversed()),
        tabs,
    );
    match app.page {
        Page::Mic => draw_fields(f, body, app, &MIC_FIELDS),
        Page::Eq => draw_eq(f, body, app),
        Page::Light => draw_fields(f, body, app, &LIGHT_FIELDS),
    }
    draw_footer(f, footer, app);
}

fn draw_header(f: &mut Frame, area: Rect, app: &App) {
    let state = if app.connected() {
        Span::styled("● connected", Style::new().green())
    } else {
        Span::styled("○ disconnected", Style::new().red())
    };
    let line = Line::from(vec![" MAONO PD200X ".bold().reversed(), " ".into(), state]);
    f.render_widget(Paragraph::new(line), area);
}

fn draw_meter(f: &mut Frame, area: Rect, app: &App) {
    let muted = app.settings.mute() == Some(true);
    let title = if muted { " Level · muted " } else { " Level " };
    let block = Block::bordered().title(title);
    let Some(level) = app.level else {
        f.render_widget(Paragraph::new(UNKNOWN).block(block), area);
        return;
    };
    let db = f64::from(level) / 10.0;
    let color = match db {
        _ if muted => Color::DarkGray,
        d if d > -1.0 => Color::Red,
        d if d > -6.0 => Color::Yellow,
        // The target zone for speech.
        d if d >= -12.0 => Color::Green,
        _ => Color::Cyan,
    };
    let mut label = format!("{db:.1} dBFS");
    if let Some((peak, _)) = app.peak {
        label += &format!("   peak {:.1}", f64::from(peak) / 10.0);
    }
    let gauge = Gauge::default()
        .block(block)
        .gauge_style(Style::new().fg(color))
        .ratio(((db - METER_FLOOR_DB) / -METER_FLOOR_DB).clamp(0.0, 1.0))
        .label(label);
    f.render_widget(gauge, area);
}

fn bar(value: i32, min: i32, max: i32) -> String {
    let filled = ((value - min) as f64 / (max - min) as f64 * BAR_WIDTH as f64).round() as usize;
    let filled = filled.min(BAR_WIDTH);
    "█".repeat(filled) + &"░".repeat(BAR_WIDTH - filled)
}

fn color_of(c: LightColor) -> Color {
    match c {
        LightColor::White => Color::White,
        LightColor::Red => Color::Red,
        LightColor::Orange => Color::Rgb(255, 140, 0),
        LightColor::Yellow => Color::Yellow,
        LightColor::Green => Color::Green,
        LightColor::Cyan => Color::Cyan,
        LightColor::Blue => Color::Blue,
        LightColor::Purple => Color::Magenta,
        LightColor::Rainbow => Color::LightMagenta,
    }
}

fn flag(on: bool) -> Span<'static> {
    if on {
        Span::styled("● on", Style::new().green())
    } else {
        Span::styled("○ off", Style::new().dark_gray())
    }
}

fn value_line(field: Field, app: &App) -> Line<'static> {
    match field.value(&app.settings) {
        Value::Flag(Some(on)) => flag(on).into(),
        Value::Number {
            value: Some(v),
            min,
            max,
            unit,
        } => {
            let text = match unit {
                Unit::Plain => format!("{v}"),
                Unit::Db10 => format!("{:.1} dB", f64::from(v) / 10.0),
            };
            Line::from(vec![
                Span::styled(bar(v, min, max), Style::new().cyan()),
                format!(" {text}").into(),
            ])
        }
        Value::Color(Some(c)) => Line::from(vec![
            "◀ ".into(),
            Span::styled(c.name(), Style::new().fg(color_of(c)).bold()),
            " ▶".into(),
        ]),
        Value::Flag(None) | Value::Number { value: None, .. } | Value::Color(None) => UNKNOWN.into(),
    }
}

fn draw_fields(f: &mut Frame, area: Rect, app: &App, fields: &[Field]) {
    let rows = fields
        .iter()
        .map(|&field| Row::new([Cell::from(field.label()), Cell::from(value_line(field, app))]));
    let table = Table::new(rows, [Constraint::Length(30), Constraint::Min(0)])
        .block(Block::bordered().title(format!(" {} ", app.page.title())))
        .row_highlight_style(Style::new().bg(Color::DarkGray))
        .highlight_symbol("▶ ");
    let mut state = TableState::default().with_selected(Some(app.row));
    f.render_stateful_widget(table, area, &mut state);
}

fn band_name(index: usize) -> String {
    match index {
        HPF_BAND => "High-pass".into(),
        LPF_BAND => "Low-pass".into(),
        i => format!("Band {}", i + 1),
    }
}

fn freq_text(hz: u16) -> String {
    if hz >= 1000 {
        format!("{:.2} kHz", f64::from(hz) / 1000.0)
    } else {
        format!("{hz} Hz")
    }
}

fn band_cells(index: usize, band: Option<Band>) -> [String; 5] {
    let Some(b) = band else {
        return COLUMNS.map(|_| UNKNOWN.to_string());
    };
    let fixed = || "—".to_string();
    [
        if b.enabled { "●".into() } else { "○".into() },
        b.filter.name().into(),
        freq_text(b.freq_hz),
        if index < HPF_BAND {
            format!("{:+.1} dB", f64::from(b.gain_db10) / 10.0)
        } else {
            fixed()
        },
        if index < HPF_BAND {
            format!("{:.2}", f64::from(b.q100) / 100.0)
        } else {
            fixed()
        },
    ]
}

fn draw_eq(f: &mut Frame, area: Rect, app: &App) {
    let block = Block::bordered().title(" EQ ");
    let inner = block.inner(area);
    f.render_widget(block, area);
    let [preset_area, _, table_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)]).areas(inner);

    let preset = match (app.settings.bands(), app.preset()) {
        (None, _) => UNKNOWN.to_string(),
        (Some(_), Some(i)) => PRESETS[i].name.to_string(),
        (Some(_), None) => "Custom".to_string(),
    };
    let mut line = Line::from(vec!["  Preset  ".into(), "◀ ".into(), preset.bold(), " ▶".into()]);
    if app.row == 0 {
        line = line.style(Style::new().bg(Color::DarkGray));
    }
    f.render_widget(Paragraph::new(line), preset_area);

    let selected = app.row.checked_sub(1);
    let header = Row::new(["Band", "On", "Type", "Frequency", "Gain", "Q"]).bold();
    let rows = (0..BAND_COUNT).map(|index| {
        let cells = band_cells(index, app.settings.band(index));
        let row_cells =
            std::iter::once(Cell::from(band_name(index))).chain(cells.into_iter().enumerate().map(|(col, text)| {
                let mut cell = Cell::from(text);
                if selected == Some(index) && col == app.column {
                    let style = if editable(index, COLUMNS[col]) {
                        Style::new().reversed()
                    } else {
                        Style::new().add_modifier(Modifier::CROSSED_OUT)
                    };
                    cell = cell.style(style);
                }
                cell
            }));
        Row::new(row_cells)
    });
    let widths = [
        Constraint::Length(11),
        Constraint::Length(4),
        Constraint::Length(12),
        Constraint::Length(11),
        Constraint::Length(9),
        Constraint::Length(6),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(Style::new().bg(Color::DarkGray))
        .highlight_symbol("▶ ");
    let mut state = TableState::default().with_selected(selected);
    f.render_stateful_widget(table, table_area, &mut state);
}

fn draw_footer(f: &mut Frame, area: Rect, app: &App) {
    let keys = if app.page == Page::Eq && app.row > 0 {
        "↑↓ band  ←→ column  +/- adjust  PgUp/PgDn big step  Space on/off  m mute  r reload  Tab page  q quit"
    } else {
        "↑↓ select  ←→ adjust (Shift: big step)  Space toggle  m mute  r reload  Tab page  q quit"
    };
    let lines = vec![Line::from(app.status.as_str()).dark_gray(), Line::from(keys).italic()];
    f.render_widget(Paragraph::new(lines), area);
}


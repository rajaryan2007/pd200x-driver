//! Drawing the TUI.

use pd200x_driver::presets::PRESETS;
use pd200x_driver::protocol::{BAND_COUNT, Band, HPF_BAND, LPF_BAND, LightColor};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::canvas::{Canvas, Line as Stroke};
use ratatui::widgets::{Block, Cell, Paragraph, Row, Table, TableState, Tabs};

use crate::app::{App, COLUMNS, Field, LIGHT_FIELDS, MIC_FIELDS, Page, Unit, Value, editable};
use crate::meter::{FLOOR_DB, Meter, TARGET_DB, norm};
use crate::picture::{self, Look, Ring, light_rgb};

/// Left parts of a block, empty to full.
const EIGHTHS: [&str; 8] = [" ", "▏", "▎", "▍", "▌", "▋", "▊", "▉"];
const SCALE: [(f32, &str); 7] = [
    (-60.0, "-60"),
    (-48.0, "-48"),
    (-36.0, "-36"),
    (-24.0, "-24"),
    (-12.0, "-12"),
    (-6.0, "-6"),
    (0.0, "0"),
];
const READOUT_WIDTH: u16 = 24;
const BAR_WIDTH: usize = 20;
const UNKNOWN: &str = "…";
/// Narrower terminals leave the picture out and give the settings the whole width.
const PICTURE_MIN_WIDTH: u16 = 110;
const PICTURE_MIN_HEIGHT: u16 = 14;
/// Selected rows; a fixed colour, because palette greys differ wildly between terminal themes.
const HIGHLIGHT: Color = Color::Rgb(48, 54, 72);

pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    let meter_height = (area.height / 4).clamp(9, 18);
    let [header, meter, main, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(meter_height),
        Constraint::Min(0),
        Constraint::Length(2),
    ])
    .areas(area);

    draw_header(f, header, app);
    draw_meter(f, meter, app);
    let panel = if main.width >= PICTURE_MIN_WIDTH && main.height >= PICTURE_MIN_HEIGHT {
        let [picture, panel] = Layout::horizontal([Constraint::Percentage(45), Constraint::Min(0)]).areas(main);
        draw_picture(f, picture, app);
        panel
    } else {
        main
    };
    let [tabs, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(panel);
    let selected = Page::ALL.iter().position(|&p| p == app.page).unwrap_or(0);
    let titles = Page::ALL
        .iter()
        .enumerate()
        .map(|(i, p)| format!(" {} {} ", i + 1, p.title()));
    f.render_widget(
        Tabs::new(titles)
            .select(selected)
            .highlight_style(Style::new().reversed().bold()),
        tabs,
    );
    match app.page {
        Page::Mic => draw_fields(f, body, app, &MIC_FIELDS),
        Page::Eq => draw_eq(f, body, app),
        Page::Light => draw_fields(f, body, app, &LIGHT_FIELDS),
    }
    draw_footer(f, footer, app);
}

/// What the picture should show, from the settings the microphone reported.
fn look(app: &App) -> Look {
    let s = &app.settings;
    let muted = s.mute() == Some(true);
    // With the linkage on, the microphone turns its light off while muted.
    let lit = s.light() == Some(true) && !(muted && s.linkage() == Some(true));
    let ring = lit.then(|| Ring {
        color: s.color().unwrap_or(LightColor::White),
        brightness: f32::from(s.brightness().unwrap_or(100)) / 100.0,
    });
    // Silent below about −48 dB, full waves from about −18 dB.
    let voice = match app.meter.last() {
        Some(_) => ((norm(app.meter.shown()) - 0.2) / 0.5).clamp(0.0, 1.0),
        None => 0.0,
    };
    Look {
        ring,
        muted,
        voice,
        time: app.time,
    }
}

fn swatch_rgb(c: LightColor, time: f32) -> picture::Rgb {
    match c {
        LightColor::Rainbow => picture::hue(time * 0.15),
        c => light_rgb(c),
    }
}

fn draw_picture(f: &mut Frame, area: Rect, app: &App) {
    let block = Block::bordered().title(" PD200X ");
    let inner = block.inner(area);
    f.render_widget(block, area);
    let [picture_area, caption_area] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(inner);
    let look = look(app);
    picture::draw(f.buffer_mut(), picture_area, &look);

    let s = &app.settings;
    let caption = match look.ring {
        _ if !app.connected() => Line::from("not connected").dark_gray(),
        Some(ring) => Line::from(vec![
            Span::styled(
                ring.color.name(),
                Style::new().fg(swatch_rgb(ring.color, app.time).color()).bold(),
            ),
            format!(" · {:.0} %", ring.brightness * 100.0).into(),
        ]),
        None if s.light() == Some(true) => Line::from("light off while muted").dark_gray(),
        None => Line::from("light off").dark_gray(),
    };
    f.render_widget(Paragraph::new(caption).centered(), caption_area);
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

/// Level colour: calm green while quiet, bright green in the speech target, then yellow, orange and red.
fn level_color(db: f32) -> Color {
    const STOPS: [(f32, (u8, u8, u8)); 6] = [
        (FLOOR_DB, (40, 110, 80)),
        (-30.0, (50, 190, 120)),
        (-12.0, (90, 220, 90)),
        (-6.0, (235, 215, 60)),
        (-3.0, (250, 140, 40)),
        (0.0, (240, 50, 50)),
    ];
    let db = db.clamp(FLOOR_DB, 0.0);
    let i = STOPS
        .iter()
        .position(|&(at, _)| at >= db)
        .unwrap_or(STOPS.len() - 1)
        .max(1);
    let ((from, a), (to, b)) = (STOPS[i - 1], STOPS[i]);
    let t = (db - from) / (to - from);
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color::Rgb(mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

fn draw_meter(f: &mut Frame, area: Rect, app: &App) {
    let meter = &app.meter;
    let muted = app.settings.mute() == Some(true);
    let state = match meter.last() {
        _ if muted => Span::styled(" ✕ muted ", Style::new().red().bold()),
        None => Span::styled(" waiting for the microphone ", Style::new().dark_gray()),
        Some(_) if meter.speaking() => Span::styled(" ● speaking ", Style::new().green().bold()),
        Some(_) => Span::styled(" ○ quiet ", Style::new().dark_gray()),
    };
    let block = Block::bordered()
        .title(" Level ")
        .title(Line::from(state).right_aligned());
    let inner = block.inner(area);
    f.render_widget(block, area);

    let [bar_row, scale_row, wave] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)]).areas(inner);
    let columns = Layout::horizontal([Constraint::Min(10), Constraint::Length(READOUT_WIDTH)]);
    let [bar, readout] = columns.areas(bar_row);
    let [scale, _] = columns.areas(scale_row);

    draw_bar(f.buffer_mut(), bar, meter, muted);
    draw_scale(f.buffer_mut(), scale);
    if meter.last().is_some() {
        let color = if muted {
            Color::DarkGray
        } else {
            level_color(meter.shown())
        };
        let text = Line::from(vec![
            Span::styled(format!("{:>7.1} dB", meter.shown()), Style::new().fg(color).bold()),
            Span::styled(format!("  peak {:>5.1}", meter.peak()), Style::new().dark_gray()),
        ]);
        f.render_widget(Paragraph::new(text), readout);
    }
    draw_wave(f, wave, meter, muted);
}

/// Gradient bar with sub-cell resolution, a peak marker and the speech target marked on the track.
fn draw_bar(buf: &mut Buffer, area: Rect, meter: &Meter, muted: bool) {
    let width = f32::from(area.width);
    let fill = norm(meter.shown()) * width;
    let peak_x = (norm(meter.peak()) * width).min(width - 1.0) as u16;
    let show_peak = meter.last().is_some() && meter.peak() > FLOOR_DB && f32::from(peak_x) >= fill;
    for x in 0..area.width {
        let start = f32::from(x);
        let db = FLOOR_DB + (start + 0.5) / width * -FLOOR_DB;
        let color = if muted { Color::DarkGray } else { level_color(db) };
        let cell = &mut buf[(area.x + x, area.y)];
        let part = ((fill - start).clamp(0.0, 1.0) * 8.0) as usize;
        if part >= 8 {
            cell.set_symbol("█").set_fg(color);
        } else if part > 0 {
            cell.set_symbol(EIGHTHS[part]).set_fg(color);
        } else if show_peak && x == peak_x {
            let peak_color = if muted {
                Color::DarkGray
            } else {
                level_color(meter.peak())
            };
            cell.set_symbol("┃").set_fg(peak_color);
        } else if (TARGET_DB.0..=TARGET_DB.1).contains(&db) {
            cell.set_symbol("━").set_fg(Color::Rgb(40, 90, 40));
        } else {
            cell.set_symbol("─").set_fg(Color::DarkGray);
        }
    }
}

fn draw_scale(buf: &mut Buffer, area: Rect) {
    let width = f32::from(area.width);
    for (db, label) in SCALE {
        let len = label.len() as u16;
        let x = ((norm(db) * width) as u16).min(area.width.saturating_sub(len));
        let style = if (TARGET_DB.0..=TARGET_DB.1).contains(&db) {
            Style::new().green()
        } else {
            Style::new().dark_gray()
        };
        buf.set_string(area.x + x, area.y, label, style);
    }
}

/// Scrolling, mirrored level history: newest on the right, a flat line in silence.
fn draw_wave(f: &mut Frame, area: Rect, meter: &Meter, muted: bool) {
    // Braille has two dots per cell horizontally.
    let samples = usize::from(area.width) * 2;
    let canvas = Canvas::default()
        .marker(Marker::Braille)
        .x_bounds([0.0, samples as f64])
        .y_bounds([-1.0, 1.0])
        .paint(|ctx| {
            for (i, db) in meter.history().take(samples).enumerate() {
                let x = (samples - i) as f64 - 0.5;
                // Lifts the quiet end so normal speech fills more than a third of the height.
                let v = f64::from(norm(db)).powf(0.6);
                let color = if muted { Color::DarkGray } else { level_color(db) };
                ctx.draw(&Stroke::new(x, -v, x, v, color));
            }
        });
    f.render_widget(canvas, area);
}

fn bar(value: i32, min: i32, max: i32) -> String {
    let filled = ((value - min) as f64 / (max - min) as f64 * BAR_WIDTH as f64).round() as usize;
    let filled = filled.min(BAR_WIDTH);
    "█".repeat(filled) + &"░".repeat(BAR_WIDTH - filled)
}

fn swatches(selected: LightColor, time: f32) -> Line<'static> {
    let mut spans: Vec<Span> = LightColor::ALL
        .iter()
        .map(|&c| {
            let style = Style::new().fg(swatch_rgb(c, time).color());
            if c == selected {
                Span::styled("[●]", style.bold())
            } else {
                Span::styled(" ● ", style)
            }
        })
        .collect();
    spans.push(format!("  {}", selected.name()).bold());
    Line::from(spans)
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
        Value::Color(Some(c)) => swatches(c, app.time),
        Value::Flag(None) | Value::Number { value: None, .. } | Value::Color(None) => UNKNOWN.into(),
    }
}

fn draw_fields(f: &mut Frame, area: Rect, app: &App, fields: &[Field]) {
    let rows = fields
        .iter()
        .map(|&field| Row::new([Cell::from(field.label()), Cell::from(value_line(field, app))]));
    let table = Table::new(rows, [Constraint::Length(30), Constraint::Min(0)])
        .block(Block::bordered().title(format!(" {} ", app.page.title())))
        .row_highlight_style(Style::new().bg(HIGHLIGHT).bold())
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
        line = line.style(Style::new().bg(HIGHLIGHT).bold());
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
        .row_highlight_style(Style::new().bg(HIGHLIGHT).bold())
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

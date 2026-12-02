//! TUI state: the connection, the settings and what the cursor is on.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use pd200x_driver::device::{Device, Event};
use pd200x_driver::presets::{self, PRESETS};
use pd200x_driver::protocol::{
    BAND_COUNT, Band, COMPRESSOR_MIN_DB10, FREQ_RANGE, FilterType, GAIN_RANGE_DB10, HPF_BAND, LIMITER_MIN_DB10,
    LightColor, NC_STRENGTH_MAX, Q_RANGE, decode_db10, reg,
};
use pd200x_driver::settings::{Change, Settings, queryable};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

const RECONNECT_EVERY: Duration = Duration::from_secs(1);
const POLL_EVERY: Duration = Duration::from_secs(1);
const PEAK_HOLD: Duration = Duration::from_millis(1500);
/// Settings the button and the knob on the microphone can change behind our back.
const POLLED: [u16; 4] = [reg::MUTE, reg::GAIN, reg::HEADPHONE_VOLUME, reg::MONITOR];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Mic,
    Eq,
    Light,
}

impl Page {
    pub const ALL: [Self; 3] = [Self::Mic, Self::Eq, Self::Light];

    pub fn title(self) -> &'static str {
        match self {
            Self::Mic => "Mic",
            Self::Eq => "EQ",
            Self::Light => "Light",
        }
    }

    fn rows(self) -> usize {
        match self {
            Self::Mic => MIC_FIELDS.len(),
            // The preset row, then one row per band.
            Self::Eq => 1 + BAND_COUNT,
            Self::Light => LIGHT_FIELDS.len(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Mute,
    Gain,
    Monitoring,
    HeadphoneVolume,
    NoiseCancellation,
    NcStrength,
    Compressor,
    CompressorThreshold,
    Limiter,
    LimiterThreshold,
    Light,
    Brightness,
    Color,
    Linkage,
}

pub const MIC_FIELDS: [Field; 10] = [
    Field::Mute,
    Field::Gain,
    Field::Monitoring,
    Field::HeadphoneVolume,
    Field::NoiseCancellation,
    Field::NcStrength,
    Field::Compressor,
    Field::CompressorThreshold,
    Field::Limiter,
    Field::LimiterThreshold,
];

pub const LIGHT_FIELDS: [Field; 4] = [Field::Light, Field::Brightness, Field::Color, Field::Linkage];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Plain,
    /// Tenths of a dB.
    Db10,
}

pub enum Value {
    Flag(Option<bool>),
    Number {
        value: Option<i32>,
        min: i32,
        max: i32,
        unit: Unit,
    },
    Color(Option<LightColor>),
}

impl Field {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mute => "Mute",
            Self::Gain => "Gain",
            Self::Monitoring => "Monitoring",
            Self::HeadphoneVolume => "Headphone volume",
            Self::NoiseCancellation => "Noise cancellation",
            Self::NcStrength => "Noise cancellation strength",
            Self::Compressor => "Compressor",
            Self::CompressorThreshold => "Compressor threshold",
            Self::Limiter => "Limiter",
            Self::LimiterThreshold => "Limiter threshold",
            Self::Light => "Light",
            Self::Brightness => "Brightness",
            Self::Color => "Colour",
            Self::Linkage => "Light linkage",
        }
    }

    pub fn value(self, s: &Settings) -> Value {
        let percent = |v: Option<u8>| Value::Number {
            value: v.map(i32::from),
            min: 0,
            max: 100,
            unit: Unit::Plain,
        };
        let db = |v: Option<i16>, min: i16| Value::Number {
            value: v.map(i32::from),
            min: min.into(),
            max: 0,
            unit: Unit::Db10,
        };
        match self {
            Self::Mute => Value::Flag(s.mute()),
            Self::Gain => percent(s.gain()),
            Self::Monitoring => Value::Flag(s.monitoring()),
            Self::HeadphoneVolume => percent(s.headphone_volume()),
            Self::NoiseCancellation => Value::Flag(s.noise_cancellation()),
            Self::NcStrength => Value::Number {
                value: s.nc_strength().map(i32::from),
                min: 0,
                max: NC_STRENGTH_MAX.into(),
                unit: Unit::Plain,
            },
            Self::Compressor => Value::Flag(s.compressor()),
            Self::CompressorThreshold => db(s.compressor_threshold(), COMPRESSOR_MIN_DB10),
            Self::Limiter => Value::Flag(s.limiter()),
            Self::LimiterThreshold => db(s.limiter_threshold(), LIMITER_MIN_DB10),
            Self::Light => Value::Flag(s.light()),
            Self::Brightness => percent(s.brightness()),
            Self::Color => Value::Color(s.color()),
            Self::Linkage => Value::Flag(s.linkage()),
        }
    }

    fn set_flag(self, on: bool) -> Option<Change> {
        Some(match self {
            Self::Mute => Change::Mute(on),
            Self::Monitoring => Change::Monitoring(on),
            Self::NoiseCancellation => Change::NoiseCancellation(on),
            Self::Compressor => Change::Compressor(on),
            Self::Limiter => Change::Limiter(on),
            Self::Light => Change::Light(on),
            Self::Linkage => Change::Linkage(on),
            _ => return None,
        })
    }

    /// `v` is already clamped to the field's range.
    fn set_number(self, v: i32) -> Option<Change> {
        Some(match self {
            Self::Gain => Change::Gain(v as u8),
            Self::HeadphoneVolume => Change::HeadphoneVolume(v as u8),
            Self::NcStrength => Change::NcStrength(v as u8),
            Self::CompressorThreshold => Change::CompressorThreshold(v as i16),
            Self::LimiterThreshold => Change::LimiterThreshold(v as i16),
            Self::Brightness => Change::Brightness(v as u8),
            _ => return None,
        })
    }

    /// Small and big step in the field's units.
    fn steps(self) -> (i32, i32) {
        match self {
            Self::CompressorThreshold | Self::LimiterThreshold => (10, 50),
            Self::NcStrength => (1, 5),
            _ => (1, 10),
        }
    }

    fn adjust(self, s: &Settings, dir: i32, big: bool) -> Option<Change> {
        match self.value(s) {
            Value::Flag(_) => self.set_flag(dir > 0),
            Value::Number {
                value: Some(v),
                min,
                max,
                ..
            } => {
                let (small, large) = self.steps();
                let next = (v + dir * if big { large } else { small }).clamp(min, max);
                (next != v).then(|| self.set_number(next)).flatten()
            }
            Value::Color(Some(c)) => {
                let n = LightColor::ALL.len() as i32;
                let next = (c as i32 + dir).rem_euclid(n) as usize;
                Some(Change::Color(LightColor::ALL[next]))
            }
            Value::Number { value: None, .. } | Value::Color(None) => None,
        }
    }

    fn toggle(self, s: &Settings) -> Option<Change> {
        match self.value(s) {
            Value::Flag(on) => self.set_flag(!on.unwrap_or(false)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Enabled,
    Type,
    Freq,
    Gain,
    Q,
}

pub const COLUMNS: [Column; 5] = [Column::Enabled, Column::Type, Column::Freq, Column::Gain, Column::Q];

/// Filter shapes a parametric band can take in MAONO Link.
const BAND_FILTERS: [FilterType; 3] = [FilterType::Peaking, FilterType::LowShelf, FilterType::HighShelf];

/// Whether `column` can be edited on band `index`; the filters only have an on switch and a frequency.
pub fn editable(index: usize, column: Column) -> bool {
    index < HPF_BAND || matches!(column, Column::Enabled | Column::Freq)
}

fn adjust_band(band: Band, index: usize, column: Column, dir: i32, big: bool) -> Option<Band> {
    if !editable(index, column) {
        return None;
    }
    let mut b = band;
    match column {
        Column::Enabled => b.enabled = dir > 0,
        Column::Type => {
            let n = BAND_FILTERS.len() as i32;
            let next = match BAND_FILTERS.iter().position(|&f| f == band.filter) {
                Some(i) => (i as i32 + dir).rem_euclid(n),
                None => 0,
            };
            b.filter = BAND_FILTERS[next as usize];
        }
        Column::Freq => {
            // A semitone, or a third of an octave.
            let factor = 2f32.powf(if big { 1.0 / 3.0 } else { 1.0 / 12.0 });
            let scaled = (f32::from(band.freq_hz) * factor.powi(dir)).round() as i32;
            b.freq_hz = scaled.clamp(FREQ_RANGE.0.into(), FREQ_RANGE.1.into()) as u16;
        }
        Column::Gain => {
            let step = if big { 30 } else { 5 };
            b.gain_db10 = (band.gain_db10 + dir as i16 * step).clamp(GAIN_RANGE_DB10.0, GAIN_RANGE_DB10.1);
        }
        Column::Q => {
            let step = if big { 50 } else { 5 };
            let q = i32::from(band.q100) + dir * step;
            b.q100 = q.clamp(Q_RANGE.0.into(), Q_RANGE.1.into()) as u16;
        }
    }
    (b != band).then_some(b)
}

struct Connection {
    device: Device,
    events: Receiver<Event>,
}

pub struct App {
    conn: Option<Connection>,
    pub settings: Settings,
    pub status: String,
    pub page: Page,
    /// On the EQ page row 0 is the preset, rows 1… are the bands.
    pub row: usize,
    pub column: usize,
    /// Level in tenths of a dBFS.
    pub level: Option<i16>,
    pub peak: Option<(i16, Instant)>,
    next_connect: Instant,
    next_poll: Instant,
    pub quit: bool,
}

impl App {
    pub fn new(now: Instant) -> Self {
        Self {
            conn: None,
            settings: Settings::default(),
            status: String::new(),
            page: Page::Mic,
            row: 0,
            column: 0,
            level: None,
            peak: None,
            next_connect: now,
            next_poll: now,
            quit: false,
        }
    }

    pub fn connected(&self) -> bool {
        self.conn.is_some()
    }

    pub fn preset(&self) -> Option<usize> {
        self.settings.bands().as_ref().and_then(presets::detect)
    }

    pub fn tick(&mut self, now: Instant) {
        if self.conn.is_none() && now >= self.next_connect {
            self.connect(now);
        }
        self.drain(now);
        if let Some(conn) = &self.conn
            && now >= self.next_poll
        {
            let missing = self.settings.missing().filter(|r| !POLLED.contains(r));
            for register in POLLED.into_iter().chain(missing) {
                conn.device.query(register);
            }
            self.next_poll = now + POLL_EVERY;
        }
        if self.peak.is_some_and(|(_, at)| now.duration_since(at) > PEAK_HOLD) {
            self.peak = self.level.map(|l| (l, now));
        }
    }

    fn connect(&mut self, now: Instant) {
        match Device::open() {
            Ok((device, events)) => {
                self.status = format!("Connected on {}", device.path().display());
                self.settings = Settings::default();
                for register in queryable() {
                    device.query(register);
                }
                self.conn = Some(Connection { device, events });
                self.next_poll = now + POLL_EVERY;
            }
            Err(e) => {
                self.status = e.to_string();
                self.next_connect = now + RECONNECT_EVERY;
            }
        }
    }

    fn disconnect(&mut self, reason: String, now: Instant) {
        self.conn = None;
        self.settings = Settings::default();
        self.level = None;
        self.peak = None;
        self.status = reason;
        self.next_connect = now + RECONNECT_EVERY;
    }

    fn drain(&mut self, now: Instant) {
        while let Some(conn) = &self.conn {
            match conn.events.try_recv() {
                Ok(Event::Report(r)) if r.register == reg::LEVEL => self.on_level(decode_db10(r.value), now),
                Ok(Event::Report(r)) => self.settings.update(r),
                Ok(Event::Lost(e)) => return self.disconnect(format!("Connection lost: {e}"), now),
                Err(TryRecvError::Disconnected) => return self.disconnect("Connection lost".into(), now),
                Err(TryRecvError::Empty) => return,
            }
        }
    }

    fn on_level(&mut self, db10: i16, now: Instant) {
        self.level = Some(db10);
        if self.peak.is_none_or(|(peak, _)| db10 >= peak) {
            self.peak = Some((db10, now));
        }
    }

    fn send(&mut self, change: Change) {
        match &self.conn {
            Some(conn) => {
                conn.device.apply(&change);
                self.settings.apply(&change);
            }
            None => self.status = "Not connected".into(),
        }
    }

    fn reload(&mut self) {
        if let Some(conn) = &self.conn {
            self.settings = Settings::default();
            for register in queryable() {
                conn.device.query(register);
            }
            self.status = "Reading settings from the microphone".into();
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        if key.kind == KeyEventKind::Release {
            return;
        }
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => self.quit = true,
            KeyCode::Tab => self.switch_page(1),
            KeyCode::BackTab => self.switch_page(-1),
            KeyCode::Char(c @ '1'..='3') => self.open_page(Page::ALL[c as usize - '1' as usize]),
            KeyCode::Up | KeyCode::Char('k') => self.move_row(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_row(1),
            KeyCode::Left | KeyCode::Char('h') => self.horizontal(-1, shift),
            KeyCode::Right | KeyCode::Char('l') => self.horizontal(1, shift),
            KeyCode::Char('H') => self.horizontal(-1, true),
            KeyCode::Char('L') => self.horizontal(1, true),
            KeyCode::Char('+' | '=') => self.adjust(1, false),
            KeyCode::Char('-') => self.adjust(-1, false),
            KeyCode::PageUp => self.adjust(1, true),
            KeyCode::PageDown => self.adjust(-1, true),
            KeyCode::Char(' ') | KeyCode::Enter => self.toggle(),
            KeyCode::Char('m') => {
                if let Some(change) = Field::Mute.toggle(&self.settings) {
                    self.send(change);
                }
            }
            KeyCode::Char('r') => self.reload(),
            _ => {}
        }
    }

    fn open_page(&mut self, page: Page) {
        if page != self.page {
            self.page = page;
            self.row = 0;
            self.column = 0;
        }
    }

    fn switch_page(&mut self, dir: i32) {
        let n = Page::ALL.len() as i32;
        let i = Page::ALL.iter().position(|&p| p == self.page).unwrap_or(0) as i32;
        self.open_page(Page::ALL[(i + dir).rem_euclid(n) as usize]);
    }

    fn move_row(&mut self, dir: i32) {
        let last = self.page.rows() - 1;
        self.row = (self.row as i32 + dir).clamp(0, last as i32) as usize;
    }

    /// The band under the cursor on the EQ page.
    fn band_row(&self) -> Option<usize> {
        (self.page == Page::Eq && self.row > 0).then(|| self.row - 1)
    }

    fn field(&self) -> Option<Field> {
        match self.page {
            Page::Mic => MIC_FIELDS.get(self.row).copied(),
            Page::Light => LIGHT_FIELDS.get(self.row).copied(),
            Page::Eq => None,
        }
    }

    fn horizontal(&mut self, dir: i32, big: bool) {
        if self.band_row().is_some() {
            self.column = (self.column as i32 + dir).clamp(0, COLUMNS.len() as i32 - 1) as usize;
        } else {
            self.adjust(dir, big);
        }
    }

    fn adjust(&mut self, dir: i32, big: bool) {
        if self.page == Page::Eq {
            match self.band_row() {
                Some(index) => self.adjust_band(index, dir, big),
                None => self.step_preset(dir),
            }
        } else if let Some(change) = self.field().and_then(|f| f.adjust(&self.settings, dir, big)) {
            self.send(change);
        }
    }

    fn adjust_band(&mut self, index: usize, dir: i32, big: bool) {
        let Some(band) = self.settings.band(index) else { return };
        if let Some(next) = adjust_band(band, index, COLUMNS[self.column], dir, big) {
            self.send(Change::Band(index, next));
        }
    }

    fn step_preset(&mut self, dir: i32) {
        let n = PRESETS.len() as i32;
        let next = match self.preset() {
            Some(i) => (i as i32 + dir).rem_euclid(n),
            None if dir > 0 => 0,
            None => n - 1,
        } as usize;
        for (index, band) in PRESETS[next].bands.iter().enumerate() {
            self.send(Change::Band(index, *band));
        }
    }

    fn toggle(&mut self) {
        let change = match self.band_row() {
            Some(index) => self.settings.band(index).map(|b| {
                Change::Band(
                    index,
                    Band {
                        enabled: !b.enabled,
                        ..b
                    },
                )
            }),
            None => self.field().and_then(|f| f.toggle(&self.settings)),
        };
        if let Some(change) = change {
            self.send(change);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn band(filter: FilterType) -> Band {
        Band {
            enabled: true,
            filter,
            freq_hz: 1000,
            gain_db10: 0,
            q100: 100,
        }
    }

    #[test]
    fn filters_only_change_switch_and_frequency() {
        let hpf = band(FilterType::HighPass);
        assert_eq!(adjust_band(hpf, HPF_BAND, Column::Gain, 1, false), None);
        assert_eq!(adjust_band(hpf, HPF_BAND, Column::Type, 1, false), None);
        assert!(adjust_band(hpf, HPF_BAND, Column::Freq, 1, false).is_some());
    }

    #[test]
    fn frequency_steps_by_semitones_and_stays_in_range() {
        let b = band(FilterType::Peaking);
        assert_eq!(adjust_band(b, 0, Column::Freq, 1, false).unwrap().freq_hz, 1059);
        assert_eq!(adjust_band(b, 0, Column::Freq, -1, true).unwrap().freq_hz, 794);
        let low = Band { freq_hz: 20, ..b };
        assert_eq!(adjust_band(low, 0, Column::Freq, -1, false), None);
    }

    #[test]
    fn gain_and_type_steps() {
        let b = band(FilterType::Peaking);
        assert_eq!(adjust_band(b, 2, Column::Gain, -1, true).unwrap().gain_db10, -30);
        let top = Band { gain_db10: 120, ..b };
        assert_eq!(adjust_band(top, 2, Column::Gain, 1, false), None);
        assert_eq!(
            adjust_band(b, 2, Column::Type, -1, false).unwrap().filter,
            FilterType::HighShelf
        );
    }

    #[test]
    fn unknown_values_are_not_adjusted() {
        let s = Settings::default();
        assert_eq!(Field::Gain.adjust(&s, 1, false), None);
        assert_eq!(Field::Color.adjust(&s, 1, false), None);
        assert_eq!(Field::Mute.toggle(&s), Some(Change::Mute(true)));
    }

    #[test]
    fn thresholds_clamp_at_zero_db() {
        let mut s = Settings::default();
        s.apply(&Change::CompressorThreshold(-30));
        assert_eq!(
            Field::CompressorThreshold.adjust(&s, 1, true),
            Some(Change::CompressorThreshold(0))
        );
        s.apply(&Change::CompressorThreshold(0));
        assert_eq!(Field::CompressorThreshold.adjust(&s, 1, false), None);
    }
}

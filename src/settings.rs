//! What the microphone is set to, as far as it has told us or we have written.

use crate::protocol::{
    BAND_COUNT, Band, LightColor, Report, decode_db10, decode_nc_strength, encode_db10, encode_nc_strength, reg,
};

const FIRST: u16 = reg::MUTE;
const SPAN: usize = (reg::MONITOR - FIRST) as usize + 1;
const EQ_REGISTERS: u16 = 5 * BAND_COUNT as u16;

/// Registers that answer queries with their current value.
pub fn queryable() -> impl Iterator<Item = u16> {
    [
        reg::MUTE,
        reg::GAIN,
        reg::COMPRESSOR,
        reg::COMPRESSOR_THRESHOLD,
        reg::LIMITER,
        reg::LIMITER_THRESHOLD,
        reg::HEADPHONE_VOLUME,
        reg::MONITOR,
        reg::LIGHT,
        reg::BRIGHTNESS,
        reg::COLOR,
        reg::NOISE_CANCELLATION,
        reg::NC_STRENGTH,
    ]
    .into_iter()
    .chain(reg::EQ_BASE..reg::EQ_BASE + EQ_REGISTERS)
}

/// One user-facing setting change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Mute(bool),
    Gain(u8),
    HeadphoneVolume(u8),
    Monitoring(bool),
    NoiseCancellation(bool),
    NcStrength(u8),
    Compressor(bool),
    CompressorThreshold(i16),
    Limiter(bool),
    LimiterThreshold(i16),
    Light(bool),
    Brightness(u8),
    Color(LightColor),
    Linkage(bool),
    Band(usize, Band),
}

/// Register writes of a [`Change`], in the order they must be sent.
pub struct Writes {
    pairs: [(u16, u16); 5],
    len: usize,
}

impl std::ops::Deref for Writes {
    type Target = [(u16, u16)];

    fn deref(&self) -> &Self::Target {
        &self.pairs[..self.len]
    }
}

impl Writes {
    fn one(register: u16, value: u16) -> Self {
        let mut pairs = [(0, 0); 5];
        pairs[0] = (register, value);
        Self { pairs, len: 1 }
    }
}

impl Change {
    pub fn writes(&self) -> Writes {
        let one = Writes::one;
        match *self {
            Self::Mute(on) => one(reg::MUTE, on.into()),
            Self::Gain(v) => one(reg::GAIN, v.min(100).into()),
            Self::HeadphoneVolume(v) => one(reg::HEADPHONE_VOLUME, v.min(100).into()),
            Self::Monitoring(on) => {
                let mut pairs = [(0, 0); 5];
                pairs[0] = (reg::MONITOR_GATE, if on { 2000 } else { 3000 });
                pairs[1] = (reg::MONITOR, (!on).into());
                Writes { pairs, len: 2 }
            }
            Self::NoiseCancellation(on) => one(reg::NOISE_CANCELLATION, on.into()),
            Self::NcStrength(v) => one(reg::NC_STRENGTH, encode_nc_strength(v)),
            Self::Compressor(on) => one(reg::COMPRESSOR, on.into()),
            Self::CompressorThreshold(db10) => one(reg::COMPRESSOR_THRESHOLD, encode_db10(db10)),
            Self::Limiter(on) => one(reg::LIMITER, on.into()),
            Self::LimiterThreshold(db10) => one(reg::LIMITER_THRESHOLD, encode_db10(db10)),
            Self::Light(on) => one(reg::LIGHT, on.into()),
            Self::Brightness(v) => one(reg::BRIGHTNESS, v.min(100).into()),
            Self::Color(c) => one(reg::COLOR, c as u16),
            Self::Linkage(on) => one(reg::LINKAGE, on.into()),
            Self::Band(index, band) => Writes {
                pairs: band.registers(index),
                len: 5,
            },
        }
    }
}

/// Raw register values; `None` until the microphone reports one or we write it.
#[derive(Debug, Clone)]
pub struct Settings {
    values: [Option<u16>; SPAN],
}

impl Default for Settings {
    fn default() -> Self {
        Self { values: [None; SPAN] }
    }
}

impl Settings {
    fn slot(register: u16) -> Option<usize> {
        let i = usize::from(register.checked_sub(FIRST)?);
        (i < SPAN).then_some(i)
    }

    pub fn get(&self, register: u16) -> Option<u16> {
        self.values[Self::slot(register)?]
    }

    fn set(&mut self, register: u16, value: u16) {
        if let Some(i) = Self::slot(register) {
            self.values[i] = Some(value);
        }
    }

    /// Takes a value the microphone reported.
    pub fn update(&mut self, report: Report) {
        // The level is a stream, not a setting; the linkage reads back garbage.
        if !matches!(report.register, reg::LEVEL | reg::LINKAGE) {
            self.set(report.register, report.value);
        }
    }

    /// Records a change sent to the microphone, which does not confirm writes.
    pub fn apply(&mut self, change: &Change) {
        for &(register, value) in change.writes().iter() {
            self.set(register, value);
        }
    }

    /// Queryable registers with no known value yet.
    pub fn missing(&self) -> impl Iterator<Item = u16> + '_ {
        queryable().filter(|&r| self.get(r).is_none())
    }

    fn flag(&self, register: u16) -> Option<bool> {
        self.get(register).map(|v| v != 0)
    }

    fn percent(&self, register: u16) -> Option<u8> {
        self.get(register).map(|v| v.min(100) as u8)
    }

    pub fn mute(&self) -> Option<bool> {
        self.flag(reg::MUTE)
    }

    pub fn gain(&self) -> Option<u8> {
        self.percent(reg::GAIN)
    }

    pub fn headphone_volume(&self) -> Option<u8> {
        self.percent(reg::HEADPHONE_VOLUME)
    }

    pub fn monitoring(&self) -> Option<bool> {
        self.get(reg::MONITOR).map(|v| v == 0)
    }

    pub fn noise_cancellation(&self) -> Option<bool> {
        self.flag(reg::NOISE_CANCELLATION)
    }

    pub fn nc_strength(&self) -> Option<u8> {
        self.get(reg::NC_STRENGTH).map(decode_nc_strength)
    }

    pub fn compressor(&self) -> Option<bool> {
        self.flag(reg::COMPRESSOR)
    }

    pub fn compressor_threshold(&self) -> Option<i16> {
        self.get(reg::COMPRESSOR_THRESHOLD).map(decode_db10)
    }

    pub fn limiter(&self) -> Option<bool> {
        self.flag(reg::LIMITER)
    }

    pub fn limiter_threshold(&self) -> Option<i16> {
        self.get(reg::LIMITER_THRESHOLD).map(decode_db10)
    }

    pub fn light(&self) -> Option<bool> {
        self.flag(reg::LIGHT)
    }

    pub fn brightness(&self) -> Option<u8> {
        self.percent(reg::BRIGHTNESS)
    }

    pub fn color(&self) -> Option<LightColor> {
        self.get(reg::COLOR).and_then(LightColor::from_raw)
    }

    /// Only known after this program wrote it.
    pub fn linkage(&self) -> Option<bool> {
        self.flag(reg::LINKAGE)
    }

    pub fn band(&self, index: usize) -> Option<Band> {
        let base = Band::base_register(index);
        let mut raw = [0; 5];
        for (i, slot) in raw.iter_mut().enumerate() {
            *slot = self.get(base + i as u16)?;
        }
        Band::from_registers(raw)
    }

    pub fn bands(&self) -> Option<[Band; BAND_COUNT]> {
        let mut bands = [self.band(0)?; BAND_COUNT];
        for (i, band) in bands.iter_mut().enumerate().skip(1) {
            *band = self.band(i)?;
        }
        Some(bands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::{PRESETS, detect};

    #[test]
    fn monitoring_writes_gate_then_monitor() {
        assert_eq!(
            &*Change::Monitoring(true).writes(),
            &[(reg::MONITOR_GATE, 2000), (reg::MONITOR, 0)]
        );
        assert_eq!(
            &*Change::Monitoring(false).writes(),
            &[(reg::MONITOR_GATE, 3000), (reg::MONITOR, 1)]
        );
    }

    #[test]
    fn reports_and_writes_fill_the_settings() {
        let mut s = Settings::default();
        assert_eq!(s.gain(), None);
        s.update(Report {
            register: reg::GAIN,
            value: 64,
        });
        s.update(Report {
            register: reg::COMPRESSOR_THRESHOLD,
            value: 1800,
        });
        s.apply(&Change::Monitoring(true));
        assert_eq!(s.gain(), Some(64));
        assert_eq!(s.compressor_threshold(), Some(-200));
        assert_eq!(s.monitoring(), Some(true));
        assert!(s.missing().all(|r| r != reg::GAIN && r != reg::MONITOR));
    }

    #[test]
    fn level_and_linkage_reports_are_not_settings() {
        let mut s = Settings::default();
        s.update(Report {
            register: reg::LEVEL,
            value: 1500,
        });
        s.update(Report {
            register: reg::LINKAGE,
            value: 7,
        });
        assert_eq!(s.get(reg::LEVEL), None);
        assert_eq!(s.linkage(), None);
        s.apply(&Change::Linkage(true));
        assert_eq!(s.linkage(), Some(true));
    }

    #[test]
    fn bands_read_back_into_a_detected_preset() {
        let mut s = Settings::default();
        let natural = &PRESETS[5];
        for (i, band) in natural.bands.iter().enumerate() {
            for (register, value) in band.registers(i) {
                assert_eq!(s.bands(), None);
                s.update(Report { register, value });
            }
        }
        assert_eq!(s.bands().as_ref().and_then(detect), Some(5));
        assert_eq!(natural.name, "Natural");
    }
}

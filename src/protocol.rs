//! USB HID protocol of the PD200X: registers, packets and value encodings.
//!
//! Register map and packet layout follow the MAONO Link USB captures
//! published by advnpzn/pd200x (MIT).

pub const VENDOR_ID: u16 = 0x352F;
pub const PRODUCT_ID: u16 = 0x0104;

/// Report id of the vendor channel in the HID report descriptor.
const REPORT_ID: u8 = 0x4B;
const MAGIC: u8 = 0xC4;
const KIND_WRITE: u8 = 0x03;
const KIND_QUERY: u8 = 0x04;

/// Report id plus the 63 data bytes the report descriptor declares.
pub const PACKET_LEN: usize = 64;
pub type Packet = [u8; PACKET_LEN];

/// Every setting is a 16-bit register.
pub mod reg {
    pub const MUTE: u16 = 0x2022;
    pub const GAIN: u16 = 0x2023;
    pub const COMPRESSOR: u16 = 0x2026;
    pub const COMPRESSOR_THRESHOLD: u16 = 0x2027;
    pub const LIMITER: u16 = 0x202C;
    pub const LIMITER_THRESHOLD: u16 = 0x202D;
    pub const HEADPHONE_VOLUME: u16 = 0x2030;
    /// Written together with [`MONITOR`]: 2000 with monitoring on, 3000 off.
    pub const MONITOR_GATE: u16 = 0x2031;
    /// Sent by the microphone on its own, about 18 times a second.
    pub const LEVEL: u16 = 0x2034;
    pub const LIGHT: u16 = 0x2036;
    pub const BRIGHTNESS: u16 = 0x2037;
    pub const COLOR: u16 = 0x2038;
    /// Reads back values that do not match what was written.
    pub const LINKAGE: u16 = 0x2039;
    pub const NOISE_CANCELLATION: u16 = 0x203A;
    pub const NC_STRENGTH: u16 = 0x203B;
    /// First register of EQ band 0; each band has five (enabled, type,
    /// frequency, gain, Q) and the bands follow each other.
    pub const EQ_BASE: u16 = 0x204D;
    /// 0 = monitoring on, 1 = off.
    pub const MONITOR: u16 = 0x2070;
}

/// A register value sent by the microphone: a query answer or a level report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub register: u16,
    pub value: u16,
}

/// Two's complement of the byte sum, little endian.
fn checksum(bytes: &[u8]) -> [u8; 2] {
    let sum: u32 = bytes.iter().map(|&b| u32::from(b)).sum();
    (sum.wrapping_neg() as u16).to_le_bytes()
}

/// Fills in the header and the checksum after a body ending at `body_end`.
fn finish(mut p: Packet, kind: u8, body_end: usize) -> Packet {
    p[0] = REPORT_ID;
    p[1] = MAGIC;
    // Length counts from the magic byte through the checksum.
    p[2] = (body_end + 1) as u8;
    p[5] = kind;
    let cs = checksum(&p[1..body_end]);
    p[body_end..body_end + 2].copy_from_slice(&cs);
    p
}

fn write_pairs(pairs: &[(u16, u16)]) -> Packet {
    let mut p = [0; PACKET_LEN];
    let mut at = 6;
    for &(register, value) in pairs {
        p[at..at + 2].copy_from_slice(&register.to_le_bytes());
        p[at + 2..at + 4].copy_from_slice(&value.to_le_bytes());
        at += 4;
    }
    finish(p, KIND_WRITE, at)
}

/// Writes `value` to `register`; the microphone applies it without answering.
pub fn write(register: u16, value: u16) -> Packet {
    write_pairs(&[(register, value)])
}

/// Writes the five registers of an EQ band in one packet.
pub fn write_band(pairs: &[(u16, u16); 5]) -> Packet {
    write_pairs(pairs)
}

/// Asks the microphone to report the value of `register`.
pub fn query(register: u16) -> Packet {
    let mut p = [0; PACKET_LEN];
    p[6..8].copy_from_slice(&register.to_le_bytes());
    finish(p, KIND_QUERY, 8)
}

/// Parses an input report; `None` for anything but a well-formed register report.
pub fn parse(raw: &[u8]) -> Option<Report> {
    if raw.len() < 12 || raw[0] != REPORT_ID || raw[1] != MAGIC {
        return None;
    }
    if raw[10..12] != checksum(&raw[1..10]) {
        return None;
    }
    let field = |i: usize| u16::from_le_bytes([raw[i], raw[i + 1]]);
    Some(Report {
        register: field(6),
        value: field(8),
    })
}

/// Thresholds, EQ gains and the level are `2000 + dB × 10`; here in tenths of a dB.
pub fn encode_db10(tenths: i16) -> u16 {
    (2000 + i32::from(tenths)).clamp(0, i32::from(u16::MAX)) as u16
}

pub fn decode_db10(raw: u16) -> i16 {
    (i32::from(raw) - 2000).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
}

/// Noise cancellation strength 0–40 is sent as `(strength + 120) × 10`.
pub fn encode_nc_strength(strength: u8) -> u16 {
    (u16::from(strength.min(NC_STRENGTH_MAX)) + 120) * 10
}

pub fn decode_nc_strength(raw: u16) -> u8 {
    (raw / 10).saturating_sub(120).min(u16::from(NC_STRENGTH_MAX)) as u8
}

pub const NC_STRENGTH_MAX: u8 = 40;
pub const COMPRESSOR_MIN_DB10: i16 = -400;
pub const LIMITER_MIN_DB10: i16 = -800;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterType {
    Peaking = 0,
    LowPass = 1,
    HighPass = 2,
    LowShelf = 3,
    HighShelf = 4,
}

impl FilterType {
    pub fn from_raw(raw: u16) -> Option<Self> {
        Some(match raw {
            0 => Self::Peaking,
            1 => Self::LowPass,
            2 => Self::HighPass,
            3 => Self::LowShelf,
            4 => Self::HighShelf,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Peaking => "Peak",
            Self::LowPass => "Low-pass",
            Self::HighPass => "High-pass",
            Self::LowShelf => "Low shelf",
            Self::HighShelf => "High shelf",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightColor {
    White = 0,
    Red = 1,
    Orange = 2,
    Yellow = 3,
    Green = 4,
    Cyan = 5,
    Blue = 6,
    Purple = 7,
    Rainbow = 8,
}

impl LightColor {
    /// Firmware order.
    pub const ALL: [Self; 9] = [
        Self::White,
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Cyan,
        Self::Blue,
        Self::Purple,
        Self::Rainbow,
    ];

    pub fn from_raw(raw: u16) -> Option<Self> {
        Self::ALL.get(usize::from(raw)).copied()
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::White => "White",
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Cyan => "Cyan",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Rainbow => "Rainbow",
        }
    }
}

/// Bands 0–4 are parametric, 5 is the high-pass and 6 the low-pass filter.
pub const BAND_COUNT: usize = 7;
pub const HPF_BAND: usize = 5;
pub const LPF_BAND: usize = 6;

pub const FREQ_RANGE: (u16, u16) = (20, 22_000);
pub const GAIN_RANGE_DB10: (i16, i16) = (-120, 120);
/// Q in hundredths.
pub const Q_RANGE: (u16, u16) = (10, 1000);

/// One EQ band in wire units: gain in tenths of a dB, Q in hundredths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Band {
    pub enabled: bool,
    pub filter: FilterType,
    pub freq_hz: u16,
    pub gain_db10: i16,
    pub q100: u16,
}

impl Band {
    pub fn base_register(index: usize) -> u16 {
        reg::EQ_BASE + 5 * index as u16
    }

    pub fn registers(&self, index: usize) -> [(u16, u16); 5] {
        let base = Self::base_register(index);
        [
            (base, u16::from(self.enabled)),
            (base + 1, self.filter as u16),
            (base + 2, self.freq_hz),
            (base + 3, encode_db10(self.gain_db10)),
            (base + 4, self.q100),
        ]
    }

    /// Decodes the five register values of a band.
    pub fn from_registers(raw: [u16; 5]) -> Option<Self> {
        Some(Self {
            enabled: raw[0] != 0,
            filter: FilterType::from_raw(raw[1])?,
            freq_hz: raw[2],
            gain_db10: decode_db10(raw[3]),
            q100: raw[4],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_packet_matches_capture() {
        // Gain 50 as MAONO Link sends it.
        let p = write(reg::GAIN, 50);
        assert_eq!(
            &p[..12],
            &[0x4B, 0xC4, 0x0B, 0x00, 0x00, 0x03, 0x23, 0x20, 0x32, 0x00, 0xB9, 0xFE]
        );
        assert!(p[12..].iter().all(|&b| b == 0));
    }

    #[test]
    fn query_packet_layout() {
        let p = query(reg::MUTE);
        assert_eq!(&p[..6], &[0x4B, 0xC4, 0x09, 0x00, 0x00, 0x04]);
        assert_eq!(u16::from_le_bytes([p[6], p[7]]), reg::MUTE);
        assert_eq!(p[8..10], checksum(&p[1..8]));
    }

    #[test]
    fn band_packet_layout() {
        let band = Band {
            enabled: true,
            filter: FilterType::Peaking,
            freq_hz: 110,
            gain_db10: 30,
            q100: 50,
        };
        let p = write_band(&band.registers(0));
        assert_eq!(p[2], 0x1B);
        assert_eq!(u16::from_le_bytes([p[6], p[7]]), 0x204D);
        assert_eq!(u16::from_le_bytes([p[18], p[19]]), 0x2050);
        assert_eq!(u16::from_le_bytes([p[20], p[21]]), 2030);
        assert_eq!(u16::from_le_bytes([p[22], p[23]]), 0x2051);
        assert_eq!(p[26..28], checksum(&p[1..26]));
    }

    #[test]
    fn parse_reads_a_report_and_rejects_corruption() {
        let mut raw = write(reg::GAIN, 77);
        raw[5] = KIND_QUERY;
        let cs = checksum(&raw[1..10]);
        raw[10..12].copy_from_slice(&cs);
        assert_eq!(
            parse(&raw),
            Some(Report {
                register: reg::GAIN,
                value: 77
            })
        );

        raw[8] ^= 1;
        assert_eq!(parse(&raw), None);
        assert_eq!(parse(&[0x01, 0x00]), None);
    }

    #[test]
    fn encodings_round_trip() {
        assert_eq!(encode_db10(-205), 1795);
        assert_eq!(decode_db10(1795), -205);
        assert_eq!(encode_nc_strength(25), 1450);
        assert_eq!(decode_nc_strength(1450), 25);
        assert_eq!(decode_nc_strength(0), 0);
        let band = Band {
            enabled: false,
            filter: FilterType::HighShelf,
            freq_hz: 9000,
            gain_db10: -45,
            q100: 70,
        };
        let raw = band.registers(3).map(|(_, v)| v);
        assert_eq!(Band::from_registers(raw), Some(band));
    }
}

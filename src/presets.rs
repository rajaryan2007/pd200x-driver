//! The EQ presets of MAONO Link, as captured from its USB traffic.

use crate::protocol::{BAND_COUNT, Band, FilterType};

pub struct Preset {
    pub name: &'static str,
    pub bands: [Band; BAND_COUNT],
}

const fn band(enabled: bool, filter: FilterType, freq_hz: u16, gain_db10: i16, q100: u16) -> Band {
    Band {
        enabled,
        filter,
        freq_hz,
        gain_db10,
        q100,
    }
}

use FilterType::{HighPass as Hp, LowPass as Lp, LowShelf as Ls, Peaking as Pk};

pub const PRESETS: [Preset; 8] = [
    Preset {
        name: "Flat",
        bands: [
            band(false, Pk, 3000, 30, 139),
            band(false, Pk, 1000, 0, 69),
            band(false, Pk, 1000, 0, 69),
            band(false, Pk, 1000, 0, 69),
            band(false, Pk, 5000, 0, 100),
            band(false, Hp, 108, 0, 69),
            band(false, Lp, 22000, 0, 100),
        ],
    },
    Preset {
        name: "Low cut",
        bands: [
            band(false, Pk, 3000, 30, 139),
            band(false, Pk, 1000, 0, 69),
            band(false, Pk, 1000, 0, 69),
            band(false, Pk, 1000, 0, 69),
            band(false, Pk, 5000, 0, 100),
            band(true, Hp, 108, 0, 69),
            band(false, Lp, 22000, 0, 100),
        ],
    },
    Preset {
        name: "Mid boost",
        bands: [
            band(true, Pk, 3000, 30, 139),
            band(false, Pk, 1000, 0, 69),
            band(false, Pk, 1000, 0, 69),
            band(false, Pk, 1000, 0, 69),
            band(false, Pk, 5000, 0, 100),
            band(false, Hp, 108, 0, 69),
            band(false, Lp, 22000, 0, 100),
        ],
    },
    Preset {
        name: "Low cut + mid boost",
        bands: [
            band(true, Pk, 3000, 30, 139),
            band(false, Pk, 1000, 0, 69),
            band(false, Pk, 1000, 0, 69),
            band(false, Pk, 1000, 0, 69),
            band(false, Pk, 5000, 0, 100),
            band(true, Hp, 108, 0, 69),
            band(false, Lp, 22000, 0, 100),
        ],
    },
    Preset {
        name: "Bright",
        bands: [
            band(true, Ls, 200, -50, 80),
            band(true, Pk, 366, -20, 50),
            band(true, Pk, 1000, 0, 100),
            band(true, Pk, 5000, 0, 100),
            band(true, Pk, 10000, 30, 50),
            band(true, Hp, 110, 0, 100),
            band(false, Lp, 22000, 0, 100),
        ],
    },
    Preset {
        name: "Natural",
        bands: [
            band(true, Pk, 120, -30, 150),
            band(true, Pk, 500, 0, 100),
            band(true, Pk, 1320, 25, 100),
            band(true, Pk, 4310, 20, 150),
            band(true, Pk, 5000, 0, 100),
            band(true, Hp, 80, 0, 100),
            band(false, Lp, 22000, 0, 100),
        ],
    },
    Preset {
        name: "Classic",
        bands: [
            band(true, Pk, 400, -80, 300),
            band(true, Pk, 250, -30, 150),
            band(true, Pk, 1300, 25, 69),
            band(true, Pk, 10000, 0, 100),
            band(true, Pk, 5000, 0, 100),
            band(true, Hp, 50, 0, 100),
            band(false, Lp, 22000, 0, 100),
        ],
    },
    Preset {
        name: "Deep",
        bands: [
            band(true, Pk, 110, 30, 50),
            band(true, Pk, 500, 0, 100),
            band(true, Pk, 1000, 0, 100),
            band(true, Pk, 2000, 0, 100),
            band(true, Pk, 5000, 0, 100),
            band(false, Hp, 10, 0, 100),
            band(true, Lp, 7000, 0, 100),
        ],
    },
];

/// The preset whose bands the microphone currently has.
pub fn detect(bands: &[Band; BAND_COUNT]) -> Option<usize> {
    PRESETS.iter().position(|p| &p.bands == bands)
}

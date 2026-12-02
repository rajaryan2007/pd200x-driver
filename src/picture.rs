//! The PD200X drawn with box-drawing characters: the ring light in the colour and brightness the
//! microphone has, the mute button, and sound waves leaving the head while you speak.

use pd200x_driver::protocol::LightColor;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgb(f32, f32, f32);

impl Rgb {
    pub const fn from_u8(r: u8, g: u8, b: u8) -> Self {
        Self(r as f32, g as f32, b as f32)
    }

    fn lerp(self, o: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self(
            self.0 + (o.0 - self.0) * t,
            self.1 + (o.1 - self.1) * t,
            self.2 + (o.2 - self.2) * t,
        )
    }

    fn scale(self, k: f32) -> Self {
        Self(self.0 * k, self.1 * k, self.2 * k)
    }

    pub fn color(self) -> Color {
        let c = |v: f32| v.round().clamp(0.0, 255.0) as u8;
        Color::Rgb(c(self.0), c(self.1), c(self.2))
    }
}

const WHITE: Rgb = Rgb::from_u8(255, 255, 255);
/// Assumed terminal background, what faint characters fade towards.
const BG: Rgb = Rgb::from_u8(22, 23, 28);
const OUTLINE: Rgb = Rgb::from_u8(120, 126, 140);
const MESH_TOP: Rgb = Rgb::from_u8(105, 110, 122);
const MESH_BOTTOM: Rgb = Rgb::from_u8(48, 51, 58);
const METAL: Rgb = Rgb::from_u8(84, 89, 100);
const LABEL: Rgb = Rgb::from_u8(78, 82, 92);
const UNLIT: Rgb = Rgb::from_u8(52, 55, 62);
const KNOB_RING: Rgb = Rgb::from_u8(74, 222, 128);
const MUTE_ON: Rgb = Rgb::from_u8(255, 85, 85);
const MUTE_OFF: Rgb = Rgb::from_u8(120, 36, 36);
const WAVE_UNLIT: Rgb = Rgb::from_u8(150, 175, 210);

pub fn light_rgb(c: LightColor) -> Rgb {
    match c {
        LightColor::White => Rgb::from_u8(244, 245, 250),
        LightColor::Red => Rgb::from_u8(239, 68, 68),
        LightColor::Orange => Rgb::from_u8(249, 115, 22),
        LightColor::Yellow => Rgb::from_u8(234, 179, 8),
        LightColor::Green => Rgb::from_u8(34, 197, 94),
        LightColor::Cyan => Rgb::from_u8(6, 182, 212),
        LightColor::Blue => Rgb::from_u8(59, 130, 246),
        LightColor::Purple => Rgb::from_u8(168, 85, 247),
        LightColor::Rainbow => Rgb::from_u8(192, 132, 252),
    }
}

/// Saturated colour at `hue` turns around the wheel.
pub fn hue(hue: f32) -> Rgb {
    let h = hue.rem_euclid(1.0) * 6.0;
    let x = 1.0 - (h % 2.0 - 1.0).abs();
    let (r, g, b) = match h as u8 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    // Slightly desaturated, so it matches the other light colours.
    Rgb(r, g, b).scale(255.0).lerp(WHITE, 0.12)
}

/// The ring light as the microphone shows it right now.
#[derive(Debug, Clone, Copy)]
pub struct Ring {
    pub color: LightColor,
    /// 0–1.
    pub brightness: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct Look {
    /// `None` while the light is off.
    pub ring: Option<Ring>,
    pub muted: bool,
    /// Voice level, 0 silent to 1 loud.
    pub voice: f32,
    /// Seconds, for the rainbow and the sound waves.
    pub time: f32,
}

impl Look {
    /// Ring colour on `row` of `rows`; the rainbow flows along the ring over time.
    fn ring_color(&self, row: i32, rows: i32) -> Option<Rgb> {
        let ring = self.ring?;
        let base = match ring.color {
            LightColor::Rainbow => hue(self.time * 0.15 + row as f32 / rows.max(1) as f32 * 0.8),
            c => light_rgb(c),
        };
        Some(base.scale(0.35 + 0.65 * ring.brightness))
    }
}

/// Where the parts go: a mic pointing left with its head `size` rows tall.
struct Geometry {
    size: i32,
    /// Left column and top row of the head.
    head_x: i32,
    top: i32,
    head_w: i32,
    ring_x: i32,
    body_x: i32,
    body_w: i32,
    band_x: i32,
}

impl Geometry {
    fn new(area: Rect) -> Option<Self> {
        let (w, h) = (i32::from(area.width), i32::from(area.height));
        // Waves, head, ring, body and cap take about eight head heights of width.
        let size = ((w - 4) / 8).min(h * 2 / 5).min(13);
        let size = if size % 2 == 0 { size - 1 } else { size };
        if size < 5 {
            return None;
        }
        let head_w = 2 * size;
        let body_w = 4 * size;
        let total = 2 * size + head_w + 1 + body_w + 2;
        let head_x = (w - total) / 2 + 2 * size;
        let ring_x = head_x + head_w;
        let body_x = ring_x + 1;
        Some(Self {
            size,
            head_x,
            // A little below the middle, to leave room for the arm.
            top: (h - size) / 2 + size / 4,
            head_w,
            ring_x,
            body_x,
            body_w,
            band_x: body_x + body_w * 3 / 4,
        })
    }

    fn centre(&self) -> i32 {
        self.top + self.size / 2
    }

    /// How far the head outline is pulled in on `row`, to round it off.
    fn inset(&self, row: i32) -> i32 {
        let from_edge = row.min(self.size - 1 - row);
        match from_edge {
            0 => 2,
            1 => 1,
            _ => 0,
        }
    }
}

struct Canvas<'a> {
    buf: &'a mut Buffer,
    area: Rect,
}

impl Canvas<'_> {
    fn put(&mut self, x: i32, y: i32, symbol: &str, fg: Rgb) {
        self.put_styled(x, y, symbol, fg, false);
    }

    fn put_styled(&mut self, x: i32, y: i32, symbol: &str, fg: Rgb, bold: bool) {
        let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
            return;
        };
        if x >= self.area.width || y >= self.area.height {
            return;
        }
        let cell = &mut self.buf[(self.area.x + x, self.area.y + y)];
        cell.set_symbol(symbol).set_fg(fg.color());
        if bold {
            cell.modifier.insert(Modifier::BOLD);
        }
    }

    fn text(&mut self, x: i32, y: i32, text: &str, fg: Rgb) {
        for (i, ch) in text.chars().enumerate() {
            let mut tmp = [0; 4];
            self.put(x + i as i32, y, ch.encode_utf8(&mut tmp), fg);
        }
    }
}

/// Draws the microphone into `area`; cells it does not draw on stay as they are.
pub fn draw(buf: &mut Buffer, area: Rect, look: &Look) {
    let Some(g) = Geometry::new(area) else { return };
    let mut c = Canvas { buf, area };
    draw_arm(&mut c, &g);
    draw_waves(&mut c, &g, look);
    draw_head(&mut c, &g, look);
    draw_ring(&mut c, &g, look);
    draw_body(&mut c, &g, look);
}

fn draw_arm(c: &mut Canvas, g: &Geometry) {
    let hinge_y = g.top - 3;
    for y in hinge_y + 1..g.top {
        c.put(g.band_x, y, "│", METAL);
    }
    c.put(g.band_x, hinge_y, "◉", OUTLINE);
    // The boom rises to the top right, two characters thick.
    let mut x = g.band_x + 1;
    for y in (0..hinge_y).rev() {
        c.put(x, y, "╱", METAL);
        c.put(x + 1, y, "╱", METAL.scale(0.7));
        x += 2;
    }
}

/// Arcs leaving the front of the head, stronger the louder you speak.
fn draw_waves(c: &mut Canvas, g: &Geometry, look: &Look) {
    if look.voice <= 0.01 || look.muted {
        return;
    }
    let color = look.ring_color(g.size / 2, g.size).unwrap_or(WAVE_UNLIT);
    let reach = (2 * g.size - 2) as f32;
    for k in 0..3 {
        let phase = (look.time * 0.9 + k as f32 / 3.0).fract();
        let distance = 1.0 + phase * reach;
        let half = ((distance / 2.0 + 1.0) as i32).min(g.size / 2 + 1);
        for r in -half..=half {
            // Bends back towards the head at its ends, like a sound wave seen from the side.
            let bend = (r * r) as f32 / (half * half).max(1) as f32 * distance / 2.0;
            let x = g.head_x - 1 - (distance - bend).round() as i32;
            let fade = (1.0 - phase * 0.75) * (1.0 - 0.4 * r.abs() as f32 / half.max(1) as f32);
            let a = (0.25 + 0.75 * look.voice) * fade;
            if a < 0.08 || x >= g.head_x {
                continue;
            }
            let symbol = match r {
                r if r == -half => "╭",
                r if r == half => "╰",
                _ => "│",
            };
            c.put_styled(x, g.centre() + r, symbol, BG.lerp(color, a), a > 0.5);
        }
    }
}

fn draw_head(c: &mut Canvas, g: &Geometry, look: &Look) {
    let last = g.head_w - 1;
    let ring = |row: i32| look.ring_color(row, g.size);
    for row in 0..g.size {
        let y = g.top + row;
        let inset = g.inset(row);
        let upper = row < g.size / 2;
        let (left, right, fill) = if row == 0 {
            ("╭", "╮", Some("─"))
        } else if row == g.size - 1 {
            ("╰", "╯", Some("─"))
        } else if inset > 0 {
            if upper {
                ("╱", "╲", None)
            } else {
                ("╲", "╱", None)
            }
        } else {
            ("│", "│", None)
        };
        // The side next to the ring picks up its light.
        let glow = ring(row).map_or(OUTLINE, |r| OUTLINE.lerp(r, 0.6));
        c.put(g.head_x + inset, y, left, OUTLINE);
        c.put(g.head_x + last - inset, y, right, glow);
        for dx in inset + 1..last - inset {
            let x = g.head_x + dx;
            match fill {
                Some(line) => c.put(x, y, line, OUTLINE),
                None => {
                    // A foam mesh, lighter on top, tinted by the ring next to it.
                    let mut shade = MESH_TOP.lerp(MESH_BOTTOM, row as f32 / g.size as f32);
                    if let Some(r) = ring(row) {
                        let near = 1.0 - (last - inset - dx) as f32 / 4.0;
                        shade = shade.lerp(r, 0.45 * near);
                    }
                    c.put(x, y, if (dx + row) % 2 == 0 { "▒" } else { "░" }, shade);
                }
            }
        }
    }
}

fn draw_ring(c: &mut Canvas, g: &Geometry, look: &Look) {
    for row in 1..g.size - 1 {
        let color = match look.ring_color(row, g.size) {
            // A highlight on the upper part makes it read as a lit band.
            Some(color) if row == 1 => color.lerp(WHITE, 0.35),
            Some(color) => color,
            None => UNLIT,
        };
        c.put_styled(g.ring_x, g.top + row, "█", color, true);
    }
}

fn draw_body(c: &mut Canvas, g: &Geometry, look: &Look) {
    let (top, bottom) = (g.top + 1, g.top + g.size - 2);
    let last = g.body_w - 1;
    for y in top..=bottom {
        let row = y - g.top;
        let (left, right, fill) = match y {
            y if y == top => ("╭", "╮", "─"),
            y if y == bottom => ("╰", "╯", "─"),
            _ => ("│", "│", " "),
        };
        let glow = look.ring_color(row, g.size).map_or(OUTLINE, |r| OUTLINE.lerp(r, 0.6));
        c.put(g.body_x, y, left, glow);
        c.put(g.body_x + last, y, right, OUTLINE);
        if fill != " " {
            for dx in 1..last {
                c.put(g.body_x + dx, y, fill, OUTLINE);
            }
        }
    }

    // Mute button and the knob with its green ring.
    let controls = top + 1;
    let mute = if look.muted { MUTE_ON } else { MUTE_OFF };
    c.put_styled(g.body_x + 3, controls, "▬", mute, look.muted);
    c.put_styled(g.body_x + 4, controls, "▬", mute, look.muted);
    let knob = g.body_x + g.body_w / 2 - 2;
    c.put(knob, controls, "(", KNOB_RING);
    c.put_styled(knob + 1, controls, "◉", OUTLINE, true);
    c.put(knob + 2, controls, ")", KNOB_RING);
    if look.muted {
        c.text(g.body_x + 6, controls, "MUTED", MUTE_ON);
    }
    if bottom - top >= 4 {
        let name = "M A O N O";
        let x = g.body_x + (g.band_x - g.body_x - name.len() as i32) / 2;
        c.text(x, bottom - 1, name, LABEL);
    }

    // The yoke band, taller than the body, and the end cap.
    for y in g.top..g.top + g.size {
        c.put(g.band_x, y, "▐", METAL);
        c.put(g.band_x + 1, y, "▌", METAL.scale(0.7));
    }
    for y in top + 1..bottom {
        c.put(g.body_x + g.body_w, y, "▌", METAL.scale(0.8));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        width: 90,
        height: 30,
    };

    fn render(look: Look) -> (Buffer, Geometry) {
        let mut buf = Buffer::empty(AREA);
        draw(&mut buf, AREA, &look);
        (buf, Geometry::new(AREA).unwrap())
    }

    fn look(ring: Option<Ring>) -> Look {
        Look {
            ring,
            muted: false,
            voice: 0.0,
            time: 0.0,
        }
    }

    fn ring_cell(buf: &Buffer, g: &Geometry) -> Color {
        buf[(g.ring_x as u16, g.centre() as u16)].fg
    }

    #[test]
    fn ring_shows_the_light_colour_and_brightness() {
        let cyan = Ring {
            color: LightColor::Cyan,
            brightness: 1.0,
        };
        let (buf, g) = render(look(Some(cyan)));
        assert_eq!(ring_cell(&buf, &g), light_rgb(LightColor::Cyan).color());

        let (buf, g) = render(look(Some(Ring {
            brightness: 0.0,
            ..cyan
        })));
        assert_eq!(ring_cell(&buf, &g), light_rgb(LightColor::Cyan).scale(0.35).color());

        let (buf, g) = render(look(None));
        assert_eq!(ring_cell(&buf, &g), UNLIT.color());
    }

    #[test]
    fn rainbow_moves_over_time() {
        let rainbow = Some(Ring {
            color: LightColor::Rainbow,
            brightness: 1.0,
        });
        let (a, g) = render(Look {
            time: 0.0,
            ..look(rainbow)
        });
        let (b, _) = render(Look {
            time: 2.0,
            ..look(rainbow)
        });
        assert_ne!(ring_cell(&a, &g), ring_cell(&b, &g));
    }

    #[test]
    fn waves_appear_only_while_speaking_unmuted() {
        let drawn = |look: Look| {
            let (buf, g) = render(look);
            (0..g.head_x as u16).any(|x| buf[(x, g.centre() as u16)].symbol() != " ")
        };
        assert!(!drawn(look(None)));
        assert!(drawn(Look {
            voice: 1.0,
            time: 0.1,
            ..look(None)
        }));
        assert!(!drawn(Look {
            voice: 1.0,
            time: 0.1,
            muted: true,
            ..look(None)
        }));
    }

    #[test]
    fn too_small_areas_draw_nothing() {
        let area = Rect::new(0, 0, 30, 8);
        let mut buf = Buffer::empty(area);
        draw(&mut buf, area, &look(None));
        assert_eq!(buf, Buffer::empty(area));
    }
}

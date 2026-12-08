//! The tray icon, drawn in code: the charter's mark (« L'objectif ») on the notch's black, and a
//! dot in the signal color while something waits. Drawn rather than shipped so the dot follows
//! « Couleur du signal ».

/// Side of the drawn icon, in pixels; the system scales it to the tray.
pub const SIZE: u32 = 64;

/// What the icon says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Nothing waits: the mark alone.
    Rest,
    /// Something waits: the mark and the signal dot.
    Signal { color: [u8; 3] },
}

struct Canvas {
    size: u32,
    pixels: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(size: u32) -> Self {
        Self {
            size,
            pixels: vec![[0.0; 4]; (size * size) as usize],
        }
    }

    /// Paints `color` over each pixel with the coverage `shape` gives at its center.
    fn paint(&mut self, color: [u8; 3], shape: impl Fn(f32, f32) -> f32) {
        let [r, g, b] = color.map(|c| f32::from(c) / 255.0);
        for y in 0..self.size {
            for x in 0..self.size {
                let coverage = shape(x as f32 + 0.5, y as f32 + 0.5).clamp(0.0, 1.0);
                if coverage <= 0.0 {
                    continue;
                }
                let pixel = &mut self.pixels[(y * self.size + x) as usize];
                let below = pixel[3] * (1.0 - coverage);
                let alpha = coverage + below;
                for (channel, value) in pixel.iter_mut().take(3).zip([r, g, b]) {
                    *channel = (value * coverage + *channel * below) / alpha;
                }
                pixel[3] = alpha;
            }
        }
    }

    fn rgba(&self) -> Vec<u8> {
        self.pixels
            .iter()
            .flat_map(|p| p.map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8))
            .collect()
    }
}

/// Coverage of a disc.
fn disc(cx: f32, cy: f32, r: f32) -> impl Fn(f32, f32) -> f32 {
    move |x, y| r - (x - cx).hypot(y - cy) + 0.5
}

/// Coverage of a ring of `width` centered on the circle of radius `r`.
fn ring(cx: f32, cy: f32, r: f32, width: f32) -> impl Fn(f32, f32) -> f32 {
    move |x, y| width / 2.0 - ((x - cx).hypot(y - cy) - r).abs() + 0.5
}

/// Coverage of a square of side `side` with rounded corners.
fn rounded_square(side: f32, radius: f32) -> impl Fn(f32, f32) -> f32 {
    move |x, y| {
        let half = side / 2.0;
        let qx = (x - half).abs() - (half - radius);
        let qy = (y - half).abs() - (half - radius);
        let outside = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
        0.5 - outside
    }
}

const NOTCH_BG: [u8; 3] = [0x00, 0x00, 0x00];
const NOTCH_INK: [u8; 3] = [0xf2, 0xf0, 0xeb];

/// The icon for Windows and Linux: black rounded square, the mark in the notch's ink (the mono
/// version, as the charter wants at small sizes), the signal dot at the bottom right.
pub fn draw(look: Look) -> Vec<u8> {
    let s = SIZE as f32;
    let mut canvas = Canvas::new(SIZE);
    canvas.paint(NOTCH_BG, rounded_square(s, s * 0.22));
    // The mark on its 64 grid, scaled into the square with a margin.
    let unit = s / 64.0 * 0.86;
    let c = s / 2.0;
    canvas.paint(NOTCH_INK, ring(c, c, 25.0 * unit, 5.5 * unit));
    canvas.paint(NOTCH_INK, disc(c, c, 12.0 * unit));
    canvas.paint(NOTCH_BG, disc(c - 4.6 * unit, c - 4.6 * unit, 3.6 * unit));
    if let Look::Signal { color } = look {
        let (x, y, r) = (s * 0.78, s * 0.78, s * 0.2);
        canvas.paint(NOTCH_BG, disc(x, y, r + s * 0.05));
        canvas.paint(color, disc(x, y, r));
    }
    canvas.rgba()
}

/// The icon for the macOS menu bar (development only): a template image, ink on transparent.
pub fn draw_template(look: Look) -> Vec<u8> {
    let s = SIZE as f32;
    let mut canvas = Canvas::new(SIZE);
    let unit = s / 64.0 * 1.1;
    let c = s / 2.0;
    let ink = [0, 0, 0];
    canvas.paint(ink, ring(c, c, 22.0 * unit, 5.0 * unit));
    canvas.paint(ink, disc(c, c, 10.5 * unit));
    if let Look::Signal { .. } = look {
        canvas.paint(ink, disc(s * 0.84, s * 0.16, s * 0.15));
    }
    canvas.rgba()
}

/// `#rrggbb` → RGB; the charter's orange when it cannot be read.
pub fn rgb(hex: &str) -> [u8; 3] {
    let digits = hex.trim_start_matches('#');
    let channel = |i: usize| {
        digits
            .get(i..i + 2)
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
    };
    match (digits.len(), channel(0), channel(2), channel(4)) {
        (6, Some(r), Some(g), Some(b)) => [r, g, b],
        _ => [0xe8, 0x77, 0x2e],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(rgba: &[u8], x: u32, y: u32) -> [u8; 4] {
        let i = ((y * SIZE + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    }

    #[test]
    fn draws_the_mark_on_black() {
        let rest = draw(Look::Rest);
        assert_eq!(rest.len(), (SIZE * SIZE * 4) as usize);
        // The corner is outside the rounded square, the center is the lens.
        assert_eq!(pixel(&rest, 0, 0)[3], 0);
        assert_eq!(pixel(&rest, SIZE / 2, SIZE / 2), [0xf2, 0xf0, 0xeb, 255]);
        assert_eq!(pixel(&rest, 6, SIZE / 2), [0, 0, 0, 255]);
    }

    #[test]
    fn the_signal_dot_takes_the_signal_color() {
        let color = rgb("#2f74c0");
        assert_eq!(color, [0x2f, 0x74, 0xc0]);
        let signal = draw(Look::Signal { color });
        let at = (SIZE as f32 * 0.78) as u32;
        assert_eq!(pixel(&signal, at, at), [0x2f, 0x74, 0xc0, 255]);
        assert_ne!(signal, draw(Look::Rest));
    }

    #[test]
    fn reads_colors() {
        assert_eq!(rgb("#E8772E"), [0xe8, 0x77, 0x2e]);
        assert_eq!(rgb("nope"), [0xe8, 0x77, 0x2e]);
    }
}

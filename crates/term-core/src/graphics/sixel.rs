//! A Sixel decoder.

use super::{Image, size_ok};

/// The first sixteen colours of the standard palette, in percent.
const BASE: [[u8; 3]; 16] = [
    [0, 0, 0],
    [20, 20, 80],
    [80, 13, 13],
    [20, 80, 20],
    [80, 20, 80],
    [20, 80, 80],
    [80, 80, 20],
    [53, 53, 53],
    [26, 26, 26],
    [33, 33, 60],
    [60, 26, 26],
    [33, 60, 33],
    [60, 33, 60],
    [33, 60, 60],
    [60, 60, 33],
    [80, 80, 80],
];

fn percent(p: u32) -> u8 {
    (p.min(100) * 255 / 100) as u8
}

fn hls(h: u32, l: u32, s: u32) -> [u8; 3] {
    // Sixel's hue puts blue at 0 degrees; shift it to the usual red-at-0 circle.
    let h = f64::from((h + 240) % 360) / 60.0;
    let (l, s) = (f64::from(l.min(100)) / 100.0, f64::from(s.min(100)) / 100.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [r, g, b].map(|v| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// The longest side while drawing; with the area cap (16 million pixels) it keeps the memory a
/// hostile stream can use to 64 MB.
const MAX_SIDE: usize = 4096;

/// Decodes the data after the `q` of a Sixel introducer. Unpainted pixels are transparent.
pub fn decode(data: &[u8]) -> Option<Image> {
    let mut palette = [[0u8; 3]; 256];
    for (i, c) in BASE.iter().enumerate() {
        palette[i] = [
            percent(u32::from(c[0])),
            percent(u32::from(c[1])),
            percent(u32::from(c[2])),
        ];
    }
    let mut rows: Vec<Vec<[u8; 4]>> = Vec::new();
    let (mut x, mut y) = (0usize, 0usize);
    let mut color = 0usize;
    let mut width = 0usize;
    let mut i = 0;
    let number = |i: &mut usize| -> Option<u32> {
        let start = *i;
        let mut n: u32 = 0;
        while *i < data.len() && data[*i].is_ascii_digit() {
            n = n
                .saturating_mul(10)
                .saturating_add(u32::from(data[*i] - b'0'));
            *i += 1;
        }
        (*i > start).then_some(n)
    };
    let paint = |rows: &mut Vec<Vec<[u8; 4]>>, x: usize, y: usize, bits: u8, rgb: [u8; 3]| {
        for bit in 0..6 {
            if bits & (1 << bit) == 0 {
                continue;
            }
            let row = y + bit;
            if row >= MAX_SIDE || x >= MAX_SIDE {
                return;
            }
            while rows.len() <= row {
                rows.push(Vec::new());
            }
            let r = &mut rows[row];
            if r.len() <= x {
                r.resize(x + 1, [0, 0, 0, 0]);
            }
            r[x] = [rgb[0], rgb[1], rgb[2], 255];
        }
    };
    while i < data.len() {
        let b = data[i];
        i += 1;
        match b {
            b'"' => {
                // Raster attributes: nothing here is needed to draw.
                while number(&mut i).is_some() {
                    if data.get(i) == Some(&b';') {
                        i += 1;
                    }
                }
            }
            b'#' => {
                let Some(pc) = number(&mut i) else { continue };
                let pc = (pc as usize).min(255);
                if data.get(i) == Some(&b';') {
                    i += 1;
                    let kind = number(&mut i).unwrap_or(0);
                    let mut v = [0u32; 3];
                    for slot in &mut v {
                        if data.get(i) == Some(&b';') {
                            i += 1;
                        }
                        *slot = number(&mut i).unwrap_or(0);
                    }
                    palette[pc] = match kind {
                        1 => hls(v[0], v[1], v[2]),
                        2 => [percent(v[0]), percent(v[1]), percent(v[2])],
                        _ => palette[pc],
                    };
                }
                color = pc;
            }
            b'!' => {
                let n = number(&mut i).unwrap_or(1).min(MAX_SIDE as u32) as usize;
                if let Some(&s) = data.get(i)
                    && (0x3f..=0x7e).contains(&s)
                {
                    i += 1;
                    for k in 0..n {
                        paint(&mut rows, x + k, y, s - 0x3f, palette[color]);
                    }
                    x += n;
                    width = width.max(x);
                }
            }
            b'$' => x = 0,
            b'-' => {
                x = 0;
                y += 6;
                if y >= MAX_SIDE {
                    break;
                }
            }
            0x3f..=0x7e => {
                paint(&mut rows, x, y, b - 0x3f, palette[color]);
                x += 1;
                width = width.max(x);
            }
            _ => {}
        }
    }
    let height = rows.len();
    if width == 0 || height == 0 || !size_ok(width as u32, height as u32) {
        return None;
    }
    let mut rgba = vec![0u8; width * height * 4];
    for (ry, row) in rows.iter().enumerate() {
        for (rx, px) in row.iter().enumerate() {
            let at = (ry * width + rx) * 4;
            rgba[at..at + 4].copy_from_slice(px);
        }
    }
    Some(Image {
        width: width as u32,
        height: height as u32,
        rgba,
    })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_red_column_of_six_pixels() {
        // Colour 1 is pure red; `~` is all six bits set; `!3` repeats it three times.
        let img = decode(b"#1;2;100;0;0#1!3~").expect("image");
        assert_eq!((img.width, img.height), (3, 6));
        assert_eq!(img.rgba[..4], [255, 0, 0, 255]);
        assert_eq!(img.rgba[(5 * 3 + 2) * 4..][..4], [255, 0, 0, 255]);
    }

    #[test]
    fn bands_stack_and_unpainted_pixels_are_clear() {
        // Band one: only the top bit in the first column; `-` starts the next band.
        let img = decode(b"#0;2;0;100;0@-#0;2;0;0;100~").expect("image");
        assert_eq!(img.height, 12);
        assert_eq!(img.rgba[..4], [0, 255, 0, 255]);
        // Second pixel row of the first band was not painted.
        assert_eq!(img.rgba[img.width as usize * 4 + 3], 0);
    }

    #[test]
    fn empty_or_absurd_input_gives_nothing() {
        assert!(decode(b"").is_none());
        assert!(decode(b"#1;2;1;2;3").is_none());
        // A huge repeat count is cut at the size limit instead of eating memory.
        let huge = decode(b"!99999999999~").expect("clamped");
        assert!(huge.width <= 4096);
    }
}

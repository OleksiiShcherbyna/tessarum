//! `cargo xtask frame in.png out.png`: puts a picture of the window on the README's background:
//! waves of light drawn here, the window as dark glass over them, and corners that are clear, so
//! that it looks the same on a light and on a dark page.

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{Rgba, RgbaImage, imageops};

use super::Result;

/// The widest a finished picture is: twice the width the README shows it at.
const WIDEST: u32 = 1840;
/// How much of its own colour the darkest part of the window keeps. Text and buttons keep all.
const GLASS: f32 = 0.80;
/// How dark the shadow is, out of 255.
const SHADOW: f32 = 190.0;

type Colour = [f32; 3];

const NIGHT: Colour = [13.0, 16.0, 48.0];
const INDIGO: Colour = [58.0, 62.0, 190.0];
const VIOLET: Colour = [138.0, 72.0, 226.0];
const PINK: Colour = [240.0, 98.0, 168.0];
const PEACH: Colour = [255.0, 176.0, 132.0];
const CYAN: Colour = [52.0, 196.0, 226.0];

fn mix(a: Colour, b: Colour, t: f32) -> Colour {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A soft round light: 1 in the middle, nothing far away.
fn glow(u: f32, v: f32, (x, y): (f32, f32), size: f32) -> f32 {
    (-((u - x).powi(2) + (v - y).powi(2)) / (size * size)).exp()
}

/// The background at (u, v), both from 0 to 1.
fn sky(u: f32, v: f32) -> Colour {
    // The place is bent first, so that the lights flow and are not plain circles.
    let x = u + 0.07 * (v * 5.1 + 0.6).sin() + 0.03 * (u * 9.0 + v * 4.0).sin();
    let y = v + 0.09 * (u * 4.3 + 1.9).sin() + 0.03 * (v * 7.0 - u * 5.0).cos();
    let mut c = mix(NIGHT, INDIGO, 0.35 + 0.45 * (1.0 - y));
    c = mix(c, CYAN, 0.85 * glow(x, y, (0.02, 0.10), 0.34));
    c = mix(c, VIOLET, 0.90 * glow(x, y, (0.62, 0.02), 0.42));
    c = mix(c, PINK, 0.95 * glow(x, y, (1.02, 0.42), 0.36));
    c = mix(c, PEACH, 0.90 * glow(x, y, (1.04, 1.00), 0.26));
    c = mix(c, VIOLET, 0.70 * glow(x, y, (0.42, 1.10), 0.34));
    c = mix(c, CYAN, 0.45 * glow(x, y, (0.00, 1.02), 0.24));
    // Folds of silk across it: each has a bright edge that fades to one side.
    for (i, (height, tilt, light)) in [
        (0.10, 0.30, 0.20),
        (0.42, -0.34, 0.14),
        (0.80, 0.26, 0.20),
        (1.02, -0.22, 0.16),
    ]
    .into_iter()
    .enumerate()
    {
        let i = i as f32;
        let edge = height + tilt * (u - 0.5) + 0.075 * (u * (4.2 + i) + i * 1.7).sin();
        let below = v - edge;
        let fold = smooth(-0.004, 0.004, below) * (-below.max(0.0) / 0.16).exp();
        c = mix(c, [255.0; 3], light * fold);
    }
    c
}

/// How much of the pixel at (x, y) lies inside a `w` by `h` card with corners of radius `r`.
fn inside(x: u32, y: u32, w: u32, h: u32, r: f32) -> f32 {
    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
    let dx = (r - x).max(x - (w as f32 - r)).max(0.0);
    let dy = (r - y).max(y - (h as f32 - r)).max(0.0);
    (r - dx.hypot(dy) + 0.5).clamp(0.0, 1.0)
}

/// The three buttons a window has on a Mac: the pictures are drawn without a system to add them.
fn window_buttons(card: &mut RgbaImage) {
    // The pictures have two pixels to a point.
    let (radius, y) = (12.0_f32, 34.0_f32);
    for (x, colour) in [
        (40.0_f32, [255.0, 95.0, 87.0]),
        (80.0, [254.0, 188.0, 46.0]),
        (120.0, [40.0, 200.0, 64.0]),
    ] {
        for py in (y - radius) as u32 - 1..=(y + radius) as u32 + 1 {
            for px in (x - radius) as u32 - 1..=(x + radius) as u32 + 1 {
                let far = (px as f32 + 0.5 - x).hypot(py as f32 + 0.5 - y);
                if let Some(p) = card.get_pixel_mut_checked(px, py) {
                    let old = [p.0[0], p.0[1], p.0[2]].map(f32::from);
                    let new = mix(old, colour, radius - far + 0.5);
                    *p = Rgba([new[0] as u8, new[1] as u8, new[2] as u8, 255]);
                }
            }
        }
    }
}

fn frame(picture: &RgbaImage) -> RgbaImage {
    let (w, h) = picture.dimensions();
    // In proportion to the picture, so that small cards and whole windows look alike.
    let short = w.min(h);
    let pad = (short / 11).max(40);
    let radius = (short / 55).max(12) as f32;
    let (width, height) = (w + 2 * pad, h + 2 * pad);
    let mut out = RgbaImage::from_fn(width, height, |x, y| {
        let c = sky(x as f32 / width as f32, y as f32 / height as f32);
        Rgba([
            c[0].round() as u8,
            c[1].round() as u8,
            c[2].round() as u8,
            255,
        ])
    });
    // What the glass shows of it.
    let behind = imageops::crop_imm(&out, pad, pad, w, h).to_image();
    let behind = imageops::fast_blur(&behind, (pad / 3) as f32);
    // The shadow: the shape of the card, moved down a little and blurred.
    let drop = pad / 5;
    let mut shadow = RgbaImage::new(width, height);
    for y in 0..h {
        for x in 0..w {
            let a = (inside(x, y, w, h, radius) * SHADOW) as u8;
            shadow.put_pixel(x + pad, y + pad + drop, Rgba([4, 4, 24, a]));
        }
    }
    let shadow = imageops::fast_blur(&shadow, (pad / 4) as f32);
    imageops::overlay(&mut out, &shadow, 0, 0);
    let mut card = picture.clone();
    window_buttons(&mut card);
    for (x, y, p) in card.enumerate_pixels_mut() {
        let own = [p.0[0], p.0[1], p.0[2]].map(f32::from);
        let brightest = own.into_iter().fold(0.0, f32::max);
        let solid = GLASS + (1.0 - GLASS) * smooth(24.0, 110.0, brightest);
        let through = behind.get_pixel(x, y).0;
        let through = [through[0], through[1], through[2]].map(f32::from);
        let mut c = mix(through, own, solid);
        // A thin light rim, brighter at the top, where glass catches the light.
        let whole = inside(x, y, w, h, radius);
        let inner = if x < 2 || y < 2 || x + 2 >= w || y + 2 >= h {
            0.0
        } else {
            inside(x - 2, y - 2, w - 4, h - 4, radius - 2.0)
        };
        let top = 1.0 - y as f32 / h as f32;
        c = mix(
            c,
            [255.0; 3],
            (whole - inner).max(0.0) * (0.16 + 0.22 * top),
        );
        *p = Rgba([
            c[0].round() as u8,
            c[1].round() as u8,
            c[2].round() as u8,
            (whole * 255.0).round() as u8,
        ]);
    }
    imageops::overlay(&mut out, &card, pad.into(), pad.into());
    let round = (short / 22).max(20) as f32;
    for (x, y, p) in out.enumerate_pixels_mut() {
        p.0[3] = (inside(x, y, width, height, round) * 255.0).round() as u8;
    }
    if width > WIDEST {
        let height = (height as f32 * WIDEST as f32 / width as f32).round() as u32;
        out = imageops::resize(&out, WIDEST, height, imageops::FilterType::Lanczos3);
    }
    out
}

pub fn command(from: &str, to: &str) -> Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(to)?);
    // As small as it gets: these files live in the repository.
    let small = PngEncoder::new_with_quality(file, CompressionType::Best, FilterType::Adaptive);
    frame(&image::open(from)?.to_rgba8()).write_with_encoder(small)?;
    println!("written: {to}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_is_glass_on_a_background_with_clear_corners() {
        let framed = frame(&RgbaImage::from_pixel(300, 200, Rgba([255, 255, 255, 255])));
        assert_eq!(framed.dimensions(), (380, 280));
        // What is bright in the window stays as it is.
        assert_eq!(framed.get_pixel(190, 140).0, [255, 255, 255, 255]);
        // The corner of the window is cut away and shows the background; the outer one is clear.
        assert_ne!(framed.get_pixel(40, 40).0, [255, 255, 255, 255]);
        assert_eq!(framed.get_pixel(40, 40).0[3], 255);
        assert_eq!(framed.get_pixel(0, 0).0[3], 0);
        // What is dark lets the background through.
        let framed = frame(&RgbaImage::from_pixel(300, 200, Rgba([0, 0, 0, 255])));
        assert!(framed.get_pixel(190, 140).0[..3].iter().any(|c| *c > 10));
    }

    #[test]
    fn a_wide_picture_is_made_smaller() {
        let framed = frame(&RgbaImage::new(2400, 600));
        assert_eq!(framed.width(), WIDEST);
    }
}

//! `cargo xtask frame in.png out.png`: puts a screenshot on the README's background: rounded
//! corners, a soft shadow, a blue to violet gradient.

use image::{Rgba, RgbaImage, imageops};

use super::Result;

const FROM: [u8; 3] = [0x2b, 0x4a, 0x8f];
const TO: [u8; 3] = [0x3b, 0x1f, 0x5e];
/// How dark the shadow is, out of 255.
const SHADOW: f32 = 140.0;

/// How much of the pixel at (x, y) lies inside a `w` by `h` card with corners of radius `r`.
fn inside(x: u32, y: u32, w: u32, h: u32, r: f32) -> f32 {
    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
    let dx = (r - x).max(x - (w as f32 - r)).max(0.0);
    let dy = (r - y).max(y - (h as f32 - r)).max(0.0);
    (r - dx.hypot(dy) + 0.5).clamp(0.0, 1.0)
}

fn frame(picture: &RgbaImage) -> RgbaImage {
    let (w, h) = picture.dimensions();
    // In proportion to the picture, so that small cards and whole windows look alike.
    let short = w.min(h);
    let pad = (short / 10).max(40);
    let radius = (short / 45).max(12) as f32;
    let (width, height) = (w + 2 * pad, h + 2 * pad);
    // A gradient running to the lower right.
    let span = (width + height).saturating_sub(2).max(1) as f32;
    let mut out = RgbaImage::from_fn(width, height, |x, y| {
        let t = (x + y) as f32 / span;
        let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        Rgba([
            mix(FROM[0], TO[0]),
            mix(FROM[1], TO[1]),
            mix(FROM[2], TO[2]),
            255,
        ])
    });
    // The shadow: the shape of the card, moved down a little and blurred.
    let drop = pad / 6;
    let mut shadow = RgbaImage::new(width, height);
    for y in 0..h {
        for x in 0..w {
            let a = (inside(x, y, w, h, radius) * SHADOW) as u8;
            shadow.put_pixel(x + pad, y + pad + drop, Rgba([0, 0, 0, a]));
        }
    }
    let shadow = imageops::fast_blur(&shadow, (pad / 4) as f32);
    imageops::overlay(&mut out, &shadow, 0, 0);
    let mut card = picture.clone();
    for (x, y, p) in card.enumerate_pixels_mut() {
        p.0[3] = (f32::from(p.0[3]) * inside(x, y, w, h, radius)) as u8;
    }
    imageops::overlay(&mut out, &card, pad.into(), pad.into());
    out
}

pub fn command(from: &str, to: &str) -> Result<()> {
    frame(&image::open(from)?.to_rgba8()).save(to)?;
    println!("written: {to}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_stands_on_the_background_with_round_corners() {
        let white = RgbaImage::from_pixel(200, 100, Rgba([255, 255, 255, 255]));
        let framed = frame(&white);
        assert_eq!(framed.dimensions(), (280, 180));
        assert_eq!(framed.get_pixel(140, 90).0, [255, 255, 255, 255]);
        // The corner of the card is cut away; the background shows.
        assert_ne!(framed.get_pixel(40, 40).0, [255, 255, 255, 255]);
        assert_eq!(framed.get_pixel(0, 0).0, [FROM[0], FROM[1], FROM[2], 255]);
    }
}

//! The Kitty graphics protocol, the inline-data part of it.

use std::io::Read as _;
use std::sync::{Arc, Mutex};

use base64::Engine as _;

use super::{Image, Outcome, Registry, Screen, show, size_ok};

/// The control keys of one command.
#[derive(Debug, Clone, Default)]
struct Control {
    action: u8,
    format: u32,
    medium: u8,
    width: u32,
    height: u32,
    id: u32,
    placement: u32,
    cols: u16,
    rows: u16,
    more: bool,
    quiet: u8,
    delete: u8,
    zlib: bool,
}

/// A transmission that arrives in several chunks.
#[derive(Default)]
pub struct Partial {
    control: Option<Control>,
    data: Vec<u8>,
}

/// The most data of one transmission that is kept, as base64 text.
const MAX_DATA: usize = 48 * 1024 * 1024;

fn parse(keys: &str) -> Control {
    let mut c = Control {
        action: b't',
        format: 32,
        medium: b'd',
        delete: b'a',
        ..Control::default()
    };
    for pair in keys.split(',') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        let first = v.bytes().next().unwrap_or(0);
        let num = v.parse::<u32>().unwrap_or(0);
        match k {
            "a" => c.action = first,
            "f" => c.format = num,
            "t" => c.medium = first,
            "s" => c.width = num,
            "v" => c.height = num,
            "i" | "I" => c.id = num,
            "p" => c.placement = num,
            "c" => c.cols = u16::try_from(num).unwrap_or(0),
            "r" => c.rows = u16::try_from(num).unwrap_or(0),
            "m" => c.more = num == 1,
            "q" => c.quiet = u8::try_from(num).unwrap_or(0),
            "d" => c.delete = first,
            "o" => c.zlib = first == b'z',
            _ => {}
        }
    }
    c
}

fn reply(c: &Control, ok: bool, text: &str) -> Vec<u8> {
    if c.quiet == 2 || (ok && c.quiet == 1) || c.id == 0 {
        return Vec::new();
    }
    let mut keys = format!("i={}", c.id);
    if c.placement != 0 {
        keys.push_str(&format!(",p={}", c.placement));
    }
    format!("\x1b_G{keys};{}\x1b\\", if ok { "OK" } else { text }).into_bytes()
}

fn decode_payload(c: &Control, data: &[u8]) -> Result<Image, &'static str> {
    let engine = base64::engine::GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::GeneralPurposeConfig::new()
            .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent),
    );
    let mut raw = engine.decode(data).map_err(|_| "EINVAL:bad base64")?;
    if c.zlib {
        let mut out = Vec::new();
        let limit = 64 * 1024 * 1024u64;
        flate2::read::ZlibDecoder::new(raw.as_slice())
            .take(limit)
            .read_to_end(&mut out)
            .map_err(|_| "EINVAL:bad compressed data")?;
        raw = out;
    }
    match c.format {
        100 => super::decode_any(&raw).ok_or("EBADPNG:cannot read the picture"),
        24 | 32 => {
            let bpp = if c.format == 24 { 3 } else { 4 };
            if !size_ok(c.width, c.height) {
                return Err("EINVAL:bad size");
            }
            let px = (c.width as usize) * (c.height as usize);
            if raw.len() < px * bpp {
                return Err("EINVAL:not enough data");
            }
            let rgba = if bpp == 4 {
                raw.truncate(px * 4);
                raw
            } else {
                let mut v = Vec::with_capacity(px * 4);
                for p in raw[..px * 3].as_chunks::<3>().0 {
                    v.extend_from_slice(&[p[0], p[1], p[2], 255]);
                }
                v
            };
            Ok(Image {
                width: c.width,
                height: c.height,
                rgba,
            })
        }
        _ => Err("EINVAL:unknown format"),
    }
}

/// Handles one Kitty command (`body` starts with the `G`).
pub fn handle(
    partial: &mut Partial,
    registry: &Arc<Mutex<Registry>>,
    body: &[u8],
    screen: Screen,
) -> Outcome {
    let Some(rest) = body.strip_prefix(b"G") else {
        return Outcome::default();
    };
    let (keys, payload) = match rest.iter().position(|b| *b == b';') {
        Some(p) => (&rest[..p], &rest[p + 1..]),
        None => (rest, &rest[rest.len()..]),
    };
    let keys = String::from_utf8_lossy(keys);
    let mut c = parse(&keys);
    // Later chunks carry only `m` (and perhaps `q`): the first chunk's keys apply.
    let data = if let Some(first) = partial.control.take() {
        let mut first = first;
        first.more = c.more;
        c = first;
        let mut d = std::mem::take(&mut partial.data);
        if d.len() + payload.len() <= MAX_DATA {
            d.extend_from_slice(payload);
        }
        d
    } else {
        payload.to_vec()
    };
    if c.more {
        if data.len() <= MAX_DATA {
            partial.control = Some(c);
            partial.data = data;
        }
        return Outcome::default();
    }
    run(&c, &data, registry, screen)
}

fn run(c: &Control, data: &[u8], registry: &Arc<Mutex<Registry>>, screen: Screen) -> Outcome {
    let fail = |text: &str| Outcome {
        reply: reply(c, false, text),
        show: None,
    };
    let want = (c.cols != 0 || c.rows != 0).then(|| {
        (
            (c.cols != 0).then_some(c.cols),
            (c.rows != 0).then_some(c.rows),
        )
    });
    match c.action {
        b't' | b'T' | b'q' => {
            if c.medium != b'd' {
                // Reading a file or shared memory named by the far side is not allowed.
                return fail("EPERM:only inline data is accepted");
            }
            let image = match decode_payload(c, data) {
                Ok(i) => Arc::new(i),
                Err(e) => return fail(e),
            };
            if c.action == b'q' {
                return Outcome {
                    reply: reply(c, true, ""),
                    show: None,
                };
            }
            if c.id != 0
                && let Ok(mut r) = registry.lock()
            {
                r.name(c.id, Arc::clone(&image));
            }
            let mut out = if c.action == b'T' {
                show(registry, image, (c.id != 0).then_some(c.id), want, screen)
            } else {
                Outcome::default()
            };
            out.reply = reply(c, true, "");
            out
        }
        b'p' => {
            let Some(image) = registry.lock().ok().and_then(|r| r.named(c.id)) else {
                return fail("ENOENT:no such picture");
            };
            let mut out = show(registry, image, Some(c.id), want, screen);
            out.reply = reply(c, true, "");
            out
        }
        b'd' => {
            if let Ok(mut r) = registry.lock() {
                let forget = c.delete.is_ascii_uppercase();
                match c.delete.to_ascii_lowercase() {
                    b'a' => r.delete_all(forget),
                    b'i' => r.delete_named(c.id, forget),
                    _ => {}
                }
            }
            Outcome::default()
        }
        _ => Outcome::default(),
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn screen() -> Screen {
        Screen {
            cols: 80,
            rows: 24,
            col: 0,
            cell: (10, 20),
        }
    }

    fn reg() -> Arc<Mutex<Registry>> {
        Arc::new(Mutex::new(Registry::default()))
    }

    #[test]
    fn raw_pixels_are_shown_at_their_natural_size() {
        let r = reg();
        let mut p = Partial::default();
        let body = format!("Ga=T,f=32,s=2,v=1,i=7;{}", "/wAA/wAA/wD//wAA/w==");
        let out = handle(&mut p, &r, body.as_bytes(), screen());
        let (id, cols, rows) = out.show.expect("shown");
        assert_eq!((cols, rows), (1, 1));
        let g = r.lock().expect("lock");
        let pl = g.get(id).expect("placement");
        assert_eq!(pl.image.rgba[..4], [255, 0, 0, 255]);
        assert_eq!(out.reply, b"\x1b_Gi=7;OK\x1b\\");
    }

    #[test]
    fn chunks_are_joined() {
        let r = reg();
        let mut p = Partial::default();
        let first = handle(&mut p, &r, b"Ga=T,f=32,s=1,v=1,m=1;/wAA", screen());
        assert!(first.show.is_none() && first.reply.is_empty());
        let last = handle(&mut p, &r, b"Gm=0;/w==", screen());
        assert!(last.show.is_some());
    }

    #[test]
    fn a_query_is_answered_without_storing_anything() {
        let r = reg();
        let mut p = Partial::default();
        let out = handle(&mut p, &r, b"Ga=q,i=31,s=1,v=1,f=24;AAAA", screen());
        assert_eq!(out.reply, b"\x1b_Gi=31;OK\x1b\\");
        assert!(out.show.is_none());
    }

    #[test]
    fn files_named_by_the_far_side_are_refused() {
        let r = reg();
        let mut p = Partial::default();
        let out = handle(&mut p, &r, b"Ga=T,t=f,f=100,i=2;L2V0Yy9wYXNzd2Q=", screen());
        assert!(out.show.is_none());
        assert!(String::from_utf8_lossy(&out.reply).contains("EPERM"));
    }

    #[test]
    fn quiet_levels_silence_answers() {
        let r = reg();
        let mut p = Partial::default();
        let out = handle(&mut p, &r, b"Ga=q,i=1,q=1,s=1,v=1,f=24;AAAA", screen());
        assert!(out.reply.is_empty());
        let out = handle(&mut p, &r, b"Ga=q,i=1,q=2,s=1,v=1,f=24;AA", screen());
        assert!(out.reply.is_empty());
    }

    #[test]
    fn placing_and_deleting_by_id() {
        let r = reg();
        let mut p = Partial::default();
        handle(&mut p, &r, b"Ga=t,f=32,s=1,v=1,i=5;/wAA/w==", screen());
        let out = handle(&mut p, &r, b"Ga=p,i=5,c=4,r=2", screen());
        let (id, cols, rows) = out.show.expect("placed");
        assert_eq!((cols, rows), (4, 2));
        handle(&mut p, &r, b"Ga=d,d=i,i=5", screen());
        assert!(r.lock().expect("lock").get(id).is_none());
        let again = handle(&mut p, &r, b"Ga=p,i=5", screen());
        assert!(
            again.show.is_some(),
            "a lower-case delete keeps the picture"
        );
    }

    #[test]
    fn a_picture_too_big_for_the_screen_is_scaled_down() {
        let r = reg();
        let mut p = Partial::default();
        let out = handle(
            &mut p,
            &r,
            b"Ga=T,f=32,s=1,v=1,c=200,r=10;/wAA/w==",
            screen(),
        );
        let (_, cols, rows) = out.show.expect("shown");
        assert_eq!((cols, rows), (80, 4));
    }
}

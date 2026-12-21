//! Pictures in the terminal: the Kitty graphics protocol, inline images of the other common
//! kind (OSC 1337) and Sixel. The reader thread takes these sequences out of the stream, decodes
//! them, and leaves tagged blank cells where the picture goes, so the picture scrolls, is erased
//! and is cleared together with the text around it.
//!
//! Safety: only data sent inline is read. Reading a file named by the far side is refused, and
//! the size of one picture and of everything kept is capped.

mod kitty;
mod scan;
mod sixel;

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

pub use scan::{Gfx, GfxKind, Scanner, Seg};

/// A decoded picture, 8-bit RGBA.
#[derive(Debug)]
pub struct Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

/// One picture placed on the screen.
#[derive(Debug, Clone)]
pub struct Placement {
    /// The picture.
    pub image: Arc<Image>,
    /// Width on the screen, in cells.
    pub cols: u16,
    /// Height on the screen, in cells.
    pub rows: u16,
}

/// A visible picture, as the window needs it.
#[derive(Debug, Clone)]
pub struct ImageSpot {
    /// Identifies the placement; a new one for each time a picture is shown.
    pub id: u32,
    /// Screen column of the picture's left edge (negative when it starts off to the left).
    pub col: i32,
    /// Screen row of the picture's top edge (negative when it has scrolled partly out).
    pub row: i32,
    /// The picture and its size in cells.
    pub placement: Placement,
}

/// The largest picture accepted, in pixels.
const MAX_PIXELS: u64 = 16 * 1024 * 1024;
/// The most picture data kept at once, in bytes.
const MAX_BYTES: usize = 192 * 1024 * 1024;

static NEXT_ID: AtomicU32 = AtomicU32::new(1);

/// Everything a session knows about pictures.
#[derive(Default)]
pub struct Registry {
    placements: HashMap<u32, Placement>,
    order: VecDeque<u32>,
    bytes: usize,
    /// Pictures transmitted with an id of the sender's own, for placing later.
    named: HashMap<u32, Arc<Image>>,
    /// Placements of each named picture.
    by_name: HashMap<u32, Vec<u32>>,
}

impl Registry {
    /// A placement by id.
    pub fn get(&self, id: u32) -> Option<&Placement> {
        self.placements.get(&id)
    }

    /// Keeps a picture under the sender's id.
    pub fn name(&mut self, name: u32, image: Arc<Image>) {
        self.named.insert(name, image);
    }

    /// The picture the sender named.
    pub fn named(&self, name: u32) -> Option<Arc<Image>> {
        self.named.get(&name).cloned()
    }

    /// Adds a placement and returns its id. Old ones are dropped when too much is kept.
    pub fn place(&mut self, image: Arc<Image>, cols: u16, rows: u16, name: Option<u32>) -> u32 {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        self.bytes += image.rgba.len();
        self.placements.insert(id, Placement { image, cols, rows });
        self.order.push_back(id);
        if let Some(n) = name {
            self.by_name.entry(n).or_default().push(id);
        }
        while self.bytes > MAX_BYTES && self.order.len() > 1 {
            if let Some(old) = self.order.pop_front()
                && let Some(p) = self.placements.remove(&old)
            {
                self.bytes = self.bytes.saturating_sub(p.image.rgba.len());
            }
        }
        id
    }

    /// Takes the pictures with this sender's id off the screen (and forgets the picture itself
    /// when `forget`).
    pub fn delete_named(&mut self, name: u32, forget: bool) {
        for id in self.by_name.remove(&name).unwrap_or_default() {
            self.drop_placement(id);
        }
        if forget {
            self.named.remove(&name);
        }
    }

    /// Takes every picture off the screen.
    pub fn delete_all(&mut self, forget: bool) {
        self.placements.clear();
        self.order.clear();
        self.by_name.clear();
        self.bytes = 0;
        if forget {
            self.named.clear();
        }
    }

    fn drop_placement(&mut self, id: u32) {
        if let Some(p) = self.placements.remove(&id) {
            self.bytes = self.bytes.saturating_sub(p.image.rgba.len());
        }
        self.order.retain(|o| *o != id);
    }
}

/// The tag a blank cell carries: placement, and which tile of the picture it is.
pub fn tag(placement: u32, tile_row: u16, tile_col: u16) -> String {
    format!("tessimg:{placement}:{tile_row}:{tile_col}")
}

/// Reads a tag made by [`tag`].
pub fn parse_tag(uri: &str) -> Option<(u32, u16, u16)> {
    let mut parts = uri.strip_prefix("tessimg:")?.split(':');
    let id = parts.next()?.parse().ok()?;
    let r = parts.next()?.parse().ok()?;
    let c = parts.next()?.parse().ok()?;
    Some((id, r, c))
}

/// The bytes that fill a `cols` x `rows` area, starting at the cursor, with tagged blank cells.
/// `line` is the cursor's row on the screen; rows below the screen scroll it as text would.
pub fn blank_cells(
    placement: u32,
    cols: u16,
    rows: u16,
    start: (usize, usize),
    screen_lines: usize,
    scroll: bool,
) -> Vec<u8> {
    let (line, col) = start;
    let mut out = Vec::with_capacity(usize::from(cols) * usize::from(rows) * 24);
    for r in 0..rows {
        let target = line + usize::from(r);
        if target < screen_lines {
            out.extend_from_slice(format!("\x1b[{};{}H", target + 1, col + 1).as_bytes());
        } else if scroll {
            out.extend_from_slice(format!("\n\x1b[{}G", col + 1).as_bytes());
        } else {
            break;
        }
        for c in 0..cols {
            out.extend_from_slice(b"\x1b]8;;");
            out.extend_from_slice(tag(placement, r, c).as_bytes());
            out.extend_from_slice(b"\x1b\\ ");
        }
        out.extend_from_slice(b"\x1b]8;;\x1b\\");
    }
    out
}

/// How many cells a picture of `px` pixels covers, given the size of a cell.
pub fn cells_for(px: u32, cell: u32) -> u16 {
    let cell = cell.max(1);
    u16::try_from(px.div_ceil(cell).max(1)).unwrap_or(u16::MAX)
}

/// Fits a size in cells into the room there is, keeping the picture's shape.
pub fn fit(cols: u16, rows: u16, room_cols: usize, room_rows: usize) -> (u16, u16) {
    let (mut c, mut r) = (f64::from(cols.max(1)), f64::from(rows.max(1)));
    let (rc, rr) = (room_cols.max(1) as f64, room_rows.max(1) as f64);
    if c > rc {
        r = (r * rc / c).max(1.0);
        c = rc;
    }
    if r > rr {
        c = (c * rr / r).max(1.0);
        r = rr;
    }
    (c.round().max(1.0) as u16, r.round().max(1.0) as u16)
}

/// Checks the size of a picture before its pixels are made.
pub fn size_ok(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// The state the reader thread keeps while it handles pictures.
pub struct Handler {
    registry: Arc<Mutex<Registry>>,
    kitty: kitty::Partial,
}

/// What handling one sequence asks for.
#[derive(Debug, Default)]
pub struct Outcome {
    /// Bytes to write back to the program (answers to queries).
    pub reply: Vec<u8>,
    /// A picture to show at the cursor: its placement id and size in cells.
    pub show: Option<(u32, u16, u16)>,
}

/// The screen as the handler needs to know it.
#[derive(Debug, Clone, Copy)]
pub struct Screen {
    /// Columns.
    pub cols: usize,
    /// Rows.
    pub rows: usize,
    /// Cursor column.
    pub col: usize,
    /// Pixels per cell, width then height.
    pub cell: (u32, u32),
}

impl Handler {
    /// A handler that stores pictures in `registry`.
    pub fn new(registry: Arc<Mutex<Registry>>) -> Self {
        Self {
            registry,
            kitty: kitty::Partial::default(),
        }
    }

    /// Handles one sequence the scanner took out of the stream.
    pub fn handle(&mut self, gfx: &Gfx, screen: Screen) -> Outcome {
        match gfx.kind {
            GfxKind::Apc => kitty::handle(&mut self.kitty, &self.registry, &gfx.body, screen),
            GfxKind::Osc => inline_image(&self.registry, &gfx.body, screen),
            GfxKind::Sixel => match sixel::decode(&gfx.body) {
                Some(image) => show(&self.registry, Arc::new(image), None, None, screen),
                None => Outcome::default(),
            },
        }
    }
}

/// Places a decoded picture at the cursor. `want` is a size in cells asked for by the sender.
pub(crate) fn show(
    registry: &Arc<Mutex<Registry>>,
    image: Arc<Image>,
    name: Option<u32>,
    want: Option<(Option<u16>, Option<u16>)>,
    screen: Screen,
) -> Outcome {
    let natural = (
        cells_for(image.width, screen.cell.0),
        cells_for(image.height, screen.cell.1),
    );
    let (cols, rows) = match want {
        Some((Some(c), Some(r))) => (c.max(1), r.max(1)),
        Some((Some(c), None)) => {
            let r = (f64::from(c) * f64::from(image.height) * f64::from(screen.cell.0)
                / (f64::from(image.width) * f64::from(screen.cell.1)))
            .round()
            .max(1.0);
            (c.max(1), r as u16)
        }
        Some((None, Some(r))) => {
            let c = (f64::from(r) * f64::from(image.width) * f64::from(screen.cell.1)
                / (f64::from(image.height) * f64::from(screen.cell.0)))
            .round()
            .max(1.0);
            (c as u16, r.max(1))
        }
        _ => natural,
    };
    let room = screen.cols.saturating_sub(screen.col).max(1);
    let (cols, rows) = fit(cols, rows, room, screen.rows.saturating_sub(1).max(1));
    let id = match registry.lock() {
        Ok(mut r) => r.place(image, cols, rows, name),
        Err(_) => return Outcome::default(),
    };
    Outcome {
        reply: Vec::new(),
        show: Some((id, cols, rows)),
    }
}

/// `OSC 1337 ; File=...: data`: a picture sent inline.
fn inline_image(registry: &Arc<Mutex<Registry>>, body: &[u8], screen: Screen) -> Outcome {
    use base64::Engine as _;
    let Some(rest) = body.strip_prefix(b"1337;File=") else {
        return Outcome::default();
    };
    let Some(colon) = rest.iter().position(|b| *b == b':') else {
        return Outcome::default();
    };
    let (args, data) = (&rest[..colon], &rest[colon + 1..]);
    let args = String::from_utf8_lossy(args);
    let mut inline = false;
    let (mut width, mut height) = (None, None);
    for pair in args.split(';') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        match k {
            "inline" => inline = v == "1",
            "width" => width = Some(v.to_string()),
            "height" => height = Some(v.to_string()),
            _ => {}
        }
    }
    if !inline {
        return Outcome::default();
    }
    let decoder = base64::engine::GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::GeneralPurposeConfig::new()
            .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent),
    );
    let Ok(bytes) = decoder.decode(data) else {
        return Outcome::default();
    };
    let Some(image) = decode_any(&bytes) else {
        return Outcome::default();
    };
    let to_cells = |v: &Option<String>, cell: u32, whole: usize| -> Option<u16> {
        let v = v.as_deref()?;
        if v == "auto" || v.is_empty() {
            return None;
        }
        if let Some(px) = v.strip_suffix("px") {
            return px.parse::<u32>().ok().map(|p| cells_for(p, cell));
        }
        if let Some(p) = v.strip_suffix('%') {
            let p: f64 = p.parse().ok()?;
            return Some(((whole as f64 * p / 100.0).round().max(1.0)) as u16);
        }
        v.parse::<u16>().ok()
    };
    let want = (
        to_cells(&width, screen.cell.0, screen.cols),
        to_cells(&height, screen.cell.1, screen.rows),
    );
    let want = (want.0.is_some() || want.1.is_some()).then_some(want);
    show(registry, Arc::new(image), None, want, screen)
}

/// A picture in any of the common file formats.
pub(crate) fn decode_any(bytes: &[u8]) -> Option<Image> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    if !size_ok(w, h) {
        return None;
    }
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(Image {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod soup {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    fn pick(rng: &mut Rng, alphabet: &[u8], len: usize) -> Vec<u8> {
        (0..len)
            .map(|_| {
                if rng.below(4) == 0 {
                    rng.next() as u8
                } else {
                    alphabet[rng.below(alphabet.len())]
                }
            })
            .collect()
    }

    fn screen() -> Screen {
        Screen {
            cols: 100,
            rows: 30,
            col: 7,
            cell: (9, 18),
        }
    }

    #[test]
    fn no_picture_data_can_panic_the_decoders_or_grow_memory_without_bound() {
        let mut rng = Rng(0xdead_beef_cafe_f00d);
        let reg = Arc::new(Mutex::new(Registry::default()));
        let mut handler = Handler::new(Arc::clone(&reg));
        let sixel_alphabet = b"#;!\"-$~?@AZ[]^_`abcxyz{|}0123456789";
        let kitty_alphabet = b"a=Tqtpd,fsvicrmoqz;0123456789AQ+/=";
        let inline_alphabet = b"1337;File=inline=1;width=px%auto:QUJDREVGR0hJSktM+/=";
        for _ in 0..4000 {
            let n = 1 + rng.below(600);
            let gfx = match rng.below(3) {
                0 => Gfx {
                    kind: GfxKind::Sixel,
                    body: pick(&mut rng, sixel_alphabet, n),
                },
                1 => {
                    let mut body = b"G".to_vec();
                    body.extend(pick(&mut rng, kitty_alphabet, n));
                    Gfx {
                        kind: GfxKind::Apc,
                        body,
                    }
                }
                _ => {
                    let mut body = b"1337;File=inline=1;width=3;height=2:".to_vec();
                    body.extend(pick(&mut rng, inline_alphabet, n));
                    Gfx {
                        kind: GfxKind::Osc,
                        body,
                    }
                }
            };
            let out = handler.handle(&gfx, screen());
            if let Some((_, cols, rows)) = out.show {
                assert!(usize::from(cols) <= 100 && usize::from(rows) <= 30);
            }
        }
        let held: usize = reg
            .lock()
            .expect("lock")
            .placements
            .values()
            .map(|p| p.image.rgba.len())
            .sum();
        assert!(held <= MAX_BYTES + MAX_PIXELS as usize * 4);
    }

    #[test]
    fn a_placement_always_fits_its_blank_cells_in_the_screen() {
        for (cols, rows) in [(1, 1), (100, 30), (65535, 65535), (3, 65535)] {
            let (c, r) = fit(cols, rows, 93, 29);
            assert!(c >= 1 && r >= 1 && usize::from(c) <= 93 && usize::from(r) <= 29);
            let bytes = blank_cells(1, c, r, (0, 7), 30, true);
            assert!(bytes.len() < 93 * 29 * 64);
        }
    }
}

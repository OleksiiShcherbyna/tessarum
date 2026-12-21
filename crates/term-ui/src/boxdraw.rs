//! Box-drawing (U+2500..257F) and block (U+2580..259F) characters drawn as shapes that fill the
//! cell exactly, instead of glyphs of the font. Glyphs differ in size from font to font and leave
//! gaps or overshoot, which breaks the frames that text-mode programs draw; shapes always meet
//! at the cell edges.

/// A filled rectangle in the cell's own pixels, `[x0, y0, x1, y1]`, with an opacity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    /// Left, top, right, bottom.
    pub rect: [f32; 4],
    /// 1.0 is solid; shades use less.
    pub alpha: f32,
}

/// What to draw for one character.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shape {
    /// Rectangles to fill with the text colour.
    pub pieces: Vec<Piece>,
    /// A rounded corner: horizontal arm goes right (true) or left, vertical arm goes down (true)
    /// or up.
    pub round: Option<(bool, bool)>,
    /// Diagonal lines: `/` and `\`.
    pub slash: bool,
    /// See `slash`.
    pub backslash: bool,
}

/// True for the characters this module draws.
pub fn is_box(c: char) -> bool {
    ('\u{2500}'..='\u{259f}').contains(&c)
}

/// Arms (left, right, up, down) of U+2500..257F: 0 none, 1 light, 2 heavy, 3 double.
const ARMS: &str = "1100 2200 0011 0022 1100 2200 0011 0022 1100 2200 0011 0022 \
0101 0201 0102 0202 1001 2001 1002 2002 0110 0210 0120 0220 1010 2010 1020 2020 \
0111 0211 0121 0112 0122 0221 0212 0222 1011 2011 1021 1012 1022 2021 2012 2022 \
1101 2101 1201 2201 1102 2102 1202 2202 1110 2110 1210 2210 1120 2120 1220 2220 \
1111 2111 1211 2211 1121 1112 1122 2121 1221 2112 1212 2221 2212 2122 1222 2222 \
1100 2200 0011 0022 \
3300 0033 0301 0103 0303 3001 1003 3003 0310 0130 0330 3010 1030 3030 0311 0133 0333 \
3011 1033 3033 3301 1103 3303 3310 1130 3330 3311 1133 3333 \
0101 1001 1010 0110 0000 0000 0000 \
1000 0010 0100 0001 2000 0020 0200 0002 1200 0012 2100 0021";

fn arms(c: char) -> Option<[u8; 4]> {
    let i = (c as u32).checked_sub(0x2500)? as usize;
    let word = ARMS.split_whitespace().nth(i)?;
    let b = word.as_bytes();
    Some([b[0] - b'0', b[1] - b'0', b[2] - b'0', b[3] - b'0'])
}

/// The shape of `c` in a cell of `w` x `h` pixels with light lines `t` pixels thick.
/// `None` for characters that are not drawn here.
pub fn shape(c: char, w: f32, h: f32, t: f32) -> Option<Shape> {
    if !is_box(c) {
        return None;
    }
    let (w, h, t) = (w.round().max(2.0), h.round().max(2.0), t.round().max(1.0));
    if c >= '\u{2580}' {
        return Some(block(c, w, h));
    }
    let [l, r, u, d] = arms(c)?;
    let mut s = Shape::default();
    match c {
        '\u{256d}'..='\u{2570}' => {
            s.round = Some((r != 0, d != 0));
            return Some(s);
        }
        '\u{2571}' => s.slash = true,
        '\u{2572}' => s.backslash = true,
        '\u{2573}' => {
            s.slash = true;
            s.backslash = true;
        }
        _ => {}
    }
    let cx = (w / 2.0).round();
    let cy = (h / 2.0).round();
    let off = t; // distance of the two lines of a double line from the centre
    let thick = |a: u8| if a == 2 { t * 2.0 } else { t };
    let half = |a: u8| match a {
        0 => 0.0,
        3 => off + t / 2.0,
        a => thick(a) / 2.0,
    };
    let mut push = |x0: f32, y0: f32, x1: f32, y1: f32| {
        if x1 > x0 && y1 > y0 {
            s.pieces.push(Piece {
                rect: [x0, y0, x1, y1],
                alpha: 1.0,
            });
        }
    };
    // How far an arm reaches past the centre so that it meets the others cleanly.
    let reach = |weight: u8, side: i8, p_neg: u8, p_pos: u8| -> f32 {
        if weight == 3 {
            let (here, other) = if side < 0 {
                (p_neg, p_pos)
            } else {
                (p_pos, p_neg)
            };
            if here != 0 {
                if here == 3 {
                    -off + t / 2.0
                } else {
                    half(here)
                }
            } else if other == 3 {
                off + t / 2.0
            } else {
                t / 2.0
            }
        } else if p_neg == 3 || p_pos == 3 {
            off + t / 2.0
        } else {
            half(p_neg).max(half(p_pos)).max(thick(weight) / 2.0)
        }
    };
    // Horizontal arms: left ends at cx + e, right starts at cx - e.
    for (weight, is_left) in [(l, true), (r, false)] {
        if weight == 0 {
            continue;
        }
        let lines: &[(f32, i8)] = if weight == 3 {
            &[(-off, -1), (off, 1)]
        } else {
            &[(0.0, 0)]
        };
        for &(o, side) in lines {
            let e = reach(weight, side, u, d);
            let th = thick(weight);
            let y0 = cy + o - (th / 2.0).floor();
            let (x0, x1) = if is_left { (0.0, cx + e) } else { (cx - e, w) };
            push(x0, y0, x1, y0 + th);
        }
    }
    // Vertical arms.
    for (weight, is_up) in [(u, true), (d, false)] {
        if weight == 0 {
            continue;
        }
        let lines: &[(f32, i8)] = if weight == 3 {
            &[(-off, -1), (off, 1)]
        } else {
            &[(0.0, 0)]
        };
        for &(o, side) in lines {
            let e = reach(weight, side, l, r);
            let th = thick(weight);
            let x0 = cx + o - (th / 2.0).floor();
            let (y0, y1) = if is_up { (0.0, cy + e) } else { (cy - e, h) };
            push(x0, y0, x0 + th, y1);
        }
    }
    Some(s)
}

/// Block elements and shades.
fn block(c: char, w: f32, h: f32) -> Shape {
    let mut s = Shape::default();
    let (mx, my) = ((w / 2.0).round(), (h / 2.0).round());
    let mut add = |x0: f32, y0: f32, x1: f32, y1: f32, alpha: f32| {
        s.pieces.push(Piece {
            rect: [x0, y0, x1, y1],
            alpha,
        });
    };
    let eighth_h = |n: f32| (h * n / 8.0).round();
    let eighth_w = |n: f32| (w * n / 8.0).round();
    match c {
        '\u{2580}' => add(0.0, 0.0, w, my, 1.0),
        '\u{2581}'..='\u{2587}' => {
            let n = (c as u32 - 0x2580) as f32;
            add(0.0, h - eighth_h(n), w, h, 1.0);
        }
        '\u{2588}' => add(0.0, 0.0, w, h, 1.0),
        '\u{2589}'..='\u{258f}' => {
            let n = (0x2590 - c as u32) as f32;
            add(0.0, 0.0, eighth_w(n), h, 1.0);
        }
        '\u{2590}' => add(mx, 0.0, w, h, 1.0),
        '\u{2591}' => add(0.0, 0.0, w, h, 0.25),
        '\u{2592}' => add(0.0, 0.0, w, h, 0.5),
        '\u{2593}' => add(0.0, 0.0, w, h, 0.75),
        '\u{2594}' => add(0.0, 0.0, w, eighth_h(1.0), 1.0),
        '\u{2595}' => add(w - eighth_w(1.0), 0.0, w, h, 1.0),
        _ => {
            // Quadrants: bits are upper-left, upper-right, lower-left, lower-right.
            let bits: u8 = match c {
                '\u{2596}' => 0b0010,
                '\u{2597}' => 0b0001,
                '\u{2598}' => 0b1000,
                '\u{2599}' => 0b1011,
                '\u{259a}' => 0b1001,
                '\u{259b}' => 0b1110,
                '\u{259c}' => 0b1101,
                '\u{259d}' => 0b0100,
                '\u{259e}' => 0b0110,
                _ => 0b0111,
            };
            if bits & 0b1000 != 0 {
                add(0.0, 0.0, mx, my, 1.0);
            }
            if bits & 0b0100 != 0 {
                add(mx, 0.0, w, my, 1.0);
            }
            if bits & 0b0010 != 0 {
                add(0.0, my, mx, h, 1.0);
            }
            if bits & 0b0001 != 0 {
                add(mx, my, w, h, 1.0);
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects(c: char) -> Vec<[f32; 4]> {
        shape(c, 10.0, 20.0, 1.0)
            .map(|s| s.pieces.iter().map(|p| p.rect).collect())
            .unwrap_or_default()
    }

    #[test]
    fn the_table_covers_every_box_character() {
        assert_eq!(ARMS.split_whitespace().count(), 0x80);
        for u in 0x2500..=0x257fu32 {
            assert!(arms(char::from_u32(u).expect("char")).is_some(), "{u:x}");
        }
    }

    #[test]
    fn lines_reach_the_cell_edges_so_neighbours_join() {
        let h = rects('─');
        assert_eq!(h.len(), 2);
        assert_eq!(h.iter().map(|p| p[0]).fold(f32::MAX, f32::min), 0.0);
        assert_eq!(h.iter().map(|p| p[2]).fold(0.0, f32::max), 10.0);
        // The two halves overlap at the centre: no hairline gap.
        assert!(h[0][2] >= h[1][0]);
        let v = rects('│');
        assert_eq!(v.iter().map(|p| p[1]).fold(f32::MAX, f32::min), 0.0);
        assert_eq!(v.iter().map(|p| p[3]).fold(0.0, f32::max), 20.0);
    }

    #[test]
    fn a_corner_covers_its_own_joint() {
        // ┌ : right arm and down arm, sharing the centre.
        let r = rects('┌');
        assert_eq!(r.len(), 2);
        let (cx, cy) = (5.0, 10.0);
        let covers = |x: f32, y: f32| {
            r.iter()
                .any(|p| p[0] <= x && x < p[2] && p[1] <= y && y < p[3])
        };
        assert!(covers(cx, cy));
        assert!(covers(9.5, cy));
        assert!(covers(cx, 19.5));
        assert!(!covers(0.5, cy));
        assert!(!covers(cx, 0.5));
    }

    #[test]
    fn double_lines_have_two_strokes() {
        assert_eq!(rects('═').len(), 4);
        assert_eq!(rects('║').len(), 4);
        assert_eq!(rects('╬').len(), 8);
    }

    #[test]
    fn blocks_fill_what_their_name_says() {
        assert_eq!(rects('█'), vec![[0.0, 0.0, 10.0, 20.0]]);
        assert_eq!(rects('▀'), vec![[0.0, 0.0, 10.0, 10.0]]);
        assert_eq!(rects('▄'), vec![[0.0, 10.0, 10.0, 20.0]]);
        assert_eq!(rects('▐'), vec![[5.0, 0.0, 10.0, 20.0]]);
        assert_eq!(rects('▌'), vec![[0.0, 0.0, 5.0, 20.0]]);
        assert_eq!(rects('▚').len(), 2);
        let shade = shape('▒', 10.0, 20.0, 1.0).expect("shade");
        assert_eq!(shade.pieces[0].alpha, 0.5);
    }

    #[test]
    fn rounded_corners_and_diagonals_are_flagged() {
        assert_eq!(
            shape('╭', 10.0, 20.0, 1.0).expect("s").round,
            Some((true, true))
        );
        assert_eq!(
            shape('╯', 10.0, 20.0, 1.0).expect("s").round,
            Some((false, false))
        );
        assert!(shape('╳', 10.0, 20.0, 1.0).expect("s").slash);
        assert!(shape('a', 10.0, 20.0, 1.0).is_none());
    }
}

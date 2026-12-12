//! File: crates/cue-ui/src/glyphs.rs
//! Purpose: The round-capped line icons, drawn as stroked paths at 1:1 so their strokes keep the design's weight: the kit's (Artifact v19) chevron, reset, search, microphone and warning; the Search window's 16 dip magnifier and 12 dip Enter (lucide `corner-down-left`), as its own Artifact draws them; and the Settings window's lucide icons at the sizes and strokes its page draws them (a lucide `stroke-width` is in its 24 unit box, so it thins with the icon), copied from `lucide-solid` as SVG path data.
//! Contents: Seg — an outline's pieces; Icon / icon — the icons; metrics / outline — an icon's box and pieces; parse / Path — SVG path data as pieces; stroke — paints one stroked outline in a box; tests.

use gpui_kit::{
    canvas, point, px, Bounds, Hsla, IntoElement, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Point, StrokeOptions, Styled, Window,
};

/// One piece of an outline in its own box units: a move, a line, or a cubic curve (two controls, then the end).
enum Seg {
    M(f32, f32),
    L(f32, f32),
    C([f32; 6]),
    /// An SVG arc: the radius, the large-arc and sweep flags and the end point.
    A(f32, bool, bool, f32, f32),
    Z,
}

/// The kit's icons, each in its own square box (dip) with its own stroke, as the Artifact's SVGs draw them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Chevron,
    Reset,
    Search,
    SearchBold,
    Mic,
    Warning,
    Magnifier,
    Enter,
    Back,
    Forward,
    Minimize,
    Close,
    Clear,
    Find,
    Down,
    Gear,
    GearSmall,
}

/// Lucide's settings gear, its path and its 3 unit hub.
const GEAR: &str = "M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915M15 12A3 3 0 1 1 9 12A3 3 0 1 1 15 12Z";

/// An icon's box side (dip), its stroke (dip) and the side of the box its outline is drawn in.
fn metrics(icon: Icon) -> (f32, f32, f32) {
    match icon {
        Icon::Chevron | Icon::Reset | Icon::Search => (14.0, 1.5, 14.0),
        Icon::SearchBold => (14.0, 1.75, 14.0),
        Icon::Mic => (12.0, 1.25, 12.0),
        Icon::Warning | Icon::Magnifier => (16.0, 1.5, 16.0),
        Icon::Enter => (12.0, 1.0, 24.0),
        Icon::Back | Icon::Forward | Icon::Close => (16.0, 1.0, 24.0),
        Icon::Minimize | Icon::Down => (14.0, 1.5 * 14.0 / 24.0, 24.0),
        Icon::Clear => (14.0, 1.75 * 14.0 / 24.0, 24.0),
        Icon::Find => (16.0, 1.6, 16.0),
        Icon::Gear => (13.0, 2.0 * 13.0 / 24.0, 24.0),
        Icon::GearSmall => (12.0, 1.0, 24.0),
    }
}

/// An icon's outline in its box units: the SVG paths of the design.
fn outline(icon: Icon) -> Vec<Seg> {
    use Seg::{A, L, M, Z};
    let circle = |cx: f32, cy: f32, r: f32| vec![M(cx + r, cy), A(r, false, true, cx - r, cy), A(r, false, true, cx + r, cy), Z];
    match icon {
        Icon::Chevron => vec![M(3.5, 5.25), L(7.0, 8.75), L(10.5, 5.25)],
        Icon::Reset => vec![M(2.5, 7.0), A(4.5, true, false, 3.9, 3.75), M(2.5, 2.5), L(2.5, 4.75), L(4.75, 4.75)],
        Icon::Search | Icon::SearchBold => {
            let mut lens = circle(6.0, 6.0, 3.75);
            lens.extend([M(9.0, 9.0), L(11.75, 11.75)]);
            lens
        }
        Icon::Mic => vec![
            M(4.25, 2.75),
            A(1.75, false, true, 7.75, 2.75),
            L(7.75, 5.25),
            A(1.75, false, true, 4.25, 5.25),
            Z,
            M(2.5, 5.5),
            A(3.5, false, false, 9.5, 5.5),
            M(6.0, 9.0),
            L(6.0, 11.0),
        ],
        Icon::Warning => vec![M(8.0, 2.5), L(14.0, 13.0), L(2.0, 13.0), Z, M(8.0, 6.5), L(8.0, 9.5), M(8.0, 11.25), L(8.0, 11.26)],
        Icon::Magnifier => {
            let mut lens = circle(7.0, 7.0, 4.5);
            lens.extend([M(10.5, 10.5), L(13.75, 13.75)]);
            lens
        }
        Icon::Enter => vec![
            M(9.0, 10.0),
            L(4.0, 15.0),
            L(9.0, 20.0),
            M(20.0, 4.0),
            L(20.0, 11.0),
            Seg::C([20.0, 13.21, 18.21, 15.0, 16.0, 15.0]),
            L(4.0, 15.0),
        ],
        Icon::Back => parse("m15 18-6-6 6-6"),
        Icon::Forward => parse("m9 18 6-6-6-6"),
        Icon::Minimize => parse("M5 12h14"),
        Icon::Close | Icon::Clear => parse("M18 6 6 18M6 6 18 18"),
        Icon::Find => parse("M11.5 7A4.5 4.5 0 1 1 2.5 7A4.5 4.5 0 1 1 11.5 7ZM10.5 10.5 14 14"),
        Icon::Down => parse("m6 9 6 6 6-6"),
        Icon::Gear | Icon::GearSmall => parse(GEAR),
    }
}

/// Where a path is while it is read: the pen and the start of the open subpath.
struct Path {
    pen: (f32, f32),
    start: (f32, f32),
}

impl Path {
    /// One command's pieces from its numbers, each repeat of its arguments one piece (a move's repeats are lines), relative commands from the pen. Input: the command letter, its numbers and the pieces so far.
    fn command(&mut self, letter: char, nums: &[f32], out: &mut Vec<Seg>) {
        let rel = letter.is_ascii_lowercase();
        let base = |pen: (f32, f32)| if rel { pen } else { (0.0, 0.0) };
        let step = match letter.to_ascii_uppercase() {
            'H' | 'V' => 1,
            'M' | 'L' => 2,
            'C' => 6,
            'A' => 7,
            _ => {
                self.pen = self.start;
                return out.push(Seg::Z);
            }
        };
        for (i, a) in nums.chunks_exact(step).enumerate() {
            let o = base(self.pen);
            let end = match letter.to_ascii_uppercase() {
                'H' => (o.0 + a[0], self.pen.1),
                'V' => (self.pen.0, o.1 + a[0]),
                'C' | 'A' => (o.0 + a[step - 2], o.1 + a[step - 1]),
                _ => (o.0 + a[0], o.1 + a[1]),
            };
            out.push(match letter.to_ascii_uppercase() {
                'M' if i == 0 => {
                    self.start = end;
                    Seg::M(end.0, end.1)
                }
                'C' => Seg::C([o.0 + a[0], o.1 + a[1], o.0 + a[2], o.1 + a[3], end.0, end.1]),
                'A' => Seg::A(a[0], a[3] != 0.0, a[4] != 0.0, end.0, end.1),
                _ => Seg::L(end.0, end.1),
            });
            self.pen = end;
        }
    }
}

/// SVG path data as pieces: the commands M, L, H, V, C, A and Z, absolute or relative; an arc keeps its first radius (lucide draws only circles). Input: the path data. Return: the pieces.
fn parse(d: &str) -> Vec<Seg> {
    let (mut out, mut path) = (Vec::new(), Path { pen: (0.0, 0.0), start: (0.0, 0.0) });
    let mut rest = d.trim_start();
    while let Some(letter) = rest.chars().next().filter(char::is_ascii_alphabetic) {
        let body = &rest[1..];
        let end = body.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(body.len());
        path.command(letter, &numbers(&body[..end]), &mut out);
        rest = body[end..].trim_start();
    }
    out
}

/// The numbers of one command's arguments as SVG writes them: split by spaces and commas, a minus or a second dot starting a new one. Input: the text. Return: the numbers.
fn numbers(text: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let mut word = String::new();
    for c in text.chars() {
        let starts = (c == '-' && !word.is_empty() && !word.ends_with('e')) || (c == '.' && word.contains('.'));
        if c == ' ' || c == ',' || starts {
            out.extend(word.parse::<f32>().ok());
            word.clear();
        }
        if c != ' ' && c != ',' {
            word.push(c);
        }
    }
    out.extend(word.parse::<f32>().ok());
    out
}

/// A kit icon: round caps and joins, its stroke in `color`, centred in its box. Input: the icon and the colour. Return: the element.
pub fn icon(which: Icon, color: Hsla) -> impl IntoElement {
    turned(which, color, 0.0)
}

/// A kit icon turned about its centre. Input: the icon, the colour and the turn in degrees. Return: the element.
pub fn turned(which: Icon, color: Hsla, degrees: f32) -> impl IntoElement {
    let (side, width, units) = metrics(which);
    let segs = outline(which);
    canvas(|_, _, _| {}, move |b, (), w, _| stroke(&segs, b, (side / units, width), color, (degrees, w))).size(px(side)).flex_none()
}

/// Paints one outline in a round-capped stroke in `bounds`. Input: the outline, the bounds, the scale of its units and the stroke width in dip, the colour, the turn about the box's centre in degrees and the window.
fn stroke(segs: &[Seg], bounds: Bounds<Pixels>, (scale, width): (f32, f32), color: Hsla, (turn, window): (f32, &mut Window)) {
    let (sin, cos) = turn.to_radians().sin_cos();
    let half = f32::from(bounds.size.width) / 2.0;
    let at = |x: f32, y: f32| -> Point<Pixels> {
        let (dx, dy) = (x * scale - half, y * scale - half);
        point(bounds.origin.x + px(half + dx * cos - dy * sin), bounds.origin.y + px(half + dx * sin + dy * cos))
    };
    let options = StrokeOptions { line_width: width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..StrokeOptions::default() };
    let mut path = PathBuilder::default().with_style(PathStyle::Stroke(options));
    for seg in segs {
        match *seg {
            Seg::M(x, y) => path.move_to(at(x, y)),
            Seg::L(x, y) => path.line_to(at(x, y)),
            Seg::C([ax, ay, bx, by, x, y]) => path.cubic_bezier_to(at(x, y), at(ax, ay), at(bx, by)),
            Seg::A(r, large, sweep, x, y) => path.arc_to(point(px(r * scale), px(r * scale)), px(0.0), large, sweep, at(x, y)),
            Seg::Z => path.close(),
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

#[cfg(test)]
mod tests {
    use super::{numbers, parse, Seg};

    /// SVG's packed numbers split where a sign or a second dot starts one, and the flags of an arc stand alone.
    #[test]
    fn packed_numbers_split_as_svg_reads_them() {
        assert_eq!(numbers("2.34 2.34 0 0 1-2.33 4.033"), [2.34, 2.34, 0.0, 0.0, 1.0, -2.33, 4.033]);
        assert_eq!(numbers("1.5.5-3"), [1.5, 0.5, -3.0]);
    }

    /// Relative commands move from the pen, a move's repeats are lines, H and V keep the other axis, and Z returns to the subpath's start.
    #[test]
    fn a_path_reads_to_absolute_pieces() {
        let segs = parse("m15 18-6-6 6-6M5 12h14v2z");
        let ends: Vec<(f32, f32)> = segs
            .iter()
            .filter_map(|s| match *s {
                Seg::M(x, y) | Seg::L(x, y) => Some((x, y)),
                _ => None,
            })
            .collect();
        assert_eq!(ends, [(15.0, 18.0), (9.0, 12.0), (15.0, 6.0), (5.0, 12.0), (19.0, 12.0), (19.0, 14.0)]);
        assert!(matches!(segs.last(), Some(Seg::Z)));
        let arc = parse("M9.671 4.136a2.34 2.34 0 0 1 4.659 0");
        assert!(matches!(arc[1], Seg::A(r, false, true, x, y) if r == 2.34 && (x - 14.33).abs() < 1e-4 && y == 4.136));
    }
}

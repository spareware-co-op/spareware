//! A picture as SVG, so a person can see it.
//!
//! What it does: [`Svg`] is the SVG [`Output`]: it writes a [`Picture`] as one SVG document, by
//! hand in a few lines (SVG is plain text, so no library is needed). [`to_svg`] makes the picture
//! of a drawing at a scale and writes it. Coordinates are model millimetres, the view's x to the
//! right and its y up the sheet (SVG's y runs down, so it is written negated); the document's
//! `width` and `height` are the paper size at the picture's scale, in millimetres, with a margin
//! of 5 mm of paper all round. Each hatch is one SVG `path` of straight pieces in its pen's colour
//! at its printed width, with square ends cut off at the region's edge (`stroke-linecap="butt"`),
//! carrying its material as `data-material` (a pattern's dots, pieces of no length, are a second
//! `path` of round-capped marks after it); a region with the solid fill is written before the hatches
//! as one closed `path` filled in its colour (`fill-rule="evenodd"`, inside an SVG `clipPath` when the
//! picture was cropped); the strokes follow, over the hatches, each an SVG
//! `line` (a segment) or `path` (an arc) at its printed width with round ends, carrying its
//! element and its face's role as `data-element` and `data-role`. Line patterns are drawn solid.
//! Every pen is drawn with `vector-effect="non-scaling-stroke"`, its width in pixels of the paper
//! (`pen`), so a line keeps its width on screen however near a view is zoomed and prints at its
//! printed width.
//! [`Svg::labelled`] writes the names a section's or an elevation's levels and grids carry
//! ([`crate::datum::Label`]) last, each an SVG `text` in a sans-serif face at its printed height,
//! in its colour, carrying its element and role the same way; the document's box then holds each
//! name too (a name is taken as one letter height wide for each character, which no face is
//! wider than). With no names it writes exactly what [`Svg::document`] writes.
//! What the view draws over its model ([`crate::over`]) follows the strokes: solid fills (a closed `path`
//! filled in its colour), pattern lines (as a hatch, with `data-element`), then lines.
//!
//! Numbers: a length of the drawing in millimetres is `steps / 6400`, a terminating decimal, and is
//! written exactly; so is a point of the paper size at a scale whose denominator has no prime
//! factor but 2 and 5 (1:50, 1:100, 1:200), and a hatch line's end at such a scale where the
//! region's corners are grid points. Any other value, an arc's radius or a fraction of a step from
//! a sloped cut, is written to the nearest nanometre, the one rounding of an export (chapter 18.3
//! of the geometry architecture). The same picture always gives the same bytes.

use std::fmt::Write as _;

use construct_styles::{Colour, Micrometres, Scale};

use crate::DrawingError;
use crate::datum::{Anchor, Label};
use crate::drawing::{Drawing, Shape, Turn, ViewPoint};
use crate::over::Over;
use crate::pens::Styles;
use crate::picture::{Output, Picture, Solid, Stroke, picture};

/// `num / den` as a decimal: exact when it terminates, else to nine places.
fn decimal(num: i128, den: i128) -> Result<String, DrawingError> {
    if den <= 0 {
        return Err(DrawingError::BadPoint);
    }
    let negative = num < 0;
    let n = num.unsigned_abs();
    let d = den.unsigned_abs();
    let whole = n.checked_div(d).ok_or(DrawingError::TooBig)?;
    let mut rest = n.checked_rem(d).ok_or(DrawingError::TooBig)?;
    let mut digits = String::new();
    for _ in 0..9 {
        if rest == 0 {
            break;
        }
        rest = rest.checked_mul(10).ok_or(DrawingError::TooBig)?;
        let digit = rest.checked_div(d).ok_or(DrawingError::TooBig)?;
        rest = rest.checked_rem(d).ok_or(DrawingError::TooBig)?;
        digits.push(char::from_digit(u32::try_from(digit).unwrap_or(0), 10).unwrap_or('0'));
    }
    let mut whole = whole;
    if rest != 0 {
        // Nearest at nine places, ties away from zero: add one in the last place when the rest is
        // at least half.
        let twice = rest.checked_mul(2).ok_or(DrawingError::TooBig)?;
        if twice >= d {
            let mut bytes: Vec<u8> = digits.into_bytes();
            let mut carry = true;
            for b in bytes.iter_mut().rev() {
                if !carry {
                    break;
                }
                if *b == b'9' {
                    *b = b'0';
                } else {
                    *b = b.saturating_add(1);
                    carry = false;
                }
            }
            if carry {
                whole = whole.checked_add(1).ok_or(DrawingError::TooBig)?;
            }
            digits = String::from_utf8(bytes).map_err(|_| DrawingError::TooBig)?;
        }
    }
    let digits = digits.trim_end_matches('0');
    let sign = if negative && (whole != 0 || !digits.is_empty()) {
        "-"
    } else {
        ""
    };
    Ok(if digits.is_empty() {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{digits}")
    })
}

/// Grid steps in a millimetre, as the drawing's coordinates count them: construct-params'
/// `Length::STEPS_PER_MM` (a test holds them equal).
pub const PER_MM: i128 = 6_400;

/// `v / den` steps in millimetres, as text.
fn mm(v: i128, den: i128) -> Result<String, DrawingError> {
    decimal(v, den.checked_mul(PER_MM).ok_or(DrawingError::TooBig)?)
}

/// A point's x and its SVG y (negated), in millimetres.
fn xy(p: ViewPoint) -> Result<(String, String), DrawingError> {
    Ok((
        mm(p.x, p.den)?,
        mm(p.y.checked_neg().ok_or(DrawingError::TooBig)?, p.den)?,
    ))
}

/// A point as millimetres in floating point, for an arc's flags and radius only.
#[allow(
    clippy::cast_precision_loss,
    reason = "display only: an arc's radius and which way round it goes"
)]
fn approx(p: ViewPoint) -> (f64, f64) {
    let d = p.den as f64 * PER_MM as f64;
    (p.x as f64 / d, p.y as f64 / d)
}

/// Whether `a / ad` is less than `b / bd` (both denominators positive).
fn less(a: i128, ad: i128, b: i128, bd: i128) -> Result<bool, DrawingError> {
    Ok(a.checked_mul(bd).ok_or(DrawingError::TooBig)?
        < b.checked_mul(ad).ok_or(DrawingError::TooBig)?)
}

/// The point at `x / xd` across and `y / yd` up, over one denominator.
fn corner(x: i128, xd: i128, y: i128, yd: i128) -> Result<ViewPoint, DrawingError> {
    ViewPoint::new(
        x.checked_mul(yd).ok_or(DrawingError::TooBig)?,
        y.checked_mul(xd).ok_or(DrawingError::TooBig)?,
        xd.checked_mul(yd).ok_or(DrawingError::TooBig)?,
    )
}

/// The box a solid fill is drawn in: its loops' box cut to each of its crop outlines' boxes (a
/// crop outline's box holds the outline, so the cut box holds what the clip leaves). No points
/// when nothing is left, so a fill wholly outside its crop sizes nothing.
fn drawn_box(solid: &Solid) -> Result<Vec<ViewPoint>, DrawingError> {
    let Some([mut lo, mut hi]) = bounds(solid.loops.iter().flatten().copied().collect())? else {
        return Ok(Vec::new());
    };
    for crop in &solid.crops {
        let Some([clo, chi]) = bounds(crop.clone())? else {
            return Ok(Vec::new());
        };
        // The later of the two near corners and the earlier of the two far ones, per axis.
        let (lx, lxd) = if less(lo.x, lo.den, clo.x, clo.den)? {
            (clo.x, clo.den)
        } else {
            (lo.x, lo.den)
        };
        let (ly, lyd) = if less(lo.y, lo.den, clo.y, clo.den)? {
            (clo.y, clo.den)
        } else {
            (lo.y, lo.den)
        };
        let (hx, hxd) = if less(chi.x, chi.den, hi.x, hi.den)? {
            (chi.x, chi.den)
        } else {
            (hi.x, hi.den)
        };
        let (hy, hyd) = if less(chi.y, chi.den, hi.y, hi.den)? {
            (chi.y, chi.den)
        } else {
            (hi.y, hi.den)
        };
        if less(hx, hxd, lx, lxd)? || less(hy, hyd, ly, lyd)? {
            return Ok(Vec::new());
        }
        (lo, hi) = (corner(lx, lxd, ly, lyd)?, corner(hx, hxd, hy, hyd)?);
    }
    Ok(vec![lo, hi])
}

/// The least and greatest of what the picture draws, and of `more`, along each axis. A solid fill
/// counts only where it is drawn: inside its crops.
fn extent(picture: &Picture, more: &[ViewPoint]) -> Result<Option<[ViewPoint; 2]>, DrawingError> {
    let mut points = more.to_vec();
    for solid in &picture.solids {
        points.extend(drawn_box(solid)?);
    }
    for hatch in &picture.hatches {
        for [a, b] in &hatch.lines {
            points.extend([*a, *b]);
        }
    }
    for stroke in picture.strokes.iter().chain(&picture.over.strokes) {
        match stroke.shape {
            Shape::Segment { start, end } => points.extend([start, end]),
            Shape::Arc {
                centre, start, end, ..
            } => points.extend([centre, start, end]),
        }
    }
    for fill in &picture.over.fills {
        points.extend(fill.outline.iter().copied());
    }
    for hatch in &picture.over.hatches {
        for [a, b] in &hatch.lines {
            points.extend([*a, *b]);
        }
    }
    bounds(points)
}

/// The least and greatest of `points` along each axis, as the box's two corners; `None` for no
/// points.
fn bounds(points: Vec<ViewPoint>) -> Result<Option<[ViewPoint; 2]>, DrawingError> {
    let mut it = points.into_iter();
    let Some(first) = it.next() else {
        return Ok(None);
    };
    let (mut lo, mut hi) = (
        (first.x, first.den, first.y, first.den),
        (first.x, first.den, first.y, first.den),
    );
    for p in it {
        if less(p.x, p.den, lo.0, lo.1)? {
            (lo.0, lo.1) = (p.x, p.den);
        }
        if less(p.y, p.den, lo.2, lo.3)? {
            (lo.2, lo.3) = (p.y, p.den);
        }
        if less(hi.0, hi.1, p.x, p.den)? {
            (hi.0, hi.1) = (p.x, p.den);
        }
        if less(hi.2, hi.3, p.y, p.den)? {
            (hi.2, hi.3) = (p.y, p.den);
        }
    }
    Ok(Some([
        corner(lo.0, lo.1, lo.2, lo.3)?,
        corner(hi.0, hi.1, hi.2, hi.3)?,
    ]))
}

/// The document's opening tag: the paper size at 1:`n` and the box round the drawing in model
/// millimetres, grown by 5 mm of paper on every side.
fn opening(picture: &Picture, n: i128, more: &[ViewPoint]) -> Result<String, DrawingError> {
    let big = || DrawingError::TooBig;
    // The margin: 5 mm of paper, in steps of the model.
    let margin = n
        .checked_mul(5)
        .and_then(|m| m.checked_mul(PER_MM))
        .ok_or_else(big)?;
    let [lo, hi] = extent(picture, more)?.unwrap_or([ViewPoint::grid(0, 0), ViewPoint::grid(0, 0)]);
    let both = lo.den.checked_mul(hi.den).ok_or_else(big)?;
    let twice = margin
        .checked_mul(2)
        .and_then(|m| m.checked_mul(both))
        .ok_or_else(big)?;
    // Over the denominator `both`: the far corner less the near one, and both margins.
    let span = |far: i128, near: i128| {
        far.checked_mul(lo.den)
            .zip(near.checked_mul(hi.den))
            .and_then(|(f, m)| f.checked_sub(m))
            .and_then(|d| d.checked_add(twice))
            .ok_or_else(big)
    };
    let size = ViewPoint::new(span(hi.x, lo.x)?, span(hi.y, lo.y)?, both)?;
    // The box's corner in SVG's frame: x from lo.x, y from -hi.y, less the margin.
    let less = |v: i128, den: i128| {
        margin
            .checked_mul(den)
            .and_then(|m| v.checked_sub(m))
            .ok_or_else(big)
    };
    let left = less(lo.x, lo.den)?;
    let top = less(hi.y.checked_neg().ok_or_else(big)?, hi.den)?;
    let paper = |v: i128| {
        size.den
            .checked_mul(n)
            .ok_or_else(big)
            .and_then(|d| mm(v, d))
    };
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}mm\" height=\"{}mm\" viewBox=\"{} {} {} {}\">",
        paper(size.x)?,
        paper(size.y)?,
        mm(left, lo.den)?,
        mm(top, hi.den)?,
        mm(size.x, size.den)?,
        mm(size.y, size.den)?,
    ))
}

/// An arc's SVG path data: its radius, and the flags for which way and how far round it goes,
/// from the floating-point values of its points (display only).
fn arc(
    centre: ViewPoint,
    start: ViewPoint,
    end: ViewPoint,
    turn: Turn,
) -> Result<String, DrawingError> {
    let ((x1, y1), (x2, y2)) = (xy(start)?, xy(end)?);
    let (c, a, b) = (approx(centre), approx(start), approx(end));
    let radius = (a.0 - c.0).hypot(a.1 - c.1);
    let from = (a.1 - c.1).atan2(a.0 - c.0);
    let to = (b.1 - c.1).atan2(b.0 - c.0);
    let mut sweep = match turn {
        Turn::Counterclockwise => to - from,
        Turn::Clockwise => from - to,
    };
    if sweep <= 0.0 {
        sweep += std::f64::consts::TAU;
    }
    let large = u8::from(sweep > std::f64::consts::PI);
    // The sheet's y is negated, so counter-clockwise on the drawing is SVG's positive sweep.
    let flag = u8::from(turn == Turn::Counterclockwise);
    Ok(format!(
        "M {x1} {y1} A {radius:.9} {radius:.9} 0 {large} {flag} {x2} {y2}"
    ))
}

/// A pen's printed `width` as the stroke attributes of `colour`, its width the same on the screen
/// however near a view is zoomed, as a drawing program draws its pens, and the same on paper at
/// any scale. `vector-effect="non-scaling-stroke"` gives the width in the document's own units, the
/// CSS pixels of its `width` and `height` (millimetres of paper, 96 to 25.4 mm), not the model
/// millimetres of its viewBox; so the width is printed micrometres times 96 over 25,400 (12 over
/// 3,175) pixels, and prints at its printed width. A page that draws the picture's lines in its own
/// drawing shows them that many pixels wide at every zoom.
fn pen(colour: Colour, width: Micrometres) -> Result<String, DrawingError> {
    let pixels = i128::from(width.get())
        .checked_mul(12)
        .ok_or(DrawingError::TooBig)?;
    Ok(format!(
        "stroke=\"#{:02x}{:02x}{:02x}\" stroke-width=\"{}\" vector-effect=\"non-scaling-stroke\"",
        colour.0,
        colour.1,
        colour.2,
        decimal(pixels, 3175)?
    ))
}

/// The ` opacity="..."` attribute of a fraction of full strength given in whole percent: nothing at
/// 100, so a drawing with no halftone or transparency is written as it always was.
fn tone(percent: u8) -> Result<String, DrawingError> {
    if percent >= 100 {
        return Ok(String::new());
    }
    Ok(format!(
        " opacity=\"{}\"",
        decimal(i128::from(percent), 100)?
    ))
}

/// The SVG output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Svg;

impl Svg {
    /// `picture` as an SVG document.
    ///
    /// # Errors
    ///
    /// [`DrawingError::TooBig`] for a number past 128 bits.
    pub fn document(self, picture: &Picture) -> Result<String, DrawingError> {
        self.labelled(picture, &[])
    }

    /// `picture` with `labels` written over it, as an SVG document.
    ///
    /// # Errors
    ///
    /// [`DrawingError::TooBig`] for a number past 128 bits.
    pub fn labelled(self, picture: &Picture, labels: &[Label]) -> Result<String, DrawingError> {
        let n = i128::from(picture.scale.denominator());
        let mut reach = Vec::with_capacity(labels.len().saturating_mul(2));
        for label in labels {
            reach.extend(label_box(label, n)?);
        }
        let mut out = opening(picture, n, &reach)?;
        out.push('\n');
        for (i, solid) in picture.solids.iter().enumerate() {
            write_solid(&mut out, i, solid)?;
        }
        for hatch in &picture.hatches {
            let attrs = |cap: &str| -> Result<String, DrawingError> {
                Ok(format!(
                    "fill=\"none\" {} stroke-linecap=\"{cap}\"{} data-material=\"{}\"",
                    pen(hatch.colour, hatch.width)?,
                    tone(hatch.opacity)?,
                    hatch.material.as_str()
                ))
            };
            write_pattern(&mut out, &hatch.lines, &attrs)?;
        }
        for line in &picture.strokes {
            write_stroke(&mut out, line)?;
        }
        write_over(&mut out, &picture.over)?;
        for label in labels {
            let (at_x, at_y) = xy(label.at)?;
            let size = decimal(
                i128::from(label.height.get())
                    .checked_mul(n)
                    .ok_or(DrawingError::TooBig)?,
                1000,
            )?;
            let (anchor, baseline) = match label.anchor {
                Anchor::Start => ("start", ""),
                Anchor::Middle => ("middle", " dominant-baseline=\"central\""),
            };
            let Colour(red, green, blue) = label.colour;
            let _ = writeln!(
                out,
                "<text x=\"{at_x}\" y=\"{at_y}\" font-family=\"sans-serif\" font-size=\"{size}\" \
                 text-anchor=\"{anchor}\"{baseline} fill=\"#{red:02x}{green:02x}{blue:02x}\"{} \
                 data-element=\"{}\" data-role=\"{}\">{}</text>",
                tone(label.opacity)?,
                escaped(label.element.as_str()),
                escaped(&label.role),
                escaped(&label.text)
            );
        }
        out.push_str("</svg>\n");
        Ok(out)
    }
}

/// `text` with the five characters XML reserves written as its entities.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// Two opposite corners of the box `label` takes at 1:`n`, in view coordinates: its letter height
/// up (centred for a middle anchor), and one letter height across for each character.
fn label_box(label: &Label, n: i128) -> Result<[ViewPoint; 2], DrawingError> {
    let big = || DrawingError::TooBig;
    // The letters' height in the model's steps, over 1000: micrometres of paper times n.
    let h = i128::from(label.height.get())
        .checked_mul(n)
        .and_then(|v| v.checked_mul(PER_MM))
        .ok_or_else(big)?;
    let chars = i128::try_from(label.text.chars().count()).map_err(|_| big())?;
    let w = h.checked_mul(chars.max(1)).ok_or_else(big)?;
    let p = label.at;
    // The point moved by (dx / over, dy / over) steps.
    let at = |dx: i128, dy: i128, over: i128| -> Result<ViewPoint, DrawingError> {
        let moved = |v: i128, d: i128| {
            v.checked_mul(over)
                .zip(d.checked_mul(p.den))
                .and_then(|(a, b)| a.checked_add(b))
                .ok_or_else(big)
        };
        ViewPoint::new(
            moved(p.x, dx)?,
            moved(p.y, dy)?,
            p.den.checked_mul(over).ok_or_else(big)?,
        )
    };
    let (less_w, less_h) = (
        w.checked_neg().ok_or_else(big)?,
        h.checked_neg().ok_or_else(big)?,
    );
    Ok(match label.anchor {
        // From the point, the whole width across and the height up: thousandths of a step.
        Anchor::Start => [at(0, 0, 1000)?, at(w, h, 1000)?],
        // Half of each to either side: two-thousandths.
        Anchor::Middle => [at(less_w, less_h, 2000)?, at(w, h, 2000)?],
    })
}

/// The SVG path data of a closed outline: its corners, then `Z`.
fn ring_data(ring: &[ViewPoint]) -> Result<String, DrawingError> {
    let mut d = String::new();
    for (i, p) in ring.iter().enumerate() {
        let (x, y) = xy(*p)?;
        let _ = write!(d, "{} {x} {y} ", if i == 0 { "M" } else { "L" });
    }
    d.push('Z');
    Ok(d)
}

/// A solid fill: one closed `path` of its loops, filled in its colour with no stroke (the even-odd
/// rule leaves a hole open), carrying its material as `data-material`. A cropped one is drawn
/// inside its crop outline by an SVG `clipPath` written before it; one with several crops
/// (clipped more than once) is drawn inside them all, each further `clipPath` on a `g` round the
/// ones before.
fn write_solid(out: &mut String, index: usize, solid: &Solid) -> Result<(), DrawingError> {
    let mut d = String::new();
    for ring in &solid.loops {
        if !d.is_empty() {
            d.push(' ');
        }
        d.push_str(&ring_data(ring)?);
    }
    // The first crop's clip is `solid-crop-<index>`, a later one's `solid-crop-<index>-<n>`.
    let ids: Vec<String> = (0..solid.crops.len())
        .map(|n| match n {
            0 => format!("solid-crop-{index}"),
            _ => format!("solid-crop-{index}-{n}"),
        })
        .collect();
    for (id, crop) in ids.iter().zip(&solid.crops) {
        let _ = writeln!(
            out,
            "<clipPath id=\"{id}\"><path d=\"{}\"/></clipPath>",
            ring_data(crop)?
        );
    }
    // All but the last clip are on `g` elements round the path, which the last clips itself.
    let (outer, own) = match ids.split_last() {
        Some((last, outer)) => (outer, format!(" clip-path=\"url(#{last})\"")),
        None => (&[][..], String::new()),
    };
    for id in outer {
        let _ = writeln!(out, "<g clip-path=\"url(#{id})\">");
    }
    let c = solid.colour;
    let _ = writeln!(
        out,
        "<path d=\"{d}\" fill=\"#{:02x}{:02x}{:02x}\" fill-rule=\"evenodd\" stroke=\"none\"{}{own} data-material=\"{}\"/>",
        c.0,
        c.1,
        c.2,
        tone(solid.opacity)?,
        solid.material.as_str()
    );
    for _ in outer {
        out.push_str("</g>\n");
    }
    Ok(())
}

/// The lines of one pattern: one `path` of the straight pieces with butt ends (`attrs("butt")`),
/// then, if the pattern has dots (pieces of no length), one `path` of them with round ends, which
/// is what makes a dot show. A pattern with no dots writes the one path it always did.
fn write_pattern(
    out: &mut String,
    lines: &[[ViewPoint; 2]],
    attrs: &dyn Fn(&str) -> Result<String, DrawingError>,
) -> Result<(), DrawingError> {
    let (mut pieces, mut dots) = (String::new(), String::new());
    for [a, b] in lines {
        let ((x1, y1), (x2, y2)) = (xy(*a)?, xy(*b)?);
        let (d, text) = if a == b {
            (&mut dots, format!("M {x1} {y1} h0"))
        } else {
            (&mut pieces, format!("M {x1} {y1} L {x2} {y2}"))
        };
        if !d.is_empty() {
            d.push(' ');
        }
        d.push_str(&text);
    }
    if !pieces.is_empty() || dots.is_empty() {
        let _ = writeln!(out, "<path d=\"{pieces}\" {}/>", attrs("butt")?);
    }
    if !dots.is_empty() {
        let _ = writeln!(out, "<path d=\"{dots}\" {}/>", attrs("round")?);
    }
    Ok(())
}

/// One line of the picture: an SVG `line` (a segment) or `path` (an arc).
fn write_stroke(out: &mut String, line: &Stroke) -> Result<(), DrawingError> {
    let stroke = format!(
        "{} stroke-linecap=\"round\"{}",
        pen(line.colour, line.width)?,
        tone(line.opacity)?
    );
    let data = format!(
        "data-element=\"{}\" data-role=\"{}\"",
        line.element.as_str(),
        line.role
    );
    match line.shape {
        Shape::Segment { start, end } => {
            let ((x1, y1), (x2, y2)) = (xy(start)?, xy(end)?);
            let _ = writeln!(
                out,
                "<line x1=\"{x1}\" y1=\"{y1}\" x2=\"{x2}\" y2=\"{y2}\" {stroke} {data}/>"
            );
        }
        Shape::Arc {
            centre,
            start,
            end,
            turn,
        } => {
            let d = arc(centre, start, end, turn)?;
            let _ = writeln!(out, "<path d=\"{d}\" fill=\"none\" {stroke} {data}/>");
        }
    }
    Ok(())
}

/// What a view draws over its model: solid fills (an SVG `path` closed, filled in its colour with
/// no stroke), then pattern lines (one `path` of straight pieces, as a material's hatch), then
/// lines; each carrying its item as `data-element`.
fn write_over(out: &mut String, over: &Over) -> Result<(), DrawingError> {
    for fill in &over.fills {
        let mut d = String::new();
        for (i, p) in fill.outline.iter().enumerate() {
            let (x, y) = xy(*p)?;
            let _ = write!(d, "{} {x} {y} ", if i == 0 { "M" } else { "L" });
        }
        let c = fill.colour;
        let _ = writeln!(
            out,
            "<path d=\"{d}Z\" fill=\"#{:02x}{:02x}{:02x}\" stroke=\"none\" data-element=\"{}\" data-role=\"fill\"/>",
            c.0,
            c.1,
            c.2,
            fill.element.as_str()
        );
    }
    for hatch in &over.hatches {
        let attrs = |cap: &str| -> Result<String, DrawingError> {
            Ok(format!(
                "fill=\"none\" {} stroke-linecap=\"{cap}\" data-element=\"{}\" data-role=\"pattern\"",
                pen(hatch.colour, hatch.width)?,
                hatch.element.as_str()
            ))
        };
        write_pattern(out, &hatch.lines, &attrs)?;
    }
    for line in &over.strokes {
        write_stroke(out, line)?;
    }
    Ok(())
}

impl Output for Svg {
    fn write(&self, picture: &Picture) -> Result<Vec<u8>, DrawingError> {
        self.document(picture).map(String::into_bytes)
    }
}

/// `drawing` as an SVG document at `scale`: its picture ([`picture`]: regions merged and hatched,
/// each line at its pen's printed width there) written by [`Svg`].
///
/// # Errors
///
/// What [`picture`] refuses, and [`DrawingError::TooBig`] for a number past 128 bits.
pub fn to_svg(drawing: &Drawing, styles: Styles<'_>, scale: Scale) -> Result<String, DrawingError> {
    Svg.document(&picture(drawing, styles, scale)?)
}

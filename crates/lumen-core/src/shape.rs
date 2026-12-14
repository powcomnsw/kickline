//! What shape a group of fixtures makes, so Auto can give it effects that
//! read on that shape: a meteor runs along an arm, a radar sweeps round a
//! triangle, a plasma fills a panel, and a small spot pulses.

use serde::{Deserialize, Serialize};

/// The shape of one group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    /// One strip, or strips laid end to end or doubled up: an arm, a bar.
    Line { vertical: bool },
    /// Strips joined end to end into a closed outline: a triangle, a square, a ring.
    Loop,
    /// A matrix, or three or more strips side by side.
    Panel,
    /// Too small for anything to travel across it.
    Spot,
    /// Anything else (strips crossing, odd angles): every effect is fair.
    Mixed,
}

impl Shape {
    pub fn name(self) -> &'static str {
        match self {
            Shape::Line { vertical: true } => "upright line",
            Shape::Line { vertical: false } => "line",
            Shape::Loop => "loop",
            Shape::Panel => "panel",
            Shape::Spot => "spot",
            Shape::Mixed => "mixed",
        }
    }
}

/// One fixture, in stage space (x across, y down, the same units both ways).
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    /// The ends of its long middle line.
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub rows: usize,
    pub pixels: usize,
}

impl Piece {
    fn len(&self) -> f32 {
        dist(self.a, self.b)
    }
    fn mid(&self) -> (f32, f32) {
        ((self.a.0 + self.b.0) / 2.0, (self.a.1 + self.b.1) / 2.0)
    }
    /// Direction in degrees, 0..180.
    fn angle(&self) -> f32 {
        let d = (self.b.1 - self.a.1).atan2(self.b.0 - self.a.0).to_degrees();
        d.rem_euclid(180.0)
    }
}

fn dist(p: (f32, f32), q: (f32, f32)) -> f32 {
    ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt()
}

/// Smallest difference between two directions, 0..90.
fn angle_gap(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(180.0);
    d.min(180.0 - d)
}

/// How far the angles of parallel pieces may differ.
const PARALLEL_DEG: f32 = 15.0;

pub fn classify(pieces: &[Piece]) -> Shape {
    if pieces.is_empty() {
        return Shape::Mixed;
    }
    let pixels: usize = pieces.iter().map(|p| p.pixels).sum();
    let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    for p in pieces {
        for q in [p.a, p.b] {
            lo = (lo.0.min(q.0), lo.1.min(q.1));
            hi = (hi.0.max(q.0), hi.1.max(q.1));
        }
    }
    let extent = dist(lo, hi);
    if pixels <= 24 || extent < 0.04 {
        return Shape::Spot;
    }
    if pieces.iter().any(|p| p.rows > 1) {
        return Shape::Panel;
    }
    if pieces.len() >= 3 && closes_a_loop(pieces) {
        return Shape::Loop;
    }
    let a0 = pieces[0].angle();
    if pieces.iter().all(|p| angle_gap(p.angle(), a0) < PARALLEL_DEG) {
        // All the same way: end to end (or doubled up) is a line, side by side a panel.
        let dir = (a0.to_radians().cos(), a0.to_radians().sin());
        let m0 = pieces[0].mid();
        let off = |p: &Piece| {
            let m = p.mid();
            ((m.0 - m0.0) * -dir.1 + (m.1 - m0.1) * dir.0).abs()
        };
        // Lanes: strips end to end share one; a doubled strip makes two.
        let mut offs: Vec<f32> = pieces.iter().map(off).collect();
        offs.sort_by(f32::total_cmp);
        let lanes = 1 + offs.windows(2).filter(|w| w[1] - w[0] > 0.005).count();
        let vertical = angle_gap(a0, 90.0) < 30.0;
        if lanes <= 2 {
            return Shape::Line { vertical };
        }
        return Shape::Panel;
    }
    Shape::Mixed
}

/// Every end of every piece meets the end of another piece at a corner (a
/// piece going another way: parallel bars side by side don't make an outline).
fn closes_a_loop(pieces: &[Piece]) -> bool {
    let mut lens: Vec<f32> = pieces.iter().map(|p| p.len()).collect();
    lens.sort_by(f32::total_cmp);
    let tol = lens[lens.len() / 2] * 0.2;
    let ends: Vec<(usize, (f32, f32))> = pieces.iter().enumerate().flat_map(|(i, p)| [(i, p.a), (i, p.b)]).collect();
    let turns = |i: usize, j: usize| angle_gap(pieces[i].angle(), pieces[j].angle()) > 20.0;
    ends.iter().all(|&(i, e)| ends.iter().any(|&(j, f)| j != i && dist(e, f) <= tol && turns(i, j)))
}

/// Does an effect read on this shape? `strip` says the effect runs along the
/// strips (rather than across the canvas).
pub fn suits(effect: &str, strip: bool, shape: Shape) -> bool {
    match shape {
        Shape::Mixed | Shape::Panel => true,
        // Things that travel along the strips, plus sweeps that follow the line.
        Shape::Line { vertical } => {
            strip || matches!(effect, "Wipe" | "Chase") || (effect == "Left ↔ right" && !vertical) || (effect == "Up ↕ down" && vertical)
        }
        // Along the outline, or round and out from its middle.
        Shape::Loop => strip || matches!(effect, "Radar" | "Sweep in" | "Sweep out" | "Chase"),
        // Nothing can travel across a spot: it pulses.
        Shape::Spot => matches!(effect, "Bass bloom" | "Burst" | "Bass meter" | "Checker swap"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(a: (f32, f32), b: (f32, f32)) -> Piece {
        Piece { a, b, rows: 1, pixels: 144 }
    }

    #[test]
    fn one_strip_or_strips_end_to_end_are_a_line() {
        assert_eq!(classify(&[strip((0.1, 0.5), (0.4, 0.5))]), Shape::Line { vertical: false });
        assert_eq!(classify(&[strip((0.2, 0.1), (0.2, 0.4)), strip((0.2, 0.42), (0.2, 0.7))]), Shape::Line { vertical: true });
        // A doubled strip (two side by side) is still one line.
        assert_eq!(classify(&[strip((0.1, 0.5), (0.4, 0.5)), strip((0.1, 0.52), (0.4, 0.52))]), Shape::Line { vertical: false });
    }

    #[test]
    fn a_triangle_or_a_square_outline_is_a_loop() {
        let tri = [strip((0.3, 0.6), (0.4, 0.4)), strip((0.4, 0.4), (0.5, 0.6)), strip((0.5, 0.6), (0.3, 0.6))];
        assert_eq!(classify(&tri), Shape::Loop);
        let sq = [strip((0.6, 0.4), (0.7, 0.4)), strip((0.7, 0.4), (0.7, 0.5)), strip((0.7, 0.5), (0.6, 0.5)), strip((0.6, 0.5), (0.6, 0.4))];
        assert_eq!(classify(&sq), Shape::Loop);
        // Three strips that don't meet are not a loop.
        let apart = [strip((0.1, 0.1), (0.2, 0.3)), strip((0.5, 0.1), (0.7, 0.2)), strip((0.3, 0.8), (0.5, 0.6))];
        assert_eq!(classify(&apart), Shape::Mixed);
    }

    #[test]
    fn a_matrix_or_strips_side_by_side_are_a_panel() {
        assert_eq!(classify(&[Piece { a: (0.3, 0.1), b: (0.6, 0.1), rows: 16, pixels: 512 }]), Shape::Panel);
        let bars: Vec<Piece> = (0..6).map(|i| strip((0.05 + i as f32 * 0.02, 0.1), (0.05 + i as f32 * 0.02, 0.8))).collect();
        assert_eq!(classify(&bars), Shape::Panel);
    }

    #[test]
    fn a_few_pixels_are_a_spot_and_crossing_strips_are_mixed() {
        assert_eq!(classify(&[Piece { a: (0.5, 0.5), b: (0.52, 0.5), rows: 1, pixels: 12 }]), Shape::Spot);
        let x = [strip((0.1, 0.1), (0.3, 0.3)), strip((0.1, 0.3), (0.3, 0.1))];
        assert_eq!(classify(&x), Shape::Mixed);
    }

    #[test]
    fn effects_that_travel_along_strips_suit_lines_and_loops() {
        assert!(suits("Meteor", true, Shape::Loop));
        assert!(suits("Radar", false, Shape::Loop));
        assert!(!suits("Checker swap", false, Shape::Loop));
        assert!(suits("Left ↔ right", false, Shape::Line { vertical: false }));
        assert!(!suits("Left ↔ right", false, Shape::Line { vertical: true }));
        assert!(!suits("Meteor", true, Shape::Spot));
        assert!(suits("Plasma", false, Shape::Panel) && suits("Radar", false, Shape::Mixed));
    }
}

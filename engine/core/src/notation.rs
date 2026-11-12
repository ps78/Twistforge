//! Move notation: WCA/SiGN for cubes, driven by the definition's [`NotationTable`].
//!
//! The parser knows the *shape* of the notation (layer prefixes, `w`, amounts, primes) but not
//! the letters: those come from the puzzle, so cuboids (M4) reuse this unchanged. Moves keep the
//! name they were written with, so printing gives back what was typed, in canonical spelling.
//!
//! - `R`, `2R` (second layer only), `Rw` or `r` (two layers), `3Rw` or `3r` (three),
//!   `2-4Rw` or `2-4r` (layers 2 to 4), each counted from the named face.
//! - `M E S`: every inner layer, turning like the face named in the table (`L`, `D`, `F`).
//! - `x y z`: the whole puzzle.
//! - Amounts: none, `2`, `'`, `2'`; any number, read modulo the axis order.
//!
//! [`NotationTable`]: crate::definition::NotationTable

use std::fmt;
use std::ops::RangeInclusive;

use crate::compile::CompiledPuzzle;
use crate::definition::{NamedTurn, NotationStyle};
use crate::state::State;

/// Which part of the notation table a move's letter comes from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MoveKind {
    /// A face turn, possibly of several layers.
    Face,
    /// Every inner layer.
    Slice,
    /// The whole puzzle.
    Rotation,
}

/// One move as written: a name, a range of layers counted from the named side, an amount.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Move {
    /// Where the letter is listed.
    pub kind: MoveKind,
    /// The letter, such as `R`.
    pub letter: char,
    /// The first layer, 1 being the named face.
    pub first: u32,
    /// The last layer, at least `first`.
    pub last: u32,
    /// Steps clockwise as seen from the named side, `1..order`.
    pub amount: u32,
}

/// A move as the engine applies it: layers counted from the axis tip, amount in the axis's own
/// direction.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Turn {
    /// The axis.
    pub axis: usize,
    /// The layers, counted from the tip.
    pub layers: RangeInclusive<usize>,
    /// Steps clockwise as seen from the tip, `0..order`.
    pub amount: u32,
}

/// A move sequence that does not parse.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotationError {
    /// The character offset where the problem is.
    pub position: usize,
    /// What is wrong.
    pub message: String,
}

/// `at <position>: <message>`, so the player can find the token that failed.
impl fmt::Display for NotationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "at {}: {}", self.position, self.message)
    }
}

/// Lets a notation error travel as a `dyn Error`.
impl std::error::Error for NotationError {}

/// Counts of a move sequence in the usual metrics.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Metrics {
    /// Half-turn metric (outer block turn metric on big cubes): a block holding an outer layer
    /// is 1, an inner block 2, a rotation 0.
    pub htm: u32,
    /// Quarter-turn metric: as HTM, with each quarter turn counted.
    pub qtm: u32,
    /// Slice-turn metric: every move but rotations is 1.
    pub stm: u32,
    /// Execution-turn metric: every move, rotations included, is 1.
    pub etm: u32,
}

/// Looks a letter up in the puzzle's notation table for faces, slices or rotations.
fn named(puzzle: &CompiledPuzzle, kind: MoveKind, letter: char) -> Option<&NamedTurn> {
    let table = &puzzle.notation;
    let list = match kind {
        MoveKind::Face => &table.faces,
        MoveKind::Slice => &table.slices,
        MoveKind::Rotation => &table.rotations,
    };
    list.iter().find(|t| t.letter == letter)
}

impl Move {
    /// The table entry this move was parsed from: its axis, layers and letter.
    fn names(&self, puzzle: &CompiledPuzzle) -> NamedTurn {
        named(puzzle, self.kind, self.letter)
            .expect("moves are only made from table entries")
            .clone()
    }

    /// The axis this move turns.
    pub fn axis(&self, puzzle: &CompiledPuzzle) -> usize {
        self.names(puzzle).axis
    }

    /// The move as the engine applies it.
    pub fn turn(&self, puzzle: &CompiledPuzzle) -> Turn {
        let names = self.names(puzzle);
        let axis = &puzzle.axes[names.axis];
        let n = axis.layer_count();
        let (first, last) = (self.first as usize, self.last as usize);
        let (layers, amount) = if names.from_tip {
            ((first - 1)..=(last - 1), self.amount)
        } else {
            (
                (n - last)..=(n - first),
                (axis.order - self.amount) % axis.order,
            )
        };
        Turn {
            axis: names.axis,
            layers,
            amount,
        }
    }

    /// The same move turned back.
    pub fn inverse(&self, puzzle: &CompiledPuzzle) -> Self {
        let order = puzzle.axes[self.axis(puzzle)].order;
        Self {
            amount: order - self.amount,
            ..*self
        }
    }

    /// Prints the move in canonical spelling.
    pub fn format(&self, puzzle: &CompiledPuzzle) -> String {
        let axis = &puzzle.axes[self.axis(puzzle)];
        let order = axis.order;
        let mut out = String::new();
        if self.kind == MoveKind::Face && puzzle.notation.style == NotationStyle::Pyraminx {
            // R is all but the base layer, r the tip; anything else names its layers.
            let upper = (self.first, self.last) == (1, axis.layer_count() as u32 - 1);
            let tip = (self.first, self.last) == (1, 1);
            match (self.first, self.last) {
                _ if upper || tip => {}
                (a, b) if a == b => out.push_str(&a.to_string()),
                (a, b) => out.push_str(&format!("{a}-{b}")),
            }
            out.push(if tip && !upper {
                self.letter.to_ascii_lowercase()
            } else {
                self.letter
            });
        } else {
            if self.kind == MoveKind::Face {
                match (self.first, self.last) {
                    (1, 1) | (1, 2) => {}
                    (a, b) if a == b => out.push_str(&a.to_string()),
                    (1, b) => out.push_str(&b.to_string()),
                    (a, b) => out.push_str(&format!("{a}-{b}")),
                }
            }
            out.push(self.letter);
            if self.kind == MoveKind::Face && self.last > self.first {
                out.push('w');
            }
        }
        let (steps, prime) = if self.amount * 2 <= order {
            (self.amount, false)
        } else {
            (order - self.amount, true)
        };
        if steps != 1 {
            out.push_str(&steps.to_string());
        }
        if prime {
            out.push('\'');
        }
        out
    }
}

/// Parses a move sequence. Moves may be separated by spaces or written together (`RUR'U'`).
pub fn parse(puzzle: &CompiledPuzzle, text: &str) -> Result<Vec<Move>, NotationError> {
    let chars: Vec<char> = text.chars().collect();
    let mut moves = Vec::new();
    let mut i = 0;
    let fail = |position: usize, message: String| Err(NotationError { position, message });
    let number = |i: &mut usize| -> Option<u32> {
        let start = *i;
        while *i < chars.len() && chars[*i].is_ascii_digit() {
            *i += 1;
        }
        (*i > start).then(|| {
            chars[start..*i]
                .iter()
                .collect::<String>()
                .parse()
                .unwrap_or(u32::MAX)
        })
    };
    while i < chars.len() {
        if chars[i].is_whitespace() || chars[i] == ',' {
            i += 1;
            continue;
        }
        let start = i;
        let low = number(&mut i);
        let high = if low.is_some() && i < chars.len() && chars[i] == '-' {
            i += 1;
            match number(&mut i) {
                Some(h) => Some(h),
                None => return fail(i, "a layer range needs a second number".into()),
            }
        } else {
            None
        };
        let Some(&letter) = chars.get(i) else {
            return fail(i, "a move needs a letter".into());
        };
        i += 1;
        let upper = letter.to_ascii_uppercase();
        let (kind, letter, wide) = if named(puzzle, MoveKind::Face, letter).is_some() {
            let wide = chars.get(i) == Some(&'w');
            if wide {
                i += 1;
            }
            (MoveKind::Face, letter, wide)
        } else if letter.is_ascii_lowercase()
            && named(puzzle, MoveKind::Rotation, letter).is_none()
            && named(puzzle, MoveKind::Face, upper).is_some()
        {
            (MoveKind::Face, upper, true)
        } else if named(puzzle, MoveKind::Slice, letter).is_some() {
            (MoveKind::Slice, letter, false)
        } else if named(puzzle, MoveKind::Rotation, letter).is_some() {
            (MoveKind::Rotation, letter, false)
        } else {
            return fail(start, format!("unknown move letter {letter:?}"));
        };
        let names = named(puzzle, kind, letter).unwrap();
        let axis = &puzzle.axes[names.axis];
        let n = axis.layer_count() as u32;
        let pyraminx = puzzle.notation.style == NotationStyle::Pyraminx;
        let (first, last) = match (kind, low, high, wide) {
            // WCA Pyraminx: R is every layer but the base, r the tip.
            (MoveKind::Face, None, None, false) if pyraminx => (1, n - 1),
            (MoveKind::Face, None, None, true) if pyraminx => (1, 1),
            (MoveKind::Face, Some(a), None, _) if pyraminx => (a, a),
            (MoveKind::Face, Some(a), Some(b), _) if pyraminx => (a, b),
            (MoveKind::Face, None, None, false) => (1, 1),
            (MoveKind::Face, Some(a), None, false) => (a, a),
            (MoveKind::Face, None, None, true) => (1, 2),
            (MoveKind::Face, Some(b), None, true) => (1, b),
            (MoveKind::Face, Some(a), Some(b), true) => (a, b),
            (MoveKind::Face, Some(_), Some(_), false) => {
                return fail(
                    start,
                    "a layer range needs w (2-3Rw) or a lowercase letter".into(),
                );
            }
            (MoveKind::Slice, None, _, _) => {
                if n < 3 {
                    return fail(start, format!("{letter} needs an inner layer"));
                }
                (2, n - 1)
            }
            (MoveKind::Rotation, None, _, _) => (1, n),
            _ => return fail(start, format!("{letter} takes no layer number")),
        };
        if first == 0 || first > last || last > n {
            return fail(
                start,
                format!("layers {first} to {last} do not exist; there are {n}"),
            );
        }
        // Megaminx scrambles write two fifths as `++` and minus two fifths as `--`.
        let pochmann =
            axis.order >= 5 && matches!(chars.get(i..i + 2), Some(['+', '+'] | ['-', '-']));
        let steps = if pochmann {
            let plus = chars[i] == '+';
            i += 2;
            if plus { 2 } else { axis.order - 2 }
        } else {
            number(&mut i).unwrap_or(1)
        };
        let prime = !pochmann && matches!(chars.get(i), Some('\'') | Some('’'));
        if prime {
            i += 1;
        }
        let steps = steps % axis.order;
        let amount = if prime {
            (axis.order - steps) % axis.order
        } else {
            steps
        };
        if amount == 0 {
            return fail(
                start,
                "that move turns a whole rotation, which does nothing".into(),
            );
        }
        moves.push(Move {
            kind,
            letter,
            first,
            last,
            amount,
        });
    }
    Ok(moves)
}

/// The canonical name of a turn given by its layers (from the tip) and amount: how a turn that
/// was not typed (a drag, a scramble) gets written down. `None` for a turn that does nothing or
/// does not exist.
///
/// Every layer of the axis is a rotation (`x`), every inner layer a slice (`M`), and anything else
/// a face turn counted from whichever end of the axis it touches, else from the nearer end, the
/// tip winning ties: `R`, `Rw`, `3Rw`, `2L`, `2-3Rw`. A puzzle whose table lacks a rotation or
/// slice letter for the axis gets the face-turn form instead.
pub fn name_turn(puzzle: &CompiledPuzzle, turn: &Turn) -> Option<Move> {
    let axis = puzzle.axes.get(turn.axis)?;
    let n = axis.layer_count();
    let (low, high) = (*turn.layers.start(), *turn.layers.end());
    if low > high || high >= n || turn.amount % axis.order == 0 {
        return None;
    }
    let tip_amount = turn.amount % axis.order;
    let entry = |kind: MoveKind, from: &[NamedTurn]| -> Option<(MoveKind, NamedTurn)> {
        from.iter()
            .find(|t| t.axis == turn.axis)
            .map(|t| (kind, t.clone()))
    };
    let table = &puzzle.notation;
    let special = if low == 0 && high == n - 1 {
        entry(MoveKind::Rotation, &table.rotations)
    } else if n >= 3 && low == 1 && high == n - 2 {
        entry(MoveKind::Slice, &table.slices)
    } else {
        None
    };
    let (kind, names, first, last) = match special {
        Some((kind, names)) => {
            let (first, last) = if kind == MoveKind::Rotation {
                (1, n)
            } else {
                (2, n - 1)
            };
            (kind, names, first, last)
        }
        None => {
            // Each face letter of the axis, with the layers counted from its end.
            let counted = |t: &NamedTurn| {
                if t.from_tip {
                    (low + 1, high + 1)
                } else {
                    (n - high, n - low)
                }
            };
            let (names, (first, last)) = table
                .faces
                .iter()
                .filter(|t| t.axis == turn.axis)
                .map(|t| (t.clone(), counted(t)))
                .min_by_key(|(t, (first, _))| (*first, !t.from_tip))?;
            (MoveKind::Face, names, first, last)
        }
    };
    let amount = if names.from_tip {
        tip_amount
    } else {
        axis.order - tip_amount
    };
    Some(Move {
        kind,
        letter: names.letter,
        first: first as u32,
        last: last as u32,
        amount,
    })
}

/// The moves a person reads this puzzle's notation by, one clockwise turn each, for a front end
/// that shows what each name turns: every face letter alone; on an axis of four or more layers
/// also its second layer (`2U`) and its two outer layers (`Uw`), and of six or more its three
/// (`3Uw`, the 3×3×9's regular third); on a Pyraminx, `R` for all but the base as well as the tip
/// `r`; then each slice and each rotation. Listed letter by letter as the table has them, each
/// turn once. The names are the notation's own, so a puzzle whose letters mean other layers (a
/// 3×3×5 cube's `U` is its thin top slice, `Uw` the top third) shows exactly that.
pub fn guide(puzzle: &CompiledPuzzle) -> Vec<Move> {
    let table = &puzzle.notation;
    let mut moves = Vec::new();
    let mut push = |m: Move| {
        let turn = m.turn(puzzle);
        if !moves.iter().any(|o: &Move| o.turn(puzzle) == turn) {
            moves.push(m);
        }
    };
    let layers = |t: &NamedTurn| puzzle.axes[t.axis].layer_count() as u32;
    for t in &table.faces {
        let n = layers(t);
        let face = |first, last| Move {
            kind: MoveKind::Face,
            letter: t.letter,
            first,
            last,
            amount: 1,
        };
        let mut blocks = vec![(1, 1)];
        if table.style == NotationStyle::Pyraminx && n >= 3 {
            blocks.push((1, n - 1));
        }
        if n >= 4 {
            blocks.extend([(2, 2), (1, 2)]);
        }
        if n >= 6 {
            blocks.push((1, 3));
        }
        for (first, last) in blocks {
            push(face(first, last));
        }
    }
    for t in &table.slices {
        let n = layers(t);
        if n >= 3 {
            push(Move {
                kind: MoveKind::Slice,
                letter: t.letter,
                first: 2,
                last: n - 1,
                amount: 1,
            });
        }
    }
    for t in &table.rotations {
        push(Move {
            kind: MoveKind::Rotation,
            letter: t.letter,
            first: 1,
            last: layers(t),
            amount: 1,
        });
    }
    moves
}

/// Prints a move sequence, moves separated by single spaces.
pub fn format(puzzle: &CompiledPuzzle, moves: &[Move]) -> String {
    moves
        .iter()
        .map(|m| m.format(puzzle))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The sequence that undoes `moves`.
pub fn invert(puzzle: &CompiledPuzzle, moves: &[Move]) -> Vec<Move> {
    moves.iter().rev().map(|m| m.inverse(puzzle)).collect()
}

/// Merges moves that can be merged: within a run of moves on one axis (which commute), moves of
/// the same layers add up, and those that add up to nothing disappear. Repeats until nothing
/// changes, since a run that vanishes can bring two others together. Each merged move keeps the
/// name it was first written with.
pub fn simplify(puzzle: &CompiledPuzzle, moves: &[Move]) -> Vec<Move> {
    let mut current = moves.to_vec();
    loop {
        let mut out: Vec<Move> = Vec::with_capacity(current.len());
        let mut i = 0;
        while i < current.len() {
            let axis = current[i].axis(puzzle);
            let order = puzzle.axes[axis].order;
            let mut j = i;
            // (layers, the first move written, total amount along the axis)
            let mut merged: Vec<(RangeInclusive<usize>, Move, u32)> = Vec::new();
            while j < current.len() && current[j].axis(puzzle) == axis {
                let turn = current[j].turn(puzzle);
                match merged
                    .iter_mut()
                    .find(|(layers, _, _)| *layers == turn.layers)
                {
                    Some(entry) => entry.2 = (entry.2 + turn.amount) % order,
                    None => merged.push((turn.layers, current[j], turn.amount)),
                }
                j += 1;
            }
            for (_, first, total) in merged {
                if total == 0 {
                    continue;
                }
                let from_tip = first.names(puzzle).from_tip;
                let amount = if from_tip { total } else { order - total };
                out.push(Move { amount, ..first });
            }
            i = j;
        }
        if out.len() == current.len() {
            return out;
        }
        current = out;
    }
}

/// Counts a move sequence in every metric.
pub fn metrics(puzzle: &CompiledPuzzle, moves: &[Move]) -> Metrics {
    let mut m = Metrics::default();
    for mv in moves {
        let turn = mv.turn(puzzle);
        let axis = &puzzle.axes[turn.axis];
        let n = axis.layer_count();
        m.etm += 1;
        let whole = *turn.layers.start() == 0 && *turn.layers.end() == n - 1;
        if whole {
            continue;
        }
        m.stm += 1;
        let outer = *turn.layers.start() == 0 || *turn.layers.end() == n - 1;
        let blocks = if outer { 1 } else { 2 };
        let quarters = turn.amount.min(axis.order - turn.amount);
        m.htm += blocks;
        m.qtm += blocks * quarters;
    }
    m
}

/// Applies a move sequence to a state.
pub fn apply(puzzle: &CompiledPuzzle, state: &mut State, moves: &[Move]) {
    for m in moves {
        let turn = m.turn(puzzle);
        state.apply_turn(puzzle, turn.axis, turn.layers, turn.amount);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::Appearance;
    use crate::compile::compile;
    use crate::cube::cube;
    use crate::state::SolvedLooks;

    /// The compiled `n`×`n`×`n` cube.
    fn puzzle(n: u32) -> CompiledPuzzle {
        compile(&cube(n).unwrap()).unwrap()
    }

    /// Parses and prints again: the canonical spelling of `text`.
    fn roundtrip(p: &CompiledPuzzle, text: &str) -> String {
        format(p, &parse(p, text).unwrap())
    }

    #[test]
    fn parses_and_prints_sign() {
        let p = puzzle(5);
        assert_eq!(roundtrip(&p, "R U' 2Rw2 3-4u"), "R U' Rw2 3-4Uw");
        assert_eq!(roundtrip(&p, "RUR'U'"), "R U R' U'");
        assert_eq!(
            roundtrip(&p, "r 3r' 2L M2 x y' z2 R3 R5 F2'"),
            "Rw 3Rw' 2L M2 x y' z2 R' R F2"
        );
    }

    #[test]
    fn rejects_what_does_not_exist() {
        let p = puzzle(3);
        for bad in ["Q", "4R", "2-3R", "2M", "R4", "0R", "2-"] {
            assert!(parse(&p, bad).is_err(), "{bad}");
        }
        assert!(parse(&puzzle(2), "M").is_err());
    }

    #[test]
    fn the_sexy_move_has_order_six() {
        let p = puzzle(3);
        let a = Appearance::plain(&p);
        let solved = SolvedLooks::new(&p, &a);
        let sexy = parse(&p, "R U R' U'").unwrap();
        let mut s = State::solved(&p);
        for k in 1..=6 {
            apply(&p, &mut s, &sexy);
            assert_eq!(solved.is_solved(&s, &p, &a), k == 6, "after {k}");
        }
    }

    #[test]
    fn an_inverse_undoes_and_slices_agree_with_faces() {
        let p = puzzle(4);
        let a = Appearance::plain(&p);
        let solved = SolvedLooks::new(&p, &a);
        let alg = parse(&p, "R 2U' 3Fw2 L' M x Bw D2 E S'").unwrap();
        let mut s = State::solved(&p);
        apply(&p, &mut s, &alg);
        apply(&p, &mut s, &invert(&p, &alg));
        assert_eq!(s, State::solved(&p));
        // M is L-wise on every inner layer: R L' x' == M up to nothing.
        let mut m = State::solved(&p);
        apply(&p, &mut m, &parse(&p, "M").unwrap());
        let mut faces = State::solved(&p);
        apply(&p, &mut faces, &parse(&p, "R L' x'").unwrap());
        assert_eq!(m, faces);
        assert!(!solved.is_solved(&m, &p, &a));
    }

    #[test]
    fn every_turn_has_a_name_that_reads_back_as_itself() {
        for n in 2..=7 {
            let p = puzzle(n);
            let n = n as usize;
            for axis in 0..p.axes.len() {
                for low in 0..n {
                    for high in low..n {
                        for amount in 1..4 {
                            let turn = Turn {
                                axis,
                                layers: low..=high,
                                amount,
                            };
                            let named = name_turn(&p, &turn).unwrap();
                            assert_eq!(named.turn(&p), turn);
                            let text = named.format(&p);
                            let read = parse(&p, &text).unwrap();
                            assert_eq!(read.len(), 1, "{text}");
                            assert_eq!(read[0].turn(&p), turn, "{text}");
                        }
                    }
                }
            }
        }
        let p = puzzle(5);
        let name = |axis, layers, amount| {
            name_turn(
                &p,
                &Turn {
                    axis,
                    layers,
                    amount,
                },
            )
            .unwrap()
            .format(&p)
        };
        assert_eq!(name(0, 0..=0, 1), "R");
        assert_eq!(name(0, 4..=4, 1), "L'");
        assert_eq!(name(0, 3..=4, 2), "Lw2");
        assert_eq!(name(0, 1..=1, 3), "2R'");
        assert_eq!(name(0, 3..=3, 1), "2L'");
        assert_eq!(name(0, 2..=2, 1), "3R");
        assert_eq!(name(0, 1..=3, 1), "M'");
        assert_eq!(name(1, 0..=4, 1), "y");
        assert_eq!(name(2, 1..=2, 1), "2-3Fw");
        assert!(
            name_turn(
                &p,
                &Turn {
                    axis: 0,
                    layers: 0..=0,
                    amount: 4
                }
            )
            .is_none()
        );
        assert!(
            name_turn(
                &p,
                &Turn {
                    axis: 3,
                    layers: 0..=0,
                    amount: 1
                }
            )
            .is_none()
        );
    }

    #[test]
    fn simplify_merges_and_cancels() {
        let p = puzzle(3);
        let s = |t: &str| format(&p, &simplify(&p, &parse(&p, t).unwrap()));
        assert_eq!(s("R R"), "R2");
        assert_eq!(s("R R'"), "");
        assert_eq!(s("R L R"), "R2 L");
        assert_eq!(s("U R R' U"), "U2");
        assert_eq!(s("F R U U' R' F'"), "");
        assert_eq!(s("x R x'"), "R");
    }

    #[test]
    fn metrics_count_slices_and_rotations_their_way() {
        let p = puzzle(3);
        let m = metrics(&p, &parse(&p, "R U2 M' x").unwrap());
        assert_eq!(
            m,
            Metrics {
                htm: 4,
                qtm: 5,
                stm: 3,
                etm: 4
            }
        );
        let p5 = puzzle(5);
        let m = metrics(&p5, &parse(&p5, "Rw2 2R").unwrap());
        assert_eq!(
            m,
            Metrics {
                htm: 3,
                qtm: 4,
                stm: 2,
                etm: 2
            }
        );
    }
}

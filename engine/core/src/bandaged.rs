//! Bandaged cubes: a 3×3×3 with groups of pieces fused together.
//!
//! A fused group moves as one, so a turn that would split it is blocked, and which turns are
//! possible depends on where the groups are. That makes a bandaged cube a jamming puzzle
//! ([`crate::jam`]) even though its turns are symmetries of the cube: the definition is the
//! 3×3×3's, with `jamming` set and the groups listed in `bandages`. Groups are written as
//! positions by their face letters (`UFL+UF`, `BL+L+B` for an edge fused with its two centres),
//! read here into points inside the pieces' cells.

use crate::definition::PuzzleDefinition;
use crate::geometry::Vec3;

/// The bandaged cubes on offer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BandagedModel {
    /// The owner's cube: the `UFR` corner free, the `BL` edge fused with the `L` and `B`
    /// centres, every other piece fused to one neighbour, so that at home only `U`, `F` and `R`
    /// turn (fusing [6] of the shape-graph spike, docs/m4-plan.md).
    OneFreeCorner,
}

/// The groups of [`BandagedModel::OneFreeCorner`].
const ONE_FREE_CORNER: [&str; 12] = [
    "BL+L+B", "BR+R", "DB+D", "DBL+DL", "DBR+DR", "DF+F", "DFL+FL", "DFR+FR", "UBL+UB", "UBR+UR",
    "UFL+UF", "UL+U",
];

/// The centre of the 3×3×3 piece at a position named by its face letters (`UFR`, `UF`, `U`):
/// a third of the cube's side per letter, away from the middle.
fn position(name: &str) -> Result<Vec3, String> {
    let mut at = [0.0f64; 3];
    let mut seen = [false; 3];
    for letter in name.chars() {
        let (axis, sign) = match letter {
            'R' => (0, 1.0),
            'L' => (0, -1.0),
            'U' => (1, 1.0),
            'D' => (1, -1.0),
            'F' => (2, 1.0),
            'B' => (2, -1.0),
            _ => return Err(format!("`{name}`: `{letter}` is no face")),
        };
        if seen[axis] {
            return Err(format!("`{name}` names two opposite or equal faces"));
        }
        seen[axis] = true;
        at[axis] = sign * 2.0 / 3.0;
    }
    if name.is_empty() {
        return Err("an empty position".into());
    }
    Ok(Vec3::new(at[0], at[1], at[2]))
}

/// A bandaged 3×3×3 named `name`, with `groups` fused, each written as positions joined by `+`
/// (`UFL+UF`). Pieces in no group stay free. The compiler checks that the positions are pieces
/// and that none is fused twice.
pub fn bandaged_cube(name: &str, groups: &[&str]) -> Result<PuzzleDefinition, String> {
    let mut definition = crate::cube::cube(3)?;
    definition.name = name.to_owned();
    definition.jamming = true;
    // Slices often turn where no face can: a scramble needs them to get anywhere.
    definition.scramble_blocks = crate::definition::ScrambleBlocks::EveryLayer;
    definition.bandages = groups
        .iter()
        .map(|g| g.split('+').map(position).collect::<Result<Vec<_>, _>>())
        .collect::<Result<_, _>>()?;
    Ok(definition)
}

/// One of the bandaged cubes on offer.
pub fn bandaged(model: BandagedModel) -> PuzzleDefinition {
    match model {
        BandagedModel::OneFreeCorner => {
            bandaged_cube("Bandaged 3×3×3 · one free corner", &ONE_FREE_CORNER)
                .expect("the model's groups are valid positions")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_are_read_from_face_letters() {
        assert_eq!(
            position("UFR").unwrap(),
            Vec3::new(2.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0)
        );
        assert_eq!(position("L").unwrap(), Vec3::new(-2.0 / 3.0, 0.0, 0.0));
        assert!(position("UD").is_err());
        assert!(position("UX").is_err());
        assert!(position("").is_err());
    }
}

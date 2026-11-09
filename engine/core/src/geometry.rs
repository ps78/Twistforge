//! Points, planes, convex polygons and rotations in 3D.
//!
//! The geometry compiler needs very little: clip a convex polygon by a half-space, measure it, and
//! rotate points about an axis through the origin. All of it is `f64` with explicit tolerances, so
//! a decision such as "these two points are the same sticker" is made in one place, against one
//! number, rather than by floating-point luck.

use std::ops::{Add, Mul, Neg, Sub};

/// Two points closer than this are the same point.
pub const POINT_TOLERANCE: f64 = 1e-6;

/// A polygon with less area than this is empty: a cut grazed a face instead of crossing it.
pub const AREA_TOLERANCE: f64 = 1e-9;

/// How far inside a half-space a point must be to count as inside. Points closer to the plane
/// than this are kept, so a polygon lying in a cut plane survives on both sides and is then
/// discarded by its area instead.
const SIDE_TOLERANCE: f64 = 1e-12;

/// A point or direction in space.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Vec3 {
    /// The x coordinate.
    pub x: f64,
    /// The y coordinate.
    pub y: f64,
    /// The z coordinate.
    pub z: f64,
}

impl Vec3 {
    /// A vector from its coordinates.
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    /// The dot product.
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// The cross product, right-handed.
    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    /// The Euclidean length.
    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    /// The same direction with length one. A zero vector stays zero.
    pub fn normalized(self) -> Self {
        let length = self.length();
        if length == 0.0 {
            self
        } else {
            self * (1.0 / length)
        }
    }

    /// The distance to another point.
    pub fn distance(self, other: Self) -> f64 {
        (self - other).length()
    }

    /// Whether two points are the same within [`POINT_TOLERANCE`].
    pub fn close_to(self, other: Self) -> bool {
        self.distance(other) < POINT_TOLERANCE
    }

    /// Some unit vector perpendicular to this one, for building a frame around an axis.
    pub fn any_perpendicular(self) -> Self {
        // Cross with the coordinate axis least aligned with self, so the result is never tiny.
        let a = Self::new(self.x.abs(), self.y.abs(), self.z.abs());
        let helper = if a.x <= a.y && a.x <= a.z {
            Self::new(1.0, 0.0, 0.0)
        } else if a.y <= a.z {
            Self::new(0.0, 1.0, 0.0)
        } else {
            Self::new(0.0, 0.0, 1.0)
        };
        self.cross(helper).normalized()
    }
}

/// Componentwise sum.
impl Add for Vec3 {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

/// Componentwise difference.
impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

/// Scaling by a number.
impl Mul<f64> for Vec3 {
    type Output = Self;
    fn mul(self, factor: f64) -> Self {
        Self::new(self.x * factor, self.y * factor, self.z * factor)
    }
}

/// The opposite vector.
impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// The plane `normal · p = offset`, with `normal` of length one. Its *inside* is
/// `normal · p <= offset`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Plane {
    /// The unit normal, pointing outwards.
    pub normal: Vec3,
    /// The signed distance of the plane from the origin along `normal`.
    pub offset: f64,
}

impl Plane {
    /// A plane from any non-zero normal and an offset measured along the *normalised* normal.
    pub fn new(normal: Vec3, offset: f64) -> Self {
        Self {
            normal: normal.normalized(),
            offset,
        }
    }

    /// How far `point` lies outside the plane (negative inside).
    pub fn signed_distance(&self, point: Vec3) -> f64 {
        self.normal.dot(point) - self.offset
    }
}

/// A rotation about an axis through the origin, as a 3×3 matrix (rows).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rotation {
    rows: [Vec3; 3],
}

impl Rotation {
    /// The rotation by `angle` radians about `axis`, counter-clockwise when looking from the tip
    /// of `axis` towards the origin (the right-hand rule).
    pub fn about(axis: Vec3, angle: f64) -> Self {
        let Vec3 { x, y, z } = axis.normalized();
        let (s, c) = angle.sin_cos();
        let t = 1.0 - c;
        Self {
            rows: [
                Vec3::new(t * x * x + c, t * x * y - s * z, t * x * z + s * y),
                Vec3::new(t * x * y + s * z, t * y * y + c, t * y * z - s * x),
                Vec3::new(t * x * z - s * y, t * y * z + s * x, t * z * z + c),
            ],
        }
    }

    /// The image of a point or direction.
    pub fn apply(&self, v: Vec3) -> Vec3 {
        Vec3::new(
            self.rows[0].dot(v),
            self.rows[1].dot(v),
            self.rows[2].dot(v),
        )
    }
}

/// The signed angle in radians from `from` to `to`, both perpendicular to `axis`, counter-clockwise
/// about `axis` (right-hand rule). In `(-π, π]`.
pub fn signed_angle(from: Vec3, to: Vec3, axis: Vec3) -> f64 {
    let sine = from.cross(to).dot(axis.normalized());
    let cosine = from.dot(to);
    sine.atan2(cosine)
}

/// A convex polygon in space, its vertices in order.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Polygon {
    /// The vertices, in order around the polygon.
    pub vertices: Vec<Vec3>,
}

impl Polygon {
    /// A square of the given half-size centred on the projection of the origin onto `plane`,
    /// lying in that plane, its vertices counter-clockwise seen from outside. Clipping this by the
    /// other faces of a solid gives that face's polygon, as long as `half_size` exceeds the solid.
    pub fn square_in(plane: &Plane, half_size: f64) -> Self {
        let centre = plane.normal * plane.offset;
        let u = plane.normal.any_perpendicular();
        let v = plane.normal.cross(u);
        let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
        Self {
            vertices: corners
                .iter()
                .map(|&(a, b)| centre + u * (a * half_size) + v * (b * half_size))
                .collect(),
        }
    }

    /// The part of this polygon inside `plane` (Sutherland–Hodgman for one plane). Convex in,
    /// convex out; possibly empty.
    pub fn clip(&self, plane: &Plane) -> Self {
        let n = self.vertices.len();
        let mut out = Vec::with_capacity(n + 1);
        for i in 0..n {
            let current = self.vertices[i];
            let next = self.vertices[(i + 1) % n];
            let dc = plane.signed_distance(current);
            let dn = plane.signed_distance(next);
            let current_in = dc <= SIDE_TOLERANCE;
            let next_in = dn <= SIDE_TOLERANCE;
            if current_in {
                out.push(current);
            }
            if current_in != next_in {
                let t = dc / (dc - dn);
                out.push(current + (next - current) * t);
            }
        }
        Self { vertices: out }
    }

    /// The vector area: its direction is the polygon's normal (by the vertex order), its length
    /// the area.
    pub fn vector_area(&self) -> Vec3 {
        let n = self.vertices.len();
        if n < 3 {
            return Vec3::default();
        }
        let origin = self.vertices[0];
        let mut sum = Vec3::default();
        for i in 1..n - 1 {
            sum = sum + (self.vertices[i] - origin).cross(self.vertices[i + 1] - origin);
        }
        sum * 0.5
    }

    /// The area.
    pub fn area(&self) -> f64 {
        self.vector_area().length()
    }

    /// Whether the polygon has less area than [`AREA_TOLERANCE`].
    pub fn is_empty(&self) -> bool {
        self.area() < AREA_TOLERANCE
    }

    /// The area-weighted centre.
    pub fn centroid(&self) -> Vec3 {
        let n = self.vertices.len();
        if n == 0 {
            return Vec3::default();
        }
        let origin = self.vertices[0];
        let mut weighted = Vec3::default();
        let mut total = 0.0;
        for i in 1..n.saturating_sub(1) {
            let a = self.vertices[i];
            let b = self.vertices[i + 1];
            let area = (a - origin).cross(b - origin).length();
            weighted = weighted + (origin + a + b) * (area / 3.0);
            total += area;
        }
        if total == 0.0 {
            let sum = self
                .vertices
                .iter()
                .fold(Vec3::default(), |acc, &v| acc + v);
            return sum * (1.0 / n as f64);
        }
        weighted * (1.0 / total)
    }

    /// The same polygon with vertices that coincide (within tolerance) merged, so a clip that
    /// passed exactly through a vertex leaves no duplicate behind.
    pub fn deduplicated(&self) -> Self {
        let mut out: Vec<Vec3> = Vec::with_capacity(self.vertices.len());
        for &v in &self.vertices {
            if out.last().is_none_or(|&last| !last.close_to(v)) {
                out.push(v);
            }
        }
        while out.len() > 1 && out[0].close_to(out[out.len() - 1]) {
            out.pop();
        }
        Self { vertices: out }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    #[test]
    fn a_quarter_turn_about_z_sends_x_to_y() {
        let r = Rotation::about(Vec3::new(0.0, 0.0, 1.0), FRAC_PI_2);
        assert!(
            r.apply(Vec3::new(1.0, 0.0, 0.0))
                .close_to(Vec3::new(0.0, 1.0, 0.0))
        );
    }

    #[test]
    fn clipping_a_square_halves_it() {
        let face = Plane::new(Vec3::new(0.0, 0.0, 1.0), 1.0);
        let square = Polygon::square_in(&face, 1.0);
        assert!((square.area() - 4.0).abs() < 1e-12);
        let half = square.clip(&Plane::new(Vec3::new(1.0, 0.0, 0.0), 0.0));
        assert!((half.area() - 2.0).abs() < 1e-12);
        assert!(half.centroid().close_to(Vec3::new(-0.5, 0.0, 1.0)));
        // The vertex order follows the outward normal.
        assert!(square.vector_area().z > 0.0);
    }

    #[test]
    fn a_plane_through_an_edge_leaves_nothing_on_the_far_side() {
        let face = Plane::new(Vec3::new(0.0, 0.0, 1.0), 1.0);
        let square = Polygon::square_in(&face, 1.0);
        let sliver = square.clip(&Plane::new(Vec3::new(-1.0, 0.0, 0.0), -1.0));
        assert!(sliver.is_empty());
    }

    #[test]
    fn signed_angles_follow_the_right_hand_rule() {
        let z = Vec3::new(0.0, 0.0, 1.0);
        let a = signed_angle(Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), z);
        assert!((a - FRAC_PI_2).abs() < 1e-12);
    }
}

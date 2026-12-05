//! Triangle meshes and the primitive shapes PolarCAD can build.
//! Units are millimetres, Z points up, and every primitive sits on Z = 0.

use super::text::TextFont;
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Mesh {
    pub positions: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
}

impl Mesh {
    fn vertex(&mut self, p: Vec3) -> u32 {
        self.positions.push(p);
        (self.positions.len() - 1) as u32
    }

    fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.triangles.push([a, b, c]);
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.tri(a, b, c);
        self.tri(a, c, d);
    }

    pub fn transformed(&self, m: &Mat4) -> Mesh {
        let flip = m.determinant() < 0.0;
        Mesh {
            positions: self.positions.iter().map(|p| m.transform_point3(*p)).collect(),
            triangles: if flip {
                self.triangles.iter().map(|t| [t[0], t[2], t[1]]).collect()
            } else {
                self.triangles.clone()
            },
        }
    }

    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let first = *self.positions.first()?;
        Some(self.positions.iter().fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))))
    }

    pub fn append(&mut self, other: &Mesh) {
        let base = self.positions.len() as u32;
        self.positions.extend_from_slice(&other.positions);
        self.triangles
            .extend(other.triangles.iter().map(|t| [t[0] + base, t[1] + base, t[2] + base]));
    }

    pub fn tri_points(&self, t: &[u32; 3]) -> [Vec3; 3] {
        [
            self.positions[t[0] as usize],
            self.positions[t[1] as usize],
            self.positions[t[2] as usize],
        ]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Shape {
    Box { size: Vec3, radius: f32 },
    Cylinder { radius: f32, height: f32, segments: u32 },
    Cone { bottom: f32, top: f32, height: f32, segments: u32 },
    Sphere { radius: f32, segments: u32 },
    Torus { major: f32, minor: f32, segments: u32 },
    Wedge { size: Vec3 },
    Tube { outer: f32, inner: f32, height: f32, segments: u32 },
    Text { text: String, height: f32, depth: f32, spacing: f32, font: TextFont },
    Imported { mesh: ImportedMesh },
}

/// Imported meshes are stored as plain arrays so projects stay readable JSON.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ImportedMesh {
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShapeKind {
    Box,
    Cylinder,
    Cone,
    Sphere,
    Torus,
    Wedge,
    Tube,
    Text,
}

impl ShapeKind {
    pub const ALL: [ShapeKind; 8] = [
        ShapeKind::Box,
        ShapeKind::Cylinder,
        ShapeKind::Sphere,
        ShapeKind::Cone,
        ShapeKind::Torus,
        ShapeKind::Wedge,
        ShapeKind::Tube,
        ShapeKind::Text,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ShapeKind::Box => "Box",
            ShapeKind::Cylinder => "Cylinder",
            ShapeKind::Cone => "Cone",
            ShapeKind::Sphere => "Sphere",
            ShapeKind::Torus => "Ring",
            ShapeKind::Wedge => "Wedge",
            ShapeKind::Tube => "Tube",
            ShapeKind::Text => "Text",
        }
    }

    pub fn default_shape(self) -> Shape {
        match self {
            ShapeKind::Box => Shape::Box { size: Vec3::splat(20.0), radius: 0.0 },
            ShapeKind::Cylinder => Shape::Cylinder { radius: 10.0, height: 20.0, segments: 64 },
            ShapeKind::Cone => Shape::Cone { bottom: 10.0, top: 0.0, height: 20.0, segments: 64 },
            ShapeKind::Sphere => Shape::Sphere { radius: 10.0, segments: 48 },
            ShapeKind::Torus => Shape::Torus { major: 12.0, minor: 4.0, segments: 64 },
            ShapeKind::Wedge => Shape::Wedge { size: Vec3::new(20.0, 20.0, 20.0) },
            ShapeKind::Tube => Shape::Tube { outer: 10.0, inner: 7.0, height: 20.0, segments: 64 },
            ShapeKind::Text => Shape::Text {
                text: "Hello".into(),
                height: 10.0,
                depth: 3.0,
                spacing: 0.5,
                font: TextFont::Rounded,
            },
        }
    }
}

impl Shape {
    pub fn label(&self) -> &'static str {
        match self {
            Shape::Box { .. } => "Box",
            Shape::Cylinder { .. } => "Cylinder",
            Shape::Cone { .. } => "Cone",
            Shape::Sphere { .. } => "Sphere",
            Shape::Torus { .. } => "Ring",
            Shape::Wedge { .. } => "Wedge",
            Shape::Tube { .. } => "Tube",
            Shape::Text { .. } => "Text",
            Shape::Imported { .. } => "Imported mesh",
        }
    }

    pub fn mesh(&self) -> Mesh {
        match self {
            Shape::Box { size, radius } => {
                if *radius > 0.01 {
                    rounded_box(*size, *radius, 8)
                } else {
                    cuboid(*size)
                }
            }
            Shape::Cylinder { radius, height, segments } => frustum(*radius, *radius, *height, *segments),
            Shape::Cone { bottom, top, height, segments } => frustum(*bottom, *top, *height, *segments),
            Shape::Sphere { radius, segments } => sphere(*radius, *segments),
            Shape::Torus { major, minor, segments } => torus(*major, *minor, *segments),
            Shape::Wedge { size } => wedge(*size),
            Shape::Tube { outer, inner, height, segments } => tube(*outer, *inner, *height, *segments),
            Shape::Text { text, height, depth, spacing, font } => super::text::mesh(text, *height, *depth, *spacing, *font),
            Shape::Imported { mesh } => Mesh {
                positions: mesh.positions.iter().map(|p| Vec3::from_array(*p)).collect(),
                triangles: mesh.triangles.clone(),
            },
        }
    }
}

pub fn cuboid(size: Vec3) -> Mesh {
    let h = Vec3::new(size.x / 2.0, size.y / 2.0, 0.0);
    let mut m = Mesh::default();
    let p = |x: f32, y: f32, z: f32| Vec3::new(x * h.x, y * h.y, z * size.z);
    let faces = [
        [p(-1., -1., 0.), p(-1., 1., 0.), p(1., 1., 0.), p(1., -1., 0.)], // bottom
        [p(-1., -1., 1.), p(1., -1., 1.), p(1., 1., 1.), p(-1., 1., 1.)], // top
        [p(-1., -1., 0.), p(1., -1., 0.), p(1., -1., 1.), p(-1., -1., 1.)], // front
        [p(1., 1., 0.), p(-1., 1., 0.), p(-1., 1., 1.), p(1., 1., 1.)],   // back
        [p(-1., 1., 0.), p(-1., -1., 0.), p(-1., -1., 1.), p(-1., 1., 1.)], // left
        [p(1., -1., 0.), p(1., 1., 0.), p(1., 1., 1.), p(1., -1., 1.)],   // right
    ];
    for f in faces {
        let i = f.map(|v| m.vertex(v));
        m.quad(i[0], i[1], i[2], i[3]);
    }
    m
}

/// A box with every edge rounded. It is a sphere cut into eight corner
/// patches that are pushed apart, so the faces between them stay flat.
pub fn rounded_box(size: Vec3, radius: f32, steps: u32) -> Mesh {
    let r = radius.min(size.x / 2.0).min(size.y / 2.0).min(size.z / 2.0).max(0.0);
    let inner = Vec3::new(size.x / 2.0 - r, size.y / 2.0 - r, size.z / 2.0 - r);
    let steps = steps.max(1) as usize;
    let quadrant_sign = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
    let mut m = Mesh::default();
    let mut grid: Vec<Vec<u32>> = Vec::new();
    for half in 0..2 {
        let sz = if half == 0 { 1.0 } else { -1.0 };
        for i in 0..=steps {
            let theta = PI / 2.0 * (half as f32 + i as f32 / steps as f32);
            let mut row = Vec::new();
            for (q, (sx, sy)) in quadrant_sign.iter().enumerate() {
                for j in 0..=steps {
                    let phi = PI / 2.0 * (q as f32 + j as f32 / steps as f32);
                    // Snap the poles so each quadrant's pole collapses to one point.
                    let (st, ct) = match (half, i) {
                        (0, 0) => (0.0, 1.0),
                        (1, i) if i == steps => (0.0, -1.0),
                        _ => theta.sin_cos(),
                    };
                    let n = Vec3::new(st * phi.cos(), st * phi.sin(), ct);
                    let off = Vec3::new(sx * inner.x, sy * inner.y, sz * inner.z + size.z / 2.0);
                    row.push(m.vertex(n * r + off));
                }
            }
            grid.push(row);
        }
    }
    let cols = grid[0].len();
    for r in 0..grid.len() - 1 {
        for c in 0..cols {
            let c2 = (c + 1) % cols;
            m.quad(grid[r][c], grid[r + 1][c], grid[r + 1][c2], grid[r][c2]);
        }
    }
    let corner = |row: &Vec<u32>, q: usize| row[q * (steps + 1)];
    let top = &grid[0];
    let (a, b, c, d) = (corner(top, 0), corner(top, 1), corner(top, 2), corner(top, 3));
    m.quad(a, b, c, d);
    let bottom = &grid[grid.len() - 1];
    let (a, b, c, d) = (corner(bottom, 0), corner(bottom, 1), corner(bottom, 2), corner(bottom, 3));
    m.quad(a, d, c, b);
    m
}

pub fn frustum(bottom: f32, top: f32, height: f32, segments: u32) -> Mesh {
    let n = segments.max(3);
    let mut m = Mesh::default();
    let c0 = m.vertex(Vec3::ZERO);
    let c1 = m.vertex(Vec3::new(0.0, 0.0, height));
    let ring = |r: f32, z: f32, m: &mut Mesh| -> Vec<u32> {
        (0..n)
            .map(|i| {
                let a = TAU * i as f32 / n as f32;
                m.vertex(Vec3::new(r * a.cos(), r * a.sin(), z))
            })
            .collect()
    };
    let b = ring(bottom, 0.0, &mut m);
    let t = ring(top.max(0.0), height, &mut m);
    for i in 0..n as usize {
        let j = (i + 1) % n as usize;
        m.tri(c0, b[j], b[i]);
        if top > 0.0 {
            m.tri(c1, t[i], t[j]);
            m.quad(b[i], b[j], t[j], t[i]);
        } else {
            m.tri(b[i], b[j], c1);
        }
    }
    m
}

pub fn tube(outer: f32, inner: f32, height: f32, segments: u32) -> Mesh {
    let n = segments.max(3) as usize;
    let inner = inner.clamp(0.0, outer - 0.1);
    let mut m = Mesh::default();
    let mut ring = |r: f32, z: f32| -> Vec<u32> {
        (0..n)
            .map(|i| {
                let a = TAU * i as f32 / n as f32;
                m.vertex(Vec3::new(r * a.cos(), r * a.sin(), z))
            })
            .collect()
    };
    let ob = ring(outer, 0.0);
    let ot = ring(outer, height);
    let ib = ring(inner, 0.0);
    let it = ring(inner, height);
    for i in 0..n {
        let j = (i + 1) % n;
        m.quad(ob[i], ob[j], ot[j], ot[i]);
        m.quad(ib[j], ib[i], it[i], it[j]);
        m.quad(ot[i], ot[j], it[j], it[i]);
        m.quad(ob[j], ob[i], ib[i], ib[j]);
    }
    m
}

pub fn sphere(radius: f32, segments: u32) -> Mesh {
    let segs = segments.max(8);
    let rings = (segs / 2).max(4);
    let mut m = Mesh::default();
    let top = m.vertex(Vec3::new(0.0, 0.0, radius * 2.0));
    let mut rows = Vec::new();
    for i in 1..rings {
        let theta = PI * i as f32 / rings as f32;
        rows.push(
            (0..segs)
                .map(|j| {
                    let phi = TAU * j as f32 / segs as f32;
                    m.vertex(Vec3::new(
                        radius * theta.sin() * phi.cos(),
                        radius * theta.sin() * phi.sin(),
                        radius + radius * theta.cos(),
                    ))
                })
                .collect::<Vec<_>>(),
        );
    }
    let bottom = m.vertex(Vec3::ZERO);
    let s = segs as usize;
    for j in 0..s {
        let k = (j + 1) % s;
        m.tri(top, rows[0][j], rows[0][k]);
        m.tri(bottom, rows[rows.len() - 1][k], rows[rows.len() - 1][j]);
    }
    for r in 0..rows.len() - 1 {
        for j in 0..s {
            let k = (j + 1) % s;
            m.quad(rows[r][j], rows[r + 1][j], rows[r + 1][k], rows[r][k]);
        }
    }
    m
}

pub fn torus(major: f32, minor: f32, segments: u32) -> Mesh {
    let n = segments.max(8) as usize;
    let k = (segments / 2).max(6) as usize;
    let mut m = Mesh::default();
    let mut grid = vec![vec![0u32; k]; n];
    for (i, row) in grid.iter_mut().enumerate() {
        let u = TAU * i as f32 / n as f32;
        for (j, cell) in row.iter_mut().enumerate() {
            let v = TAU * j as f32 / k as f32;
            let r = major + minor * v.cos();
            *cell = m.vertex(Vec3::new(r * u.cos(), r * u.sin(), minor + minor * v.sin()));
        }
    }
    for i in 0..n {
        let i2 = (i + 1) % n;
        for j in 0..k {
            let j2 = (j + 1) % k;
            m.quad(grid[i][j], grid[i2][j], grid[i2][j2], grid[i][j2]);
        }
    }
    m
}

pub fn wedge(size: Vec3) -> Mesh {
    let (x, y, z) = (size.x / 2.0, size.y / 2.0, size.z);
    let mut m = Mesh::default();
    let v = [
        Vec3::new(-x, -y, 0.0),
        Vec3::new(x, -y, 0.0),
        Vec3::new(x, y, 0.0),
        Vec3::new(-x, y, 0.0),
        Vec3::new(-x, y, z),
        Vec3::new(x, y, z),
    ]
    .map(|p| m.vertex(p));
    m.quad(v[0], v[3], v[2], v[1]); // bottom
    m.quad(v[3], v[4], v[5], v[2]); // back
    m.quad(v[0], v[1], v[5], v[4]); // slope
    m.tri(v[0], v[4], v[3]); // left
    m.tri(v[1], v[2], v[5]); // right
    m
}

// ---------------------------------------------------------------- STL

pub fn parse_stl(bytes: &[u8]) -> Result<Mesh, String> {
    let looks_ascii = bytes.starts_with(b"solid") && std::str::from_utf8(&bytes[..bytes.len().min(1024)]).map(|s| s.contains("facet")).unwrap_or(false);
    if looks_ascii {
        return parse_ascii_stl(std::str::from_utf8(bytes).map_err(|e| e.to_string())?);
    }
    if bytes.len() < 84 {
        return Err("File is too short to be an STL".into());
    }
    let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    if bytes.len() < 84 + count * 50 {
        return Err("STL file is cut off".into());
    }
    let mut m = Mesh::default();
    let f = |o: usize| f32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    for i in 0..count {
        let base = 84 + i * 50 + 12;
        let ids = [0, 1, 2].map(|k| {
            let o = base + k * 12;
            m.vertex(Vec3::new(f(o), f(o + 4), f(o + 8)))
        });
        m.tri(ids[0], ids[1], ids[2]);
    }
    Ok(weld(m))
}

fn parse_ascii_stl(text: &str) -> Result<Mesh, String> {
    let mut m = Mesh::default();
    let mut pending = Vec::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if parts.next() == Some("vertex") {
            let v: Vec<f32> = parts.filter_map(|s| s.parse().ok()).collect();
            if v.len() != 3 {
                return Err("Bad vertex line in STL".into());
            }
            pending.push(m.vertex(Vec3::new(v[0], v[1], v[2])));
            if pending.len() == 3 {
                m.tri(pending[0], pending[1], pending[2]);
                pending.clear();
            }
        }
    }
    if m.triangles.is_empty() {
        return Err("No triangles found in STL".into());
    }
    Ok(weld(m))
}

/// Merge identical vertices so imported meshes are smaller and export cleanly.
pub fn weld(m: Mesh) -> Mesh {
    use std::collections::HashMap;
    let mut map: HashMap<[u32; 3], u32> = HashMap::new();
    let mut out = Mesh::default();
    let mut remap = Vec::with_capacity(m.positions.len());
    for p in &m.positions {
        // Adding 0.0 turns -0.0 into 0.0 so both weld together.
        let key = [(p.x + 0.0).to_bits(), (p.y + 0.0).to_bits(), (p.z + 0.0).to_bits()];
        let id = *map.entry(key).or_insert_with(|| {
            out.positions.push(*p);
            (out.positions.len() - 1) as u32
        });
        remap.push(id);
    }
    out.triangles = m
        .triangles
        .iter()
        .map(|t| t.map(|i| remap[i as usize]))
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
        .collect();
    out
}

pub fn write_stl(mesh: &Mesh) -> Vec<u8> {
    let mut out = Vec::with_capacity(84 + mesh.triangles.len() * 50);
    let mut header = [0u8; 80];
    let label = b"PolarCAD binary STL";
    header[..label.len()].copy_from_slice(label);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(mesh.triangles.len() as u32).to_le_bytes());
    for t in &mesh.triangles {
        let [a, b, c] = mesh.tri_points(t);
        let n = (b - a).cross(c - a).normalize_or_zero();
        for v in [n, a, b, c] {
            for k in v.to_array() {
                out.extend_from_slice(&k.to_le_bytes());
            }
        }
        out.extend_from_slice(&[0, 0]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every edge of a closed mesh is shared by exactly two triangles going
    /// opposite ways. Slicers need that to print a shape.
    fn assert_watertight(m: &Mesh, what: &str) {
        use std::collections::HashMap;
        let welded = weld(m.clone());
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        for t in &welded.triangles {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *edges.entry((a, b)).or_default() += 1;
            }
        }
        for ((a, b), n) in &edges {
            assert_eq!(*n, 1, "{what}: edge used twice in the same direction");
            assert!(edges.contains_key(&(*b, *a)), "{what}: open edge {a}-{b}");
        }
    }

    #[test]
    fn primitives_are_closed() {
        for kind in ShapeKind::ALL {
            assert_watertight(&kind.default_shape().mesh(), kind.label());
        }
        assert_watertight(&rounded_box(Vec3::new(30.0, 20.0, 10.0), 3.0, 6), "rounded box");
    }

    /// Positive volume means the triangles face outward, as slicers expect.
    #[test]
    fn primitives_face_outward() {
        let volume = |m: &Mesh| -> f32 {
            m.triangles.iter().map(|t| {
                let [a, b, c] = m.tri_points(t);
                a.dot(b.cross(c)) / 6.0
            }).sum()
        };
        for kind in ShapeKind::ALL {
            assert!(volume(&kind.default_shape().mesh()) > 0.0, "{kind:?} is inside out");
        }
        let rb = rounded_box(Vec3::new(30.0, 20.0, 10.0), 3.0, 6);
        assert!(volume(&rb) > 0.0, "rounded box is inside out");
        let exact = volume(&cuboid(Vec3::new(10.0, 20.0, 30.0)));
        assert!((exact - 6000.0).abs() < 0.01);
    }

    #[test]
    fn primitives_sit_on_plate() {
        for kind in ShapeKind::ALL {
            let (lo, _) = kind.default_shape().mesh().bounds().unwrap();
            assert!(lo.z.abs() < 1e-4, "{kind:?} starts at z={}", lo.z);
        }
    }

    #[test]
    fn stl_roundtrip() {
        let m = cuboid(Vec3::new(10.0, 20.0, 30.0));
        let parsed = parse_stl(&write_stl(&m)).unwrap();
        assert_eq!(parsed.triangles.len(), m.triangles.len());
        assert_eq!(parsed.positions.len(), 8);
    }
}

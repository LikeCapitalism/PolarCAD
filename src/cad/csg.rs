//! Solid boolean operations with BSP trees, after Evan Wallace's csg.js.
//! Used to cut holes out of shapes.

use super::mesh::Mesh;
use glam::Vec3;

const EPS: f32 = 1e-4;

#[derive(Clone, Copy, Debug)]
struct Plane {
    normal: Vec3,
    w: f32,
}

impl Plane {
    fn from_points(a: Vec3, b: Vec3, c: Vec3) -> Option<Self> {
        let n = (b - a).cross(c - a);
        let len = n.length();
        if len < 1e-9 {
            return None;
        }
        let normal = n / len;
        Some(Plane { normal, w: normal.dot(a) })
    }

    fn flip(&mut self) {
        self.normal = -self.normal;
        self.w = -self.w;
    }

    /// Sort `poly` into the four lists, cutting it in two if it spans the plane.
    fn split(
        &self,
        poly: Polygon,
        coplanar_front: &mut Vec<Polygon>,
        coplanar_back: &mut Vec<Polygon>,
        front: &mut Vec<Polygon>,
        back: &mut Vec<Polygon>,
    ) {
        const COPLANAR: u8 = 0;
        const FRONT: u8 = 1;
        const BACK: u8 = 2;
        const SPANNING: u8 = 3;
        let mut kind = 0u8;
        let types: Vec<u8> = poly
            .vertices
            .iter()
            .map(|v| {
                let t = self.normal.dot(*v) - self.w;
                let ty = if t < -EPS {
                    BACK
                } else if t > EPS {
                    FRONT
                } else {
                    COPLANAR
                };
                kind |= ty;
                ty
            })
            .collect();
        match kind {
            COPLANAR => {
                if self.normal.dot(poly.plane.normal) > 0.0 {
                    coplanar_front.push(poly);
                } else {
                    coplanar_back.push(poly);
                }
            }
            FRONT => front.push(poly),
            BACK => back.push(poly),
            _ => {
                let _ = SPANNING;
                let n = poly.vertices.len();
                let mut f = Vec::new();
                let mut b = Vec::new();
                for i in 0..n {
                    let j = (i + 1) % n;
                    let (ti, tj) = (types[i], types[j]);
                    let (vi, vj) = (poly.vertices[i], poly.vertices[j]);
                    if ti != BACK {
                        f.push(vi);
                    }
                    if ti != FRONT {
                        b.push(vi);
                    }
                    if (ti | tj) == SPANNING {
                        let t = (self.w - self.normal.dot(vi)) / self.normal.dot(vj - vi);
                        let v = vi.lerp(vj, t);
                        f.push(v);
                        b.push(v);
                    }
                }
                if f.len() >= 3 {
                    front.push(Polygon { vertices: f, plane: poly.plane });
                }
                if b.len() >= 3 {
                    back.push(Polygon { vertices: b, plane: poly.plane });
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Polygon {
    vertices: Vec<Vec3>,
    plane: Plane,
}

impl Polygon {
    fn flip(&mut self) {
        self.vertices.reverse();
        self.plane.flip();
    }
}

#[derive(Default)]
struct Node {
    plane: Option<Plane>,
    front: Option<Box<Node>>,
    back: Option<Box<Node>>,
    polygons: Vec<Polygon>,
}

impl Node {
    fn new(polys: Vec<Polygon>) -> Self {
        let mut n = Node::default();
        n.build(polys);
        n
    }

    fn invert(&mut self) {
        for p in &mut self.polygons {
            p.flip();
        }
        if let Some(pl) = &mut self.plane {
            pl.flip();
        }
        if let Some(f) = &mut self.front {
            f.invert();
        }
        if let Some(b) = &mut self.back {
            b.invert();
        }
        std::mem::swap(&mut self.front, &mut self.back);
    }

    /// Remove the parts of `polys` that are inside this solid.
    fn clip_polygons(&self, polys: Vec<Polygon>) -> Vec<Polygon> {
        let Some(plane) = self.plane else { return polys };
        let mut front = Vec::new();
        let mut back = Vec::new();
        for p in polys {
            let (mut cf, mut cb) = (Vec::new(), Vec::new());
            plane.split(p, &mut cf, &mut cb, &mut front, &mut back);
            front.extend(cf);
            back.extend(cb);
        }
        let mut front = match &self.front {
            Some(f) => f.clip_polygons(front),
            None => front,
        };
        let back = match &self.back {
            Some(b) => b.clip_polygons(back),
            None => Vec::new(),
        };
        front.extend(back);
        front
    }

    fn clip_to(&mut self, other: &Node) {
        self.polygons = other.clip_polygons(std::mem::take(&mut self.polygons));
        if let Some(f) = &mut self.front {
            f.clip_to(other);
        }
        if let Some(b) = &mut self.back {
            b.clip_to(other);
        }
    }

    fn all_polygons(&self, out: &mut Vec<Polygon>) {
        out.extend(self.polygons.iter().cloned());
        if let Some(f) = &self.front {
            f.all_polygons(out);
        }
        if let Some(b) = &self.back {
            b.all_polygons(out);
        }
    }

    fn build(&mut self, polys: Vec<Polygon>) {
        if polys.is_empty() {
            return;
        }
        let plane = *self.plane.get_or_insert(polys[0].plane);
        let mut front = Vec::new();
        let mut back = Vec::new();
        for p in polys {
            let (mut cf, mut cb) = (Vec::new(), Vec::new());
            plane.split(p, &mut cf, &mut cb, &mut front, &mut back);
            self.polygons.extend(cf);
            self.polygons.extend(cb);
        }
        if !front.is_empty() {
            self.front.get_or_insert_with(Default::default).build(front);
        }
        if !back.is_empty() {
            self.back.get_or_insert_with(Default::default).build(back);
        }
    }
}

fn to_polygons(m: &Mesh) -> Vec<Polygon> {
    m.triangles
        .iter()
        .filter_map(|t| {
            let [a, b, c] = m.tri_points(t);
            Plane::from_points(a, b, c).map(|plane| Polygon { vertices: vec![a, b, c], plane })
        })
        .collect()
}

fn to_mesh(polys: Vec<Polygon>) -> Mesh {
    let mut m = Mesh::default();
    for p in polys {
        let base = m.positions.len() as u32;
        m.positions.extend_from_slice(&p.vertices);
        for i in 1..p.vertices.len() as u32 - 1 {
            m.triangles.push([base, base + i, base + i + 1]);
        }
    }
    fix_t_junctions(weld_close(m))
}

/// Merge vertices closer than 0.1 µm. Cut points computed from two sides
/// of the same edge can differ in the last float bits.
fn weld_close(m: Mesh) -> Mesh {
    use std::collections::HashMap;
    const TOL: f32 = 1e-4;
    let cell = |p: Vec3| {
        let q = |v: f32| (v / (TOL * 4.0)).floor() as i64;
        (q(p.x), q(p.y), q(p.z))
    };
    let mut grid: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::new();
    let mut out = Mesh::default();
    let mut remap = Vec::with_capacity(m.positions.len());
    for p in &m.positions {
        let (cx, cy, cz) = cell(*p);
        let mut found = None;
        'search: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = grid.get(&(cx + dx, cy + dy, cz + dz)) {
                        for &i in list {
                            if out.positions[i as usize].distance(*p) < TOL {
                                found = Some(i);
                                break 'search;
                            }
                        }
                    }
                }
            }
        }
        let id = found.unwrap_or_else(|| {
            out.positions.push(*p);
            let id = (out.positions.len() - 1) as u32;
            grid.entry((cx, cy, cz)).or_default().push(id);
            id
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

/// Splitting faces leaves vertices sitting in the middle of a neighbour's
/// edge. Split those neighbours too, so every edge is shared and the mesh
/// is closed again.
fn fix_t_junctions(mut m: Mesh) -> Mesh {
    use std::collections::{HashMap, HashSet};
    for _ in 0..8 {
        let mut edges: HashSet<(u32, u32)> = HashSet::new();
        for t in &m.triangles {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                edges.insert((a, b));
            }
        }
        let open = |a: u32, b: u32| !edges.contains(&(b, a));
        if !edges.iter().any(|(a, b)| open(*a, *b)) {
            break;
        }
        // Any vertex may sit on an open edge, so check them all.
        let mut on_open: Vec<u32> = (0..m.positions.len() as u32).collect();
        on_open.sort_by(|a, b| m.positions[*a as usize].x.total_cmp(&m.positions[*b as usize].x));
        let xs: Vec<f32> = on_open.iter().map(|i| m.positions[*i as usize].x).collect();

        let mut splits: HashMap<usize, (usize, Vec<(f32, u32)>)> = HashMap::new();
        for (ti, t) in m.triangles.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if !open(a, b) {
                    continue;
                }
                let (pa, pb) = (m.positions[a as usize], m.positions[b as usize]);
                let (lo, hi) = (pa.x.min(pb.x) - 1e-3, pa.x.max(pb.x) + 1e-3);
                let start = xs.partition_point(|x| *x < lo);
                let ab = pb - pa;
                let len2 = ab.length_squared();
                if len2 < 1e-12 {
                    continue;
                }
                let mut hits = Vec::new();
                for (j, &x) in xs.iter().enumerate().skip(start) {
                    if x > hi {
                        break;
                    }
                    let v = on_open[j];
                    if v == a || v == b {
                        continue;
                    }
                    let p = m.positions[v as usize];
                    let s = (p - pa).dot(ab) / len2;
                    if s <= 1e-4 || s >= 1.0 - 1e-4 {
                        continue;
                    }
                    if (pa + ab * s).distance_squared(p) < 1e-6 {
                        hits.push((s, v));
                    }
                }
                if !hits.is_empty() {
                    hits.sort_by(|x, y| x.0.total_cmp(&y.0));
                    splits.insert(ti, (k, hits));
                    break; // one edge per triangle per pass
                }
            }
        }
        if splits.is_empty() {
            break;
        }
        let mut tris = Vec::with_capacity(m.triangles.len() + splits.len() * 2);
        for (ti, t) in m.triangles.iter().enumerate() {
            match splits.get(&ti) {
                None => tris.push(*t),
                Some((k, hits)) => {
                    let (a, b, c) = (t[*k], t[(k + 1) % 3], t[(k + 2) % 3]);
                    let mut prev = a;
                    for (_, v) in hits {
                        tris.push([prev, *v, c]);
                        prev = *v;
                    }
                    tris.push([prev, b, c]);
                }
            }
        }
        m.triangles = tris;
    }
    m
}

/// `a` with every part of `b` taken away.
fn subtract_now(a: &Mesh, b: &Mesh) -> Mesh {
    let mut a = Node::new(to_polygons(a));
    let mut b = Node::new(to_polygons(b));
    a.invert();
    a.clip_to(&b);
    b.clip_to(&a);
    b.invert();
    b.clip_to(&a);
    b.invert();
    let mut bp = Vec::new();
    b.all_polygons(&mut bp);
    a.build(bp);
    a.invert();
    let mut out = Vec::new();
    a.all_polygons(&mut out);
    to_mesh(out)
}

/// `solid` minus each of `holes`. BSP trees recurse deeply on big meshes,
/// so the work runs on a thread with a large stack.
pub fn subtract_all(solid: &Mesh, holes: &[Mesh]) -> Mesh {
    if holes.is_empty() {
        return solid.clone();
    }
    let solid = solid.clone();
    let holes = holes.to_vec();
    std::thread::Builder::new()
        .name("csg".into())
        .stack_size(256 * 1024 * 1024)
        .spawn(move || holes.iter().fold(solid, |acc, h| subtract_now(&acc, h)))
        .expect("spawn csg thread")
        .join()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cad::mesh::{cuboid, frustum};

    fn volume(m: &Mesh) -> f32 {
        m.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = m.tri_points(t);
                a.dot(b.cross(c)) / 6.0
            })
            .sum()
    }

    #[test]
    fn box_minus_box_has_the_right_volume() {
        let a = cuboid(Vec3::new(20.0, 20.0, 20.0));
        // A 10 mm cube sunk into the top centre removes 10 x 10 x 5.
        let mut b = cuboid(Vec3::new(10.0, 10.0, 10.0));
        for p in &mut b.positions {
            p.z += 15.0;
        }
        let out = subtract_all(&a, &[b]);
        assert!((volume(&out) - (8000.0 - 500.0)).abs() < 1.0, "volume {}", volume(&out));
    }

    #[test]
    fn hole_through_box() {
        let a = cuboid(Vec3::new(20.0, 20.0, 10.0));
        let mut c = frustum(3.0, 3.0, 20.0, 32);
        for p in &mut c.positions {
            p.z -= 5.0;
        }
        let out = subtract_all(&a, &[c.clone()]);
        let cyl_area = {
            let ring: f32 = (0..32)
                .map(|i| {
                    let a0 = i as f32 / 32.0 * std::f32::consts::TAU;
                    let a1 = (i + 1) as f32 / 32.0 * std::f32::consts::TAU;
                    9.0 * (a1 - a0).sin() / 2.0
                })
                .sum();
            ring
        };
        let expected = 4000.0 - cyl_area * 10.0;
        assert!((volume(&out) - expected).abs() < 1.0, "volume {} vs {expected}", volume(&out));
    }

    #[test]
    fn hole_outside_changes_nothing() {
        let a = cuboid(Vec3::new(10.0, 10.0, 10.0));
        let mut b = cuboid(Vec3::new(5.0, 5.0, 5.0));
        for p in &mut b.positions {
            p.x += 50.0;
        }
        let out = subtract_all(&a, &[b]);
        assert!((volume(&out) - 1000.0).abs() < 0.01);
    }
}

#[cfg(test)]
mod closed {
    use super::*;
    use crate::cad::mesh::ShapeKind;
    use std::collections::HashMap;

    fn open_edges(m: &Mesh) -> usize {
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        for t in &m.triangles {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *edges.entry((a, b)).or_default() += 1;
            }
        }
        edges.keys().filter(|(a, b)| !edges.contains_key(&(*b, *a))).count()
    }

    /// Cut results must be closed so slicers accept them without repairs.
    #[test]
    fn cuts_are_watertight() {
        for (a, b) in [(ShapeKind::Sphere, ShapeKind::Cylinder), (ShapeKind::Box, ShapeKind::Text), (ShapeKind::Torus, ShapeKind::Box)] {
            let sa = a.default_shape().mesh();
            let mut sb = b.default_shape().mesh();
            for p in &mut sb.positions {
                p.x += 6.0;
                p.z += 4.0;
            }
            let out = subtract_all(&sa, &[sb]);
            assert!(!out.triangles.is_empty());
            assert_eq!(open_edges(&out), 0, "{a:?} minus {b:?} has open edges");
        }
    }
}

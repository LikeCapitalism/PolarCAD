//! A PolarCAD project: the objects on the plate and their history.

use super::mesh::{Mesh, Shape};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Transform {
    pub position: Vec3,
    /// Degrees around X, Y and Z, applied in that order.
    pub rotation: Vec3,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self { position: Vec3::ZERO, rotation: Vec3::ZERO, scale: Vec3::ONE }
    }
}

impl Transform {
    pub fn matrix(&self) -> Mat4 {
        let r = self.rotation * (std::f32::consts::PI / 180.0);
        Mat4::from_scale_rotation_translation(
            self.scale,
            Quat::from_euler(EulerRot::ZYX, r.z, r.y, r.x),
            self.position,
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Object {
    pub id: u64,
    pub name: String,
    pub shape: Shape,
    pub transform: Transform,
    pub color: [u8; 3],
    #[serde(default = "yes")]
    pub visible: bool,
    /// Holes cut into every solid they overlap instead of printing.
    #[serde(default)]
    pub hole: bool,
}

fn yes() -> bool {
    true
}

impl Object {
    pub fn world_mesh(&self) -> Mesh {
        self.shape.mesh().transformed(&self.transform.matrix())
    }
}

/// Friendly filament-like colours for new objects.
pub const COLORS: [[u8; 3]; 10] = [
    [0x00, 0x7A, 0xFF],
    [0xFF, 0x95, 0x00],
    [0x34, 0xC7, 0x59],
    [0xFF, 0x2D, 0x55],
    [0xAF, 0x52, 0xDE],
    [0x30, 0xB0, 0xC7],
    [0xFF, 0xCC, 0x00],
    [0xF2, 0xF2, 0xF7],
    [0x3A, 0x3A, 0x3C],
    [0xFF, 0x3B, 0x30],
];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Document {
    pub objects: Vec<Object>,
    pub next_id: u64,
}

impl Document {
    pub fn add(&mut self, name: String, shape: Shape, position: Vec3) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        let color = COLORS[(id as usize - 1) % COLORS.len()];
        self.objects.push(Object {
            id,
            name,
            shape,
            transform: Transform { position, ..Default::default() },
            color,
            visible: true,
            hole: false,
        });
        id
    }

    pub fn get(&self, id: u64) -> Option<&Object> {
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Object> {
        self.objects.iter_mut().find(|o| o.id == id)
    }

    pub fn remove(&mut self, id: u64) {
        self.objects.retain(|o| o.id != id);
    }

    pub fn duplicate(&mut self, id: u64) -> Option<u64> {
        let mut copy = self.get(id)?.clone();
        self.next_id += 1;
        copy.id = self.next_id;
        copy.name = format!("{} copy", copy.name);
        copy.transform.position += Vec3::new(10.0, 10.0, 0.0);
        let new_id = copy.id;
        self.objects.push(copy);
        Some(new_id)
    }

    /// Lift or lower an object so its lowest point touches the plate.
    pub fn drop_to_plate(&mut self, id: u64) {
        if let Some(obj) = self.get_mut(id) {
            if let Some((lo, _)) = obj.world_mesh().bounds() {
                obj.transform.position.z -= lo.z;
            }
        }
    }

    /// One mesh with every visible object, for exporting.
    pub fn merged_mesh(&self) -> Mesh {
        let mut out = Mesh::default();
        for o in self.printable() {
            out.append(&self.solid_mesh(o));
        }
        out
    }

    /// Visible objects that end up in the print (everything but holes).
    pub fn printable(&self) -> impl Iterator<Item = &Object> {
        self.objects.iter().filter(|o| o.visible && !o.hole)
    }

    pub fn holes(&self) -> Vec<&Object> {
        self.objects.iter().filter(|o| o.visible && o.hole).collect()
    }

    /// The object in world space with every overlapping hole cut out.
    pub fn solid_mesh(&self, obj: &Object) -> Mesh {
        let mesh = obj.world_mesh();
        if obj.hole {
            return mesh;
        }
        let Some((lo, hi)) = mesh.bounds() else { return mesh };
        let cutters: Vec<Mesh> = self
            .holes()
            .into_iter()
            .map(|h| h.world_mesh())
            .filter(|h| match h.bounds() {
                Some((hl, hh)) => hl.cmple(hi).all() && hh.cmpge(lo).all(),
                None => false,
            })
            .collect();
        super::csg::subtract_all(&mesh, &cutters)
    }

    pub fn unique_name(&self, base: &str) -> String {
        let taken = |n: &str| self.objects.iter().any(|o| o.name == n);
        if !taken(base) {
            return base.to_owned();
        }
        (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap()
    }
}

/// Snapshot undo. Shapes are small, so copying the document is simple and safe.
#[derive(Default)]
pub struct History {
    undo: Vec<Document>,
    redo: Vec<Document>,
}

impl History {
    pub fn record(&mut self, before: &Document) {
        if self.undo.last() == Some(before) {
            return;
        }
        self.undo.push(before.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self, doc: &mut Document) -> bool {
        match self.undo.pop() {
            Some(prev) => {
                self.redo.push(std::mem::replace(doc, prev));
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self, doc: &mut Document) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(doc, next));
                true
            }
            None => false,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

/// What gets written to a .polarcad file.
#[derive(Serialize, Deserialize)]
pub struct ProjectFile {
    pub format: String,
    pub version: u32,
    pub document: Document,
}

impl ProjectFile {
    pub fn new(document: Document) -> Self {
        Self { format: "polarcad".into(), version: 1, document }
    }
}

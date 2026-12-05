//! Turns text into a solid, printable mesh: glyph outlines from the font,
//! filled with triangles for the top and bottom, and walls in between.

use super::mesh::Mesh;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

/// Which font a text object uses. The two Nunito weights ship with the
/// app; any font installed on the computer can be picked as well.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextFont {
    #[default]
    Rounded,
    RoundedLight,
    System { name: String, path: String, index: u32 },
}

const NUNITO_BOLD: &[u8] = include_bytes!("../../assets/fonts/Nunito-800.ttf");
const NUNITO_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Nunito-400.ttf");

impl TextFont {
    pub fn label(&self) -> String {
        match self {
            TextFont::Rounded => "Nunito Bold".into(),
            TextFont::RoundedLight => "Nunito Regular".into(),
            TextFont::System { name, .. } => name.clone(),
        }
    }

    /// Run `f` with the parsed font. A system font that is missing on this
    /// computer falls back to the built-in bold font.
    fn with_face<R>(&self, f: impl Fn(&ttf_parser::Face) -> R) -> Option<R> {
        let builtin = |data: &[u8]| ttf_parser::Face::parse(data, 0).ok().map(|face| f(&face));
        match self {
            TextFont::Rounded => builtin(NUNITO_BOLD),
            TextFont::RoundedLight => builtin(NUNITO_REGULAR),
            TextFont::System { path, index, .. } => match font_file(path) {
                Some(data) => match ttf_parser::Face::parse(&data, *index) {
                    Ok(face) => Some(f(&face)),
                    Err(_) => builtin(NUNITO_BOLD),
                },
                None => builtin(NUNITO_BOLD),
            },
        }
    }
}

type FontCache = Mutex<HashMap<String, Option<Arc<Vec<u8>>>>>;

/// Font files stay in memory once read, since text is re-meshed often.
fn font_file(path: &str) -> Option<Arc<Vec<u8>>> {
    static CACHE: OnceLock<FontCache> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(hit) = cache.lock().unwrap().get(path) {
        return hit.clone();
    }
    let data = std::fs::read(path).ok().map(Arc::new);
    cache.lock().unwrap().insert(path.to_owned(), data.clone());
    data
}

#[derive(Clone, Debug)]
pub struct SystemFont {
    pub name: String,
    pub path: String,
    pub index: u32,
}

impl SystemFont {
    pub fn to_text_font(&self) -> TextFont {
        TextFont::System { name: self.name.clone(), path: self.path.clone(), index: self.index }
    }
}

/// Fonts installed on this computer. The first call starts a scan in the
/// background and returns None until it is done.
pub fn system_fonts() -> Option<Arc<Vec<SystemFont>>> {
    static LIST: OnceLock<Mutex<Option<Arc<Vec<SystemFont>>>>> = OnceLock::new();
    static STARTED: OnceLock<()> = OnceLock::new();
    let list = LIST.get_or_init(Default::default);
    STARTED.get_or_init(|| {
        std::thread::spawn(|| {
            let found = Arc::new(scan_fonts());
            *LIST.get().unwrap().lock().unwrap() = Some(found);
        });
    });
    list.lock().unwrap().clone()
}

fn font_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    {
        dirs.push("/System/Library/Fonts".into());
        dirs.push("/Library/Fonts".into());
        if let Some(h) = &home {
            dirs.push(h.join("Library/Fonts"));
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(w) = std::env::var_os("WINDIR") {
            dirs.push(PathBuf::from(w).join("Fonts"));
        }
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(l).join("Microsoft/Windows/Fonts"));
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        dirs.push("/usr/share/fonts".into());
        dirs.push("/usr/local/share/fonts".into());
        if let Some(h) = &home {
            dirs.push(h.join(".local/share/fonts"));
            dirs.push(h.join(".fonts"));
        }
    }
    let _ = &home;
    dirs
}

fn scan_fonts() -> Vec<SystemFont> {
    let mut files = Vec::new();
    let mut stack = font_dirs();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else if matches!(
                path.extension().and_then(|x| x.to_str()).map(|x| x.to_ascii_lowercase()).as_deref(),
                Some("ttf" | "otf" | "ttc" | "otc")
            ) {
                files.push(path);
            }
        }
    }
    let mut out: Vec<SystemFont> = Vec::new();
    for path in files {
        let Ok(data) = std::fs::read(&path) else { continue };
        let count = ttf_parser::fonts_in_collection(&data).unwrap_or(1);
        for index in 0..count {
            let Ok(face) = ttf_parser::Face::parse(&data, index) else { continue };
            // Only fonts with real outlines can become 3D letters.
            let Some(glyph) = face.glyph_index('A') else { continue };
            if face.outline_glyph(glyph, &mut NullOutline).is_none() {
                continue;
            }
            let Some(name) = font_name(&face) else { continue };
            if name.starts_with('.') {
                continue; // hidden system fonts
            }
            out.push(SystemFont { name, path: path.to_string_lossy().into_owned(), index });
        }
    }
    out.sort_by_key(|f| f.name.to_lowercase());
    out.dedup_by(|a, b| a.name == b.name);
    out
}

fn font_name(face: &ttf_parser::Face) -> Option<String> {
    let find = |id: u16| {
        face.names()
            .into_iter()
            .filter(|n| n.name_id == id && n.is_unicode())
            .find_map(|n| n.to_string())
            .filter(|s| !s.trim().is_empty())
    };
    find(ttf_parser::name_id::FULL_NAME).or_else(|| find(ttf_parser::name_id::FAMILY))
}

struct NullOutline;

impl ttf_parser::OutlineBuilder for NullOutline {
    fn move_to(&mut self, _: f32, _: f32) {}
    fn line_to(&mut self, _: f32, _: f32) {}
    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
    fn close(&mut self) {}
}

/// Collects glyph outlines as flattened polygons.
struct Outline {
    contours: Vec<Vec<Vec2>>,
    current: Vec<Vec2>,
    offset: Vec2,
    scale: f32,
    steps: usize,
}

impl Outline {
    fn pt(&self, x: f32, y: f32) -> Vec2 {
        Vec2::new(x, y) * self.scale + self.offset
    }
    fn last(&self) -> Vec2 {
        *self.current.last().unwrap_or(&Vec2::ZERO)
    }
    fn finish(&mut self) {
        let mut c = std::mem::take(&mut self.current);
        if c.len() > 1 && c.first().unwrap().distance(*c.last().unwrap()) < 1e-6 {
            c.pop();
        }
        // Drop points that sit on top of each other; they break triangulation.
        c.dedup_by(|a, b| a.distance(*b) < 1e-5);
        if c.len() >= 3 {
            self.contours.push(c);
        }
    }
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.finish();
        let p = self.pt(x, y);
        self.current.push(p);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.current.push(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, c, b) = (self.last(), self.pt(x1, y1), self.pt(x, y));
        for i in 1..=self.steps {
            let t = i as f32 / self.steps as f32;
            let u = 1.0 - t;
            self.current.push(a * u * u + c * 2.0 * u * t + b * t * t);
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, c1, c2, b) = (self.last(), self.pt(x1, y1), self.pt(x2, y2), self.pt(x, y));
        for i in 1..=self.steps {
            let t = i as f32 / self.steps as f32;
            let u = 1.0 - t;
            self.current.push(a * u * u * u + c1 * 3.0 * u * u * t + c2 * 3.0 * u * t * t + b * t * t * t);
        }
    }
    fn close(&mut self) {
        self.finish();
    }
}

fn signed_area(c: &[Vec2]) -> f32 {
    let mut a = 0.0;
    for i in 0..c.len() {
        let p = c[i];
        let q = c[(i + 1) % c.len()];
        a += p.x * q.y - q.x * p.y;
    }
    a / 2.0
}

fn contains(poly: &[Vec2], p: Vec2) -> bool {
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// 2D outlines of `text`, `height` mm tall (capital letters), centred on
/// the origin. Lines are split on newlines.
pub fn outlines(text: &str, height: f32, spacing: f32, font: &TextFont) -> Vec<Vec<Vec2>> {
    font.with_face(|face| layout(face, text, height, spacing)).unwrap_or_default()
}

fn layout(face: &ttf_parser::Face, text: &str, height: f32, spacing: f32) -> Vec<Vec<Vec2>> {
    let cap = face.capital_height().map(|v| v as f32).unwrap_or(face.units_per_em() as f32 * 0.7);
    let scale = height / cap;
    let line_h = (face.ascender() - face.descender() + face.line_gap()) as f32 * scale;
    let mut out = Outline { contours: Vec::new(), current: Vec::new(), offset: Vec2::ZERO, scale, steps: 6 };
    let lines: Vec<&str> = text.lines().collect();
    let mut widths = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let mut x = 0.0;
        let start = out.contours.len();
        for ch in line.chars() {
            let Some(id) = face.glyph_index(ch) else {
                x += face.units_per_em() as f32 * 0.5 * scale;
                continue;
            };
            out.offset = Vec2::new(x, -(row as f32) * line_h);
            face.outline_glyph(id, &mut out);
            out.finish();
            x += face.glyph_hor_advance(id).unwrap_or(0) as f32 * scale + spacing;
        }
        let width = (x - spacing).max(0.0);
        widths.push(width);
        // Centre each line on its own.
        for c in &mut out.contours[start..] {
            for p in c.iter_mut() {
                p.x -= width / 2.0;
            }
        }
    }
    // Centre the block vertically.
    let mut lo = f32::MAX;
    let mut hi = f32::MIN;
    for p in out.contours.iter().flatten() {
        lo = lo.min(p.y);
        hi = hi.max(p.y);
    }
    if lo <= hi {
        let mid = (lo + hi) / 2.0;
        for p in out.contours.iter_mut().flatten() {
            p.y -= mid;
        }
    }
    out.contours
}

/// Solid text standing on Z = 0, `depth` mm thick.
pub fn mesh(text: &str, height: f32, depth: f32, spacing: f32, font: &TextFont) -> Mesh {
    let contours = outlines(text, height, spacing, font);
    let n = contours.len();
    // Fonts wind outlines one way and holes the other. The biggest contour
    // is always an outline, so its direction tells us which is which.
    // (Nesting alone is not enough: the tail of a Q overlaps its ring.)
    let areas: Vec<f32> = contours.iter().map(|c| signed_area(c)).collect();
    let outer_sign = areas
        .iter()
        .copied()
        .max_by(|a, b| a.abs().total_cmp(&b.abs()))
        .map(f32::signum)
        .unwrap_or(1.0);
    let is_hole: Vec<bool> = areas.iter().map(|a| a.signum() != outer_sign).collect();
    // Each hole belongs to the smallest outline around it.
    let owner: Vec<Option<usize>> = (0..n)
        .map(|h| {
            if !is_hole[h] {
                return None;
            }
            (0..n)
                .filter(|&o| !is_hole[o] && contains(&contours[o], contours[h][0]))
                .min_by(|a, b| areas[*a].abs().total_cmp(&areas[*b].abs()))
        })
        .collect();

    let mut m = Mesh::default();
    let add_vertex = |m: &mut Mesh, p: Vec2, z: f32| {
        m.positions.push(Vec3::new(p.x, p.y, z));
        (m.positions.len() - 1) as u32
    };

    for (i, outer) in contours.iter().enumerate() {
        if is_hole[i] {
            continue;
        }
        let holes: Vec<usize> = (0..n).filter(|&j| owner[j] == Some(i)).collect();
        let mut rings: Vec<Vec<Vec2>> = Vec::new();
        let mut ccw = outer.clone();
        if signed_area(&ccw) < 0.0 {
            ccw.reverse();
        }
        rings.push(ccw);
        for &h in &holes {
            let mut cw = contours[h].clone();
            if signed_area(&cw) > 0.0 {
                cw.reverse();
            }
            rings.push(cw);
        }

        let mut flat = Vec::new();
        let mut hole_starts = Vec::new();
        for (k, ring) in rings.iter().enumerate() {
            if k > 0 {
                hole_starts.push(flat.len() / 2);
            }
            for p in ring {
                flat.push(p.x as f64);
                flat.push(p.y as f64);
            }
        }
        let Ok(tris) = earcutr::earcut(&flat, &hole_starts, 2) else { continue };
        let pts: Vec<Vec2> = rings.iter().flatten().copied().collect();
        let bottom: Vec<u32> = pts.iter().map(|p| add_vertex(&mut m, *p, 0.0)).collect();
        let top: Vec<u32> = pts.iter().map(|p| add_vertex(&mut m, *p, depth)).collect();
        for t in tris.chunks(3) {
            let (a, b, c) = (t[0], t[1], t[2]);
            let ccw = (pts[b] - pts[a]).perp_dot(pts[c] - pts[a]) > 0.0;
            let (b, c) = if ccw { (b, c) } else { (c, b) };
            m.triangles.push([top[a], top[b], top[c]]);
            m.triangles.push([bottom[a], bottom[c], bottom[b]]);
        }
        // Walls. Outer rings run counter-clockwise and holes clockwise, so
        // the same winding faces outward for both.
        let mut base = 0;
        for ring in &rings {
            let len = ring.len();
            for k in 0..len {
                let a = base + k;
                let b = base + (k + 1) % len;
                m.triangles.push([bottom[a], bottom[b], top[b]]);
                m.triangles.push([bottom[a], top[b], top[a]]);
            }
            base += len;
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_has_holes_and_size() {
        let m = mesh("A8", 10.0, 2.0, 0.0, &TextFont::Rounded);
        assert!(!m.triangles.is_empty());
        let (lo, hi) = m.bounds().unwrap();
        assert!((hi.z - 2.0).abs() < 1e-4 && lo.z.abs() < 1e-4);
        // Capital letters are about as tall as asked.
        assert!((hi.y - lo.y - 10.0).abs() < 1.5, "height {}", hi.y - lo.y);
    }

    /// Letters with holes (A, B, 8, @, %) must still form closed solids.
    #[test]
    fn tricky_text_is_closed() {
        use std::collections::HashMap;
        let m = crate::cad::mesh::weld(mesh("AB8@%gQ&\nPolar", 10.0, 2.0, 0.5, &TextFont::Rounded));
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        for t in &m.triangles {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *edges.entry((a, b)).or_default() += 1;
            }
        }
        let open = edges.keys().filter(|(a, b)| !edges.contains_key(&(*b, *a))).count();
        assert_eq!(open, 0, "{open} open edges");
        let volume: f32 = m.triangles.iter().map(|t| {
            let [a, b, c] = m.tri_points(t);
            a.dot(b.cross(c)) / 6.0
        }).sum();
        assert!(volume > 0.0);
    }

    #[test]
    fn empty_text_is_empty() {
        assert!(mesh("", 10.0, 2.0, 0.0, &TextFont::Rounded).triangles.is_empty());
        assert!(mesh("   ", 10.0, 2.0, 0.0, &TextFont::Rounded).triangles.is_empty());
    }
}

#[cfg(test)]
mod system_font_tests {
    use super::*;

    /// Scans the fonts on this machine. Slow, so run with --ignored.
    #[test]
    #[ignore]
    fn scan_and_mesh_system_fonts() {
        let t = std::time::Instant::now();
        let fonts = scan_fonts();
        eprintln!("{} fonts in {:?}", fonts.len(), t.elapsed());
        for f in fonts.iter().take(400).step_by(20) {
            let m = mesh("Ag8", 10.0, 2.0, 0.0, &f.to_text_font());
            eprintln!("{:40} {} triangles", f.name, m.triangles.len());
        }
    }
}

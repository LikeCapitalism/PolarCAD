//! 3MF and STL export. 3MF keeps each object separate, which is what
//! Bambu Studio expects for multi-part and multi-colour plates.

use super::document::Document;
use super::mesh::{weld, write_stl, Mesh};
use glam::Vec3;
use std::fmt::Write as _;
use std::io::Write;

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Write the visible objects as a 3MF file.
/// `plate_offset` moves PolarCAD's centred plate onto the slicer's plate,
/// whose origin sits in a corner.
pub fn write_3mf(doc: &Document, plate_offset: Vec3) -> Result<Vec<u8>, String> {
    let mut model = String::new();
    model.push_str(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <model unit=\"millimeter\" xml:lang=\"en-US\" \
         xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n\
         <metadata name=\"Application\">PolarCAD</metadata>\n<resources>\n",
    );
    let mut ids = Vec::new();
    for obj in doc.printable() {
        // Shared corners keep the mesh closed, which slicers check for.
        let mesh: Mesh = weld(doc.solid_mesh(obj));
        if mesh.triangles.is_empty() {
            continue; // cut away completely
        }
        let id = ids.len() + 1;
        ids.push(id);
        let _ = writeln!(
            model,
            "<object id=\"{id}\" type=\"model\" name=\"{}\"><mesh><vertices>",
            xml_escape(&obj.name)
        );
        for p in &mesh.positions {
            let p = *p + plate_offset;
            let _ = writeln!(model, "<vertex x=\"{:.4}\" y=\"{:.4}\" z=\"{:.4}\"/>", p.x, p.y, p.z);
        }
        model.push_str("</vertices><triangles>\n");
        for t in &mesh.triangles {
            let _ = writeln!(model, "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>", t[0], t[1], t[2]);
        }
        model.push_str("</triangles></mesh></object>\n");
    }
    if ids.is_empty() {
        return Err("There is nothing on the plate to export".into());
    }
    model.push_str("</resources>\n<build>\n");
    for id in ids {
        let _ = writeln!(model, "<item objectid=\"{id}\"/>");
    }
    model.push_str("</build>\n</model>\n");

    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
        <Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/>\
        </Types>\n";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" \
        Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/>\
        </Relationships>\n";

    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut put = |name: &str, data: &[u8]| -> Result<(), String> {
            zip.start_file(name, opts).map_err(|e| e.to_string())?;
            zip.write_all(data).map_err(|e| e.to_string())
        };
        put("[Content_Types].xml", content_types.as_bytes())?;
        put("_rels/.rels", rels.as_bytes())?;
        put("3D/3dmodel.model", model.as_bytes())?;
        zip.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf.into_inner())
}

pub fn write_stl_doc(doc: &Document) -> Result<Vec<u8>, String> {
    let mesh = doc.merged_mesh();
    if mesh.triangles.is_empty() {
        return Err("There is nothing on the plate to export".into());
    }
    Ok(write_stl(&mesh))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cad::mesh::ShapeKind;

    #[test]
    fn writes_a_readable_3mf() {
        let mut doc = Document::default();
        doc.add("Box".into(), ShapeKind::Box.default_shape(), Vec3::ZERO);
        let bytes = write_3mf(&doc, Vec3::new(128.0, 128.0, 0.0)).unwrap();
        assert_eq!(&bytes[..2], b"PK");
        if let Ok(dir) = std::env::var("POLARCAD_TEST_OUT") {
            std::fs::write(std::path::Path::new(&dir).join("test.3mf"), &bytes).unwrap();
        }
    }
}

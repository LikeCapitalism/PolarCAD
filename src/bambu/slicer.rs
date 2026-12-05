//! Slices a plate with Bambu Studio's command-line mode, so PolarCAD can
//! go from model to printer in one click.
//!
//! Bambu Studio's printer, process and filament presets inherit from each
//! other. We resolve that chain ourselves and hand the CLI complete
//! settings files, which makes it pick up every value (filament density,
//! plate temperatures and so on).

use super::models::PrinterModel;
use serde_json::{Map, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    PlaBasic,
    PlaMatte,
    PetgHf,
    PetgBasic,
    Abs,
    Asa,
    Tpu,
}

impl Material {
    pub const ALL: [Material; 7] = [
        Material::PlaBasic,
        Material::PlaMatte,
        Material::PetgHf,
        Material::PetgBasic,
        Material::Abs,
        Material::Asa,
        Material::Tpu,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Material::PlaBasic => "PLA Basic",
            Material::PlaMatte => "PLA Matte",
            Material::PetgHf => "PETG HF",
            Material::PetgBasic => "PETG Basic",
            Material::Abs => "ABS",
            Material::Asa => "ASA",
            Material::Tpu => "TPU 95A HF",
        }
    }

    /// Preset name prefixes to try, Bambu's own filament first.
    fn presets(self) -> [&'static str; 2] {
        match self {
            Material::PlaBasic => ["Bambu PLA Basic @BBL", "Generic PLA @BBL"],
            Material::PlaMatte => ["Bambu PLA Matte @BBL", "Generic PLA @BBL"],
            Material::PetgHf => ["Bambu PETG HF @BBL", "Generic PETG HF @BBL"],
            Material::PetgBasic => ["Bambu PETG Basic @BBL", "Generic PETG @BBL"],
            Material::Abs => ["Bambu ABS @BBL", "Generic ABS @BBL"],
            Material::Asa => ["Bambu ASA @BBL", "Generic ASA @BBL"],
            Material::Tpu => ["Bambu TPU 95A HF @BBL", "Generic TPU @BBL"],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plate {
    TexturedPei,
    SmoothPei,
    Cool,
    Engineering,
}

impl Plate {
    pub const ALL: [Plate; 4] = [Plate::TexturedPei, Plate::SmoothPei, Plate::Cool, Plate::Engineering];

    pub fn label(self) -> &'static str {
        match self {
            Plate::TexturedPei => "Textured PEI",
            Plate::SmoothPei => "Smooth PEI / High Temp",
            Plate::Cool => "Cool Plate",
            Plate::Engineering => "Engineering Plate",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Plate::TexturedPei => "Textured PEI Plate",
            Plate::SmoothPei => "High Temp Plate",
            Plate::Cool => "Cool Plate",
            Plate::Engineering => "Engineering Plate",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SliceOptions {
    pub material: Material,
    pub plate: Plate,
    pub supports: bool,
}

impl Default for SliceOptions {
    fn default() -> Self {
        Self { material: Material::PlaBasic, plate: Plate::TexturedPei, supports: false }
    }
}

#[derive(Clone, Debug)]
pub struct Sliced {
    pub file: PathBuf,
    pub data: Vec<u8>,
    pub seconds: Option<u32>,
    pub grams: Option<f32>,
}

fn profiles_dir(studio: &Path) -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = if cfg!(target_os = "macos") {
        vec![studio.join("Contents/Resources/profiles/BBL")]
    } else {
        let dir = studio.parent().map(Path::to_path_buf).unwrap_or_default();
        vec![
            dir.join("resources/profiles/BBL"),
            dir.join("../share/BambuStudio/profiles/BBL"),
            dir.join("../resources/profiles/BBL"),
        ]
    };
    candidates.into_iter().find(|p| p.is_dir())
}

fn cli_binary(studio: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        studio.join("Contents/MacOS/BambuStudio")
    } else {
        studio.to_path_buf()
    }
}

/// Load a preset and everything it inherits from, child values winning.
fn load_flat(dir: &Path, category: &str, name: &str) -> Result<Map<String, Value>, String> {
    let mut chain = Vec::new();
    let mut next = Some(name.to_owned());
    while let Some(n) = next.take() {
        if chain.len() > 12 {
            return Err(format!("The preset \"{name}\" inherits too deeply"));
        }
        let path = dir.join(category).join(format!("{n}.json"));
        let text = std::fs::read_to_string(&path).map_err(|_| format!("Bambu Studio has no preset called \"{n}\""))?;
        let map: Map<String, Value> = serde_json::from_str(&text).map_err(|e| format!("Could not read preset \"{n}\": {e}"))?;
        next = map.get("inherits").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
        chain.push(map);
    }
    let mut out = Map::new();
    for map in chain.into_iter().rev() {
        out.extend(map);
    }
    out.remove("inherits");
    Ok(out)
}

fn compatible(map: &Map<String, Value>, machine: &str) -> bool {
    map.get("compatible_printers")
        .and_then(Value::as_array)
        .map(|list| list.iter().any(|v| v.as_str() == Some(machine)))
        .unwrap_or(false)
}

/// The first preset starting with `prefix` that lists `machine` as compatible.
fn find_compatible(dir: &Path, category: &str, prefix: &str, machine: &str) -> Option<Map<String, Value>> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join(category))
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|n| n.starts_with(prefix) && n.ends_with(".json") && !n.contains("template"))
        .map(|n| n.trim_end_matches(".json").to_owned())
        .collect();
    names.sort_by_key(|n| n.len());
    names
        .into_iter()
        .filter_map(|n| load_flat(dir, category, &n).ok())
        .find(|m| compatible(m, machine))
}

fn metadata(xml: &str, key: &str) -> Option<String> {
    let needle = format!("key=\"{key}\" value=\"");
    let start = xml.find(&needle)? + needle.len();
    let end = xml[start..].find('"')? + start;
    Some(xml[start..end].to_owned())
}

/// Slice `input` (a 3MF from PolarCAD) into a print-ready `.gcode.3mf`.
pub fn slice(
    studio: &Path,
    model: PrinterModel,
    input: &Path,
    output: &Path,
    opts: &SliceOptions,
) -> Result<Sliced, String> {
    let dir = profiles_dir(studio).ok_or("Could not find Bambu Studio's printer presets")?;
    let machine_name = format!("Bambu Lab {} 0.4 nozzle", model.name());
    let machine = load_flat(&dir, "machine", &machine_name)
        .map_err(|_| format!("This Bambu Studio has no preset for the {}. Try updating Bambu Studio.", model.name()))?;
    let mut process = find_compatible(&dir, "process", "0.20mm Standard @BBL", &machine_name)
        .ok_or("Bambu Studio has no standard print preset for this printer")?;
    // Some printers share filament presets with a sibling that has the
    // same hotend, e.g. the P1P uses the P1S ones.
    let mut filament_machines = vec![machine_name.clone()];
    if model == PrinterModel::P1P {
        filament_machines.push("Bambu Lab P1S 0.4 nozzle".into());
    }
    let filament = filament_machines
        .iter()
        .find_map(|m| opts.material.presets().iter().find_map(|prefix| find_compatible(&dir, "filament", prefix, m)))
        .ok_or_else(|| format!("Bambu Studio has no {} preset for this printer", opts.material.label()))?;

    process.insert("curr_bed_type".into(), Value::String(opts.plate.key().into()));
    if opts.supports {
        process.insert("enable_support".into(), Value::String("1".into()));
        process.insert("support_type".into(), Value::String("tree(auto)".into()));
    }

    let work = output.parent().unwrap_or(Path::new(".")).to_path_buf();
    let write = |name: &str, map: &Map<String, Value>| -> Result<PathBuf, String> {
        let p = work.join(name);
        std::fs::write(&p, serde_json::to_vec_pretty(map).unwrap()).map_err(|e| e.to_string())?;
        Ok(p)
    };
    let m = write("machine.json", &machine)?;
    let p = write("process.json", &process)?;
    let f = write("filament.json", &filament)?;
    let _ = std::fs::remove_file(output);

    let mut child = Command::new(cli_binary(studio))
        .arg("--slice")
        .arg("0")
        .arg("--debug")
        .arg("1")
        .arg("--load-settings")
        .arg(format!("{};{}", m.display(), p.display()))
        .arg("--load-filaments")
        .arg(f.display().to_string())
        .arg("--export-3mf")
        .arg(output)
        .arg(input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start Bambu Studio: {e}"))?;

    let deadline = Instant::now() + Duration::from_secs(600);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            return Err("Slicing took longer than 10 minutes and was stopped".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let mut log = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut log);
    }
    if let Some(mut o) = child.stdout.take() {
        let _ = o.read_to_string(&mut log);
    }

    let data = std::fs::read(output).map_err(|_| {
        let last = log.lines().rev().find(|l| l.contains("error") || l.contains("fatal")).unwrap_or("").trim().to_owned();
        if last.is_empty() {
            format!("Bambu Studio could not slice the plate (exit code {:?})", status.code())
        } else {
            format!("Bambu Studio could not slice the plate: {last}")
        }
    })?;

    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&data)).map_err(|e| format!("The sliced file is damaged: {e}"))?;
    if zip.by_name("Metadata/plate_1.gcode").is_err() {
        return Err("Bambu Studio did not produce any G-code".into());
    }
    let mut info = String::new();
    if let Ok(mut f) = zip.by_name("Metadata/slice_info.config") {
        let _ = f.read_to_string(&mut info);
    }
    if metadata(&info, "outside").as_deref() == Some("true") {
        return Err("Part of the model is outside the build plate".into());
    }
    Ok(Sliced {
        file: output.to_path_buf(),
        seconds: metadata(&info, "prediction").and_then(|v| v.parse().ok()),
        grams: metadata(&info, "weight").and_then(|v| v.parse().ok()),
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_slice_metadata() {
        let xml = r#"<metadata key="prediction" value="620"/><metadata key="weight" value="3.72"/>"#;
        assert_eq!(metadata(xml, "prediction").as_deref(), Some("620"));
        assert_eq!(metadata(xml, "weight").as_deref(), Some("3.72"));
        assert_eq!(metadata(xml, "outside"), None);
    }

    /// Slices a box with the Bambu Studio installed on this computer.
    #[test]
    #[ignore]
    fn slices_with_installed_studio() {
        use crate::cad::document::Document;
        use crate::cad::mesh::ShapeKind;
        let Some(studio) = super::super::studio::find() else { return };
        let dir = std::env::temp_dir().join("polarcad-slice-test");
        std::fs::create_dir_all(&dir).unwrap();
        for model in PrinterModel::ALL {
            let mut doc = Document::default();
            doc.add("Box".into(), ShapeKind::Box.default_shape(), glam::Vec3::ZERO);
            let (w, d, _) = model.volume();
            let input = dir.join("in.3mf");
            std::fs::write(&input, crate::cad::export::write_3mf(&doc, glam::Vec3::new(w / 2.0, d / 2.0, 0.0)).unwrap()).unwrap();
            let t = Instant::now();
            let r = slice(&studio, model, &input, &dir.join("out.gcode.3mf"), &SliceOptions::default());
            match r {
                Ok(s) => eprintln!("{:10} ok in {:?}: {:?} s, {:?} g", model.name(), t.elapsed(), s.seconds, s.grams),
                Err(e) => eprintln!("{:10} FAILED: {e}", model.name()),
            }
        }
        for model in [PrinterModel::P1S, PrinterModel::A1Mini] {
            for material in Material::ALL {
                let opts = SliceOptions { material, plate: Plate::TexturedPei, supports: true };
                let r = slice(&studio, model, &dir.join("in.3mf"), &dir.join("out.gcode.3mf"), &opts);
                eprintln!("{:8} {:12} {}", model.name(), material.label(), r.map(|s| format!("ok, {:?} g", s.grams)).unwrap_or_else(|e| format!("FAILED: {e}")));
            }
        }
    }
}

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrinterModel {
    X1C,
    X1E,
    P1S,
    P1P,
    P2S,
    A1,
    A1Mini,
    H2D,
    H2S,
}

impl PrinterModel {
    pub const ALL: [PrinterModel; 9] = [
        PrinterModel::X1C,
        PrinterModel::X1E,
        PrinterModel::P1S,
        PrinterModel::P1P,
        PrinterModel::P2S,
        PrinterModel::A1,
        PrinterModel::A1Mini,
        PrinterModel::H2D,
        PrinterModel::H2S,
    ];

    pub fn name(self) -> &'static str {
        match self {
            PrinterModel::X1C => "X1 Carbon",
            PrinterModel::X1E => "X1E",
            PrinterModel::P1S => "P1S",
            PrinterModel::P1P => "P1P",
            PrinterModel::P2S => "P2S",
            PrinterModel::A1 => "A1",
            PrinterModel::A1Mini => "A1 mini",
            PrinterModel::H2D => "H2D",
            PrinterModel::H2S => "H2S",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            PrinterModel::X1C | PrinterModel::X1E => "Enclosed, lidar, 256 mm plate",
            PrinterModel::P1S => "Enclosed, 256 mm plate",
            PrinterModel::P1P => "Open frame, 256 mm plate",
            PrinterModel::P2S => "Enclosed, 256 mm plate",
            PrinterModel::A1 => "Bed slinger, 256 mm plate",
            PrinterModel::A1Mini => "Compact, 180 mm plate",
            PrinterModel::H2D => "Dual nozzle, 350 mm plate",
            PrinterModel::H2S => "Large format, 340 mm plate",
        }
    }

    /// Build volume in millimetres (width, depth, height).
    pub fn volume(self) -> (f32, f32, f32) {
        match self {
            PrinterModel::A1Mini => (180.0, 180.0, 180.0),
            PrinterModel::H2D => (350.0, 320.0, 325.0),
            PrinterModel::H2S => (340.0, 320.0, 340.0),
            _ => (256.0, 256.0, 256.0),
        }
    }

    /// X1 and H2 series read prints from internal storage paths; the
    /// others want the FTP location.
    pub fn file_url(self, name: &str) -> String {
        match self {
            PrinterModel::X1C | PrinterModel::X1E | PrinterModel::H2D | PrinterModel::H2S => {
                format!("file:///sdcard/{name}")
            }
            _ => format!("ftp:///{name}"),
        }
    }
}

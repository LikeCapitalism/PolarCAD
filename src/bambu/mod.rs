//! Bambu Lab printers over the local network.
//!
//! Printers talk MQTT over TLS on port 8883 for status and commands, and
//! accept files over implicit FTPS on port 990. Both log in as `bblp`
//! with the access code shown on the printer's screen.

pub mod client;
pub mod ftps;
pub mod models;
pub mod slicer;
pub mod mqtt;
pub mod studio;
pub mod tls;

pub use client::{ConnState, Printer, PrinterConfig, PrinterStatus};
pub use models::PrinterModel;

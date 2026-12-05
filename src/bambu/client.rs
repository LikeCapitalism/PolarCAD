//! Keeps a live connection to one printer on a background thread.

use super::models::PrinterModel;
use super::{ftps, mqtt::Mqtt};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PrinterConfig {
    pub model: Option<PrinterModel>,
    pub name: String,
    pub host: String,
    pub serial: String,
    pub access_code: String,
}

impl PrinterConfig {
    pub fn is_complete(&self) -> bool {
        !self.host.trim().is_empty() && !self.serial.trim().is_empty() && !self.access_code.trim().is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConnState {
    Connecting,
    Connected,
    Failed(String),
    Disconnected,
}

#[derive(Clone, Debug, Default)]
pub struct PrinterStatus {
    pub gcode_state: String,
    pub percent: Option<u8>,
    pub remaining_min: Option<u32>,
    pub layer: Option<u32>,
    pub total_layers: Option<u32>,
    pub nozzle: Option<f32>,
    pub nozzle_target: Option<f32>,
    pub bed: Option<f32>,
    pub bed_target: Option<f32>,
    pub chamber_light: Option<bool>,
    pub job_name: String,
    pub wifi_signal: String,
    pub error_code: Option<i64>,
}

impl PrinterStatus {
    pub fn friendly_state(&self) -> &'static str {
        match self.gcode_state.as_str() {
            "IDLE" | "" => "Ready",
            "PREPARE" | "SLICING" => "Getting ready",
            "RUNNING" => "Printing",
            "PAUSE" => "Paused",
            "FINISH" => "Finished",
            "FAILED" => "Failed",
            _ => "Busy",
        }
    }

    pub fn is_printing(&self) -> bool {
        matches!(self.gcode_state.as_str(), "RUNNING" | "PREPARE" | "PAUSE" | "SLICING")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum UploadState {
    Uploading(f32),
    Starting,
    Done(String),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct PrintOptions {
    pub plate: u32,
    pub bed_leveling: bool,
    pub timelapse: bool,
    pub use_ams: bool,
    pub flow_calibration: bool,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self { plate: 1, bed_leveling: true, timelapse: false, use_ams: false, flow_calibration: false }
    }
}

pub struct Shared {
    pub state: ConnState,
    pub status: PrinterStatus,
    pub upload: Option<UploadState>,
    pub last_report: Option<Instant>,
    raw: Value,
}

enum Cmd {
    Publish(Value),
    Stop,
}

pub struct Printer {
    pub config: PrinterConfig,
    shared: Arc<Mutex<Shared>>,
    tx: Sender<Cmd>,
}

impl Printer {
    pub fn connect(config: PrinterConfig, ctx: egui::Context) -> Self {
        let shared = Arc::new(Mutex::new(Shared {
            state: ConnState::Connecting,
            status: PrinterStatus::default(),
            upload: None,
            last_report: None,
            raw: json!({}),
        }));
        let (tx, rx) = channel();
        let thread_shared = shared.clone();
        let cfg = config.clone();
        thread::Builder::new()
            .name("bambu-mqtt".into())
            .spawn(move || run(cfg, thread_shared, rx, ctx))
            .expect("spawn printer thread");
        Self { config, shared, tx }
    }

    pub fn state(&self) -> ConnState {
        self.shared.lock().unwrap().state.clone()
    }

    pub fn status(&self) -> PrinterStatus {
        self.shared.lock().unwrap().status.clone()
    }

    pub fn upload_state(&self) -> Option<UploadState> {
        self.shared.lock().unwrap().upload.clone()
    }

    pub fn clear_upload(&self) {
        self.shared.lock().unwrap().upload = None;
    }

    fn send(&self, v: Value) {
        let _ = self.tx.send(Cmd::Publish(v));
    }

    pub fn refresh(&self) {
        self.send(json!({"pushing": {"sequence_id": "0", "command": "pushall"}}));
    }

    pub fn pause(&self) {
        self.send(json!({"print": {"sequence_id": "0", "command": "pause"}}));
    }

    pub fn resume(&self) {
        self.send(json!({"print": {"sequence_id": "0", "command": "resume"}}));
    }

    pub fn stop(&self) {
        self.send(json!({"print": {"sequence_id": "0", "command": "stop"}}));
    }

    pub fn set_light(&self, on: bool) {
        self.send(json!({"system": {
            "sequence_id": "0",
            "command": "ledctrl",
            "led_node": "chamber_light",
            "led_mode": if on { "on" } else { "off" },
            "led_on_time": 500,
            "led_off_time": 500,
            "loop_times": 0,
            "interval_time": 0
        }}));
    }

    /// Upload a sliced `.gcode.3mf` and start it. Runs on its own thread.
    pub fn upload_and_print(&self, file_name: String, data: Vec<u8>, opts: PrintOptions, ctx: egui::Context) {
        let shared = self.shared.clone();
        let tx = self.tx.clone();
        let cfg = self.config.clone();
        shared.lock().unwrap().upload = Some(UploadState::Uploading(0.0));
        thread::spawn(move || {
            let set = |s: UploadState| {
                shared.lock().unwrap().upload = Some(s);
                ctx.request_repaint();
            };
            let remote = sanitize_name(&file_name);
            let result = ftps::upload(cfg.host.trim(), cfg.access_code.trim(), &remote, &data, |f| {
                set(UploadState::Uploading(f));
            });
            if let Err(e) = result {
                set(UploadState::Failed(e));
                return;
            }
            set(UploadState::Starting);
            let md5 = format!("{:x}", Md5::digest(&data));
            let title = remote.trim_end_matches(".3mf").trim_end_matches(".gcode").to_owned();
            let model = cfg.model.unwrap_or(PrinterModel::P1S);
            let cmd = json!({"print": {
                "sequence_id": "0",
                "command": "project_file",
                "param": format!("Metadata/plate_{}.gcode", opts.plate),
                "project_id": "0",
                "profile_id": "0",
                "task_id": "0",
                "subtask_id": "0",
                "subtask_name": title,
                "file": remote,
                "url": model.file_url(&remote),
                "md5": md5,
                "timelapse": opts.timelapse,
                "bed_type": "auto",
                "bed_levelling": opts.bed_leveling,
                "bed_leveling": opts.bed_leveling,
                "flow_cali": opts.flow_calibration,
                "vibration_cali": false,
                "layer_inspect": false,
                "use_ams": opts.use_ams,
                "ams_mapping": if opts.use_ams { json!([0]) } else { json!([]) }
            }});
            if tx.send(Cmd::Publish(cmd)).is_err() {
                set(UploadState::Failed("Not connected to the printer".into()));
                return;
            }
            set(UploadState::Done(remote));
        });
    }
}

impl Drop for Printer {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Stop);
    }
}

/// Keep names the printer's file system and the print command both accept.
pub fn sanitize_name(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' })
        .collect();
    if !s.ends_with(".3mf") {
        s.push_str(".gcode.3mf");
    }
    s
}

fn merge(dst: &mut Value, src: &Value) {
    match (dst, src) {
        (Value::Object(d), Value::Object(s)) => {
            for (k, v) in s {
                merge(d.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (d, s) => *d = s.clone(),
    }
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

fn read_status(raw: &Value) -> PrinterStatus {
    let p = &raw["print"];
    let light = p["lights_report"].as_array().and_then(|lights| {
        lights
            .iter()
            .find(|l| l["node"] == "chamber_light")
            .map(|l| l["mode"] == "on")
    });
    PrinterStatus {
        gcode_state: p["gcode_state"].as_str().unwrap_or_default().to_owned(),
        percent: num(&p["mc_percent"]).map(|v| v.clamp(0.0, 100.0) as u8),
        remaining_min: num(&p["mc_remaining_time"]).map(|v| v.max(0.0) as u32),
        layer: num(&p["layer_num"]).map(|v| v as u32),
        total_layers: num(&p["total_layer_num"]).map(|v| v as u32),
        nozzle: num(&p["nozzle_temper"]).map(|v| v as f32),
        nozzle_target: num(&p["nozzle_target_temper"]).map(|v| v as f32),
        bed: num(&p["bed_temper"]).map(|v| v as f32),
        bed_target: num(&p["bed_target_temper"]).map(|v| v as f32),
        chamber_light: light,
        job_name: p["subtask_name"].as_str().unwrap_or_default().to_owned(),
        wifi_signal: p["wifi_signal"].as_str().unwrap_or_default().to_owned(),
        error_code: num(&p["print_error"]).map(|v| v as i64).filter(|v| *v != 0),
    }
}

fn run(cfg: PrinterConfig, shared: Arc<Mutex<Shared>>, rx: Receiver<Cmd>, ctx: egui::Context) {
    let set_state = |s: ConnState| {
        shared.lock().unwrap().state = s;
        ctx.request_repaint();
    };
    let serial = cfg.serial.trim().to_owned();
    let report = format!("device/{serial}/report");
    let request = format!("device/{serial}/request");
    let mut retry_delay = Duration::from_secs(3);

    'outer: loop {
        set_state(ConnState::Connecting);
        let client_id = format!("polarcad-{}", std::process::id());
        let mut mqtt = match Mqtt::connect(cfg.host.trim(), &client_id, "bblp", cfg.access_code.trim()) {
            Ok(m) => m,
            Err(e) => {
                set_state(ConnState::Failed(e));
                // Wait before retrying, but leave at once if asked to stop.
                let until = Instant::now() + retry_delay;
                retry_delay = (retry_delay * 2).min(Duration::from_secs(30));
                while Instant::now() < until {
                    match rx.recv_timeout(Duration::from_millis(200)) {
                        Ok(Cmd::Stop) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break 'outer,
                        _ => {}
                    }
                }
                continue;
            }
        };
        let setup = mqtt.subscribe(&report).and_then(|_| {
            mqtt.publish(&request, br#"{"pushing":{"sequence_id":"0","command":"pushall"}}"#)
        });
        if let Err(e) = setup {
            set_state(ConnState::Failed(e));
            thread::sleep(retry_delay);
            continue;
        }
        set_state(ConnState::Connected);
        retry_delay = Duration::from_secs(3);

        loop {
            match rx.try_recv() {
                Ok(Cmd::Publish(v)) => {
                    if let Err(e) = mqtt.publish(&request, v.to_string().as_bytes()) {
                        set_state(ConnState::Failed(e));
                        continue 'outer;
                    }
                    continue;
                }
                Ok(Cmd::Stop) | Err(TryRecvError::Disconnected) => {
                    mqtt.disconnect();
                    break 'outer;
                }
                Err(TryRecvError::Empty) => {}
            }
            if let Err(e) = mqtt.keep_alive() {
                set_state(ConnState::Failed(e));
                continue 'outer;
            }
            match mqtt.poll() {
                Ok(Some(msg)) if msg.topic == report => {
                    if let Ok(v) = serde_json::from_slice::<Value>(&msg.payload) {
                        let mut s = shared.lock().unwrap();
                        merge(&mut s.raw, &v);
                        s.status = read_status(&s.raw);
                        s.last_report = Some(Instant::now());
                        drop(s);
                        ctx.request_repaint();
                    }
                }
                Ok(_) => {}
                Err(e) => {
                    set_state(ConnState::Failed(e));
                    continue 'outer;
                }
            }
        }
    }
    shared.lock().unwrap().state = ConnState::Disconnected;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_reports_are_merged() {
        let mut raw = json!({});
        merge(&mut raw, &json!({"print": {"gcode_state": "RUNNING", "mc_percent": 10, "nozzle_temper": 220.5}}));
        merge(&mut raw, &json!({"print": {"mc_percent": 42}}));
        let s = read_status(&raw);
        assert_eq!(s.gcode_state, "RUNNING");
        assert_eq!(s.percent, Some(42));
        assert_eq!(s.nozzle, Some(220.5));
    }

    #[test]
    fn names_are_safe() {
        assert_eq!(sanitize_name("My Part (v2).gcode.3mf"), "My_Part__v2_.gcode.3mf");
        assert_eq!(sanitize_name("bracket"), "bracket.gcode.3mf");
    }
}

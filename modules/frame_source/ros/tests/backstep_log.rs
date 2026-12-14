use std::sync::Mutex;

use frame_source_core::Config;
use frame_source_ros::hooks::Hooks;
use log::{Level, LevelFilter, Log, Metadata, Record};
use ros_env::builtin_interfaces::msg::Time;
use ros_env::sensor_msgs::msg::{CameraInfo, Image};
use ros_env::std_msgs::msg::Header;
use ros_env::vision_interfaces::msg::Frame;

static RECORDS: Mutex<Vec<(Level, String)>> = Mutex::new(Vec::new());

struct Capture;

impl Log for Capture {
    fn enabled(&self, _: &Metadata) -> bool {
        true
    }

    fn log(&self, record: &Record) {
        RECORDS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((record.level(), record.args().to_string()));
    }

    fn flush(&self) {}
}

static CAPTURE: Capture = Capture;

fn take_records() -> Vec<(Level, String)> {
    std::mem::take(&mut *RECORDS.lock().unwrap_or_else(|e| e.into_inner()))
}

fn header(sec: i32) -> Header {
    Header {
        stamp: Time { sec, nanosec: 0 },
        frame_id: "f".to_string(),
    }
}

fn image(sec: i32) -> Image {
    Image {
        header: header(sec),
        ..Default::default()
    }
}

fn feed(h: &mut Hooks, sec: i32) -> Option<Frame> {
    let _ = h.on_color(image(sec));
    let _ = h.on_depth(image(sec));
    h.on_camera_info(CameraInfo {
        header: header(sec),
        ..Default::default()
    })
}

#[test]
fn continuous_backstep_logs_one_warn_with_both_stamps_and_publishes() {
    log::set_logger(&CAPTURE).expect("capture logger");
    log::set_max_level(LevelFilter::Trace);

    let mut h = Hooks::new(Config {
        tolerance_ns: 1_000,
        buffer_size: 4,
        max_age_ns: 0,
        depth_enabled: true,
        camera_info_enabled: true,
    })
    .expect("valid config");
    h.on_continuous_start("c1");

    assert!(feed(&mut h, 6).is_some());
    assert!(feed(&mut h, 7).is_some());
    let warns: Vec<String> = take_records()
        .into_iter()
        .filter(|(l, _)| *l <= Level::Warn)
        .map(|(_, m)| m)
        .collect();
    assert!(warns.is_empty(), "normal publishes log no warn: {warns:?}");

    let frame = feed(&mut h, 5).expect("set after a backstep is published");
    assert_eq!(frame.header.stamp, Time { sec: 5, nanosec: 0 });
    assert_eq!(frame.header.request_id, "c1");

    let records = take_records();
    let warns: Vec<&String> = records
        .iter()
        .filter(|(l, _)| *l == Level::Warn)
        .map(|(_, m)| m)
        .collect();
    assert_eq!(warns.len(), 1, "one warn per backstep: {records:?}");
    assert!(
        warns[0].contains("7000000000") && warns[0].contains("5000000000"),
        "warn names the previous and current color stamps in ns: {}",
        warns[0]
    );
    assert!(
        records.iter().all(|(l, _)| *l != Level::Error),
        "no error log: {records:?}"
    );

    assert!(feed(&mut h, 6).is_some());
    let warns: Vec<(Level, String)> = take_records()
        .into_iter()
        .filter(|(l, _)| *l <= Level::Warn)
        .collect();
    assert!(
        warns.is_empty(),
        "later normal publishes log no warn: {warns:?}"
    );
}

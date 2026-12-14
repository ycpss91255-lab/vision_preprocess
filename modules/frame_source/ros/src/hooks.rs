use frame_source_core::{Config, ConfigError, FrameSource, StampNs, Stamped};
use ros_env::builtin_interfaces::msg::Time;
use ros_env::sensor_msgs::msg::{CameraInfo, Image};
use ros_env::vision_interfaces::msg::{Frame, RequestHeader};

pub struct Hooks {
    source: FrameSource<Image, Image, CameraInfo>,
}

impl Hooks {
    pub fn new(config: Config) -> Result<Self, ConfigError> {
        Ok(Self {
            source: FrameSource::new(config)?,
        })
    }

    pub fn on_color(&mut self, msg: Image) -> Option<Frame> {
        let stamp = stamp_ns(&msg.header.stamp);
        let frame = self.source.push_color(Stamped {
            stamp_ns: stamp,
            data: msg,
        });
        self.report_backstep();
        frame.map(to_msg)
    }

    pub fn on_depth(&mut self, msg: Image) -> Option<Frame> {
        let stamp = stamp_ns(&msg.header.stamp);
        let frame = self.source.push_depth(Stamped {
            stamp_ns: stamp,
            data: msg,
        });
        self.report_backstep();
        frame.map(to_msg)
    }

    pub fn on_camera_info(&mut self, msg: CameraInfo) -> Option<Frame> {
        let stamp = stamp_ns(&msg.header.stamp);
        let frame = self.source.push_camera_info(Stamped {
            stamp_ns: stamp,
            data: msg,
        });
        self.report_backstep();
        frame.map(to_msg)
    }

    pub fn on_once(&mut self, request_id: &str, now_ns: StampNs) -> Result<Frame, String> {
        self.source
            .once(request_id, now_ns)
            .map(to_msg)
            .map_err(|f| f.to_string())
    }

    pub fn on_continuous_start(&mut self, request_id: &str) {
        self.source.start_continuous(request_id);
    }

    pub fn on_continuous_stop(&mut self) {
        self.source.stop();
    }

    fn report_backstep(&mut self) {
        if let Some(b) = self.source.take_backstep() {
            log::warn!(
                "color timestamp stepped back from {} ns to {} ns; CONTINUOUS base reset",
                b.previous_ns,
                b.current_ns
            );
        }
    }
}

fn stamp_ns(t: &Time) -> StampNs {
    i64::from(t.sec) * 1_000_000_000 + i64::from(t.nanosec)
}

fn to_msg(f: frame_source_core::Frame<Image, Image, CameraInfo>) -> Frame {
    Frame {
        header: RequestHeader {
            request_id: f.request_id,
            stamp: f.color.header.stamp.clone(),
            frame_id: f.color.header.frame_id.clone(),
        },
        color: f.color,
        depth: f.depth.unwrap_or_default(),
        camera_info: f.camera_info.unwrap_or_default(),
    }
}

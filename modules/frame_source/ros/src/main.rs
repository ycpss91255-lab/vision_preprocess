//! Node `frame_source`: subscribes `~/input/color`, `~/input/depth`
//! (sensor_msgs/Image, depth aligned to color) and `~/input/camera_info`
//! (sensor_msgs/CameraInfo), and publishes `~/output/frame`
//! (vision_interfaces/Frame): the latest color / depth / camera_info set
//! within `tolerance_ns`, stamped with the scheduler's request id
//! (frame_source_ros::hooks). Topic names, each port's QoS, tolerance_ns and
//! buffer_size are mandatory parameters: their values come from
//! config/frame_source.param.yaml (or a later layer), never from code.

use std::process::ExitCode;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use frame_source_core::Config;
use frame_source_ros::hooks::Hooks;
use frame_source_ros::rclrs::*;
use ros_env::sensor_msgs::msg::{CameraInfo, Image};
use ros_env::vision_interfaces::msg::Frame;

const NODE_NAME: &str = "frame_source";
const TOLERANCE_PARAM: &str = "tolerance_ns";
const BUFFER_SIZE_PARAM: &str = "buffer_size";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{NODE_NAME}: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let context = Context::default_from_env()?;
    let mut executor = context.create_basic_executor();
    // `-p` beats both param files (repo < deployment < -p).
    let node = executor.create_node(
        NODE_NAME.arguments(frame_source_ros::params::cli_param_args(std::env::args())),
    )?;
    // The core's `log` records go to this node's ROS logger (rosout).
    frame_source_ros::logging::install(&node)?;
    // An old ready file goes now; a new one only once initialisation is done.
    let mut readiness = frame_source_ros::ready::Readiness::begin(&node)?;

    // Every handle stays alive until spin returns: rclrs undeclares a
    // parameter when its handle is dropped.
    let tolerance = node
        .declare_parameter::<i64>(TOLERANCE_PARAM)
        .mandatory()
        .map_err(|e| format!("parameter '{TOLERANCE_PARAM}': {e}"))?;
    let buffer_size = node
        .declare_parameter::<i64>(BUFFER_SIZE_PARAM)
        .mandatory()
        .map_err(|e| format!("parameter '{BUFFER_SIZE_PARAM}': {e}"))?;
    let config = Config {
        tolerance_ns: u64::try_from(tolerance.get()).map_err(|_| {
            format!(
                "parameter '{TOLERANCE_PARAM}': invalid value {} (expected an integer >= 0)",
                tolerance.get()
            )
        })?,
        buffer_size: usize::try_from(buffer_size.get())
            .ok()
            .filter(|n| *n >= 1)
            .ok_or_else(|| {
                format!(
                    "parameter '{BUFFER_SIZE_PARAM}': invalid value {} (expected an integer >= 1)",
                    buffer_size.get()
                )
            })?,
    };
    let hooks = Arc::new(Mutex::new(
        Hooks::new(config).map_err(|e| format!("parameter '{BUFFER_SIZE_PARAM}': {e}"))?,
    ));

    let color_topic = frame_source_ros::topics::input(&node, "color")?;
    let depth_topic = frame_source_ros::topics::input(&node, "depth")?;
    let info_topic = frame_source_ros::topics::input(&node, "camera_info")?;
    let frame_topic = frame_source_ros::topics::output(&node, "frame")?;
    let color_qos = frame_source_ros::qos::input(&node, "color")?;
    let depth_qos = frame_source_ros::qos::input(&node, "depth")?;
    let info_qos = frame_source_ros::qos::input(&node, "camera_info")?;
    let frame_qos = frame_source_ros::qos::output(&node, "frame")?;

    let publisher =
        node.create_publisher::<Frame>(frame_topic.as_str().qos(frame_qos.profile()))?;
    // Publishes a Frame the hooks returned; a failed publish must not stop
    // the node, repeats are throttled.
    let publish = {
        let publisher = publisher.clone();
        let logger = node.logger().clone();
        move |frame: Option<Frame>| {
            if let Some(frame) = frame {
                if let Err(e) = publisher.publish(frame) {
                    log_error!(
                        logger.throttle(Duration::from_secs(1)),
                        "output/frame: publish failed: {e}"
                    );
                }
            }
        }
    };

    let _color_sub = {
        let hooks = Arc::clone(&hooks);
        let publish = publish.clone();
        node.create_subscription(
            color_topic.as_str().qos(color_qos.profile()),
            move |msg: Image| publish(lock(&hooks).on_color(msg)),
        )?
    };
    let _depth_sub = {
        let hooks = Arc::clone(&hooks);
        let publish = publish.clone();
        node.create_subscription(
            depth_topic.as_str().qos(depth_qos.profile()),
            move |msg: Image| publish(lock(&hooks).on_depth(msg)),
        )?
    };
    let _info_sub = {
        let hooks = Arc::clone(&hooks);
        let publish = publish.clone();
        node.create_subscription(
            info_topic.as_str().qos(info_qos.profile()),
            move |msg: CameraInfo| publish(lock(&hooks).on_camera_info(msg)),
        )?
    };

    // Scheduler integration (pipeline_scheduler doc/contract.md section 5):
    // not landed yet. Once it does, build a StepNode on `node` and wire its
    // callbacks to the hooks above:
    //   on_command(req)        -> match lock(&hooks).on_once(req.request_id()) {
    //                                Ok(frame) => publish(Some(frame)), req.done(),
    //                                Err(text) => req.failed(text),
    //                             }
    //   on_continuous start    -> lock(&hooks).on_continuous_start(run.request_id)
    //   on_continuous stop     -> lock(&hooks).on_continuous_stop()
    // The package itself sends STARTED and STOP's DONE, rejects ONCE during
    // CONTINUOUS and filters by step. Until then no frame is published.

    // SIGINT / SIGTERM halt the spin, so the ready file is deleted below.
    frame_source_ros::shutdown::halt_on_signals(executor.commands().clone())?;
    readiness.ready()?;

    executor.spin(SpinOptions::default()).first_error()?;
    readiness.finish()?;
    Ok(())
}

/// The hooks, even if a callback panicked while holding them: one bad
/// message must not stop the node.
fn lock(hooks: &Mutex<Hooks>) -> MutexGuard<'_, Hooks> {
    hooks.lock().unwrap_or_else(|e| e.into_inner())
}

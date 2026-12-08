//! Example node `frame_source`: subscribes `~/input/data`, publishes
//! `~/output/data` (std_msgs/String). Each output is the input after the
//! template example processing (frame_source_ros::example::Prefixer). Topic names, each port's QoS
//! and the prefix are mandatory parameters: their values come from
//! config/frame_source.param.yaml (or a later layer), never from code.

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use frame_source_ros::example::Prefixer;
use frame_source_ros::rclrs::*;
use ros_env::std_msgs::msg::String as StringMsg;

const NODE_NAME: &str = "frame_source";
const PREFIX_PARAM: &str = "processing.prefix";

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
    let input = frame_source_ros::topics::input(&node, "data")?;
    let output = frame_source_ros::topics::output(&node, "data")?;
    let input_qos = frame_source_ros::qos::input(&node, "data")?;
    let output_qos = frame_source_ros::qos::output(&node, "data")?;
    let prefix = node
        .declare_parameter::<Arc<str>>(PREFIX_PARAM)
        .mandatory()
        .map_err(|e| format!("parameter '{PREFIX_PARAM}': {e}"))?;

    let core = Prefixer::new(&*prefix.get());
    let logger = node.logger().clone();
    let publisher =
        node.create_publisher::<StringMsg>(output.as_str().qos(output_qos.profile()))?;
    let _subscription = node.create_subscription(
        input.as_str().qos(input_qos.profile()),
        move |msg: StringMsg| {
            let out = StringMsg {
                data: core.process(&msg.data),
            };
            if let Err(e) = publisher.publish(out) {
                // A failed message must not stop the node; repeats are throttled.
                log_error!(
                    logger.throttle(Duration::from_secs(1)),
                    "output/data: publish failed: {e}"
                );
            }
        },
    )?;

    // SIGINT / SIGTERM halt the spin, so the ready file is deleted below.
    frame_source_ros::shutdown::halt_on_signals(executor.commands().clone())?;
    readiness.ready()?;

    executor.spin(SpinOptions::default()).first_error()?;
    readiness.finish()?;
    Ok(())
}

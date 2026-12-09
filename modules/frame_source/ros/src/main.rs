//! Node `frame_source`: subscribes `~/input/color`, `~/input/depth`
//! (sensor_msgs/Image, depth aligned to color) and `~/input/camera_info`
//! (sensor_msgs/CameraInfo), and publishes `~/output/frame`
//! (vision_interfaces/Frame): the latest color / depth / camera_info set
//! within `tolerance_ns`, stamped with the scheduler's request id
//! (frame_source_ros::hooks). Topic names, each port's QoS, tolerance_ns,
//! buffer_size and scheduler.* are mandatory parameters: their values come
//! from config/frame_source.param.yaml (or a later layer), never from code.
//!
//! The scheduler directs it through the integration package
//! (pipeline_scheduler doc/contract.md section 5): the ports are made by
//! StepNode (inputs unpaired: they carry no request_id), ONCE publishes the
//! latest matched set and reports DONE or FAILED with the reason, and
//! CONTINUOUS publishes every new set until STOP.

use std::process::ExitCode;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use frame_source_core::Config;
use frame_source_ros::hooks::Hooks;
use frame_source_ros::rclrs::rosidl_runtime_rs::Message;
use frame_source_ros::rclrs::*;
use pipeline_scheduler_step::ros::{ContinuousStart, StepNode, StepRequest};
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
    let tolerance = mandatory_int(&node, TOLERANCE_PARAM)?;
    let buffer_size = mandatory_int(&node, BUFFER_SIZE_PARAM)?;
    let config = Config {
        tolerance_ns: at_least(TOLERANCE_PARAM, tolerance.get(), 0)?,
        buffer_size: at_least(BUFFER_SIZE_PARAM, buffer_size.get(), 1)?,
    };
    let hooks = Arc::new(Mutex::new(
        Hooks::new(config).map_err(|e| format!("parameter '{BUFFER_SIZE_PARAM}': {e}"))?,
    ));

    // Reads scheduler.*; subscribes the scheduler's step_command / wiring.
    let step = StepNode::new(&node)?;

    // Ports are made by StepNode, so a Wiring announcement can move them.
    let frame = PortParams::output(&node, "frame")?;
    let publisher =
        Arc::new(step.output::<Frame>("frame", frame.topic.as_str(), frame.qos.profile())?);
    // Publishes a Frame the hooks returned while continuous; a failed
    // publish must not stop the node (contract 5.2: log it, keep going),
    // repeats are throttled.
    let publish = {
        let publisher = Arc::clone(&publisher);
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

    // Unpaired inputs (no request_id): ONCE does not wait for them, the
    // hooks keep them.
    let _color = input(
        &node,
        &step,
        "color",
        feed(&hooks, &publish, Hooks::on_color),
    )?;
    let _depth = input(
        &node,
        &step,
        "depth",
        feed(&hooks, &publish, Hooks::on_depth),
    )?;
    let _camera_info = input(
        &node,
        &step,
        "camera_info",
        feed(&hooks, &publish, Hooks::on_camera_info),
    )?;

    // ONCE: the package sent STARTED; publish the latest matched set and
    // report DONE, or FAILED with the reason.
    {
        let hooks = Arc::clone(&hooks);
        let publisher = Arc::clone(&publisher);
        step.on_command(move |req: StepRequest| {
            // Bound first so the lock is released before publishing.
            let result = lock(&hooks).on_once(req.request_id());
            match result {
                Ok(frame) => match publisher.publish(frame) {
                    Ok(()) => req.done(),
                    Err(e) => req.failed(&format!("output 'frame': publish failed: {e}")),
                },
                Err(reason) => req.failed(&reason),
            }
        });
    }

    // CONTINUOUS: every new set carries the starting request_id until stop.
    {
        let on_start = Arc::clone(&hooks);
        let on_stop = Arc::clone(&hooks);
        step.on_continuous(
            move |run: ContinuousStart| lock(&on_start).on_continuous_start(&run.request_id),
            move |_request_id: &str| lock(&on_stop).on_continuous_stop(),
        );
    }

    // SIGINT / SIGTERM halt the spin, so the ready file is deleted below.
    frame_source_ros::shutdown::halt_on_signals(executor.commands().clone())?;
    readiness.ready()?;

    executor.spin(SpinOptions::default()).first_error()?;
    readiness.finish()?;
    Ok(())
}

/// Declares the mandatory integer parameter `name`; the error names it.
fn mandatory_int(node: &Node, name: &str) -> Result<MandatoryParameter<i64>, String> {
    node.declare_parameter::<i64>(name)
        .mandatory()
        .map_err(|e| format!("parameter '{name}': {e}"))
}

/// `value` of parameter `name` as `T`, if it is at least `min`; the error
/// names the parameter.
fn at_least<T: TryFrom<i64>>(name: &str, value: i64, min: i64) -> Result<T, String> {
    T::try_from(value)
        .ok()
        .filter(|_| value >= min)
        .ok_or_else(|| {
            format!("parameter '{name}': invalid value {value} (expected an integer >= {min})")
        })
}

/// The parameters of one port: topic `topics.<dir>.<port>` and QoS
/// `qos.<dir>.<port>.*`. Keep it while the node runs: rclrs undeclares a
/// parameter when its handle is dropped.
struct PortParams {
    topic: frame_source_ros::topics::Topic,
    qos: frame_source_ros::qos::PortQos,
}

impl PortParams {
    fn input(node: &Node, port: &str) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            topic: frame_source_ros::topics::input(node, port)?,
            qos: frame_source_ros::qos::input(node, port)?,
        })
    }

    fn output(node: &Node, port: &str) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            topic: frame_source_ros::topics::output(node, port)?,
            qos: frame_source_ros::qos::output(node, port)?,
        })
    }
}

/// Registers the unpaired input port `port` on `step` with `callback`; the
/// returned parameters must outlive the spin.
fn input<M, F>(
    node: &Node,
    step: &StepNode,
    port: &str,
    callback: F,
) -> Result<PortParams, Box<dyn std::error::Error>>
where
    M: Message,
    F: Fn(M) + Send + Sync + 'static,
{
    let params = PortParams::input(node, port)?;
    step.input(port, params.topic.as_str(), params.qos.profile(), callback)?;
    Ok(params)
}

/// Subscription callback: hands each message to `on` and publishes the
/// Frame it returns, if any.
fn feed<M, P>(
    hooks: &Arc<Mutex<Hooks>>,
    publish: &P,
    on: fn(&mut Hooks, M) -> Option<Frame>,
) -> impl Fn(M) + Send + Sync + 'static
where
    M: 'static,
    P: Fn(Option<Frame>) + Clone + Send + Sync + 'static,
{
    let hooks = Arc::clone(hooks);
    let publish = publish.clone();
    move |msg: M| publish(on(&mut lock(&hooks), msg))
}

/// The hooks, even if a callback panicked while holding them: one bad
/// message must not stop the node.
fn lock(hooks: &Mutex<Hooks>) -> MutexGuard<'_, Hooks> {
    hooks.lock().unwrap_or_else(|e| e.into_inner())
}

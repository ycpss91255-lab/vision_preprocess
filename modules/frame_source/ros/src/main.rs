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
const MAX_AGE_PARAM: &str = "max_age_ns";
const DEPTH_ENABLED_PARAM: &str = "inputs.depth.enabled";
const CAMERA_INFO_ENABLED_PARAM: &str = "inputs.camera_info.enabled";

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
    let node = executor.create_node(
        NODE_NAME.arguments(frame_source_ros::params::cli_param_args(std::env::args())),
    )?;
    frame_source_ros::logging::install(&node)?;
    let mut readiness = frame_source_ros::ready::Readiness::begin(&node)?;

    let tolerance = mandatory_int(&node, TOLERANCE_PARAM)?;
    let buffer_size = mandatory_int(&node, BUFFER_SIZE_PARAM)?;
    let max_age = mandatory_int(&node, MAX_AGE_PARAM)?;
    let depth_enabled = mandatory_bool(&node, DEPTH_ENABLED_PARAM)?;
    let camera_info_enabled = mandatory_bool(&node, CAMERA_INFO_ENABLED_PARAM)?;
    let config = Config {
        tolerance_ns: at_least(TOLERANCE_PARAM, tolerance.get(), 0)?,
        buffer_size: at_least(BUFFER_SIZE_PARAM, buffer_size.get(), 1)?,
        max_age_ns: at_least(MAX_AGE_PARAM, max_age.get(), 0)?,
        depth_enabled: depth_enabled.get(),
        camera_info_enabled: camera_info_enabled.get(),
    };
    let hooks = Arc::new(Mutex::new(
        Hooks::new(config).map_err(|e| format!("parameter '{BUFFER_SIZE_PARAM}': {e}"))?,
    ));

    let step = StepNode::new(&node)?;

    let frame = PortParams::output(&node, "frame")?;
    let publisher =
        Arc::new(step.output::<Frame>("frame", frame.topic.as_str(), frame.qos.profile())?);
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

    let _color = input(
        &node,
        &step,
        "color",
        feed(&hooks, &publish, Hooks::on_color),
    )?;
    let _depth = optional_input(
        depth_enabled.get(),
        &node,
        &step,
        "depth",
        feed(&hooks, &publish, Hooks::on_depth),
    )?;
    let _camera_info = optional_input(
        camera_info_enabled.get(),
        &node,
        &step,
        "camera_info",
        feed(&hooks, &publish, Hooks::on_camera_info),
    )?;

    {
        let hooks = Arc::clone(&hooks);
        let publisher = Arc::clone(&publisher);
        let clock = node.get_clock();
        step.on_command(move |req: StepRequest| {
            let result = lock(&hooks).on_once(req.request_id(), clock.now().nsec);
            match result {
                Ok(frame) => match publisher.publish(frame) {
                    Ok(()) => req.done(),
                    Err(e) => req.failed(&format!("output 'frame': publish failed: {e}")),
                },
                Err(reason) => req.failed(&reason),
            }
        });
    }

    {
        let on_start = Arc::clone(&hooks);
        let on_stop = Arc::clone(&hooks);
        step.on_continuous(
            move |run: ContinuousStart| lock(&on_start).on_continuous_start(&run.request_id),
            move |_request_id: &str| lock(&on_stop).on_continuous_stop(),
        );
    }

    frame_source_ros::shutdown::halt_on_signals(executor.commands().clone())?;
    readiness.ready()?;

    executor.spin(SpinOptions::default()).first_error()?;
    readiness.finish()?;
    Ok(())
}

fn mandatory_int(node: &Node, name: &str) -> Result<MandatoryParameter<i64>, String> {
    node.declare_parameter::<i64>(name)
        .mandatory()
        .map_err(|e| format!("parameter '{name}': {e}"))
}

fn mandatory_bool(node: &Node, name: &str) -> Result<MandatoryParameter<bool>, String> {
    node.declare_parameter::<bool>(name)
        .mandatory()
        .map_err(|e| format!("parameter '{name}': {e}"))
}

fn at_least<T: TryFrom<i64>>(name: &str, value: i64, min: i64) -> Result<T, String> {
    T::try_from(value)
        .ok()
        .filter(|_| value >= min)
        .ok_or_else(|| {
            format!("parameter '{name}': invalid value {value} (expected an integer >= {min})")
        })
}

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

fn optional_input<M, F>(
    enabled: bool,
    node: &Node,
    step: &StepNode,
    port: &str,
    callback: F,
) -> Result<Option<PortParams>, Box<dyn std::error::Error>>
where
    M: Message,
    F: Fn(M) + Send + Sync + 'static,
{
    enabled
        .then(|| input(node, step, port, callback))
        .transpose()
}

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

fn lock(hooks: &Mutex<Hooks>) -> MutexGuard<'_, Hooks> {
    hooks.lock().unwrap_or_else(|e| e.into_inner())
}

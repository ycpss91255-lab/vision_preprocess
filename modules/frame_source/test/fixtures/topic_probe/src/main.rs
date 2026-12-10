use frame_source_ros::rclrs::*;
use ros_env::std_msgs::msg::String as StringMsg;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("topic_probe: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let context = Context::default_from_env()?;
    let mut executor = context.create_basic_executor();
    let node = executor.create_node("topic_probe")?;

    let input = frame_source_ros::topics::input(&node, "data")?;
    let output = frame_source_ros::topics::output(&node, "data")?;

    let publisher = node.create_publisher::<StringMsg>(output.as_str())?;
    let _subscription = node.create_subscription(input.as_str(), move |msg: StringMsg| {
        let _ = publisher.publish(msg);
    })?;

    executor.spin(SpinOptions::default()).first_error()?;
    Ok(())
}

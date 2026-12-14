use pipeline_scheduler_step::command::Command;
use ros_env::pipeline_scheduler_msgs::msg::StepCommand;

#[test]
fn step_command_carries_skipped_inputs_into_the_node_command() {
    let msg = StepCommand {
        request_id: "r1".to_string(),
        step: "frame_source".to_string(),
        mode: 1,
        timeout_ms: 500,
        skipped_inputs: vec!["depth".to_string()],
        ..Default::default()
    };
    let cmd = Command::from(msg);
    assert_eq!(cmd.request_id, "r1");
    assert_eq!(cmd.skipped_inputs, vec!["depth".to_string()]);
}

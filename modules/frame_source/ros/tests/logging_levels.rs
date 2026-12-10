use frame_source_ros::logging::severity;
use frame_source_ros::rclrs::LogSeverity;
use log::Level;

#[test]
fn log_levels_map_to_ros_severities() {
    let table = [
        (Level::Trace, LogSeverity::Debug),
        (Level::Debug, LogSeverity::Debug),
        (Level::Info, LogSeverity::Info),
        (Level::Warn, LogSeverity::Warn),
        (Level::Error, LogSeverity::Error),
    ];
    for (level, want) in table {
        assert_eq!(severity(level), want, "log level {level}");
    }
}

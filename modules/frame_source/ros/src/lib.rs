//! ROS 2 adapter around `frame_source_core`, built on rclrs. Needs a sourced ROS
//! environment (ROS_DISTRO, AMENT_PREFIX_PATH) to build.

pub use frame_source_core;
pub use rclrs;

pub mod example;
pub mod logging;
pub mod params;
pub mod qos;
pub mod ready;
pub mod shutdown;
pub mod topics;

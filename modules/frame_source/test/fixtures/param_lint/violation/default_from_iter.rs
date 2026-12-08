use rclrs::*;
use std::sync::Arc;

pub fn declare(node: &Node) -> Result<MandatoryParameter<Arc<[i64]>>, DeclarationError> {
    node.declare_parameter("roi")
        .default_from_iter([0, 0, 640, 480])
        .mandatory()
}

use rclrs::*;
use std::sync::Arc;

pub fn declare(node: &Node) -> Result<MandatoryParameter<Arc<[Arc<str>]>>, DeclarationError> {
    node.declare_parameter("labels")
        .description("class labels")
        .default_string_array(["person", "car"])
        .mandatory()
}

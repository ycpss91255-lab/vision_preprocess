use rclrs::*;
use std::sync::Arc;

// A "//" inside a string literal must not hide the violation after it.
pub fn declare(node: &Node) -> Result<MandatoryParameter<Arc<str>>, DeclarationError> {
    node.declare_parameter("endpoint").description("e.g. http://host:8080").default("http://localhost".into()).mandatory()
}

use rclrs::*;

pub fn declare(node: &Node) -> Result<MandatoryParameter<i64>, DeclarationError> {
    node.declare_parameter("count").default(3).mandatory()
}

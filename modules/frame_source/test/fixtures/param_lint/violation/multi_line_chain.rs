use rclrs::*;

pub fn declare(node: &Node) -> Result<MandatoryParameter<f64>, DeclarationError> {
    node
        .declare_parameter("rate_hz")
        .description("processing rate")
        .default(30.0)
        .mandatory()
}

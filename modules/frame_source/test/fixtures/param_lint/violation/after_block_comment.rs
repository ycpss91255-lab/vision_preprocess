use rclrs::*;

pub fn declare(node: &Node) -> Result<MandatoryParameter<i64>, DeclarationError> {
    /* a closed block comment must not hide code after it */ node.declare_parameter("n")
        .default(7) /* tuned */
        .mandatory()
}

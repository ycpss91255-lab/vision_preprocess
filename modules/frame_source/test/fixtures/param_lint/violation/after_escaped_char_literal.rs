use rclrs::*;

// The escaped char literal '\'' must end at its real closing quote; ending it
// early desyncs the scanner and hides the .default( call on the same line.
pub fn declare(node: &Node) -> Result<MandatoryParameter<i64>, DeclarationError> {
    let quotes = ['\'','"']; let p = node.declare_parameter("n").default(1).mandatory();
    let _ = quotes;
    p
}

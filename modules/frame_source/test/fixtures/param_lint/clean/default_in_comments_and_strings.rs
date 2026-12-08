// Clean: the word "default" appears only in comments, strings, and
// non-parameter APIs. None of these is a parameter default.
// Do NOT write node.declare_parameter("x").default(1) here.

/// Never call `.default(...)` on a ParameterBuilder.
/// Example of what is forbidden: `.default_from_iter([1, 2])`
use rclrs::*;

/* Block comment: .default(42) and .default_string_array(["a"]) are banned. */

/*
 * Multi-line block comment:
 *     node.declare_parameter("rate_hz")
 *         .default(30.0)
 *         .mandatory()
 */

#[derive(Default)]
pub struct Config {
    pub default_rate: f64,
}

pub fn declare(node: &Node) -> Result<MandatoryParameter<i64>, DeclarationError> {
    let msg = "set .default(5) in the param file instead";
    let raw = r#"node.declare_parameter("a").default(1)"#;
    let cfg = Config::default();
    let opts: Option<i64> = None;
    let n = opts.unwrap_or_default() + i64::default();
    let _ = (msg, raw, cfg.default_rate, n);
    node.declare_parameter("count") // .default(3) would be wrong
        .description("no .default( here, it's a string")
        .mandatory()
}

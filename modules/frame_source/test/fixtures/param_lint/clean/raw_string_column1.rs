// Clean: a raw string that starts in column 1 and spans lines; its content
// contains ".default(" and must not be reported.
pub const FORBIDDEN_EXAMPLE: &str =
r#"Do not write this in code:
    node.declare_parameter("rate_hz").default(30.0).mandatory()
    node.declare_parameter("roi").default_from_iter([0, 0, 640, 480])
"#;

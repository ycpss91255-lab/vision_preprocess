// Clean: parameters are only declared; values come from config/<node>.param.yaml
// (passed with --params-file), so no default is written in code.
use rclrs::*;

pub struct Params {
    pub rate_hz: MandatoryParameter<f64>,
    pub frame_id: ReadOnlyParameter<std::sync::Arc<str>>,
    pub roi: OptionalParameter<std::sync::Arc<[i64]>>,
}

pub fn declare(node: &Node) -> Result<Params, DeclarationError> {
    let range = ParameterRange {
        lower: Some(1.0),
        upper: Some(120.0),
        step: None,
    };
    let rate_hz = node
        .declare_parameter("rate_hz")
        .description("processing rate")
        .range(range)
        .mandatory()?;
    let frame_id = node.declare_parameter("frame_id").read_only()?;
    let roi = node.declare_parameter("roi").optional()?;
    Ok(Params { rate_hz, frame_id, roi })
}

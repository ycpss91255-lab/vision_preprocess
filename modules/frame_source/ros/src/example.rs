//! Template example processing, imported with the ros_node-rs template and
//! kept only until the frame_source node logic replaces it. It lives in the
//! ROS layer so frame_source_core stays free of it.

/// The example node's processing: puts a fixed prefix in front of each input.
///
/// The prefix comes from the parameter `processing.prefix`; the node reads
/// it and hands it over.
#[derive(Debug, Clone)]
pub struct Prefixer {
    prefix: String,
}

impl Prefixer {
    pub fn new(prefix: impl Into<String>) -> Self {
        Self {
            prefix: prefix.into(),
        }
    }

    /// `prefix + input`. An empty input is still processed, with a warning.
    pub fn process(&self, input: &str) -> String {
        if input.is_empty() {
            log::warn!("empty input: output is the prefix alone");
        }
        let mut out = String::with_capacity(self.prefix.len() + input.len());
        out.push_str(&self.prefix);
        out.push_str(input);
        out
    }
}

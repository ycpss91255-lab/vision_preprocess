use std::collections::BTreeMap;

use pipeline_scheduler_step::params::{
    scheduler_topics, PARAM_INPUT_BUFFER, PARAM_SCHEDULER_NODE, PARAM_STEP, PARAM_WIRING_ENABLED,
};

const REPO_PARAMS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../config/frame_source.param.yaml"
);

fn repo_params() -> BTreeMap<String, String> {
    let text =
        std::fs::read_to_string(REPO_PARAMS).unwrap_or_else(|e| panic!("read {REPO_PARAMS}: {e}"));
    let mut out = BTreeMap::new();
    let mut path: Vec<(usize, String)> = Vec::new();
    for line in text.lines() {
        let content = line.split(" #").next().unwrap_or("");
        if content.trim().is_empty() || content.trim_start().starts_with('#') {
            continue;
        }
        let indent = content.len() - content.trim_start().len();
        let Some((key, value)) = content.trim().split_once(':') else {
            continue;
        };
        while path.last().is_some_and(|(i, _)| *i >= indent) {
            path.pop();
        }
        let value = value.trim();
        if value.is_empty() {
            path.push((indent, key.trim().to_string()));
            continue;
        }
        let keys: Vec<&str> = path.iter().map(|(_, k)| k.as_str()).collect();
        if let Some(pos) = keys.iter().position(|k| *k == "ros__parameters") {
            let mut name: Vec<&str> = keys[pos + 1..].to_vec();
            name.push(key.trim());
            out.insert(name.join("."), value.trim_matches(['"', '\'']).to_string());
        }
    }
    out
}

fn value(name: &str) -> String {
    let params = repo_params();
    params.get(name).cloned().unwrap_or_else(|| {
        panic!(
            "config/frame_source.param.yaml sets no {name} (has: {:?})",
            params.keys().collect::<Vec<_>>()
        )
    })
}

#[test]
fn repo_param_file_sets_scheduler_step() {
    assert!(!value(PARAM_STEP).is_empty(), "{PARAM_STEP} is empty");
}

#[test]
fn repo_param_file_sets_scheduler_node_to_an_absolute_node_name() {
    let node = value(PARAM_SCHEDULER_NODE);
    scheduler_topics(&node).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn repo_param_file_sets_scheduler_wiring_enabled_to_a_bool() {
    let v = value(PARAM_WIRING_ENABLED);
    assert!(
        v == "true" || v == "false",
        "{PARAM_WIRING_ENABLED} = {v:?}, want true or false"
    );
}

#[test]
fn repo_param_file_sets_scheduler_input_buffer_above_zero() {
    let v = value(PARAM_INPUT_BUFFER);
    let n: i64 = v
        .parse()
        .unwrap_or_else(|_| panic!("{PARAM_INPUT_BUFFER} = {v:?}, want an integer"));
    assert!(n > 0, "{PARAM_INPUT_BUFFER} = {n}, want > 0");
}

#[test]
fn parser_reads_the_existing_parameters() {
    let params = repo_params();
    assert!(params.contains_key("tolerance_ns"), "{params:?}");
    assert_eq!(
        params.get("topics.input.color").map(String::as_str),
        Some("~/input/color")
    );
}

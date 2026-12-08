"""Check a module.toml against the pipeline_scheduler module contract
(pipeline_scheduler doc/contract.md, section 2), mirroring the contract
crate's parse rules:

  - top level: [module] (required), [[inputs]], [[outputs]],
    [request_params]; no other key anywhere (unknown fields are an error)
  - [module]: only `name`, non-empty
  - each port: only `port` and `type`, both non-empty
  - type: only <pkg>/msg/<Type>, all three parts non-empty
  - a port name may not appear in both inputs and outputs
  - [request_params]: only `keys`, each key non-empty

Usage: python3 module_toml_check.py <module.toml>
Exit 0: valid, prints the parsed spec as JSON. Exit 1: violation, prints
the reason. Exit 2: missing or unparsable file.
"""

import json
import re
import sys

import tomli

MSG_TYPE = re.compile(r"^[^/]+/msg/[^/]+$")


def fail(msg):
    print(msg)
    sys.exit(1)


def only_keys(table, allowed, where):
    if not isinstance(table, dict):
        fail(f"{where}: not a table")
    for key in table:
        if key not in allowed:
            fail(f"{where}: unknown field '{key}'")


def non_empty_str(value, where):
    if not isinstance(value, str) or value == "":
        fail(f"{where}: must be a non-empty string, got {value!r}")


def main(path):
    try:
        with open(path, "rb") as f:
            doc = tomli.load(f)
    except OSError as e:
        print(f"{path}: {e}")
        sys.exit(2)
    except tomli.TOMLDecodeError as e:
        print(f"{path}: not valid TOML: {e}")
        sys.exit(2)

    only_keys(doc, {"module", "inputs", "outputs", "request_params"}, "top level")
    if "module" not in doc:
        fail("missing [module]")
    only_keys(doc["module"], {"name"}, "[module]")
    if "name" not in doc["module"]:
        fail("[module].name: missing")
    non_empty_str(doc["module"]["name"], "[module].name")

    sides = {}
    for side in ("inputs", "outputs"):
        ports = doc.get(side, [])
        if not isinstance(ports, list):
            fail(f"[[{side}]]: not an array of tables")
        for p in ports:
            only_keys(p, {"port", "type"}, f"[[{side}]]")
            for key in ("port", "type"):
                if key not in p:
                    fail(f"[[{side}]].{key}: missing")
                non_empty_str(p[key], f"[[{side}]].{key}")
            if not MSG_TYPE.match(p["type"]):
                fail(f"[[{side}]].type: '{p['type']}' is not <pkg>/msg/<Type>")
        sides[side] = ports

    shared = {p["port"] for p in sides["inputs"]} & {p["port"] for p in sides["outputs"]}
    if shared:
        fail(f"port name used by both inputs and outputs: {sorted(shared)}")

    keys = []
    if "request_params" in doc:
        only_keys(doc["request_params"], {"keys"}, "[request_params]")
        keys = doc["request_params"].get("keys", [])
        if not isinstance(keys, list):
            fail("[request_params].keys: not an array")
        for k in keys:
            non_empty_str(k, "[request_params].keys")

    print(json.dumps({
        "name": doc["module"]["name"],
        "inputs": sides["inputs"],
        "outputs": sides["outputs"],
        "request_params": keys if "request_params" in doc else None,
    }))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print("usage: module_toml_check.py <module.toml>")
        sys.exit(2)
    main(sys.argv[1])

import json
import os
import subprocess
import time
from pathlib import Path

import rclpy
from pipeline_scheduler_msgs.msg import StepCommand, StepStatus
from sensor_msgs.msg import CameraInfo, Image
from vision_interfaces.msg import Frame

sample = json.loads(Path("example/input.json").read_text())
expected = json.loads(Path("example/expected.json").read_text())
states = {StepStatus.STARTED: "STARTED", StepStatus.DONE: "DONE", StepStatus.FAILED: "FAILED"}


def run(rgb_only, evicted_depth=False):
    args = ["/opt/frame_source/install/lib/frame_source_ros/frame_source",
            "--ros-args", "--params-file", "/config/frame_source.param.yaml"]
    ports = {"color": Image}
    if rgb_only:
        args.extend(["-p", "inputs.depth.enabled:=false", "-p", "inputs.camera_info.enabled:=false"])
    else:
        ports.update(depth=Image, camera_info=CameraInfo)

    rclpy.init()
    node = rclpy.create_node("pipeline_scheduler", namespace="/vision")
    frames, statuses = [], []
    command = node.create_publisher(StepCommand, "~/step_command", 10)
    status_sub = node.create_subscription(StepStatus, "~/step_status", statuses.append, 10)
    frame_sub = node.create_subscription(Frame, "/frame_source/output/frame", frames.append, 10)
    pubs = {p: node.create_publisher(t, f"/frame_source/input/{p}", 10) for p, t in ports.items()}

    def spin(seconds, ready=None):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if ready and ready():
                return
            rclpy.spin_once(node, timeout_sec=0.05)
        if ready and not ready():
            raise TimeoutError(f"frames={len(frames)} statuses={statuses}")

    def publish(port, stamp_ms):
        msg = ports[port](**sample[port])
        msg.header.frame_id = "cam"
        sec, ms = divmod(stamp_ms, 1000)
        msg.header.stamp.sec = sec
        msg.header.stamp.nanosec = ms * 1_000_000
        pubs[port].publish(msg)

    def send(sec):
        for port in pubs:
            publish(port, sec * 1000)
        spin(0.3)

    def step(request_id, mode):
        statuses.clear()
        command.publish(StepCommand(request_id=request_id, step="frame_source", mode=mode))
        count = 2 if mode == StepCommand.ONCE else 1
        spin(10, lambda: len(statuses) >= count)
        if any(s.request_id != request_id or s.step != "frame_source" for s in statuses):
            raise ValueError(statuses)
        return "->".join(states.get(s.state, str(s.state)) for s in statuses)

    process = subprocess.Popen(args)
    try:
        spin(30, lambda: command.get_subscription_count() and node.count_publishers(status_sub.topic_name)
             and node.count_publishers(frame_sub.topic_name) and all(p.get_subscription_count() for p in pubs.values()))
        spin(0.5)
        if rgb_only:
            send(100)
            step("rgb", StepCommand.ONCE)
            spin(10, lambda: frames)
            return {"rgb_only": {p: "empty" if getattr(frames[0], p) == t() else "nonempty"
                                 for p, t in (("depth", Image), ("camera_info", CameraInfo))}}

        if evicted_depth:
            step("stream", StepCommand.CONTINUOUS)
            send(2)
            spin(5, lambda: frames)
            publish("depth", 1000)
            spin(0.3)
            for stamp_ms in range(2001, 2011):
                publish("depth", stamp_ms)
                spin(0.1)
            publish("color", 1000)
            publish("camera_info", 1000)
            spin(1)
            return {"evicted_depth": {"frames_after_backstep": len(frames) - 1}}

        step("none", StepCommand.ONCE)
        missing = statuses[-1].detail.removeprefix("no input received for: ")
        result = {"no_input": {"status": states[statuses[-1].state], "detail": missing}}
        step("stream", StepCommand.CONTINUOUS)
        for i in (1, 2):
            send(100 + i)
            spin(5, lambda: len(frames) >= i)
        count = len(frames)
        stop = step("stream", StepCommand.STOP)
        send(103)
        spin(1)
        result["continuous"] = {"frames": count, "stop_status": stop, "frames_after_stop": len(frames) - count}

        frames.clear()
        send(104)
        status = step(sample["request_id"], StepCommand.ONCE)
        spin(10, lambda: frames)
        frame = frames.pop()
        result["once"] = {"request_id": frame.header.request_id, "status": status,
                          "color": list(frame.color.data), "depth": list(frame.depth.data),
                          "camera_info": [frame.camera_info.width, frame.camera_info.height]}

        return result
    finally:
        process.terminate()
        process.wait(timeout=5)
        node.destroy_node()
        rclpy.shutdown()


actual = run(False)
os.environ["ROS_DOMAIN_ID"] = "145"
actual.update(run(True))
os.environ["ROS_DOMAIN_ID"] = "146"
actual.update(run(False, evicted_depth=True))
for scenario, fields in actual.items():
    for key, value in fields.items():
        want = expected[scenario][key]
        print(f"{scenario}.{key} actual={value} expected={want} tolerance=0")
raise SystemExit(actual != expected)

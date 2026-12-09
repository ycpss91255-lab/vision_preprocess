#!/usr/bin/env python3
"""Fake scheduler for the frame_source scheduler e2e spec (14_scheduler_step.bats).

Node /e2e/pipeline_scheduler with the scheduler endpoints of
pipeline_scheduler doc/contract.md 1.5 (~/step_command, ~/step_status,
~/wiring). The node under test is /t/frame_source, started with the repo
param file and test/fixtures/scheduler_step/deploy.param.yaml
(scheduler.step = frame_e2e, scheduler.node = /e2e/pipeline_scheduler).
The driver publishes fake color / depth / camera_info messages on the
node's ~/input/<port> topics, sends StepCommands and checks the StepStatus
reports and the Frames on ~/output/frame.

Usage: driver.py <scenario> [--tolerance-ns N]
  endpoints   the node subscribes step_command / wiring, publishes step_status
  once        one set, ONCE(r1) -> Frame with r1; STARTED, DONE
  no_input    nothing sent, ONCE -> STARTED, FAILED naming every input
  partial     color only, ONCE -> FAILED naming depth and camera_info
  tolerance   depth stamp 3 ms off, tolerance N -> FAILED with spread and N
  continuous  CONTINUOUS(r2): each new set -> Frame with r2; STOP -> DONE,
              no Frame afterwards
Prints one "ok: <check>" / "FAIL: <check>: <why>" line per check; exit 1
if any check failed.
"""
import argparse
import sys
import time

import rclpy
from rclpy.node import Node
from rclpy.qos import (DurabilityPolicy, HistoryPolicy, QoSProfile,
                       ReliabilityPolicy)
from builtin_interfaces.msg import Time
from sensor_msgs.msg import CameraInfo, Image
from std_msgs.msg import Header
from pipeline_scheduler_msgs.msg import StepCommand, StepStatus, Wiring
from vision_interfaces.msg import Frame

SCHED_NS, SCHED_NAME = '/e2e', 'pipeline_scheduler'
SCHED = f'{SCHED_NS}/{SCHED_NAME}'
STEP = 'frame_e2e'
NODE_NAME, NODE = 'frame_source', '/t/frame_source'
IN = {p: f'{NODE}/input/{p}' for p in ('color', 'depth', 'camera_info')}
OUT = f'{NODE}/output/frame'

CMD_QOS = QoSProfile(reliability=ReliabilityPolicy.RELIABLE,
                     durability=DurabilityPolicy.VOLATILE,
                     history=HistoryPolicy.KEEP_LAST, depth=10)
STATUS_QOS = QoSProfile(reliability=ReliabilityPolicy.RELIABLE,
                        durability=DurabilityPolicy.VOLATILE,
                        history=HistoryPolicy.KEEP_LAST, depth=100)
WIRING_QOS = QoSProfile(reliability=ReliabilityPolicy.RELIABLE,
                        durability=DurabilityPolicy.TRANSIENT_LOCAL,
                        history=HistoryPolicy.KEEP_LAST, depth=1)
# Reliable publishers match the node's sensor-data (best effort) inputs too.
DATA_QOS = QoSProfile(reliability=ReliabilityPolicy.RELIABLE,
                      durability=DurabilityPolicy.VOLATILE,
                      history=HistoryPolicy.KEEP_LAST, depth=10)

STATE = {1: 'STARTED', 2: 'DONE', 3: 'FAILED', 4: 'TIMEOUT', 5: 'SKIPPED'}
fails = 0


def ok(name):
    print(f'ok:   {name}', flush=True)


def fail(name, why):
    global fails
    fails += 1
    print(f'FAIL: {name}: {why}', flush=True)


def header(sec, nanosec, frame_id='cam'):
    return Header(stamp=Time(sec=sec, nanosec=nanosec), frame_id=frame_id)


class Fake(Node):
    def __init__(self):
        super().__init__(SCHED_NAME, namespace=SCHED_NS)
        self.cmd_pub = self.create_publisher(StepCommand, '~/step_command', CMD_QOS)
        self.wiring_pub = self.create_publisher(Wiring, '~/wiring', WIRING_QOS)
        self.statuses = []
        self.create_subscription(StepStatus, '~/step_status',
                                 self.statuses.append, STATUS_QOS)
        self.frames = []
        self.create_subscription(Frame, OUT, self.frames.append, DATA_QOS)
        self.pubs = {
            'color': self.create_publisher(Image, IN['color'], DATA_QOS),
            'depth': self.create_publisher(Image, IN['depth'], DATA_QOS),
            'camera_info': self.create_publisher(CameraInfo, IN['camera_info'], DATA_QOS),
        }

    def spin_for(self, seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            rclpy.spin_once(self, timeout_sec=0.05)

    def wait(self, cond, seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if cond():
                return True
            rclpy.spin_once(self, timeout_sec=0.05)
        return cond()

    def node_subs(self, topic):
        return [i for i in self.get_subscriptions_info_by_topic(topic)
                if i.node_name == NODE_NAME]

    def node_pubs(self, topic):
        return [i for i in self.get_publishers_info_by_topic(topic)
                if i.node_name == NODE_NAME]

    def command(self, request_id, mode, timeout_ms=5000):
        self.cmd_pub.publish(StepCommand(request_id=request_id, step=STEP,
                                         mode=mode, timeout_ms=timeout_ms))

    def status_of(self, request_id):
        return [s for s in self.statuses if s.request_id == request_id]

    def send(self, port, sec, nanosec=0):
        h = header(sec, nanosec)
        if port == 'color':
            msg = Image(header=h, height=1, width=1, encoding='rgb8',
                        step=3, data=[1, 2, 3])
        elif port == 'depth':
            msg = Image(header=h, height=1, width=1, encoding='16UC1',
                        step=2, data=[4, 5])
        else:
            msg = CameraInfo(header=h, height=1, width=1)
        self.pubs[port].publish(msg)
        self.spin_for(0.1)

    def send_set(self, sec, nanosec=0):
        for port in ('color', 'depth', 'camera_info'):
            self.send(port, sec, nanosec)


def fmt(statuses):
    return [(s.request_id, s.step, STATE.get(s.state, s.state), s.detail,
             s.duration_ms) for s in statuses]


def states(statuses):
    return [STATE.get(s.state, s.state) for s in statuses]


def stamp(t):
    return (t.sec, t.nanosec)


def frames_fmt(frames):
    return [(f.header.request_id, stamp(f.header.stamp), f.header.frame_id)
            for f in frames]


def ready(f):
    """The node talks to this scheduler and its data endpoints are matched."""
    name = (f'{NODE} subscribes {SCHED}/step_command and /wiring, publishes '
            f'/step_status (scheduler.node from the deployment param file)')
    up = f.wait(lambda: f.node_subs(f'{SCHED}/step_command')
                and f.node_subs(f'{SCHED}/wiring')
                and f.node_pubs(f'{SCHED}/step_status')
                and f.cmd_pub.get_subscription_count() >= 1
                and all(p.get_subscription_count() >= 1 for p in f.pubs.values())
                and f.count_publishers(OUT) >= 1, 30)
    if not up:
        fail(name, f'step_command subs={len(f.node_subs(SCHED + "/step_command"))} '
                   f'wiring subs={len(f.node_subs(SCHED + "/wiring"))} '
                   f'step_status pubs={len(f.node_pubs(SCHED + "/step_status"))} '
                   f'input subs={[p.get_subscription_count() for p in f.pubs.values()]} '
                   f'frame pubs={f.count_publishers(OUT)}')
        return False
    ok(name)
    return True


def scenario_endpoints(f, _args):
    # ready() already checked them; the input / output topics are still the
    # node's ~/input/<port> and ~/output/frame once StepNode created them.
    name = 'ports via StepNode keep ~/input/<port> and ~/output/frame'
    subs = {p: len(f.node_subs(t)) for p, t in IN.items()}
    pubs = len(f.node_pubs(OUT))
    if all(n == 1 for n in subs.values()) and pubs == 1:
        ok(name)
    else:
        fail(name, f'subs={subs} frame pubs={pubs}')


def scenario_once(f, _args):
    name = 'one color/depth/camera_info set, ONCE(r1) -> Frame with r1, STARTED then DONE'
    f.send_set(100, 0)
    f.spin_for(1.0)
    f.command('r1', StepCommand.ONCE)
    f.wait(lambda: len(f.status_of('r1')) >= 2 and f.frames, 10)
    f.spin_for(0.5)
    got = f.status_of('r1')
    fr = f.frames
    good = (states(got) == ['STARTED', 'DONE']
            and all(s.step == STEP for s in got)
            and len(fr) == 1
            and fr[0].header.request_id == 'r1'
            and stamp(fr[0].header.stamp) == (100, 0)
            and fr[0].header.frame_id == 'cam'
            and stamp(fr[0].color.header.stamp) == (100, 0)
            and stamp(fr[0].depth.header.stamp) == (100, 0)
            and stamp(fr[0].camera_info.header.stamp) == (100, 0)
            and list(fr[0].color.data) == [1, 2, 3]
            and list(fr[0].depth.data) == [4, 5])
    if good:
        ok(name)
    else:
        fail(name, f'status={fmt(got)} frames={frames_fmt(fr)}')


def scenario_no_input(f, _args):
    name = 'no image yet, ONCE -> STARTED, FAILED naming color, depth, camera_info; not stuck'
    f.command('r-none', StepCommand.ONCE, timeout_ms=10000)
    f.wait(lambda: len(f.status_of('r-none')) >= 2, 5)
    f.spin_for(0.5)
    got = f.status_of('r-none')
    if (states(got) == ['STARTED', 'FAILED']
            and all(p in got[1].detail for p in ('color', 'depth', 'camera_info'))
            and got[1].duration_ms < 5000 and f.frames == []):
        ok(name)
    else:
        fail(name, f'status={fmt(got)} frames={frames_fmt(f.frames)}')


def scenario_partial(f, _args):
    name = 'only color received, ONCE -> STARTED, FAILED naming depth and camera_info, not color'
    f.send('color', 100, 0)
    f.spin_for(1.0)
    f.command('r-part', StepCommand.ONCE, timeout_ms=10000)
    f.wait(lambda: len(f.status_of('r-part')) >= 2, 5)
    f.spin_for(0.5)
    got = f.status_of('r-part')
    if (states(got) == ['STARTED', 'FAILED']
            and 'depth' in got[1].detail and 'camera_info' in got[1].detail
            and 'color' not in got[1].detail and f.frames == []):
        ok(name)
    else:
        fail(name, f'status={fmt(got)} frames={frames_fmt(f.frames)}')


def scenario_tolerance(f, args):
    tol = args.tolerance_ns
    spread = 3_000_000
    name = (f'stamps {spread} ns apart, tolerance_ns {tol}, ONCE -> STARTED, '
            f'FAILED with the spread and the tolerance')
    if tol >= spread:
        fail(name, f'spec error: tolerance {tol} must be below {spread}')
        return
    f.send('color', 100, 0)
    f.send('depth', 100, spread)
    f.send('camera_info', 100, 0)
    f.spin_for(1.0)
    f.command('r-tol', StepCommand.ONCE, timeout_ms=10000)
    f.wait(lambda: len(f.status_of('r-tol')) >= 2, 5)
    f.spin_for(0.5)
    got = f.status_of('r-tol')
    if (states(got) == ['STARTED', 'FAILED']
            and str(spread) in got[1].detail and str(tol) in got[1].detail
            and f.frames == []):
        ok(name)
    else:
        fail(name, f'status={fmt(got)} frames={frames_fmt(f.frames)}')


def scenario_continuous(f, _args):
    name = 'CONTINUOUS(r2) -> STARTED; every new set -> one Frame with r2'
    f.command('r2', StepCommand.CONTINUOUS)
    f.wait(lambda: len(f.status_of('r2')) >= 1, 10)
    f.spin_for(0.5)
    f.send_set(200, 0)
    f.wait(lambda: len(f.frames) >= 1, 5)
    f.send_set(201, 0)
    f.wait(lambda: len(f.frames) >= 2, 5)
    f.spin_for(0.5)
    got = f.status_of('r2')
    fr = f.frames
    if (states(got) == ['STARTED'] and got[0].step == STEP
            and [x.header.request_id for x in fr] == ['r2', 'r2']
            and [stamp(x.header.stamp) for x in fr] == [(200, 0), (201, 0)]):
        ok(name)
    else:
        fail(name, f'status={fmt(got)} frames={frames_fmt(fr)}')

    name = 'STOP(r2) -> DONE; no Frame for sets after it'
    f.command('r2', StepCommand.STOP)
    f.wait(lambda: len(f.status_of('r2')) >= 2, 10)
    f.spin_for(0.5)
    f.frames.clear()
    f.send_set(202, 0)
    f.spin_for(1.5)
    got = f.status_of('r2')
    if states(got) == ['STARTED', 'DONE'] and f.frames == []:
        ok(name)
    else:
        fail(name, f'status={fmt(got)} frames={frames_fmt(f.frames)}')


SCENARIOS = {
    'endpoints': scenario_endpoints,
    'once': scenario_once,
    'no_input': scenario_no_input,
    'partial': scenario_partial,
    'tolerance': scenario_tolerance,
    'continuous': scenario_continuous,
}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('scenario', choices=sorted(SCENARIOS))
    ap.add_argument('--tolerance-ns', type=int, default=None)
    args = ap.parse_args()
    if args.scenario == 'tolerance' and args.tolerance_ns is None:
        ap.error('tolerance needs --tolerance-ns')
    rclpy.init()
    f = Fake()
    if ready(f):
        SCENARIOS[args.scenario](f, args)
    f.destroy_node()
    rclpy.shutdown()
    print(f'driver {args.scenario}: {fails} check(s) failed' if fails
          else f'driver {args.scenario}: all checks passed')
    return 1 if fails else 0


if __name__ == '__main__':
    sys.exit(main())

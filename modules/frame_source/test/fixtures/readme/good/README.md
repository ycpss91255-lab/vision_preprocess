# frame_source (readme_check fixture)

## 用途

Fixture for test/sh/readme_test.sh.

## 輸入與輸出

| port | type |
|---|---|
| `color` | `sensor_msgs/msg/Image` |
| `frame` | `vision_interfaces/msg/Frame` |

## 參數與預設值

| 參數 | 預設值 |
|---|---|
| `tolerance_ns` | `10000000` |
| `buffer_size` | 10 |
| `scheduler.step` | `frame_source` |
| `scheduler.node` | `/pipeline_scheduler` |
| `scheduler.wiring.enabled` | `true` |
| `scheduler.input_buffer` | `8` |
| `topics.<dir>.<port>` | `~/<dir>/<port>` |
| `qos.{input,output}.*.reliability`, `qos.<dir>.<port>.depth` | see config |

## 使用方式

ros2 launch frame_source_ros frame_source.launch.xml

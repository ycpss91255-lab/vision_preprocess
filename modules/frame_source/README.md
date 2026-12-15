# frame_source

取一幀並蓋上請求編號：把相機的彩色影像、對齊後的深度與相機內參組成一個 `vision_interfaces/msg/Frame`，帶上排程器給的 `request_id` 發布。是 pipeline 的第一步（vision_preprocess#1）。

## 用途

相機驅動（例 realsense_ros2）發出的影像不帶請求編號，但 pipeline 的每個輸出都要帶同一個請求編號（D14）。frame_source 收下三個輸入，依排程器指令挑出時間戳相符的一組，蓋上 `request_id` 後發布成一則 `Frame`。

- 只組合與蓋編號，不做影像處理（去畸變、縮放等不在範圍內）。
- 核心邏輯在純 Rust crate `frame_source_core`（`core/`，不 import ROS）；ROS 2 外層是 `frame_source_ros`（`ros/`，rclrs），node 名稱 `frame_source`。

## 輸入與輸出

port 與 `module.toml` 一致；topic 名稱由參數 `topics.<dir>.<port>` 決定（預設 `~/<dir>/<port>`）。參數值原樣交給 rcl（由 rcl 展開 `~`），所以 `-r ~/input/<port>:=...` 只在參數維持預設值時生效，`-p` 優先於 `-r`。

| 方向 | port | 型別 | 預設 topic | 說明 |
|---|---|---|---|---|
| 輸入 | `color` | `sensor_msgs/msg/Image` | `~/input/color` | 彩色影像 |
| 輸入 | `depth` | `sensor_msgs/msg/Image` | `~/input/depth` | 已對齊到彩色影像的深度 |
| 輸入 | `camera_info` | `sensor_msgs/msg/CameraInfo` | `~/input/camera_info` | 相機內參 |
| 輸出 | `frame` | `vision_interfaces/msg/Frame` | `~/output/frame` | 時間戳相符的一組，帶 `request_id` |

depth 與 camera_info 可由 `inputs.depth.enabled`、`inputs.camera_info.enabled` 關閉：關閉的輸入不訂閱、不參與配對，在 `Frame` 中是空訊息（該型別的預設值）；color 一定開啟。

三個輸入都是外部輸入、不帶 `request_id`：排程器整合套件不配對它們，ONCE 不等它們到達；node 自己保留每個輸入最近 `buffer_size` 則。

`Frame` 的內容：

| 欄位 | 值 |
|---|---|
| `header.request_id` | 指令的 `request_id`（CONTINUOUS 時是啟動它的 `request_id`） |
| `header.stamp` | 彩色影像的 `header.stamp` |
| `header.frame_id` | 彩色影像的 `header.frame_id` |
| `color`、`depth`、`camera_info` | 收到的原訊息，不修改；關閉的輸入為空訊息 |

時間戳比較用奈秒（`sec * 1e9 + nanosec`）；一組三者的差距是最大與最小時間戳之差。

## 排程器指令

經 pipeline_scheduler 的整合套件 `pipeline_scheduler_step`（doc/contract.md 第 5 章）接收 `StepCommand`、回報 `StepStatus`。node 訂閱 `<scheduler.node>/step_command`、`<scheduler.node>/wiring`，發布到 `<scheduler.node>/step_status`；只處理 `step` 等於 `scheduler.step` 的指令。

| 指令 | 行為 |
|---|---|
| `ONCE(r)` | 回報 `STARTED`；取最近一組差距不超過 `tolerance_ns` 的三者，以 `request_id = r` 發布一則 `Frame`，回報 `DONE`。找不到時回報 `FAILED`，不會卡住。`max_age_ns` > 0 時，若這組的年齡（node 的 ROS clock 現在時間減 color 時間戳，支援 sim time）超過 `max_age_ns` 也回報 `FAILED`；等於上限仍成功，color 時間戳晚於現在時間不算過期 |
| `CONTINUOUS(r)` | 回報 `STARTED`；之後每湊出新的一組就發布一則 `Frame`，`request_id` 都是 `r`（啟動持續模式的請求編號，G6） |
| `STOP` | 停止持續模式、回報 `DONE`；之後不再發布 |

CONTINUOUS 只發布 color 時間戳比上次發布更新的組；晚到、比上次發布舊但差距在 `tolerance_ns` 以內（含相等）的組丟棄。若配成的一組 color 時間戳比上次發布的倒退超過 `tolerance_ns`（rosbag 循環播放、sim time 重設、相機重啟），視為時間基準重置：清空三路緩衝、發布這一組並以它為新基準，記一則 warn log（含上次與這次的 color 時間戳），不另外回報 `StepStatus`。

`FAILED` 的 `detail`：

| 原因 | detail |
|---|---|
| 有輸入從沒收到過（NoInput） | `no input received for: <缺的輸入>`，例 `no input received for: color, depth, camera_info` |
| 每一組的差距都超過容許值（ToleranceExceeded） | `no timestamp-matched set: best spread <差距> ns exceeds tolerance <容許值> ns` |
| 配成的一組年齡超過上限（Stale） | `matched set is stale: age <年齡> ns exceeds max age <上限> ns` |
| 發布失敗 | `output 'frame': publish failed: <錯誤>` |

其餘情況由整合套件處理：持續模式中收到 `ONCE` 回報 `FAILED`（`step is running continuously`）、持續模式中再收 `CONTINUOUS` 先結束舊的再開始新的、未知 mode 回報 `FAILED`。持續模式中的發布錯誤只寫 log，不回報 `FAILED`。

## 參數與預設值

預設值只在 `config/frame_source.param.yaml`，以 `schema/frame_source.schema.json` 驗證；程式內不寫預設值，缺少或不合法時 node 啟動失敗並寫出參數名稱。

| 參數 | 預設值 | 說明 |
|---|---|---|
| `tolerance_ns` | `10000000` | 一組三者時間戳差距（最大減最小，ns）的上限，≥ 0。10 ms 為暫定值，待 #1 確認 |
| `buffer_size` | `10` | 每個輸入保留的訊息數，≥ 1；超過時丟最舊的 |
| `max_age_ns` | `0` | ONCE 配成的一組的年齡（現在時間減 color 時間戳，ns）上限，≥ 0；`0` 表示不檢查。CONTINUOUS 不受影響 |
| `scheduler.step` | `frame_source` | 本 node 的步驟名稱（`[[step]].name`）；由部署參數檔覆蓋 |
| `scheduler.node` | `/vision/pipeline_scheduler` | 排程器的絕對 node 名稱；由部署參數檔覆蓋 |
| `scheduler.wiring.enabled` | `true` | 是否套用排程器的接線公告（第 4 層） |
| `scheduler.input_buffer` | `8` | 每個配對輸入 port 保留的 request_id 數，≥ 1。本 node 沒有配對輸入，但整合套件要求有值 |
| `inputs.depth.enabled` | `true` | 是否訂閱 depth；`false` 時 `Frame.depth` 為空訊息 |
| `inputs.camera_info.enabled` | `true` | 是否訂閱 camera_info；`false` 時 `Frame.camera_info` 為空訊息 |
| `topics.<dir>.<port>` | `~/<dir>/<port>` | 各 port 的 topic 名稱，例 `topics.input.color` = `~/input/color` |
| `qos.{input,output}.*.reliability` | 輸入 `best_effort`、輸出 `reliable` | `reliable` 或 `best_effort` |
| `qos.{input,output}.*.durability` | `volatile` | `volatile` 或 `transient_local` |
| `qos.{input,output}.*.history` | `keep_last` | `keep_last` 或 `keep_all` |
| `qos.{input,output}.*.depth` | 輸入 5、輸出 10 | 佇列深度，≥ 1 |

輸入 QoS 照相機驅動的 sensor data（REP 2003）；輸出是處理階段之間的 reliable、volatile、keep last。

參數分層，後者覆蓋前者：

1. repo 參數檔 `config/frame_source.param.yaml`
2. 部署參數檔（launch 參數 `deploy_param_file`）
3. ROS param（啟動時 `-p`）
4. 排程器的接線公告（`Wiring`，只改 port 的 topic；`scheduler.wiring.enabled = false` 時忽略）

rcl 本身在有兩個 `--params-file` 時，後面參數檔的值會蓋過命令列的 `-p`；node 把命令列的 `-p` 規則原樣再交給自己當 node 專屬參數，所以第 3 層一定高於參數檔。帶 node 名稱前綴的 `-p <node>:<name>:=<value>` 對 node 沒有作用。

## log

核心只經 `log` crate 寫 log，node 把它們轉到自己的 ROS logger（rosout）。層級對應：trace、debug → DEBUG，info → INFO，warn → WARN，error → ERROR；印出與否由 ROS logger 的層級（`--log-level`）決定。同一個呼叫位置（檔案與行號）每秒最多轉送一則，不分層級，其餘丟棄。ROS log 記錄的檔案、行號與函式指向轉送處，不是原本寫 log 的地方。

## 使用方式

建置與測試全部在 Docker 內，在 `modules/frame_source/` 執行：

```sh
just test   # bats 單元規格（colcon build、cargo test、node 端對端）、參數 lint、README 檢查
just lint   # cargo fmt --check + cargo clippy -D warnings
just e2e    # 用本機 build 的 runtime 映像處理 example/ 合成輸入並比對（根目錄也可執行）
```

啟動（在 ROS 環境內，例 devel 映像）：

```sh
# 只用 repo 參數檔
ros2 launch frame_source_ros frame_source.launch.xml
# 加上部署參數檔（設定 scheduler.step、scheduler.node 等）
ros2 launch frame_source_ros frame_source.launch.xml deploy_param_file:=<部署參數檔>
# 或直接執行
ros2 run frame_source_ros frame_source --ros-args --params-file <參數檔>
```

只用 RGB 時，在部署參數檔關閉 depth 與 camera_info（範例值）：

```yaml
/**:
  ros__parameters:
    inputs:
      depth:
        enabled: false
      camera_info:
        enabled: false
```

launch 檔不設 namespace，由呼叫端（例 `push-ros-namespace`）決定。

就緒檢查：node 初始化完成後寫出就緒檔，`node_ready <node 全名>` 只讀本機狀態，適合 Docker healthcheck。

```sh
ros2 run frame_source_ros node_ready /vision/frame_source   # 0 就緒、1 未就緒、2 用法錯誤
```

就緒檔目錄是 `$ROS_NODE_READY_DIR`（未設時 `/tmp/ros_node_ready`）。檔名是 node 全名去掉開頭的 `/`、其餘 `/` 換成 `.`（`/t/frame_source` → `t.frame_source`）；內容是 `<pid> <starttime>`（`/proc/<pid>/stat` 第 22 欄），PID 被別的程序重用時不會算就緒。node 啟動時先刪掉舊的就緒檔（容器重啟留下的不算），參數、endpoint 與核心都準備好後才寫入，正常結束時刪除。

第一個 SIGINT 或 SIGTERM 讓 node 停止 spin、正常結束（刪除就緒檔）；同一種訊號第二次照預設動作處理，卡住的 node 仍可中斷。

## 相依

- `ghcr.io/ycpss91255-lab/ros_node-rs:main-rust-base`：ROS 2 Humble、Rust 1.85、rclrs 0.8 的建置映像
- [vision_interfaces](https://github.com/ycpss91255-lab/vision_interfaces) v0.1.0：`Frame`、`RequestHeader`（映像內 colcon build，Rust 經 ros-env 0.3）
- [pipeline_scheduler](https://github.com/ycpss91255-lab/pipeline_scheduler) v0.2.0-rc2：整合套件 `pipeline_scheduler_step`（Cargo git 相依）與 `pipeline_scheduler_msgs`（映像內 colcon build）

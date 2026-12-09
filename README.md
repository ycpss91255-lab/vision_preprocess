# vision_preprocess

vision 系統的**前處理模組集合**：影像送進模型前的處理，例如去畸變、縮放、色彩轉換、對齊、裁切。架構決策見 [vision_system#1](https://github.com/ycpss91255-lab/vision_system/issues/1)。

## 收錄規則

- 一個模組一個 Dockerfile，放在 `modules/<name>/`。
- **只收小模組**：不使用模型權重、也不依賴深度學習框架的模組（D20、D21）。大模組（例如需要模型）各自開獨立 repo。
- 來源可以是 ROS 官方套件、硬體廠商、主流開源專案或自己寫的模組。第三方 ROS 套件可以先直接使用，之後再把 ROS 部分剝離（D10）。
- 自己寫的模組以 Rust 為主（D8、D31）。核心不綁 ROS，ROS 2 只作為最外層的通訊方式（D9）。
- 每個模組要驗證自己的輸入與輸出，並用一份 TOML 宣告輸入、輸出的名稱和型別（D18、D32）；整個系統的驗證在 `vision_system` 做。
- 模組之間怎麼串接，由 [`pipeline_scheduler`](https://github.com/ycpss91255-lab/pipeline_scheduler) 的 `config.toml` 決定（D2、D14），模組本身不知道上下游是誰。

## 模組

| 模組 | 說明 |
|---|---|
| [frame_source](modules/frame_source/README.md) | 取一幀並蓋上請求編號：彩色、深度、相機內參組成 `vision_interfaces/msg/Frame`，由排程器指揮 |

# Quick Translate 划词翻译工具 技术设计

Feature Name: quick-translate
Updated: 2026-12-11

## Description

Windows 桌面端划词翻译工具，基于 Tauri 2（Rust 核心 + WebView 前端）。核心链路：全局鼠标钩子检测拖选 → 模拟 Ctrl+C 读取选中文本 → 调用免费翻译接口英译中 → 在鼠标位置弹出无边框置顶气泡展示译文。选 Tauri 2 的理由：安装包约 4-6MB（满足 <10MB），运行内存约 50MB（满足 <80MB），Rust 生态提供成熟的全局输入监听（rdev）、按键模拟（enigo）、剪贴板（arboard）与托盘（tray-icon）支持。

## Architecture

```mermaid
graph TD
    A["全局鼠标钩子 input_monitor (rdev)"] --> B["划词判定: 位移大于8px"]
    B --> C["前台进程检查 excluded_apps"]
    C --> D["选中文本捕获 capturer"]
    D --> D1["arboard 记录旧剪贴板"]
    D --> D2["enigo 模拟 Ctrl+C"]
    D --> D3["arboard 读取新内容并比对"]
    D3 --> E["文本预处理: 截断5000字/去重"]
    E --> F["翻译引擎链 translator"]
    F --> F1["Google 免费端点 (主)"]
    F --> F2["MyMemory 端点 (备)"]
    F --> G["气泡窗口 bubble (Tauri WebviewWindow)"]
    G --> H["前端渲染 HTML/CSS/JS 原生"]
    I["系统托盘 tray"] --> J["使用说明/退出"]
    K["配置文件 config.json"] -.-> C
    K -.-> G
```

进程与线程模型：

- 主线程：Tauri 事件循环（窗口、托盘、前端 IPC）
- 钩子线程：`rdev::listen` 阻塞循环，通过 mpsc 通道把鼠标事件发给工作线程
- 工作线程（tokio runtime）：执行划词捕获（同步 API 放 `spawn_blocking`）与异步翻译请求

## Components and Interfaces

### 1. input_monitor（Rust 模块）

- `rdev::listen` 注册全局鼠标钩子（Windows 为 `WH_MOUSE_LL` 低级钩子）
- 记录左键按下坐标；释放时计算欧氏距离，距离 > 8px 视为拖选
- 通过 `std::sync::mpsc::Sender<MouseEvent>` 将 `DragSelect { x, y }` 发给工作线程
- 纯逻辑函数 `is_drag_select(press, release) -> bool` 独立实现以便单元测试

### 2. capturer（Rust 模块）

- `foreground_process() -> Option<String>`：`GetForegroundWindow` → `GetWindowThreadProcessId` → `QueryFullProcessImageNameW` 提取 exe 文件名（小写）；UWP 应用会返回 `applicationframehost.exe`，随默认排除列表一并处理
- 捕获流程（`capture_text() -> Option<String>`）：
  1. `arboard::Clipboard::new()` 读取并暂存旧剪贴板内容（文本或图片标记）
  2. `enigo::Enigo` 模拟 `Ctrl+C`（key down ctrl → click c → key up ctrl）
  3. 等待 80ms 后读取新剪贴板内容
  4. 新旧内容一致 → 返回 None；不一致 → 返回新文本
  5. 通过 `spawn_blocking` 在 200ms 后将剪贴板恢复为旧内容，避免破坏用户剪贴板
- 所有 win32/arboard/enigo 调用失败均静默返回 None，保证钩子线程存活

### 3. translator（Rust 模块）

```rust
#[async_trait]
trait Translator: Send + Sync {
    async fn translate(&self, text: &str) -> Result<String, TranslateError>;
}
```

- `GoogleFreeTranslator`：`GET https://translate.googleapis.com/translate_a/single?client=gtx&sl=en&tl=zh-CN&dt=t&q={text}`，响应为嵌套数组 JSON，解析 `response[0]` 中各段 `trans` 拼接；解析逻辑 `parse_google_response(&str) -> Result<String>` 独立函数便于测试
- `MyMemoryTranslator`（备用）：`GET https://api.mymemory.translated.net/get?q={text}&langpair=en|zh-CN`，取 `responseData.translatedText`
- `TranslatorChain`：按顺序尝试，`reqwest::Client` 超时 3s，使用 `rustls-tls`（免 OpenSSL，Windows 构建简单）

### 4. bubble（Tauri WebviewWindow + 前端）

- 窗口配置：`decorations: false, transparent: true, always_on_top: true, skip_taskbar: true, focus: false, resizable: false`，初始尺寸 320x120，按内容自适应（上限 480x360）
- 显示位置：鼠标释放点偏移 (16, 16)；越界时向左/向上翻转；通过 `set_position` 定位
- 状态机：`Hidden → Showing(auto-close 8s) → Pinned(鼠标进入) → Hidden(鼠标离开/Esc)`
- Rust ↔ 前端事件：
  - `translate://result` payload: `{ original, translated, engine, elapsed_ms, ok, error }`
  - 前端 `Esc` → `window.__TAURI__.event.emit("bubble://close")`
  - 失败气泡"重试"按钮 → `bubble://retry`
- 新划词到达时复用同一窗口，更新内容并重置计时（全局只存在一个气泡实例）
- 前端为单个 `index.html` + 内联 CSS/JS，零 npm 依赖

### 5. tray（Rust 模块）

- `tauri tray-icon`：图标 + 菜单项（使用说明 / 退出）
- "使用说明" 打开设置窗口（显示用法、排除列表编辑指引、版本号）
- "退出" → `app.exit(0)`
- 主窗口 `visible: false`，任务栏无条目

### 6. config（Rust 模块）

- 路径：`%APPDATA%/quick-translate/config.json`
- 结构：`{ "excluded_apps": ["windowsterminal.exe","cmd.exe","powershell.exe","applicationframehost.exe"], "auto_close_ms": 8000, "drag_threshold_px": 8 }`
- 文件不存在时写入默认配置；每次划词时按文件 mtime 决定是否重读（避免 fs watch 复杂度）

## Data Models

```rust
struct TranslationResult {
    original: String,
    translated: String,
    engine: String,       // "google-free" | "mymemory"
    elapsed_ms: u64,
    ok: bool,
    error: Option<String>,
}

enum TranslateError {
    Network(reqwest::Error),
    Parse(String),
    Empty,
}

struct DragSelectEvent { x: f64, y: f64 }   // mpsc 消息，鼠标释放坐标

struct AppConfig {
    excluded_apps: Vec<String>,
    auto_close_ms: u32,
    drag_threshold_px: u32,
}
```

## Correctness Properties

- C1 剪贴板无痕：划词读取完成后 200ms 内将剪贴板恢复为用户原内容；恢复失败静默
- C2 去重：相同文本 500ms 内只触发一次翻译（`last_text: RwLock<(String, Instant)>`）
- C3 单实例气泡：任意时刻至多一个气泡窗口；新划词复用并重置状态
- C4 健壮性：钩子线程、捕获、翻译中任何一步失败均静默或提示，进程持续运行
- C5 排除优先：排除列表命中时在模拟按键之前短路返回，零副作用

## Error Handling

| 场景 | 处理 |
|------|------|
| 前台进程名读取失败 | 按空排除列表继续（需求 6.4） |
| 模拟按键/剪贴板读写失败 | 静默返回 None，跳过本次划词 |
| 主接口网络失败/超时 | 自动切换备用接口 |
| 主备均失败 | 气泡显示"翻译失败"+ 重试按钮（`bubble://retry` 重新走翻译链） |
| 选中文本为空或全空白 | 不弹气泡 |
| 剪贴板被其他进程占用 | arboard 返回错误，静默跳过 |
| rdev 钩子线程 panic | `catch_unwind` 包裹并重启监听线程 |

## Test Strategy

- **单元测试（cargo test，本环境可跑）**：
  - `parse_google_response`：真实响应样例、畸形 JSON、空结果
  - `is_drag_select`：阈值边界（7px/8px/9px）
  - 文本截断（5000 字符边界）、去重窗口逻辑
  - 配置解析：缺省字段回退、非法 JSON 回落默认值
- **编译验证（本环境）**：`cargo check` + `cargo clippy` 通过；`cargo test` 全绿
- **Windows 手动验收清单**（交付用户）：浏览器/Word/记事本划词弹出气泡；终端应用划词无副作用；复制大段文本 > 5000 字符被截断；断网时显示失败并可重试；托盘退出彻底结束进程
- **性能验收**：安装包体积 `ls` 校验 < 10MB；任务管理器观察内存 < 80MB

## References

[^1]: (Website) - Tauri 2 Documentation https://v2.tauri.app/
[^2]: (Website) - rdev crate https://crates.io/crates/rdev
[^3]: (Website) - enigo crate https://crates.io/crates/enigo
[^4]: (Website) - arboard crate https://crates.io/crates/arboard
[^5]: (Website) - Google Translate free endpoint (client=gtx) 社区文档 https://github.com/ssut/py-googletrans

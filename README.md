# Quick Translate

Windows 桌面端划词翻译工具：在任意软件中选中英文文本，自动弹出中文翻译气泡。

- 轻量：基于 Tauri 2，安装包约 4-6 MB，常驻内存约 50 MB
- 快速：划词后气泡 1 秒内出现，译文流式就绪即更新
- 开箱即用：默认使用 Google 免费翻译接口（失败自动切换 MyMemory 备用接口），无需注册任何账号或 API Key
- 剪贴板无痕：划词读取后自动恢复你的原剪贴板内容
- 终端保护：Windows Terminal / cmd / PowerShell 中划词不会触发模拟复制

需求与设计文档见 `.monkeycode/specs/quick-translate/`。

## 使用方法

1. 启动后程序驻留系统托盘（任务栏无窗口条目）
2. 在任意软件中用鼠标拖选英文文本，松开鼠标自动弹出翻译气泡
3. 气泡 8 秒无操作自动消失；鼠标移入可停留查看；按 Esc 立即关闭
4. 翻译失败时点击气泡内"重试"按钮
5. 双击托盘图标查看使用说明；托盘右键菜单可退出

## 配置

配置文件位于 `%APPDATA%\quick-translate\config.json`（首次启动自动生成）：

```json
{
  "excluded_apps": ["windowsterminal.exe", "cmd.exe", "powershell.exe", "pwsh.exe", "conhost.exe", "applicationframehost.exe"],
  "auto_close_ms": 8000,
  "drag_threshold_px": 8.0
}
```

- `excluded_apps`：忽略划词的应用可执行文件名（模拟复制会干扰终端，默认排除终端类应用）
- `auto_close_ms`：气泡自动关闭时长
- `drag_threshold_px`：判定为拖选的最小鼠标位移

修改后保存即生效（下次划词时自动重读）。

## Windows 构建

前置条件：

1. Rust（MSVC 工具链）：https://rustup.rs 安装
2. Microsoft C++ Build Tools：https://visualstudio.microsoft.com/visual-cpp-build-tools/ （勾选"使用 C++ 的桌面开发"）
3. WebView2 Runtime：Windows 10/11 通常已内置

构建命令：

```bash
cargo install tauri-cli --version "^2"
cargo tauri build
```

安装包输出路径：

```text
src-tauri/target/release/bundle/nsis/Quick Translate_0.1.0_x64-setup.exe
```

开发调试模式：

```bash
cargo tauri dev
```

## 项目结构

```text
src/                      前端（气泡窗口、使用说明窗口，原生 HTML/CSS/JS）
src-tauri/src/
  lib.rs                  应用装配：托盘、输入监听线程、划词工作线程、事件桥
  input.rs                rdev 全局鼠标钩子：拖选判定、Esc 监听（崩溃自动重启）
  capturer.rs             选中文本捕获：模拟 Ctrl+C、剪贴板读写与恢复、前台进程名
  translator.rs           翻译引擎链：Google 免费端点(主) + MyMemory(备)、响应解析
  config.rs               配置加载/热重载、文本截断
  tray.rs                 系统托盘图标与菜单
```

## 技术要点

- 划词链路：鼠标释放（位移 > 8px）→ 前台进程排除检查 → 暂存旧剪贴板 → 模拟 Ctrl+C → 读新剪贴板比对 → 截断至 5000 字符 → 500ms 去重 → 异步翻译 → 气泡展示
- 翻译引擎顺序尝试，单请求 3 秒超时；超过 1200 字符自动改用 POST 避免 GET URL 超长
- rdev 钩子线程 panic 自动重启，任何单步失败均静默或提示，进程持续运行

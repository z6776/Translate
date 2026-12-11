# Requirements Document: Quick Translate（划词翻译工具）

Feature Name: quick-translate
Updated: 2026-12-11

## Introduction

一款 Windows 桌面端划词翻译工具。用户在任意软件中选中英文文本后，系统自动将其翻译为简体中文，并以悬浮气泡形式在鼠标位置附近展示。软件定位为轻量常驻工具：安装包小、内存占用低、响应快、开箱即用（无需注册任何账号或 API Key）。

## Glossary

- **系统**：Quick Translate 桌面应用程序
- **划词**：用户在任意前台应用中用鼠标左键拖选文本的操作
- **选中文本**：划词后通过模拟复制操作从剪贴板读取的文本内容
- **气泡**：无边框、置顶、跟随鼠标释放位置的悬浮翻译结果窗口
- **翻译接口**：提供英文到简体中文翻译服务的 HTTP 接口
- **主翻译接口**：Google 翻译免费端点（translate.googleapis.com，client=gtx）
- **备用翻译接口**：主接口失败时自动启用的免费翻译端点
- **排除列表**：忽略划词动作的应用程序可执行文件名列表
- **拖选位移**：鼠标左键按下位置与释放位置之间的直线距离

## Requirements

### Requirement 1: 全局划词捕获

**User Story:** AS 用户，I want 在任意软件中选中英文文本后自动触发翻译，so that 我无需切换窗口或手动粘贴即可理解英文内容。

#### Acceptance Criteria

1. WHEN 用户在任意前台应用中释放鼠标左键且拖选位移大于 8 像素，系统 SHALL 在 500ms 内检测到划词动作
2. WHEN 系统检测到划词动作，系统 SHALL 通过模拟 Ctrl+C 复制操作读取剪贴板内容作为选中文本
3. IF 模拟复制后剪贴板内容与划词动作前记录的剪贴板内容一致，系统 SHALL 判定本次划选未选中文本并保持静默
4. IF 选中文本长度超过 5000 字符，系统 SHALL 截断至前 5000 字符后进行翻译
5. WHEN 系统在 500ms 内对同一文本重复触发划词，系统 SHALL 跳过重复翻译并保持现有气泡显示

### Requirement 2: 英译中翻译

**User Story:** AS 用户，I want 选中的英文被自动翻译为流畅的简体中文，so that 我能快速理解英文内容。

#### Acceptance Criteria

1. WHEN 系统获取到选中文本，系统 SHALL 调用翻译接口将英文翻译为简体中文
2. WHEN 翻译请求发出后 3 秒内未收到响应，系统 SHALL 终止该请求并判定本次翻译失败
3. IF 主翻译接口请求失败，系统 SHALL 自动改用备用翻译接口完成本次翻译
4. IF 主备接口均请求失败，系统 SHALL 在气泡中显示"翻译失败"提示与重试按钮

### Requirement 3: 气泡展示

**User Story:** AS 用户，I want 翻译结果以不打扰的方式出现在鼠标附近，so that 我可以边阅读边看译文。

#### Acceptance Criteria

1. WHEN 翻译结果返回，系统 SHALL 在鼠标释放位置附近显示气泡窗口
2. WHILE 气泡处于显示状态，系统 SHALL 将气泡置顶于所有窗口之上且不在任务栏显示
3. WHEN 气泡显示后 8 秒内鼠标未进入气泡区域，系统 SHALL 自动关闭气泡
4. WHEN 鼠标进入气泡区域，系统 SHALL 保持气泡显示直至鼠标离开气泡区域
5. WHEN 用户在气泡显示期间按下 Esc 键，系统 SHALL 立即关闭气泡
6. IF 翻译失败，系统 SHALL 在气泡中显示失败提示并提供点击重试入口

### Requirement 4: 性能与轻量

**User Story:** AS 用户，I want 软件轻便快速，so that 常驻后台不影响电脑性能且不占磁盘空间。

#### Acceptance Criteria

1. WHEN 划词动作触发且网络正常，系统 SHALL 在 1.5 秒内完成从划词到气泡显示译文的全过程
2. WHILE 应用常驻后台，系统 SHALL 保持内存占用低于 80MB
3. 系统 SHALL 将 Windows 安装包体积控制在 10MB 以内
4. WHEN 应用启动，系统 SHALL 在 1 秒内完成启动并进入托盘待命状态

### Requirement 5: 托盘常驻

**User Story:** AS 用户，I want 软件在后台常驻运行，so that 我随时可用划词翻译且桌面保持整洁。

#### Acceptance Criteria

1. WHILE 应用运行中，系统 SHALL 在系统托盘显示应用图标
2. WHILE 应用运行中，系统 SHALL 隐藏任务栏窗口条目
3. WHEN 用户点击托盘菜单中的"退出"，系统 SHALL 结束进程
4. WHEN 用户双击托盘图标，系统 SHALL 显示包含使用说明的设置窗口

### Requirement 6: 应用排除

**User Story:** AS 用户，I want 在终端等敏感应用中划词不触发模拟复制，so that 划词功能干扰终端正常操作。

#### Acceptance Criteria

1. WHILE 前台应用的可执行文件名在排除列表中，系统 SHALL 忽略划词动作且执行模拟复制
2. 系统 SHALL 默认将 Windows Terminal、cmd、PowerShell 的可执行文件名加入排除列表
3. WHEN 用户编辑配置文件中的排除列表并保存，系统 SHALL 在下一次划词时应用新列表
4. IF 系统读取前台应用进程名失败，系统 SHALL 按排除列表为空的情形继续处理划词

## Out of Scope（v1 范围外）

- 翻译历史记录与收藏
- 多语言互译（v1 仅支持英 → 简体中文）
- OCR 截图翻译
- 开机自启动
- TTS 朗读
- macOS / Linux 支持

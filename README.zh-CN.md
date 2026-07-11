# Foreground Logger

一个 Windows 系统托盘后台工具，静默监控当前前台窗口，并将活动记录到本地 SQLite 数据库中。附带内置 GUI 查看器，用于分析电脑使用情况。

## 功能

- **静默后台记录** — 在系统托盘运行，每秒采样一次
- **活动检测** — 记录你是否正在使用键盘/鼠标（空闲阈值：1.5 秒）
- **托盘状态指示** — 绿点 = 活跃，红点 = 空闲
- **开机自启** — 安装脚本自动添加注册表 `Run` 项
- **本地 SQLite 存储** — 无网络、无遥测
- **GUI 日志查看器** — 交互式时间线（缩放/拖拽）、饼图（带程序图标）、可筛选数据表
- **程序图标** — 自动提取并显示每个应用的 Windows 原生图标
- **泳道-饼图联动** — 鼠标悬停在时间线段上时，饼图中对应条目高亮并绘制连接折线
- **颜色编码时间线** — 活跃线段使用饼图中对应的程序颜色；空闲线段显示斜线纹理
- **时间标尺** — 时间线下方的可缩放标尺，自适应刻度标签
- **日历日期选择** — 自定义弹窗，快速切换日期
- **国际化** — 中文/英文 UI 切换

## 二进制文件

| 文件 | 源码 | 用途 |
|---|---|---|
| `foreground-logger.exe` | `src/main.rs` | 后台托盘记录器 |
| `log-viewer.exe` | `src/bin/log-viewer.rs` | GUI 活动查看器 |

## 安装

### 方式一：下载 release 压缩包（推荐）

从 [Releases 页面](https://github.com/ChenXin-2009/foreground-logger/releases) 下载 `foreground-logger-v1.1.0.zip`，解压后双击 `install.bat`。

### 方式二：安装脚本（从源码编译）

双击 `install.bat`，脚本将自动：

1. 检测 Rust 环境，缺失则自动下载安装
2. 执行 `cargo build --release` 编译两个程序
3. 将 `foreground-logger.exe` 复制到 `%LOCALAPPDATA%\foreground-logger\`
4. 添加开机自启注册表项
5. 立即启动记录器

### 方式二：手动编译

```powershell
cargo build --release
copy target\release\foreground-logger.exe %LOCALAPPDATA%\foreground-logger\
start %LOCALAPPDATA%\foreground-logger\foreground-logger.exe
```

## 使用方法

- **记录器** — 安装后自动运行。右键点击托盘图标 → **Exit** 退出。
- **查看器** — 运行 `log-viewer.exe` 打开活动仪表盘：
  - **泳道图**（顶部）：彩色线段按程序显示活跃/空闲；拖拽平移、滚轮缩放；悬停查看详情
  - **时间标尺**（泳道图下方）：自适应刻度（3小时/1小时/15分钟）
  - **饼图**（右侧面板）：程序使用分布，带原生图标
  - **连接折线**：悬停泳道段时，折线指向饼图中对应条目
  - **数据表**（下方）：可按应用名称搜索筛选；每行显示时间戳、进程和活跃状态
  - **日历弹窗**：点击日期打开月历导航，含"今天"按钮
  - **语言切换**：中英文一键切换

## 数据存储

- **位置**：`%LOCALAPPDATA%\foreground-logger\activity.db`
- **表结构**：

```sql
CREATE TABLE activity(
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp INTEGER NOT NULL,        -- Unix 纪元秒数（UTC）
    process_name TEXT NOT NULL DEFAULT '',
    window_title TEXT NOT NULL DEFAULT '',
    mouse_active INTEGER NOT NULL DEFAULT 0  -- 1 = 活跃，0 = 空闲
);
```

## 卸载

运行 `uninstall.bat`，脚本将终止进程、删除注册表项，并询问是否删除数据目录。

## 系统要求

- **Windows**（使用 Win32 API — Vista / 7 / 8 / 10 / 11）
- **Rust**（`install.bat` 会自动安装）

## 编译

```powershell
cargo build --release
```

## 许可证

MIT

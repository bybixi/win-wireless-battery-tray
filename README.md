# 无线外设电量托盘

在 Windows 任务栏查看鼠标、耳机和手柄的剩余电量。默认只占一个图标，悬停即可查看三台设备。右键打开面板，还可以监测电脑功耗与硬件状态。

**[下载 Windows x64 单文件版](https://github.com/bybixi/win-wireless-battery-tray/releases/latest/download/WirelessBatteryTray.exe)** · [版本更新](CHANGELOG.md) · [所有发行版](https://github.com/bybixi/win-wireless-battery-tray/releases)

![深浅色托盘图标对照，含四种样式、六种状态及实际尺寸](docs/Tray-icons.png)

上方为 24 像素图标的两倍预览，下方展示 16、20、24 和 32 像素的实际效果。蓝牙条和电池条用青绿色表示常规电量，21%–35% 显示琥珀色，20% 及以下显示红色。充电时为亮绿色，离线时为灰色。

## 开始使用

1. 将 EXE 保存到有写入权限的固定目录，双击运行。Rust 版无需 Python。
2. 在任务栏右侧找到图标。若图标被折叠，可从隐藏图标区拖到任务栏。
3. 左键立即刷新，右键调整显示模式、图标样式、刷新间隔和开机自启。设置保存在程序旁的 `config.json`。

**从 1.x 升级**　先在旧版关闭自启并退出托盘。保留原来的 `config.json`，将新版 EXE 放到它旁边，再启动并开启新版自启。两个版本的自启项相互独立。

## 如何选择托盘图标

| 模式 | 显示规则 |
| --- | --- |
| 智能 | 优先显示正在充电且电量不高于 80% 的设备。多台符合条件时选电量最低的，其余时间显示电量最低的在线设备。 |
| 仅最低 | 始终优先显示电量最低的在线设备。 |
| 全部 | 各启用设备分别占用一个图标。 |

四种样式可自由搭配。想快速认出设备可选**蓝牙条**或**图标 + %**，主要看数值可选**纯数字**或**电池 + %**。蓝牙条是显示样式，同样适用于接收器和 USB 连接。

## 支持的设备

| 设备 | 连接方式 | 读数来源 |
| --- | --- | --- |
| 雷蛇毒蝰 V2 Pro | 2.4 GHz 接收器、USB | 雷蛇 HID 电量与充电状态 |
| 漫步者 HECATE G3 无线版 | 2.4 GHz 接收器、USB | 耳机 HID 状态报文 |
| Xbox Elite 2 | 蓝牙 LE、Xbox 无线适配器、USB | 蓝牙优先直读 GATT，失败时回退到 Windows 缓存。适配器按 XInput 四档估算，有线模式可能只显示连接状态。 |

Xbox 手柄重连时上报值可能跳变。若低电量提示灯与软件读数冲突，请优先参考手柄指示灯。

## 硬件监测

右键托盘，选择 **此电脑 → 硬件监测**。点击传感器行查看最近 1–30 分钟的曲线，可将读数放进置顶小窗或托盘，也可设置阈值提醒。**导出统计**保存当前、最低、最高和平均值，**记录 CSV** 按采样间隔连续写入。

可用项目由硬件和驱动决定，包括电池健康度、充放电功率、CPU 封装功耗、GPU、内存、磁盘和网络。NVIDIA 详情默认关闭，打开后可能唤醒独显。关闭监测窗口即可停止硬件采样。

电池功率正值表示充电，负值表示放电。点击 **输入功率 · 估算** 可调整其他负载和转换效率。估算区间无法确认 USB-C 实际输入功率或 PD 协商档位。

## 命令行与构建

| 参数 | 用途 |
| --- | --- |
| `--settings` / `--panel` | 打开设置窗口或托盘面板 |
| `--monitor` | 打开硬件监测 |
| `--once` / `--scan` | 查询外设电量或列出受支持的 HID 接口 |
| `--sensors` | 输出硬件读数，可加 `--nvidia` |
| `--install` / `--uninstall` | 开启或关闭当前用户的 Rust 版自启 |
| `--quit` | 退出 Rust 托盘 |

在 Windows x64 安装稳定版 Rust 后，从仓库根目录执行以下命令。

```powershell
cd rust
cargo test --locked --release
cargo build --locked --release
.\target\release\wireless-battery-tray.exe --settings
```

Rust 源码位于 [rust](rust)。根目录保留 [Python 兼容版](razer_battery.py)，需要高级 HID 调试和标定时可运行 `python razer_battery.py --debug-ui`。

## 许可

[MIT](LICENSE)

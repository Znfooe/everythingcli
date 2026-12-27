## 先选电脑，只下载一个文件

| 你的电脑 | 点这里下载，只选一个 | 下载后怎么用 |
| :--- | :--- | :--- |
| **Windows 10 / 11**（64 位 x64） | [**01 · Windows 安装版（推荐）.exe**](https://github.com/Znfooe/everythingcli/releases/download/v0.2.0/01-everythingcli-Windows-10-11-64bit-Setup-v0.2.0.exe) | 双击安装，之后从桌面或开始菜单打开。 |
| **苹果电脑 Mac**（macOS 13 或更新） | [**02 · Mac 通用安装包 .dmg**](https://github.com/Znfooe/everythingcli/releases/download/v0.2.0/02-everythingcli-Mac-Universal-Apple-and-Intel-v0.2.0.dmg) | 双击，把 everythingcli 拖到 Applications（应用程序），再从那里打开。**M 系列和 Intel 都用这个包。** |
| Windows 64 位，不想安装 | [03 · Windows 免安装版 .zip](https://github.com/Znfooe/everythingcli/releases/download/v0.2.0/03-everythingcli-Windows-64bit-Portable-v0.2.0.zip) | 右键「全部解压」，打开文件夹，双击 `everythingcli-desktop.exe`。 |

`Source code` 是给开发者的源码，**不是安装包**。[SHA256SUMS.txt](https://github.com/Znfooe/everythingcli/releases/download/v0.2.0/SHA256SUMS.txt) 是校验清单，不需要安装。

## 装好后试一试

打开 **everythingcli → 接入软件 → 使用示例**。按提示接入随附的 LabelDesk，试运行一次，核对导出的 PNG 后再授权。去「动作库」复制命令，或到「设置」复制本机的 MCP 配置。

- 支持目录扫描、主程序推荐和逐项授权，扫描过程不运行候选程序。
- 允许用界面示范把输入、点击、读取结果或文件导出组合成命令。并非所有软件都能被自动识别和操作。
- 配置保存在本机，不需要模型密钥。Mac 读取或操作窗口需要为发起操作的应用开启[辅助功能权限](https://support.apple.com/zh-cn/guide/mac-help/mh43185/mac)。7-Zip 只读适配仅支持 Windows。

Windows 界面使用 [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/)。本版 Windows 程序未签名；Mac 使用本地签名，未经 Apple 公证，首次打开时系统可能提示无法验证开发者。请先确认下载来源和校验值，参考 [Apple 的说明](https://support.apple.com/zh-cn/guide/mac-help/mh40616/mac)。

**升级与卸载**：本次为首次公开发布。不会自动搬迁原有测试版的数据。安装版卸载后保留用户配置，准备清空时请先在软件库中撤销接入。详见[使用说明与常见问题](https://github.com/Znfooe/everythingcli/blob/v0.2.0/docs/guide.md)。

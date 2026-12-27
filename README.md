# everythingcli · 万物皆可 CLI

把你在桌面软件里反复做的操作变成命令，交给终端或支持本地 MCP 的 AI 客户端调用。**无需给软件打补丁，也不需要模型密钥。**

## 下载 v0.2.0

如果[发布页](https://github.com/Znfooe/everythingcli/releases)还没有对应版本，说明安装包仍在验证中，请不要把源码压缩包当作安装包。

| 你的电脑 | 点这里下载，只选一个 | 下载后怎么用 |
| :--- | :--- | :--- |
| **Windows 10 / 11**（64 位 x64） | [**01 · Windows 安装版（推荐）.exe**](https://github.com/Znfooe/everythingcli/releases/download/v0.2.0/01-everythingcli-Windows-10-11-64bit-Setup-v0.2.0.exe) | 双击安装，之后从桌面或开始菜单打开。 |
| **苹果电脑 Mac**（macOS 13 或更新） | [**02 · Mac 通用安装包 .dmg**](https://github.com/Znfooe/everythingcli/releases/download/v0.2.0/02-everythingcli-Mac-Universal-Apple-and-Intel-v0.2.0.dmg) | 双击，把 everythingcli 拖到 Applications（应用程序），再从那里打开。**M 系列和 Intel 都用这个包。** |
| Windows 64 位，不想安装 | [03 · Windows 免安装版 .zip](https://github.com/Znfooe/everythingcli/releases/download/v0.2.0/03-everythingcli-Windows-64bit-Portable-v0.2.0.zip) | 右键「全部解压」，打开文件夹，双击 `everythingcli-desktop.exe`。 |

`Source code` 是给开发者的源码，**不是安装包**。[SHA256SUMS.txt](https://github.com/Znfooe/everythingcli/releases/download/v0.2.0/SHA256SUMS.txt) 是校验清单，不需要安装。

Windows 界面使用 [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/)。本版 Windows 程序未签名；Mac 使用本地签名，未经 Apple 公证，首次打开时系统可能提示无法验证开发者。请先确认下载来源和校验值，参考 [Apple 的说明](https://support.apple.com/zh-cn/guide/mac-help/mh40616/mac)。

[所有版本](https://github.com/Znfooe/everythingcli/releases) · [第一次使用](docs/guide.md) · [从源码构建](docs/build.md) · [反馈问题](https://github.com/Znfooe/everythingcli/issues)

## 第一次用：让图形编辑器导出一张标签

随包的 **LabelDesk** 只有文字框、文件路径和导出按钮，它自己不接受导出命令。用它体验整个流程，无需接入自己的软件：

1. 打开 everythingcli，点 **接入软件 → 使用示例**，保留命令标识 `labels`，确认接入。
2. 点 **开始示范**，打开编辑器并载入三步示范。Mac 操作窗口时，需要为实际发起操作的应用授予[辅助功能权限](https://support.apple.com/zh-cn/guide/mac-help/mh43185/mac)。
3. 选择允许写入的文件夹，点 **试运行**。看到预期的 PNG 后，再点 **确认并授权**。
4. 保持编辑器窗口打开，在 **动作库 → 查看命令** 复制完整命令。下次只需要换文字和新文件名。

![为 LabelDesk 选择窗口控件、填写标签文字与文件路径，再点击导出 PNG 的三步示范](docs/labeldesk.png)

例如，Windows 在程序目录打开 PowerShell，已经允许写入 `D:\Labels` 时：

```powershell
.\everythingcli.exe --json labels export-png --text '样品 02' --out 'D:\Labels\02.png'
```

Mac 上，假设已授权「图片」下的 `Labels` 文件夹：

```bash
tool=/Applications/everythingcli.app/Contents/MacOS/everythingcli
"$tool" --json labels export-png --text '样品 02' --out "$HOME/Pictures/Labels/02.png"
```

## 接入你自己的软件

- **找主程序**：选择目录或拖入 `.exe` / `.app`。扫描只读文件信息，不运行候选程序。核对推荐路径，按需授权启动或控件查看。
- **教一个动作**：选择输入框、按钮和结果控件，给可变内容命名。试运行会实际操作软件，需要确认结果才会开放给外部客户端。Windows 还支持在指定目录内只读列出 7-Zip 压缩包内容。
- **给 AI 使用**：在 **设置 → 命令行与 AI 接入 → 复制 MCP 配置**，按客户端的本地 stdio 格式添加。工具列表只包含已授权动作，例如 `labels__export-png`。也可以用 `everythingcli --json apps list` 和 `everythingcli --json apps describe labels` 查询。
- **撤销**：动作可单独删除，也可在软件库中取消整个接入。不会卸载原应用或删除已生成的文件。

### 它做不到什么？

扫描无法自动理解所有软件功能。窗口操作依赖 Windows UI Automation 或 macOS 辅助功能；全自绘、未公开可定位控件、窗口被最小化或软件更新都可能使动作不可用。两端使用不同的控件标识，跨平台应重新示范。它不注入程序，不启动网络服务，不自动配置任何 AI 账号。

本地数据包括软件路径、入口指纹、动作定义、授权目录与最近 200 条调用摘要。摘要不记录输入参数，但控件标签可能带有文档内容。只授权可信软件、动作和客户端；可直接执行本机 Shell 或改写配置的程序不受 MCP 工具列表的隔离。更多细节见[使用说明](docs/guide.md)。

## 开发与许可

Rust 共享内核，桌面端使用 Tao + Wry；界面资源随程序内嵌。Windows 使用 WebView2，macOS 使用系统 WebKit 和 AppKit。构建前请阅读[开发、打包与验证](docs/build.md)。

本项目原创代码按 [MIT](LICENSE) 开源。界面图标为经过适配的 Google Material Symbols Rounded，使用 [Apache-2.0](design/Material-Symbols-LICENSE.txt)。[第三方许可与出处](THIRD_PARTY_NOTICES.txt)另列。

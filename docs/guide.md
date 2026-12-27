# everythingcli · 使用说明

适用版本：0.2.0。只需下载一个适合自己电脑的包。

| 你的电脑 | 先做什么 |
| --- | --- |
| Windows 10 / 11，64 位 x64 | 双击文件名以 `01` 开头、含 `Setup` 的 `.exe` 安装包，按提示安装。之后从桌面或开始菜单打开 **everythingcli**。 |
| Mac，macOS 13 或更高，M 系列或 Intel | 双击 `02` 开头的 `.dmg`，把 **everythingcli** 拖到 **Applications（应用程序）**，推出磁盘映像，再从「应用程序」打开。 |
| Windows 免安装 | 右键 `03` 开头的 `.zip` →「全部解压」。打开解压出的 `everythingcli` 文件夹，双击 `everythingcli-desktop.exe`，不要只移走一个文件。 |

Windows 界面依赖 [Microsoft Edge WebView2 运行时](https://developer.microsoft.com/microsoft-edge/webview2/)。Mac 使用系统 WebKit。无需 Rust、Node、Python、模型密钥或修改 PATH。
Windows 包没有代码签名证书，Mac 包只有本地签名，没有经过 Apple 公证。请先核对[发布页](https://github.com/Znfooe/everythingcli/releases)与 SHA-256；不确定来源时停止。Mac 若提示开发者未验证，参阅 [Apple 打开应用的说明](https://support.apple.com/zh-cn/guide/mac-help/mh40616/mac)，无需关闭系统防护。

everythingcli 把选定软件的一组动作变成可复用命令，不修改原软件，不自动猜测全部功能。接入时不调用 AI。客户端与目标软件的网络行为、账号和费用由各自管理。

**Mac 的窗口操作**：扫描、登记和列出授权不需要辅助功能。执行窗口示范、读取或操作控件时，需要为实际发起操作的应用在「系统设置 → 隐私与安全性 → 辅助功能」中授权。桌面端、终端和 AI 客户端可能需要分别确认，只授权你信任的程序。[Apple 辅助功能权限说明](https://support.apple.com/zh-cn/guide/mac-help/mh43185/mac)

## 先跑通一次没有 CLI 的软件

1. 在「接入软件」点「使用示例」。随附的 LabelDesk 是独立的图形标签编辑器，没有导出命令行参数。核对路径，保留命令标识 `labels` 和「启动软件」，不必开放「查看界面控件」，点「确认接入」。
2. 选「开始示范」。若未打开编辑器，确认「启动并载入」。只保留一个 LabelDesk 窗口。已载入的三步为：填写文字、填写输出路径、点击导出 PNG。若加载太早，等窗口出现后点「载入示范」。
3. 选择专门的**空输出目录**。点「试运行」→「开始试运行」，用 1–36 个字符试印。确认出现预期的 1000 × 320 PNG 后，再点「确认并授权」。试运行会真的创建文件；返回修改不会自动删除它。
4. 到「动作库」点「查看命令」。将命令复制到 PowerShell 或 Mac 终端，换文字和**新文件名**即可再次导出。目标窗口需保持打开、未最小化。

假定刚才允许写入的现有目录是 `E:\标签`，在 Windows 的 everythingcli 程序目录打开 PowerShell：

```powershell
.\everythingcli.exe --json apps list
.\everythingcli.exe --json apps describe labels
.\everythingcli.exe --json labels export-png --text '样品 02' --out 'E:\标签\02.png'
```

在 Mac 上，假设已经授权的文件夹是「图片」下的「标签」，并将应用拖入了「应用程序」：

```bash
tool="/Applications/everythingcli.app/Contents/MacOS/everythingcli"
"$tool" --json apps list
"$tool" --json apps describe labels
"$tool" --json labels export-png --text '样品 02' --out "$HOME/Pictures/标签/02.png"
```

成功时返回 `ok: true`、`action`、`path` 和字节数 `bytes`。路径不是授权范围内的新文件时，不会执行界面步骤。

## 连接你自己的软件

在「接入软件」选择文件夹，或直接指定 Windows 的 `.exe` 或 Mac 的 `.app`。也可拖入文件夹或主程序，或粘贴路径后回车。Windows 会查看 PE 文件头和版本资源；Mac 会把应用包视为一个整体，核对 Info.plist 中的入口和 Mach-O 标识，不枚举内部助手。扫描**不启动候选程序**。推荐并非发布者认证，仍需核对路径；安装器、卸载器、升级和辅助工具按规则排除。

- **命令标识**是软件在命令里的名字。例如 `music`，可用小写英文、数字和中间短横线，1–32 位。
- **启动软件**只启动核对过的应用，不传入来自外部的任意参数。
- **查看界面控件**单独授权。控件标签可能含当前文档或页面文字，能用单个动作满足需求就不必开放整个列表。用户在本机示范时可以查看控件，不需要向外部开放 `controls`。
- **播放器只读示范**：选择音乐播放器，设定命令标识 `music`。停留在「首页」，在软件详情点「载入只读示范」。程序只会为唯一匹配的「首页」或「Home」控件建立一个读取草稿，不会控制播放。没有匹配时请手动添加读取步骤。试运行核对后再决定是否授权。`examples/read-nav.json` 仅展示动作格式，实际控件随应用而异。
- **Windows：7-Zip**：指定可信安装中的命令行入口 `7z.exe`，开启「列出压缩包内容」并选择现有只读目录。只支持列出内容，不解压。`7zFM.exe` 是另一图形入口。

```powershell
.\everythingcli.exe --json music read-nav
.\everythingcli.exe --json 7zip list 'E:\归档\样例.zip'
```

每行命令都要求对应软件、动作和目录已经单独授权。新安装和免安装包都没有预置授权，复装会保留已有授权。

## 示范自己的动作

打开目标界面，在软件详情点「示范动作」→「读取窗口控件」。按标签筛选，或点「指向获取」后将指针停留在目标控件三秒。它只定位，不进行点击。按顺序加入步骤：

| 操作 | 用法 |
| --- | --- |
| 填写文字 | 给普通内容命名，如 `text`。不能用来代替受目录限制的文件路径或密码。 |
| 填写输入文件路径 | 从授权目录选择已有文件，调用参数固定为 `--input`。 |
| 填写输出文件路径 | 使用 `--out`，选择允许新建的目录和格式，随后加入目标软件的导出按钮。 |
| 点击或选中 | 通过窗口的可访问性接口触发控件，不使用记忆坐标或全局按键。 |
| 读取当前值 | 取最后一个控件当时的值或名称，是快照，不能据此断言前序操作已完成。 |
| 等待结果变化 | 操作前先读同一结果控件，操作后最多等约 5 秒，直到观察到不同值。若中间会显示“处理中”，变化不等于业务已最终完成。 |

一个动作 1–24 步。输入路径、输出路径各不超过一个，每个填写控件只配置一次。末尾应读取结果，或配置输出并触发导出。输出先写入同目录临时子文件夹，PNG 校验解码，TXT 检查非空 UTF-8 文本，PDF 仅核对头和尾标记，最长等约 8 秒，再以不覆盖方式发布。格式检查不等于内容正确，尤其首次试跑要人工核对。输入、点击已经发生的副作用不能自动回滚。

密码框、不可见或无法唯一匹配的控件不可用。保持桌面可交互、目标程序和 everythingcli 处于相同权限级别，尽量只打开一个目标窗口。不要在运行中切换对应页面。全自绘、未暴露 Windows UI Automation 或 macOS 辅助功能接口、动态控件名频繁变化、需要全局快捷键或复杂对话框的软件可能需要专用适配。

## 给本地 AI 客户端使用

优先用「设置 → 命令行与 AI 接入 → 复制 MCP 配置」。将 `command`、`args`、`env` 按客户端提供的**本地 stdio 服务**配置方式填入，再刷新工具列表。everythingcli 不会自动修改任何客户端配置或登录信息。示例：

```json
{
  "mcpServers": {
    "everythingcli": {
      "command": "D:\\Tools\\everythingcli\\everythingcli.exe",
      "args": ["mcp"],
      "env": {"EVERYTHINGCLI_HOME": "D:\\Tools\\everythingcli\\data"}
    }
  }
}
```

以上是 Windows 免安装版的示意路径，**不要原样粘贴**。实际位置以「设置」为准。导出后可使用 `labels__export-png`，参数是 `{"text":"新标签","out":"E:\\标签\\03.png"}`。工具列表只公开已授权的动作，不公开登记、示范、删除或权限管理。客户端可能缓存列表；取消授权后即使列表未刷新，新的调用也会重新检查。连接 MCP 时可关闭 everythingcli 管理窗口，但界面流程仍需目标软件已打开。

若 AI 已经能在本机执行 Shell 命令，也可让它先调用 `everythingcli.exe --json apps list` 和 `apps describe <标识>`，再按实际参数调用。**拥有本机 Shell 或文件写入权限的程序也能调用管理命令或修改配置**；`--yes` 和 `PUBLISH` 是本地操作确认，不是隔离任意程序的沙箱。普通网页聊天不会自动拥有本机能力。

## 管理、错误与撤销

- 调用 `.\everythingcli.exe --help`、`.\everythingcli.exe apps --help` 或 `.\everythingcli.exe --json doctor` 查看用法和当前数据目录。`--json` 放在软件标识之前，操作错误返回非零退出码及 `error.code`。
- 「软件库 → 管理权限」调整基础权限；「动作库」可以单独移除、复制或导出流程。导出草稿去掉授权目录，但控件标签可能含界面内容；不要分享敏感草稿。导入后重新选择目录、试跑并确认。更新或迁移目标软件前建议先导出流程。
- 主程序路径或 SHA-256 变化后拒绝调用，应核对来源并重新接入。核对的是 Windows 的 EXE，或 Mac 的 Info.plist 和主程序，不验证其全部依赖或窗口业务逻辑。只登记自己信任的程序，操作回执不代表第三方软件不会产生其他影响。
- Windows 安装版默认数据在 `%LOCALAPPDATA%\everythingcli\data`，免安装版在 `everythingcli.exe` 同级 `data` 下。Mac 默认在 `~/Library/Application Support/everythingcli`。`registry.json` 保存软件路径、指纹、动作、目录授权、偏好和最近 200 条调用摘要。摘要仅包含时间、标识、动作名和状态，目标应用与客户端可能另有历史。`data\webview` 是 WebView2 配置和缓存。可以用进程环境变量 `EVERYTHINGCLI_HOME` 指向单独的本地目录；客户端和界面要指向同一个目录。
- 卸载前，从客户端移除 MCP 配置并退出相关程序。Windows 安装版在「设置 → 应用」卸载，免安装版可备份后移走整个解压目录；Mac 把应用移到废纸篓，按需撤回辅助功能授权。卸载安装版不删除用户数据，若想清空授权，请先在软件库中逐一撤销。撤销不会删除目标软件、已生成文件或中断已经开始的任务。

| 错误 | 处理方式 |
| --- | --- |
| `APP_NOT_REGISTERED` / `ACTION_UNAVAILABLE` | 核对数据目录和已授权动作，不自动扩权。 |
| `ENTRY_CHANGED` / `ENTRY_MISSING` | 先确认程序更新或移动，再重新接入。 |
| `ACCESSIBILITY_REQUIRED` | Mac 中确认实际发起操作的应用有辅助功能权限，退出并重新打开。 |
| `WINDOW_NOT_FOUND` / `WINDOW_MINIMIZED` | 打开正确程序，还原窗口并等待加载。 |
| `CONTROL_MISSING` / `CONTROL_AMBIGUOUS` | 回到示范时的页面，关闭多余窗口，必要时重新示范。 |
| `OUTPUT_EXISTS` / `PATH_NOT_ALLOWED` | 使用现有授权目录内的全新绝对路径，避免链接、目录跳转、网络或设备路径。 |
| `RESULT_UNVERIFIED` / `BUSY` | 先查看实际界面与文件，不盲目重试。 |

图标：Google Material Symbols Rounded，Apache License 2.0，选取并适配为本地单色 SVG 图标集；许可见同目录 `Material-Symbols-LICENSE.txt`。

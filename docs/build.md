# 从源码构建 everythingcli

普通用户请直接选[发布页](https://github.com/Znfooe/everythingcli/releases)里的安装包。本说明供开发者和验收人员使用。所有命令从仓库根目录运行。支持 Windows x64 MSVC 与 macOS 原生构建，不提供 Linux 桌面端。

## 项目结构

- `src/catalog.rs`、`src/apple_catalog.rs`：静态扫描、入口筛选和排序。
- `src/store.rs`、`src/engine.rs`、`src/flow.rs`：入口指纹、权限、单实例操作锁、试运行和文件发布。
- `src/native.rs`、`src/platform/apple_native.rs`、`src/platform/apple/automation.m`：Windows UI Automation、Mac Accessibility。仅在用户显式调用时操作窗口。
- `src/command.rs`、`src/mcp.rs`、`src/bridge.rs`：命令行、标准输入输出上的 MCP、桌面内嵌页面，复用同一策略层。
- `ui/`：离线 HTML、CSS、JS 和单色 SVG 图标。命令示例分别按 PowerShell / POSIX shell 引用；不拼接执行 shell 命令。
- `packaging/`：构建时的图标与版本资源、NSIS 安装器、Mac 应用包和磁盘映像。
- `qa/`：隔离的黑盒验收脚本；`scripts/`：检查、覆盖率和 Windows 打包。

## 本机开发

需要 Rust 1.92 或更新的稳定版工具链，包含 Cargo、rustfmt、Clippy；构建以 `Cargo.lock` 为准。前端测试使用 Node 22 或更新版本的标准库，不需要 npm install。Windows 使用 MSVC 和 Windows SDK；Mac 使用 Xcode 命令行工具和系统框架。构建桌面程序还需要相应的系统 WebView。

```text
cargo build --locked --all-features --bins
cargo run --locked --bin everythingcli -- --json doctor
cargo build --locked --no-default-features --bin everythingcli
node scripts/check-ui.mjs
node --test scripts/ui-unit.mjs
```

直接使用开发版时，建议为当前进程设置独立的绝对目录 `EVERYTHINGCLI_HOME`，避免与安装版混用授权。不要用带个人配置的目录生成安装包。

## Windows 10 / 11 · x64

使用 PowerShell 7.4+。默认输出在仓库的 `.build` 下，也可以预设绝对目录 `EVERYTHINGCLI_DEV`、`CARGO_HOME` 和 `CARGO_TARGET_DIR`。每次打包使用全新的候选名。打包前会单独编译目录条件判断并做 4 项单元检查，不执行真实安装。NSIS 3.11 Unicode 编译器需在当前 PATH 中，或传 `-MakeNsis` 指定文件路径；构建工具链应包含标准库版权文档。

```powershell
./scripts/check.ps1
./scripts/coverage.ps1
./scripts/release-build.ps1
./scripts/package.ps1 -Candidate rc1 -IncludeSandbox
```

- `check.ps1` 会检查格式、类型、Clippy、脚本、离线资源、三目标依赖许可、OSV 与单元测试。OSV 查询只发送公开的 crates.io 包名和版本。结果在 `reports/`。
- `coverage.ps1` 使用与 rustc 匹配的 llvm-cov、llvm-profdata；可用 `-LlvmBin` 显式指定目录。以 LLVM 的 LCOV 行执行次数统计 Windows 上实际编译的 Rust 库生产代码，不含测试模块和专用夹具。门槛为整体 80%、每个关键模块 90%；这不是 macOS 原生层、安装器或前端的覆盖率。
- `rc1/dist/` 只含公开安装版和免安装版。`rc1/everythingcli/` 是同源载荷。`rc1/test/QA-SANDBOX.exe` 只用于验收，不写注册表、快捷方式，不自动启动，禁止作为正式安装包分发。
- 使用独立的 `EVERYTHINGCLI_QA_ROOT`。`qa/cli.ps1` 需要本机已有的 7-Zip；`qa/labels.ps1`、`qa/desktop.ps1` 仅操作随包程序，运行时保持桌面可交互。各脚本要求从已固定的清单独立传入 SHA-256，参数见文件头。安装、升级、卸载和回归步骤见[安装验收计划](../qa/installer-plan.md)。

## Mac · Apple 芯片 + Intel 通用安装包

需要 Python 3.9+ 标准库、Xcode 的 clang / lipo、系统自带的 iconutil / codesign / hdiutil。部署目标为 macOS 13.0。默认输出 `dist/`；可用绝对路径 `EVERYTHINGCLI_DIST` 覆盖。每次用空目录重新构建，不能用旧切片补齐新版本。

1. 在 Apple 芯片 Mac 上运行 `bash packaging/macos.sh build arm64`，在 Intel Mac 上运行 `bash packaging/macos.sh build x86_64`。每边检查真实主机架构、原生单元测试和构建结果。工具链必须包含标准库版权文件，缺少任一架构的版权文件都会中止打包。
2. 把同一提交产生的 `arm64.tar.gz` 与 `x86_64.tar.gz` 原样放入同一 Mac 的 `dist/`，运行 `bash packaging/macos.sh package`。脚本合并 CLI、桌面程序和示例三组二进制，分别本地签名并校验，最后生成 DMG 和 `mac.sha256`。
3. 将同一份 DMG 和校验文件交给两台有图形会话的 Mac，分别运行 `bash packaging/macos.sh verify arm64` 和 `bash packaging/macos.sh verify x86_64`。只读挂载，检查签名、架构、应用包结构，运行 `qa/macos.sh` 验证扫描、授权、拒绝未授权操作、撤销、MCP 和 WKWebView 首屏。启动和停止示例的用例只在指定的 GitHub 托管 CI 会话运行。

原生单元测试还覆盖 AppKit 标签的 PNG 输出、拒绝覆盖文件，以及 AX 有效空值与读取失败的区别。CI 不申请或变更 macOS 辅助功能权限，不等于已经验证所有第三方软件的控件。手工验收应在自己授权的 Mac 上，依[指南](guide.md)对 LabelDesk 做一次示范、导出和撤销。发布包是 ad hoc 签名，不能代替 Apple Developer ID 或公证。

## 依赖与发布

`node scripts/notices.mjs --check` 校验三个目标的依赖与许可索引。依赖更新后检查新增组件、工作区级许可证及第三方静态库的版本和校验值，再运行 `node scripts/notices.mjs` 更新索引。Material Symbols 的许可单独保留。安装器仅使用 zlib 压缩。

[构建工作流](../.github/workflows/build.yml)只读仓库，无发布权限。正式版本需核对同一提交、三份候选文件及 SHA-256，完成独立测试和审核后才能手工上传。不要附带测试包、工作目录、用户配置、原始测试日志或密钥。

Windows 安装器只为当前用户创建固定文件、快捷方式和卸载记录，不修改 PATH。安装版卸载后保留用户配置。回退时先保留必要的动作草稿和数据备份，退出客户端并卸载，再使用此前核验过的版本；目标入口指纹或平台发生变化时必须重新授权。

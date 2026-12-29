# GitNest

面向 FPGA / ASIC / RTL 工程的个人轻量 Git 桌面工作台。使用本机 Git CLI，不需要在线账号、不实现 Git 协议。

当前阶段：**M5 日常体验、递归版本清单和高级远端升级已实现，v0.3.0 新增 Detached HEAD 提交并发布至指定远端分支；新版 Windows 实机验收待完成。** 详见 [M1](docs/M1.md)、[M2](docs/M2.md)、[M3](docs/M3.md)、[M4](docs/M4.md)、[M5](docs/M5.md) 和 [GitNest-Plan.md](GitNest-Plan.md)。

## M1 功能

- 添加已存在的本地工作仓库（支持从其子目录解析仓库根目录）、切换仓库、移除列表项（不删除磁盘文件）。
- 当前仓库、分支 / detached HEAD、提交 OID、上游、ahead/behind 和工作区状态。
- 已暂存、未暂存、未跟踪、冲突分别显示；支持单文件或多选 stage / unstage（包括空仓库首次暂存）。
- Commit（明确显示全部暂存文件；确认后复核 HEAD 和 index 快照）。
- Fetch 指定已配置远端；Pull 仅允许 clean worktree + upstream + fast-forward；Push 预览目标，首次推送需确认设置上游。
- Git 退出码、命令耗时、标准输出 / 错误日志；操作完成或失败后刷新状态。
- 本地 JSON 保存已登记仓库与最近选择。日志只在当前会话内保留。

## M2 版本管理

- Branches：本地/远程分支过滤、模糊搜索、当前分支与上游、基于本地远端引用的 ahead/behind 状态。
- 预览后切换本地分支；从远端引用显式创建并切换本地 tracking 分支。
- History：按拓扑顺序分页（50 条/页），显示 OID、作者、日期、标题、分支/标签与 merge 父提交。
- 完整/缩写哈希或分支名定位；点击和搜索仅预览，不改变 HEAD；复制完整 OID。
- 可从指定提交创建本地分支，或明确确认后切换至 Detached HEAD。
- Detached HEAD 显示直接指向、包含当前提交和本地 reflog 来源证据，不猜测唯一原分支。
- Changes → Detached HEAD 发布：明确选择直接指向或祖先远端分支，预览全部文件、现有待推送提交数和当前远端 OID；复核后暂存、提交并通过普通快进推送更新目标。成功后保持游离 HEAD 并在线验证远端 OID；父仓库需另行暂存/提交子模块指针。推送失败保留已创建的提交以供重试。
- 所有切换要求工作区干净（含未跟踪与可见 submodule 变化）、复核当前 HEAD/目标 OID，不 force、不自动 stash/reset、不改写远端。

## M3 多层 Submodule 管理

- Submodules 页按父子关系显示多层树，可展开/折叠，节点提供父 HEAD 记录、父 Index 目标和子模块实际 HEAD。
- 显示未初始化、缺失目录、版本偏离、Index 变化、实际本地修改、冲突、未知子树与祖先后代异常数量。
- 单节点或整个仓库可执行 Init（登记配置）、Sync URL，以及恢复记录版本（必要时 clone / fetch / checkout）；可选择是否包含后代。
- 恢复版本使用父仓库 Index gitlink，不追踪远程最新分支，不自动同步 URL 或提交。每一层 checkout 后再次扫描下一层，拒绝真实本地修改或异常路径。
- 独立预检确认目标、URL、未知子树与风险；执行前复核快照，结束后逐项报告结果，失败不声称自动回滚。
- 可复制 OID/磁盘路径，把已初始化子模块作为独立 Git 仓库打开，继续使用 Changes / Branches / History。

## M4 文件 Diff

- Index → 工作区、HEAD → Index、A → B 分支或提交、父提交 → 提交；Merge 支持父提交选择，根提交使用空树。
- 首先显示变化文件、增删统计和重命名路径，按需加载单文件 Git patch，支持过滤与复制。
- 统一/并排只读视图、行号、增删颜色、hunk 跳转、显式忽略空白；不加载超限 patch，二进制降级摘要，未跟踪文件显示真实内容。
- Changes / History / Branches 直接进入 Diff；多层 Submodule 节点可在其自身仓库比较父 Index 目标 → 实际 HEAD。
- Branches 勾选两个或多个分支、选择基准 A；Diff 内可逐组切换目标 B（A → B/C/...），不需要输入分支名称。游离 HEAD 可从候选分支行一键比较当前提交 → 候选分支，远端引用以最近一次 Fetch 的本地记录为准。
- M4 采用原生 React 表格，未引入 Monaco；暂不提供语法高亮和字符级对齐。详细边界及验收步骤见 [M4](docs/M4.md)。

## M5 日常使用与工程复现

- Changes / Diff 支持目录树与平铺切换，目录默认折叠、按需展开，搜索自动展开匹配目录，目录批量勾选仅包含匹配的文件（含折叠项）。超长文件列表分批显示，文件操作仍使用完整 Git 路径。
- 每个已登记仓库独立保存本次运行的状态、页签、已读分支/历史/子模块树/Diff、提交草稿及筛选。来回切换复用缓存，不重复扫描；Git 操作或 F5 后仅刷新当前页，相关父/子仓库标记为待刷新，切回时更新；外部修改请手动 F5。底部显示缓存与上次读取时间。
- 已登记子模块可直接打开；子模块仓库工具栏提供返回最近已登记上级仓库的入口。在 Detached HEAD 发布并验证成功后，当前 HEAD 已指向发布的提交，无需再次 checkout；返回上级 Changes 可定位对应 gitlink，按需暂存、提交并推送父仓库（嵌套子模块需逐层提交）。不会自动修改父仓库 Index。
- Changes / Diff 文件路径筛选、RTL/FPGA 预设及自定义扩展名（含改名前路径）。筛选仅改变显示；批量暂存/取消暂存仅作用于可见选中行，Commit 始终是全部 Index 文件，并提示隐藏数量。
- History 使用真实提交父关系绘制分页拓扑图，可关闭；超过 24 个活动通道自动退回列表。
- 仓库列表搜索、标准/紧凑/宽编辑区布局，布局选项保存在本机 WebView 存储；Ctrl+P 搜索当前页面、Alt+1～6 切页、Ctrl+Enter 确认提交、Esc 关闭确认、F5 刷新、Ctrl+O 添加。
- Versions 页扫描根仓库与所有已知子模块，记录 HEAD、分支、父 HEAD/Index gitlink、实际 OID、dirty/未知状态及可复现性，可导出 JSON/TXT 或复制。清单无绝对路径、URL 或文件内容，不上传；不是原子快照。
- 高级子模块升级：先独立 Fetch，再根据父本地配置或 Index .gitmodules 与子仓库远端确定本地远端引用，预览并固定 OID，拒绝脏状态或引用变化，确认后仅切换该节点到 detached HEAD，不递归升级、不自动 stage 或 commit。

## v0.3.0 发布

GitHub Actions 在推送版本标签时运行真实 Git 与前端测试、构建 Windows NSIS 安装器并生成 SHA256SUMS.txt，通过后发布 GitHub Release。发布从 main 执行：

```powershell
.\scripts\release.ps1 -Publish -Tag v0.3.0
# 如需通过本地 HTTP 代理访问 GitHub：
.\scripts\release.ps1 -Publish -Tag v0.3.0 -HttpProxy http://127.0.0.1:7890
```

脚本先检查远端、标签/版本及身份所需的 Git 操作权限，明确提交项目来源文件，创建 tag 并原子推送（不 force）。若远端 main 已存在不兼容历史，推送会拒绝；不要强推。发布流程和安装注意事项见 [v0.3.0 说明](docs/Release-v0.3.0.md)。 [GitHub Actions](https://github.com/mingfeii/GitNest/actions) · [Releases](https://github.com/mingfeii/GitNest/releases)

如果版本 tag 已存在但未触发 Actions，不必删除或重新创建 tag：在 GitHub Actions 左侧选择 Windows release → Run workflow → Branch: main → tag: v0.3.0（或其他已有版本标签）。工作流检出该标签的源码而非 main 最新源码，执行完整测试、构建和发布；不存在或版本不匹配的标签会失败。该手动入口须先将更新后的工作流推送至默认分支。

本机开发/打包：

```powershell
npm.cmd run tauri dev
npm.cmd run tauri build -- --bundles nsis
```

NSIS 安装产物位于 src-tauri/target/release/bundle/nsis；需本机 Git for Windows、WebView2，打包首次可能下载工具。无代码签名，尚未通过全新 Windows 安装人工验收。

## Windows 开发环境

建议 Git for Windows、Node.js LTS（当前机器 Node 24）、Rust stable MSVC、Visual Studio C++ Build Tools（含 Windows SDK）/ Community C++ 工作负载、WebView2 Runtime。

本机工具已安装，但当前终端 PATH 没有完整包含 npm 与 Rust。打开普通 PowerShell，进入项目后执行：

```powershell
$env:Path = "C:\Program Files\nodejs;$HOME\.cargo\bin;$env:Path"
git --version
node --version
npm.cmd --version
rustc --version
cargo --version
npm.cmd install
npm.cmd run tauri dev
```

如 npm 安装发生网络问题，先确认普通终端能够访问 npm / crates.io；不要修改 Git 全局安全配置。首次启动需要下载 npm 和 Cargo 依赖。安装成功后应将生成的 package-lock.json 与 src-tauri/Cargo.lock 纳入版本管理。当前 npm 和 Cargo 锁文件均已生成。

前端检查与构建：

```powershell
npm.cmd run typecheck
npm.cmd run build
cargo check --manifest-path src-tauri/Cargo.toml
npm.cmd run tauri build
```

当前配置关闭 installer bundling（M6 再开启）；tauri build 用于编译桌面二进制。单独 npm run dev 仅启动前端，Git 命令必须通过 Tauri 桌面运行，不提供 mock 数据或 HTTP Git 服务。

## 自动化测试

无需 npm 或 Cargo crate 依赖即可用已安装的 rustc 和 Node 24 运行核心测试：

```powershell
.\scripts\test-core.ps1
```

测试脚本使用独立临时目录创建 Git 工作仓库、bare remote、另一个 clone、冲突及 worktree fixture；只在 fixture 内设置用户身份和测试配置，不访问你的真实 Git 仓库或远端。

若受限 Windows 沙箱阻止 Git for Windows 的 sh.exe 本地传输，可使用备用测试模式：

```powershell
.\scripts\test-core.ps1 -DirectLocalTransport
```

该模式仍使用真实 Git 与本地 bare remote，但仅在临时 fixture 配置 ext::git 直接传输，绕开沙箱禁止的 MSYS shell；产品不启用此协议，也不修改任何全局 Git 配置。M3 的备用模式还在测试编译中直接调用 Git for Windows 的 submodule--helper，以规避沙箱阻止的 shell wrapper；产品始终使用公开的 git submodule 命令。普通本地 remote 测试仍建议在正常终端运行。若 Windows 沙箱临时目录过长，可用脚本的 -FixtureBase 参数指定一个已有、可写且路径较短的临时目录；脚本只创建自身唯一命名的 fixture。

## 使用注意事项

- 只添加信任的仓库；Git hooks、credential helper、SSH、远端 helper 沿用本机配置。
- GUI 无任意 shell/Git 参数接口，参数按独立 argv 传给 Git，文件 pathspec 使用字面语义；写入前重新验证登记仓库及状态。
- 不自动 stash、reset、clean、merge、rebase、强制 push 或提交；M1 Pull 保守要求工作区干净。
- Detached HEAD 的普通 Commit/Push 仍禁用；Changes 的专用发布入口可显式选择可快进远端分支，预检、暂存当前全部修改、提交并非强制推送。远端变化、冲突、嵌套子模块修改均阻止操作。分叉时请在终端处理。
- 认证交互无法完成时，用外部终端完成 SSH/凭据配置后重试。日志遮盖常见 URL userinfo 和 query/fragment，但第三方程序的任意输出不保证完全脱敏；不要直接公开日志。
- 非 UTF-8 的状态路径拒绝解析并提示终端处理，避免错误路径写入。
- 操作在后台线程执行，M1 同一时刻仅运行一个 Git 操作；没有网络命令超时/取消与实时流式输出，运行中界面可查看状态，直到 Git 返回前不能开始其他操作。

## 目录

```text
src/                      React + TypeScript 界面与类型化 API
src-tauri/src/git.rs       独立 Git CLI 核心、解析、操作前置检查
src-tauri/src/versions.rs  M2 分支、提交分页与安全版本切换
src-tauri/src/submodules.rs M3 三方 gitlink 状态、递归预检和更新
src-tauri/src/diff.rs       M4 比较端点、文件统计、有限输出的 patch 预览
src-tauri/src/desktop.rs   Tauri commands、配置、后台执行与全局协调锁
src-tauri/capabilities/    最小窗口权限（目录选择）
tests/                    独立 Rust 本地仓库测试、TS 分类测试
scripts/test-core.ps1      无 crate/npm 依赖的测试入口
docs/M1.md                M1 验收记录
docs/M2.md                M2 验收记录
docs/M3.md                M3 验收记录
docs/M4.md                M4 验收记录
docs/M5.md                M5 验收记录
.github/workflows/       Windows tag-triggered CI release
scripts/release.ps1      本机提交、tag、原子 push 发布入口
```

快捷键：Ctrl+O 添加仓库、Ctrl+P 搜索、F5 刷新、Ctrl+Enter 提交确认、Alt+1～6 切换页面、Esc 取消确认。布局提供三个预设，拖拽栏宽和主题暂未实现。

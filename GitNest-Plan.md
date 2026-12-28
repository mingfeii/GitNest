# GitNest — 面向 RTL 工程的轻量级 Git 桌面工具

版本：v0.1 规划 | 日期：2026-12-28

## 1. 项目定位

GitNest 是个人使用的桌面 Git 管理工具，优先服务 FPGA、ASIC、RTL 工程及多层 submodule 的日常版本管理。它不是 GitKraken、SourceTree 或 VS Code 的替代品，也不实现 Git 协议。目标是在一个界面中迅速了解工程整体状态、选择正确版本、执行常用操作、检查 RTL 差异。

设计原则：操作少、信息密度高、响应快、默认安全、无需在线账户、依赖尽量少；所有 Git 操作都基于本机 Git CLI。优先 Windows，后续视需求扩展 Linux；保留用户已有 SSH、凭据、代理与 Git 配置。

### 必须实现的四类能力

1. 仓库管理：添加本地仓库、切换仓库、status、add/unstage、commit、fetch、pull、push。
2. Submodule：多层树、递归状态检查、初始化、同步、更新至父仓库记录版本，单独更新；清楚区分远程跟踪版本更新。
3. 分支与游离 HEAD：快速搜索和切换本地及远程分支，定位当前 HEAD、包含它的分支和可能的历史来源。
4. Commit 与 Diff：搜索完整或缩写哈希，预览提交与文件变化，切换指定提交，比对任意两个 commit、分支和工作区文件。

### 暂不实现

在线账号、PR/Issue、Git LFS 管理界面、合并冲突编辑器、复杂 rebase、cherry-pick、批量历史改写、强制推送、自动丢弃修改、内置通用代码编辑器。可用终端解决低频复杂操作。Clone、stash、tag 创建、工程版本导出可作为后续增强，不阻塞首版。

## 2. 推荐技术栈与环境

| 层级 | 方案 |
| --- | --- |
| 桌面框架 | Tauri 2，Windows 优先 |
| 前端 | React + TypeScript + Vite |
| 后端 | Rust，serde 序列化，异步 Git 子进程 |
| Git | 用户本机 Git CLI，不嵌入 libgit2，不依赖 GitHub API |
| 文件差异 | 初期只读统一 diff；M4 引入 Monaco Diff Editor（按需加载） |
| 图形 | 后期 SVG/Canvas 提交关系图，初期列表足够 |
| 配置 | 应用数据目录 JSON，保存仓库列表、最近选择、界面布局 |
| 测试 | Rust 单元/集成测试 + TypeScript 单元测试 + 手动 GUI 验收 |

不预设具体 npm / Rust crate 小版本；初始化时选择兼容的稳定版本并提交 lockfile。桌面框架不另起常驻 HTTP 服务。前端不要直接执行 shell。

Windows 开发环境：Git for Windows、Node.js LTS、Rust stable（MSVC 工具链）、Visual Studio C++ Build Tools（含 Windows SDK）、WebView2 Runtime。开始前检查 `git --version`、`node --version`、`npm --version`、`rustc --version`、`cargo --version`；缺少依赖时具体说明，让用户按当前官方安装文档配置。开发目标命令 `npm install`、`npm run tauri dev`；打包目标 `npm run tauri build`。Windows PowerShell 若拦截 npm.ps1，可使用 npm.cmd。

## 3. 界面规划

采用紧凑的桌面工作台，面向 1080p 及更高分辨率，支持可拖拽调整栏宽、浅色/深色主题、等宽代码字体。无需营销首页。

```text
┌────────────────────────────────────────────────────────────────────┐
│ GitNest | 当前项目 ▼ | 仓库路径 | Fetch Pull Push | 刷新 | 终端       │
├───────────────────┬────────────────────────┬───────────────────────┤
│ 仓库 / Submodule  │ 分支 / 历史 / 变更     │ 详情 / 差异             │
│ FPGA_Project      │ 搜索分支 / 哈希         │ 选中提交 / 文件         │
│ ├─ isp_core       │ main    ↑2 ↓0           │ Before       After      │
│ │  └─ math_lib    │ develop                │ - old        + new      │
│ ├─ mipi_rx        │ origin/main            │                        │
│ └─ usb_core       │ 提交历史列表 / 拓扑图   │ 状态与操作预览         │
│                  │ commit / staged 文件   │                        │
├───────────────────┴────────────────────────┴───────────────────────┤
│ 当前仓库 / 当前分支 / HEAD | 操作结果及 Git 日志（可展开）             │
└────────────────────────────────────────────────────────────────────┘
```

- 左侧树：父仓库与各子仓库相互区分，每个节点独立显示分支、HEAD、变更数、未初始化、版本偏离等状态；点击即切换操作对象，不改变 checkout。
- 顶部固定显示当前操作目标（相对路径及绝对路径提示）、分支、远程上游、ahead/behind。
- 中央三页：Changes、Branches、History；支持快速模糊搜索与键盘导航。仓库切换后自动刷新数据，不应残留其他仓库的详情。
- 右侧：提交元信息、文件差异、候选分支、submodule 版本对照。复制哈希不需要切换提交。
- 工作区文件分为未暂存、已暂存、未跟踪、冲突；允许单文件或多选暂存/取消暂存；提交编辑框明确目标仓库和已暂存文件范围。
- 快捷键初步建议：Ctrl+O 添加仓库、Ctrl+P 快速搜索、F5 刷新、Ctrl+Enter 提交（确认范围）。后续可修改。
- RTL 筛选：`.v`、`.sv`、`.vh`、`.svh`、`.vhd`、`.sdc`、`.xdc`、`.tcl`、`.qsf`、`.qpf`、`.xci`、`.ip`，支持自定义后缀。筛选仅改变显示，不隐式改变操作范围；明确标注隐藏的 staged 文件数量。

## 4. Git 后端设计

### 4.1 命令映射（示意）

| 操作 | Git 命令 |
| --- | --- |
| 查找根目录 | `git rev-parse --show-toplevel` |
| 状态 | `git status --porcelain=v2 --branch -z` |
| HEAD | `git rev-parse --verify HEAD` / `git symbolic-ref --quiet --short HEAD` |
| 暂存 | `git add -- <paths>` |
| 取消暂存 | `git restore --staged -- <paths>`（空仓库另行处理） |
| 提交 | `git commit -m <message>` |
| 拉取 | `git pull --ff-only` |
| 拉取远端引用 | `git fetch <remote>` |
| 推送 | `git push`（显示实际目标；无上游时显式设置） |
| 分支引用 | `git for-each-ref`，限定 refs/heads 与 refs/remotes |
| 包含提交的分支 | `git branch -a --contains <resolved-oid>` 或 `for-each-ref --contains` |
| 分支指向提交 | `git for-each-ref --points-at <resolved-oid>` |
| 历史来源 | `git reflog`（本地可用时） |
| 明确切换分支 | `git switch <validated-local-branch>` |
| 从远程分支创建跟踪分支 | `git switch --create <local> --track <remote-ref>` |
| 切换至提交 | `git switch --detach <resolved-oid>` |
| 提交详情 | `git show --no-patch <resolved-oid>` |
| 工作区差异 | `git diff -- <path>` |
| 暂存区差异 | `git diff --cached -- <path>` |
| 两版本差异 | `git diff <oid-a> <oid-b> -- <path>` |
| 子模块状态 | `git submodule status --recursive` |
| 子模块同步 | `git submodule sync --recursive` |
| 更新目标版本 | `git submodule update --init --recursive --checkout` |

这些是逻辑映射而非可直接拼接执行的字符串。操作在目标仓库目录运行，动态值验证后作为独立参数传递；路径参数需要字面路径语义，避免 Git pathspec 通配误匹配（例如全局 `--literal-pathspecs`）。任意版本先解析为唯一 commit OID；文件列表用 `-z`，不能按空格或换行猜测。对显示类命令关闭 pager、颜色、外部 diff/textconv（按命令适用性），并解析稳定机器格式。处理空仓库、非 UTF-8 路径/输出、Git worktree 的 `.git` 文件与 submodule 的 gitfile，不假定 `.git` 是目录。

### 4.2 架构与 DTO

前端仅调用有限的类型化 Tauri command，禁止提供接受任意 shell / Git 参数串的通用执行接口。后端使用 `std::process::Command` 或异步等效机制，捕获退出码、stdout/stderr、持续时间；无 shell 展开、无拼接路径、无隐式提升权限。仓库路径 canonicalize，验证仓库属于用户已登记的根/合法子模块，考虑 Windows 大小写和符号链接。每次写操作前重新验证目标和状态。

```ts
type RepoId = string;
type HeadState = { branch: string | null; oid: string | null };
type RepoSummary = {
  id: RepoId; path: string; head: HeadState;
  upstream: string | null; ahead: number | null; behind: number | null;
  staged: number; unstaged: number; untracked: number; conflicts: number;
};
type SubmoduleNode = {
  parentRepoId: RepoId; path: string; repoId: RepoId | null;
  indexOid: string | null; parentHeadOid: string | null;
  actualOid: string | null; initialized: boolean;
  dirty: boolean | null; children: SubmoduleNode[];
};
type GitResult<T> = {
  ok: boolean; data?: T; exitCode: number | null;
  message?: string; durationMs: number;
};
```

重要：同一个 submodule 在父仓库 HEAD、父仓库 index 和子仓库实际 HEAD 可能是三个不同版本；状态不能压缩成单一布尔值。`null` 表示无法取得信息而非正常/零。

建议目录：

```text
GitNest/
  GitNest-Plan.md
  README.md
  src/
    components/  features/  hooks/  api/  types/
  src-tauri/
    src/
      commands/  git/  models/  state/
    capabilities/
  tests/                 # 集成测试与临时仓库 fixture
  docs/                  # 开发记录、验收清单
```

前后端 DTO 和错误分类尽早统一。单仓库写操作串行化；递归变更对树内相关仓库加协调锁，读操作有节流、缓存与过期响应丢弃。操作完成后刷新受影响仓库及祖先节点。网络操作非阻塞，显示执行阶段/失败原因；不要把“取消等待”描述为回滚。避免每次刷新自动 fetch。

## 5. Submodule（核心特色）

### 5.1 状态树

逐层读取直接 submodule 声明与父仓库 gitlink；已初始化的子仓库递归读取，未初始化的节点标记未知子树。将 `.gitmodules`、index 的 mode 160000 gitlink、HEAD tree、子仓库 HEAD 与脏状态组合起来；处理 `.gitmodules` 不一致、冲突和缺失。不可仅凭磁盘目录存在判断初始化成功。

每项显示：父 HEAD 记录 OID、父 index 目标 OID、实际 OID、branch/detached、是否 dirty、是否缺失、是否发生 gitlink 变化。树节点支持定位磁盘路径和复制 OID；祖先节点汇总异常数量。未初始化子树不可显示为“全部正常”。

### 5.2 明确区分更新意图

**Update to recorded commit（默认，工程复现）**：更新至父仓库 index 中指定的 gitlink；递归时各级父仓库决定下一级实际目标。若父 index 与 HEAD 不同，预览中突出显示使用的是 index。同步 URL 是独立操作或显式勾选；默认不主动改配置。使用 checkout 更新方式，避免隐式 merge/rebase。

**Update to tracked remote（高级，后期）**：明确展示远程和所跟踪分支，执行经过预览的 `git submodule update --remote --checkout`，递归范围另选。这可能改变 gitlink，后续是否暂存/提交由用户决定，绝不自动更新父仓库引用或提交。不要把普通 Pull 与此动作合并。

**Preflight**：扫描相关已初始化后代的 staged/unstaged/untracked/conflict 状态，预览目标、远程访问及未知子树。发现脏工作区或冲突默认阻止递归更新；不得自动 stash、reset 或丢弃文件。对新 checkout 后才可发现的嵌套节点，提示预览不一定完整；完成后再次核对并逐项报告失败/偏差。Git 多仓库操作本质非原子，失败可能已改变一部分节点，不声称回滚成功。

可选增强：生成 JSON/纯文本版本清单，包含根仓库与各子模块 OID、分支、gitlink 目标、dirty 状态，用于复现问题；无自动上传。

## 6. 分支与 Detached HEAD

分支页支持 local/remote 过滤、名称模糊搜索、当前/上游标记、ahead/behind（基于本地已有远程引用，不声称实时）。支持分支预览→切换；远程分支默认提示创建本地 tracking branch，避免不小心进入 detached 状态。对已有其他 worktree 占用、同名分支、无上游等错误明确提示。

Detached HEAD 面板分为：

1. **直接指向 HEAD**：refs 的对象正好等于当前 OID。
2. **包含当前提交**：当前 OID 是分支 tip 的祖先，包括本地和已有 remote-tracking refs。
3. **可能历史来源**：本地 reflog 中的 checkout 记录（若仍存在），与父仓库 gitlink 目标对照；显示依据，不能与“唯一原分支”混为一谈。

Git commit 不记录唯一归属分支，无法保证恢复原分支。存在多个候选时列出全部，可优先排序直接指向、reflog 有据、其他包含；不自动选择或切换。没有候选时提示可能浅克隆、尚未 fetch、分支已删除或提交未被引用。Detached HEAD 下禁止默认 push/commit；若需保留工作，引导创建本地分支（显式命名）。

## 7. Commit 搜索与 Diff

- 支持输入完整/缩写 OID、分支名称，解析并校验唯一 commit；有歧义/不存在时提示，不能自动猜测。通常是 40 位 SHA-1，也兼容 Git 输出的其他对象哈希长度，禁止硬编码长度假设。
- 搜索/选择只读取信息，不移动 HEAD。提供复制、查看改动、设置 A/B、切换至此提交的独立按钮。切换提交前提醒 detached 状态，显示当前和目标版本并检查脏状态；推荐先创建分支以保存后续工作。
- 历史列表按页/按需加载，显示短 OID、作者、日期、标题、分支标签；完整 OID 可复制。后期可增加 topo-order 提交图，合并提交显示实际父节点。
- 比较模式：工作区 vs index（未暂存）；index vs HEAD（已暂存）；任意两个 OID/分支；提交 vs 指定父提交；submodule 当前 vs 父 gitlink 目标。合并提交必须说明选哪个父提交，根提交按空树处理。
- A/B 对比标明方向、版本与路径，先返回变更文件列表/统计，再按选择加载 diff；支持改名、添加、删除、二进制和超大文件（降级显示统计/文本并可复制）。未跟踪文件显示内容预览而非虚构 `git diff` 结果。
- M4 可使用 Monaco 只读并排/统一视图、折叠未修改行、跳到下一差异；保持换行及空白差异可见，忽略空白为显式选项。RTL 语法高亮非阻塞要求；没有内置 SystemVerilog 语法时先用纯文本或适合的语法定义，不能声称完全支持。

## 8. 安全、交互与性能约束

- 禁止默认 `reset --hard`、`clean -fd`、`checkout -f`、`push --force`、隐式自动提交、自动 stash/pop；不在未确认情况下修改其他仓库或远端。
- Pull 默认仅 fast-forward。分叉或冲突时停止，返回错误及建议，不静默 rebase/merge。
- Branch/commit 切换、递归更新前检查工作区和包含的 submodule；首版采用保守策略：有脏状态即阻止；以后可支持用户明确确认的安全切换。
- Push 前显示目标 remote/ref 与上游；未配置上游、远端不明确或 detached 时需显式解决。普通 push 也可能改变远端、不可伪装成只读。
- Git hook、凭据 helper 和 SSH 等沿用系统配置，说明它们可能执行本地程序。对陌生仓库/未信任仓库先提示用户，遵守 Git 自身的 safe.directory / protocol 安全限制，不自动全局放宽。递归更新前显示新增/未知的 submodule URL，不自动启用 file 协议。
- 不自行存储密码/token、不记录凭据、脱敏远程 URL 中的认证信息；认证需要交互而无法完成时明确提示使用外部终端。不能把无提示认证失败误报为成功。
- 所有 Git 输出在 GUI 当作文本显示，不当作 HTML/命令；前端不拥有任意 shell 权限，Tauri capability 最小化。终端入口只能打开指定已验证仓库路径，不拼接用户命令。
- 目标：本地普通项目快速切换、列表增量加载、大仓库不阻塞界面。避免递归全盘扫描、一次性读取整个历史、为树中每个节点高频重复启动 Git。大型 RTL diff 支持大小限制与按需加载。

## 9. 实施里程碑与验收

每个里程碑都应可运行、可测试、可验收；先建立真实 Git 操作，再优化 UI，不以纯 mock 界面冒充完成。

| 阶段 | 实现范围 | 验收 |
| --- | --- | --- |
| M1 核心 | 初始化 Tauri；本地仓库列表/路径选择；状态；逐文件及多选 stage/unstage；commit、fetch、ff-only pull、push；日志/错误；配置 | 用真实临时仓库和本地 bare remote 完成从修改、暂存、取消暂存、提交至推送/拉取；GUI 不冻结；失败无假成功 |
| M2 版本 | 分支搜索/切换/远程 tracking；分页提交列表；OID 解析/预览/checkout；Detached HEAD 候选面板 | 两分支及 merge 示例，包含多个候选、缩写冲突或不存在、dirty 阻止、空仓库；点击提交不改变 HEAD |
| M3 Submodule | 递归仓库树；HEAD/index/实际 OID 三方状态；初始化/同步/记录版本更新；单独节点更新 | 根→一级→二级 fixture；未初始化、版本偏离、dirty、冲突、更新失败分别可见；递归恢复指定版本且不自动提交 |
| M4 Diff | 分栏/统一 Diff、任意 A/B commit 或 branch、工作区/暂存区、文件过滤 | 对比结果与 Git 一致，覆盖新增/删除/改名、空文件、根/merge commit、大文件、二进制、RTL 文件 |
| M5 体验 | 可选提交拓扑图、键盘快捷键、RTL 筛选、自定义布局、版本清单、高级 remote 更新 | 多仓库和大型工程操作流畅；危险操作有预览；版本清单准确 |
| M6 发布 | Windows 打包、README、截图、版本/tag、可选 GitHub Actions | 全新 Windows 用户环境验证（安装本机 Git/WebView2 等必要依赖），不得宣称未经测试的便携能力；发布动作需单独确认 |

M1～M4 达到的功能已足以作为首个日常可用版本。不要为了拓扑图延期；如开发时间有限，先使用历史列表。

## 10. 测试与开发纪律

使用独立临时目录构造 Git fixtures，不用用户真实 RTL 工程执行自动化写操作。测试配置在 fixture 范围内设置 user.name/email、必要的本地 file 协议许可，绝不修改用户全局配置。搭建本地 bare remote、分支与 merge、嵌套 submodule、未初始化节点、dirty/冲突状态、带中文或空格路径。测试 Git 子进程参数、解析器、退出码/错误、异步结果串台以及写操作的前置检查。保留可复现测试命令和日志。至少执行前端 build/typecheck 与 Rust 测试，条件允许运行桌面 GUI 自测；环境不足时如实记录未测项。

每阶段结束更新 README 和 docs/ 下的进度/验收记录，明确：完成、测试结果、剩余限制、下一步。检查 git status 与 diff，保持改动聚焦；不得自动 push/tag/publish 到用户远端，不删除现有文件，不覆盖用户改动。若当前目录已有项目，先读取其 README、AGENTS.md 和现有架构，遵循仓库约束；不盲目重新初始化。

## 11. 首次交给 Codex 的提示词（直接复制）

> 请阅读当前 GitNest 项目目录中的 GitNest-Plan.md 全文，并检查目录、git status、已有 README/AGENTS.md、开发环境。按照文档直接开始 M1，不要只生成方案或演示界面。项目定位为面向 FPGA/RTL 工程的个人轻量 Git 客户端；技术栈为 Tauri 2 + React + TypeScript + Rust，使用本机 Git CLI，先支持 Windows。建立清晰的前后端分层、类型化命令、错误与操作日志接口，并实现真正可用的本地仓库添加/切换、状态、单个和多选 stage/unstage、commit、fetch、ff-only pull、push。当前仓库和操作目标必须始终清楚可见。所有 Git 参数独立传递，禁止任意 shell 执行、自动丢弃修改或强制推送；使用独立临时仓库和本地 bare remote 测试，不对我的真实工程或远端进行测试性写入。不必先完成复杂拓扑图、Monaco 或 submodule 管理，但给后续 M2～M6 保留合理扩展空间。缺少关键环境时明确告诉我如何补齐，能完成的部分继续做。完成后运行可用测试、构建并检查实际界面（如环境允许），汇报真实结果及未验证项，更新 README/开发记录，给出启动命令和 M1 手动验收步骤。不要擅自 push、发布或跳过失败测试。除非存在必须由我决定的问题，否则直接推进到 M1 验收就绪。

后续提示词：

> 先阅读 GitNest-Plan.md、README 和现有开发记录，检查当前代码及未提交改动。在保留现有功能、测试通过的基础上，开始下一个未完成的里程碑。完成实际实现、测试和文档更新，按对应验收项检查，说明不足。不要擅自执行远端写入或发布。

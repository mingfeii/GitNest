# GitNest v0.1.0

首个面向 FPGA / ASIC / RTL 工程的 Windows 桌面版本。

- 本地仓库管理、暂存、提交、Fetch / Fast-forward Pull / Push。
- 分支搜索、提交历史、Detached HEAD 来源证据及安全版本切换。
- 递归 Submodule 状态、恢复父 Index 指定版本、独立 URL 同步和预览远端升级。
- 工作区 / Index / 任意 A-B 版本的统一、并排 Diff。
- RTL 文件筛选、提交拓扑图、快捷键、自定义工作区布局。
- 根仓库及嵌套 Submodule 版本清单，JSON / TXT 导出。

安装：下载 Windows NSIS setup.exe，安装后启动 GitNest。需要本机 Git for Windows 与 Microsoft Edge WebView2 Runtime；安装器可能需要联网获取 WebView2。Git 操作由本机 Git 执行。

首版未进行全新 Windows 用户环境的人工安装验收，未经代码签名，Windows 可能显示 SmartScreen 提示。仅下载本项目官方 Release 资产，并核对 SHA256SUMS.txt。请先使用测试仓库熟悉操作；不自动丢弃修改或强制推送。

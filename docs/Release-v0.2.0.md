# GitNest v0.2.0

面向 FPGA / ASIC / RTL 工程的分支比较体验更新。

## 新功能
- Branches 页直接勾选两个或多个本地/远端分支，选择基准 A，不必手动输入完整分支名称。
- Diff 页固定基准并切换目标，逐组查看文件差异；保留手动比较、文件过滤、并排与统一视图。
- Detached HEAD 候选分支旁提供 HEAD → 分支快捷比较；候选证据不代表唯一来源分支。
- 明确显示两个版本指向同一提交或没有文件差异的情况。

所有比较均为只读，不切换 HEAD，不修改工作区或 Index。远程引用使用最近一次 Fetch 的本地记录。

## 安装
下载 Windows NSIS setup.exe，核对 SHA256SUMS.txt。需要 Git for Windows 和 Microsoft Edge WebView2 Runtime。安装器未进行代码签名，Windows 可能显示 SmartScreen 提示。

前端测试与生产构建已通过；实际桌面交互和全新 Windows 安装验收待完成。

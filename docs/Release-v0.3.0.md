# GitNest v0.3.0

## 新功能：Detached HEAD 发布
- 在 Changes 页面输入提交说明，读取可推送远端分支，并明确选择目标。
- 支持直接指向当前 HEAD 或可从祖先快进至当前 HEAD 的目标。预检在线核对远端 OID、展示全部修改及现有待推送提交数。
- 确认后自动暂存（含已暂存、未暂存、未跟踪文件；不包含忽略文件），创建本地提交，并普通非强制推送至所选远端分支。
- 推送后核对远端分支 OID，当前仓库保持 Detached HEAD。若推送失败，保留本地提交，可重新读取目标并重试。
- 不自动合并、rebase、创建分支或修改父仓库。若仓库是子模块，父仓库需要单独暂存并提交更新后的 gitlink。

限制：远端分支须存在且本地跟踪引用与实际远端一致；仅支持单一相同 fetch/push URL。冲突、其他 Git 操作、嵌套子模块修改及嵌套未跟踪仓库会阻止执行。确认阶段校验文件状态和 Index，暂存时读取当时的文件内容。远端验证失败时不会报告发布成功。

## 安装
下载 Windows NSIS setup.exe，校对 SHA256SUMS.txt。需要 Git for Windows 和 Microsoft Edge WebView2 Runtime。安装器未签名，Windows 可能显示 SmartScreen 提示。

实际 Windows 桌面安装以及真实工作仓库的端到端操作仍需验证；建议先使用测试仓库。

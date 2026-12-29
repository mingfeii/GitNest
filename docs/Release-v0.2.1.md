# GitNest v0.2.1

面向大型 FPGA / ASIC / RTL 工程的日常体验优化。

## 改进
- Changes 和 Diff 支持可折叠目录树与平铺切换，记住显示偏好。
- 目录显示匹配文件数量，支持批量勾选、全部展开/折叠及搜索时展开匹配目录。
- 超长文件列表初始显示最多 250 行，其余按需加载；操作仍使用完整 Git 路径。
- 同一仓库已加载的页签复用数据，重复点击当前仓库不再重复读取；刷新、Git 写操作及切换仓库使缓存失效。
- 保留已加载的分支比较和文件差异，减少 Diff 表格重复渲染；底部显示最近一次状态读取时间。

外部修改仓库后请按 F5 或点击刷新。没有改动 Git 操作的安全校验逻辑。

## 安装与验证
下载 Windows NSIS setup.exe，核对 SHA256SUMS.txt。需要 Git for Windows 和 Microsoft Edge WebView2 Runtime。安装器未签名，Windows 可能显示 SmartScreen 提示。

本地 16 项前端单元测试及生产构建通过。实际 Windows 安装及不同窗口之间切换的性能仍需实机验证。

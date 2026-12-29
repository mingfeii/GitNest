# GitNest v0.3.2

## Multi-repository browsing and submodule workflow

- Cache each registered repository independently during the current application session: status, active tab, branches, history, submodule tree, Diff, filters and commit draft.
- Reuse previously read data when switching repositories or tabs. Git operations invalidate affected related repositories; refresh the visible page and load other pages on demand.
- Open already registered submodules directly and return to the nearest registered parent repository from the toolbar.
- After a verified Detached HEAD publish, show that the current HEAD is the published commit and offer a shortcut back to the parent Changes page to locate the gitlink.
- Parent staging, commits and pushes remain explicit. External file changes require a manual refresh (F5).

## Installation

Download the Windows NSIS installer and verify SHA256SUMS.txt. Git for Windows and Microsoft Edge WebView2 Runtime are required. The installer is unsigned.

Frontend tests and production build pass; real-world Windows installation and large FPGA repository performance still need verification.

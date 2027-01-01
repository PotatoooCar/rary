# 代码规范与检查

Rary 是纯 Rust 项目（Windows x64，egui 原生界面，无 WebView2）。本文档约定代码风格与每次改动后的检查流程。

## 代码风格

- **格式**：统一用 `cargo fmt` 格式化，不手改排版。
- **警告为零**：`cargo check --workspace` 和 `cargo clippy` 不允许出现 warning，尤其是 `dead_code`、`unused_imports`、`deprecated`。废弃代码直接删除，不用 `#[allow(dead_code)]` 掩盖。
- **命名**：
  - crate 名保持 `rid-core` / `rid-app` / `rid-cli`（内部标识，不随产品名改）。
  - 面向用户/系统的名字一律用 `Rary`（产品名、注册表键、隔离区目录 `RaryQuarantine`、环境变量 `RARY_SERVER`、版权、HTTP UA 等），不残留 `Rid` / `RID` / `Buggo404`。
  - 函数与变量用 `snake_case`，类型与枚举变体用 `PascalCase`。
- **注释**：解释「为什么」而非「做了什么」；中文注释用于说明业务决策，英文用于模块/API 文档。避免过时注释。
- **UI 文本**：全部走 `i18n::tr`，不硬编码用户可见字符串；新增文本同步补齐 `i18n.rs` 的各语言表。
- **弹窗尺寸**：egui `Area::default_width` 只是首帧上限，之后按内容收缩；需要固定宽度时用 `ui.set_min_width()`，并以 `ctx.viewport_rect()` 计算、clamp 防超屏。
- **异步与安全**：耗时操作放后台线程，经 `JobMsg` 回传，不阻塞 UI；卸载/扫描/删除期间锁定向导，防止误关丢失清理流程。删除路径必须经过 `rid_core::safety` 校验。

## 每次写完代码的检查

每次修改后、提交前，按以下顺序执行（本机用 gnullvm + clang 工具链，见下）：

```powershell
# 一键执行下面全部检查
.\client\scripts\check.ps1
```

脚本依次检查：

1. `cargo fmt --all -- --check` — 格式一致（工具链装有 rustfmt 时执行）
2. `cargo check --workspace` — 类型与死代码（要求零 warning，始终执行）
3. `cargo clippy --workspace -- -D warnings` — 常见陷阱（装有 clippy 时执行）
4. `cargo test -p rid-core` — 核心库单元测试
5. 暂存区检查 — 确认不含 `target/`、`*.log`、`*.exe`、`dist/`、`node_modules/` 等构建产物与临时文件

本机 gnullvm 工具链镜像没有 rustfmt/clippy，这两项会自动跳过；CI 的标准工具链会强制启用。

单元测试中 `purging_a_batch_with_a_file_in_use` 需要把已加载 DLL 标记为重启删除，本机非管理员/安全软件会阻止该操作，本地检查会跳过这一项；CI 管理员环境全量运行。

若某项失败，修复后重新跑完整检查，直到全绿再提交。

### 本机工具链

本机无 MSVC，使用 gnullvm + clang：

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;D:\Windhawk\Compiler\bin;D:\Dev-Cpp\TDM-GCC-64\bin;$env:PATH"
$env:CC_x86_64_pc_windows_gnullvm = 'clang.exe'
$env:CFLAGS_x86_64_pc_windows_gnullvm = '--target=x86_64-w64-mingw32'
```

### 版本与发布

- 版本号集中定义在 `client/Cargo.toml` 的 `[workspace.package] version`，三个 crate 继承，改版本后 `cargo` 自动同步 `Cargo.lock`。
- 发布便携版：`cargo build --release -p rid-app`，把 `rid-app.exe` 与 `portable` 标记文件打成 `rary-<版本>-x86_64-portable.zip`，上传到对应 tag 的 GitHub Release。

## 提交前自查清单

- [ ] 代码已 `cargo fmt`，`check.ps1` 全绿
- [ ] 无新增 `dead_code` / `unused` / `deprecated` 警告
- [ ] 无 `Rid` / `RID` / `Buggo404` 旧品牌残留
- [ ] 新增用户可见文本已补齐各语言 i18n
- [ ] `git status` 中无 `target/`、日志、二进制、dist 产物
- [ ] 提交信息用英文、祈使句，说明改动目的

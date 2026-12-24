<div align="center">

<img src="icon.png" width="112" alt="Rary" />

# Rary

**A faster, auditable uninstaller, written in Rust — 把程序卸干净，而且删错了能找回来。**

Windows 上的卸载工具：卸载程序、清理残留、管理启动项。开源、免费、没有广告。纯 Rust 编写，原生界面，无需 WebView2 或浏览器引擎。

[![License](https://img.shields.io/badge/license-MIT-black)](LICENSE)
![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-black)
![Rust](https://img.shields.io/badge/Rust-2024-black)

</div>

---

## 它解决什么问题

系统自带的“卸载”只是运行程序自己的卸载器，留下的文件夹、注册表项、服务和快捷方式没人管。而很多清理工具的问题正好相反：按名字一通匹配，把别的程序甚至你的文档一起删了。

Rary 的做法是**每一项残留都要说得出理由，每一次删除都能撤销**：

- 先运行程序自带的卸载器，再扫描它遗留的文件、注册表、服务和快捷方式
- 每条残留都标注来源与证据，可逐项勾选，移入隔离区而非直接删除
- 隔离区可随时还原，误删也能一键找回

## 功能

| 功能 | 说明 |
| --- | --- |
| **卸载与残留清理** | 运行自带卸载器 → 扫描残留 → 逐项审查 → 移入隔离区，随时可还原 |
| **强制删除** | 卸载器缺失或损坏时，直接按记录清理 |
| **启动项管理** | 查看/启停/新增/删除开机启动项，带图标与来源信息 |
| **隔离区** | 被删除的文件与注册表导出留在本地，可还原或永久清除 |
| **安装追踪** | 通过 Rary 运行安装包，记录它创建的文件与注册表项，卸载时照单清理；基于 Windows 自带的事件追踪（ETW），不装驱动 |
| **AI 助手** | 可对单个程序、启动项或残留提问，支持自带服务端或自定义 OpenAI 兼容接口（密钥保存在 Windows 凭据管理器） |
| **多语言 / 主题** | 简体中文、English、Português (Brasil)、Español、Русский；深色 / 浅色 |

## 构建

需要 Rust（2024 edition）工具链。

```powershell
cd client
cargo build --release -p rid-app       # 桌面程序
cargo build --release -p rid-cli       # 命令行程序
cargo test -p rid-core                 # 单元测试
```

产物在 `client/target/release/rid-app.exe`。程序以管理员权限运行（清单中声明 `requireAdministrator`），以便卸载器继承管理员权限。

## 项目结构

```
client/
  crates/rid-core/   核心库：清单扫描、残留规则、隔离区、ETW 追踪、卸载执行
  crates/rid-app/    原生 GUI（egui / eframe）与 Windows 资源清单
  crates/rid-cli/    命令行入口
server/              可选的 AI 规则与模型服务端（Node.js）
```

## 服务端

程序默认连接内置的公开服务；编译时设置环境变量 `RID_SERVER` 可以指向自建服务端，服务端代码在本仓库 `server/` 下，可自行部署。

## 隐私

没有账号，没有统计，没有遥测。AI 密钥保存在 Windows 凭据管理器（Credential Manager），不写入配置文件。

## 许可证

MIT — 见 [LICENSE](LICENSE)。

---

## English

Rary removes Windows programs completely, and lets you take it back. It runs the program's own uninstaller, then finds what was left behind (folders, registry keys, services, shortcuts) and removes it — every item with a reason, every deletion reversible via quarantine. Open source (MIT), free, no ads. Written in pure Rust with a native egui interface (no WebView2, no browser engine).

Build with `cd client && cargo build --release -p rid-app`. Run as administrator (declared in the manifest) so uninstallers inherit elevation.

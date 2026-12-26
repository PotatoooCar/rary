<div align="center">

<img src="rary-icon.png" width="128" alt="Rary" />

<h1 align="center">Rary</h1>

<p align="center">
<strong>简体中文</strong> · <a href="../README.md">English</a> · <a href="README.pt.md">Português (Brasil)</a> · <a href="README.es.md">Español</a> · <a href="README.ru.md">Русский</a>
</p>

</div>

一款 Windows 卸载工具：运行程序自带的卸载器，扫描并清理残留，管理开机启动项。删除的内容保存在本地隔离区，可还原。纯 Rust 编写，原生界面，无需 WebView2 或浏览器引擎。

## Why

Windows 的「应用和功能」调用程序自带的卸载器，卸载器留下的文件、注册表项、服务和快捷方式通常需要另行处理。按名称匹配的清理工具可能误删无关程序或用户文件。

Rary 在卸载器结束后扫描残留，为每一项记录来源与证据，并将删除内容存入本地隔离区，以便还原。

## 功能

- **卸载与残留清理**：运行自带卸载器，扫描遗留的文件、注册表项、服务与快捷方式，删除前移入隔离区。
- **强制删除**：卸载器缺失或损坏时，按记录清理。
- **启动项管理**：查看、启停、添加与删除开机启动项，显示图标与来源。
- **安装追踪**：通过 Rary 运行安装包，借助 Windows 事件追踪（ETW）记录它创建的文件和注册表项，供卸载时参照；无需驱动。
- **AI 助手**：针对程序、启动项或残留提问，可使用内置服务或自定义 OpenAI 兼容接口，密钥保存在 Windows 凭据管理器。
- **界面**：简体中文、English、Português (Brasil)、Español、Русский；深色与浅色主题。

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

程序默认连接内置的公开服务；编译时设置环境变量 `RARY_SERVER` 可以指向自建服务端，服务端代码在本仓库 `server/` 下，可自行部署。

## 隐私

没有账号、统计或遥测。AI 密钥保存在 Windows 凭据管理器（Credential Manager），不写入配置文件。

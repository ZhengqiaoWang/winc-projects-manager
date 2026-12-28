# winc-projects-manager

[English](README.md) · 简体中文

**winc-projects-manager** 是 [Winc](https://winc.si) 的代码插件源码仓库：维护本地和 SSH 项目目录清单，在侧边栏按分组和标签浏览，并在新窗口或当前窗口中打开。

- 插件说明（中文）：[plugins/winc-projects-manager/README.zh-CN.md](plugins/winc-projects-manager/README.zh-CN.md)
- 插件说明（英文）：[plugins/winc-projects-manager/README.md](plugins/winc-projects-manager/README.md)
- 设计与协议笔记：[docs/winc-project-manager-design.md](docs/winc-project-manager-design.md)

## 仓库结构

仓库遵循 [Winc 插件规范](https://github.com/DEEIX-AI/winc-registry/blob/main/docs/plugins/README.zh-CN.md)：`plugins/` 下每个插件一个独立目录，清单、README、许可证、语言文件、图标、源码与 Cargo 配置都放在该目录内。

```text
.
├── Cargo.toml / Cargo.lock        # Cargo 工作区与锁文件
├── README.md / README.zh-CN.md    # 仓库说明（本文件）
├── LICENSE                        # 仓库许可证（MIT）
├── .github/workflows/native.yml   # 检查、原生构建与 GitHub Release
├── docs/                          # 设计与协议笔记
├── scripts/binaries.py            # 发布后写入 main.binaries
├── tools/mock_winc.py             # 协议级 mock 宿主冒烟测试
└── plugins/
    └── winc-projects-manager/     # 注册的插件目录（source.path）
        ├── plugin.json
        ├── README.md / README.zh-CN.md
        ├── LICENSE
        ├── CHANGELOG.md
        ├── Cargo.toml
        ├── locales/
        ├── icons/
        ├── src/
        └── .winc-bin/             # 本地开发构建产物（不提交）
```

插件 id 为 `zhengqiaowang.winc-projects-manager`；显示名与仓库名为 `winc-projects-manager`。

## 环境要求

- [Winc](https://winc.si) 0.4.0 及以上，支持 v1 插件布局。
- 从源码构建需要 Rust stable（含 rustfmt、clippy）。
- 运行可选的 mock 冒烟测试与 `scripts/binaries.py` 需要 Python 3。

插件本身不依赖其他程序。

## 构建与测试

在仓库根目录执行：

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p winc-projects-manager
```

发布产物位于 `target/release/winc-projects-manager`（Windows 为 `target\release\winc-projects-manager.exe`）。

`.cargo/config.toml` 为两个 Windows MSVC 目标传入 `-C target-feature=+crt-static`，Windows 可执行文件静态链接 C 运行时，不依赖 `VCRUNTIME140.dll`。

本地开发时，把二进制复制到插件目录，再在 Winc 中把该目录加载为开发插件：

```sh
mkdir -p plugins/winc-projects-manager/.winc-bin
cp target/release/winc-projects-manager plugins/winc-projects-manager/.winc-bin/
# Windows（PowerShell）：
# Copy-Item target\release\winc-projects-manager.exe plugins\winc-projects-manager\.winc-bin\
python tools/mock_winc.py
winc plugin check plugins/winc-projects-manager
```

在 Winc 中选择 **设置 → 插件 → 添加插件 → 加载开发插件**，选中 `plugins/winc-projects-manager`。

`winc plugin pack` 只打包清单、语言文件、README/CHANGELOG/LICENSE 与清单引用的文件，不打包以点号开头的目录，因此 `.winc-bin/` 不会进包；通过 Registry 安装时使用的是 `main.binaries` 中列出的预编译压缩包。

## 发布

本插件是代码插件，清单必须在 `main.binaries` 中为每个支持的系统与架构列出预编译 ZIP。仓库的 [Native 工作流](.github/workflows/native.yml) 从本仓库源码构建并发布 GitHub Release。

已发布的版本不可变更：不要替换或重新上传已有 Release 的压缩包，否则已登记的校验值会全部失效。每次构建都要使用新的版本号和新的标签。工作流只创建尚不存在的 Release，并检查标签等于 `plugin.json` 中的 `v<version>`；`scripts/binaries.py` 同样会检查标签，并拒绝改动某个标签下已记录的二进制文件。

1. 更新 `plugins/winc-projects-manager/plugin.json` 与 `plugins/winc-projects-manager/Cargo.toml` 的版本号，并在 `CHANGELOG.md` 记录改动，提交并推送到 `main`。
2. 用 `v<版本号>` 打标签并推送（`git tag v0.1.0 && git push origin v0.1.0`），或在 Actions 中手动运行 **Native** 并填写该标签。工作流会运行检查，为 Windows x64/arm64 与 Linux x64/arm64 构建 `winc-projects-manager-<os>-<arch>.zip`，并创建带这些压缩包的 GitHub Release。
3. 在本机登录 GitHub CLI 后，把压缩包的地址、大小与 SHA-256 写入清单：

   ```sh
   python3 -I scripts/binaries.py v0.1.0
   git add plugins/winc-projects-manager/plugin.json
   git commit -m "Add binaries for v0.1.0"
   ```

   脚本读取 Release 附件，只改写 `main.binaries`；四个压缩包缺任何一个、标签不等于 `v<版本号>`，或会改动该标签下已记录的二进制文件时，都不会写入。
4. 在 [winc-registry](https://github.com/DEEIX-AI/winc-registry) 提交 `plugins/zhengqiaowang.winc-projects-manager.toml`，填写 `repository = "ZhengqiaoWang/winc-projects-manager"`、`path = "plugins/winc-projects-manager"`、版本、最新提交 SHA 与作者署名，并在 PR 中附上工作流运行记录。

## 许可证

MIT。见 [LICENSE](LICENSE) 与 [plugins/winc-projects-manager/LICENSE](plugins/winc-projects-manager/LICENSE)。

# winc-projects-manager 设计方案（v0.6，已实现）

> 仓库：`git@github.com:ZhengqiaoWang/winc-projects-manager.git`，按 winc-registry 插件规范组织：插件目录为 `plugins/winc-projects-manager/`。

> 插件 id：`zhengqiaowang.winc-projects-manager`
> 页面 id：`projects`（侧边栏）；主进程动作：`main:zhengqiaowang.winc-projects-manager.quick-switch`
> 状态：已实现并通过单元测试、`winc plugin check`、协议级 mock 测试与实机加载验证。
> 实现代码：仓库中的 `plugins/winc-projects-manager/`；设计变更记录见文末。

## 1. 产品边界

1. **只添加当前打开的文件夹**（本地或 SSH），不提供手动输入路径或目录选择器。
2. **项目的改名、分组、标签、排序、删除都通过直接编辑 `projects.json` 完成**。侧边栏只提供「编辑 projects.json」「刷新」两个按钮，不实现任何编辑类表单。
3. 打开项目复用 Winc 的 `winc/openFolder`（新窗口 / 当前窗口由 Winc 处理未保存修改、终端与进程重启）。
4. 数据是纯本地 JSON 文件，不上传、不联网。

## 2. 功能清单

| 编号 | 功能 | 实现 |
| --- | --- | --- |
| F1 | 保存当前文件夹为项目 | `winc/showInput` 询问别名（默认取路径末段）；按位置检查是否已存在；先写 `.tmp`、备份 `.bak` 再替换 |
| F2 | 侧边栏项目树 | `tree` 节点按 `group` 分组，组内按文件顺序；当前项目前加 `• `；行内 `detail` 显示 SSH 主机与标签；图标 `icons/project.svg` / `icons/project-remote.svg` |
| F3 | 选中详情卡 | 选中项目后显示别名、位置、分组、标签，以及 `新窗口打开`、`当前窗口打开` 两个按钮 |
| F4 | 快速切换 | `Ctrl+Alt+P` 或点击状态栏当前项目 → `winc/showPick`（可过滤）→ 按设置 `defaultOpenMode` 打开 |
| F5 | 编辑数据文件 | `编辑 projects.json` 按钮：必要时创建空数据文件，再用 `winc/openFile {view:"text"}` 在编辑器中打开 |
| F6 | 刷新 | `刷新` 按钮：重新读取文件，更新选中/状态栏/页面并提示成功或失败 |
| F7 | 状态栏当前项目 | `winc/setStatus {id:"current", text:"项目：<别名>", tooltip:<位置>, align:"left"}`；点击触发快速切换 |
| F8 | 错误展示 | 解析失败时隐藏树与保存按钮，页面显示带序号的错误信息；修正前不写文件、不打开项目 |

明确不做：管理标签页、批量操作、缺失路径检测、多窗口实时同步（手动刷新即可）、每项目单独默认打开方式、导入 VS Code Project Manager。所有支持的平台（Windows、Linux、macOS）因 Registry 要求覆盖 `main.platforms × {arm64, x64}` 而提供二进制。

## 3. 数据文件

### 3.1 位置

| 系统 | 路径 |
| --- | --- |
| Windows | `%APPDATA%\winc-projects-manager\projects.json` |
| Linux | `$XDG_CONFIG_HOME/winc-projects-manager/projects.json`（否则 `~/.config/...`） |

环境变量 `WINC_PROJECTS_DATA` 可覆盖完整路径（开发与测试用）。

### 3.2 格式

```json
{
  "version": 1,
  "projects": [
    {
      "alias": "网关",
      "group": "工作",
      "tags": ["linux", "ssh"],
      "remote": { "host": "me@build", "path": "/home/me/gateway" }
    },
    { "alias": "本地项目", "group": "工作", "tags": "c++, 客户端", "path": "C:/work/demo" },
    { "path": "C:/work/scratch" }
  ]
}
```

宽容解析规则（`model.rs`）：

- 顶层可以是 `{version?, projects}` 或直接项目数组；`version` 大于 1 报错。
- `alias` 可省略，默认取路径最后一段（根目录等回退到主机名/原路径）。
- `group` 可省略或 `null`；空白串视为未分组。
- `tags` 可为字符串数组，或用 `,`/`，` 分隔的字符串；自动 trim、去重。
- `remote` 可为 `{host, path}`，也可写成主机名字符串加顶层 `path`；`remote.path` 必须以 `/` 开头且不含 `..`。
- 本地 `path` 必须是绝对路径（`Path::is_absolute`）。
- 位置比较键：本地归一化（`\`→`/`、去尾 `/`、Windows 忽略大小写）；SSH 区分大小写。同一位置只能出现一次：重复时报解析错误（带两个条目序号与位置），修正前不写回，避免保存时连带删掉第二条项目的别名、分组与标签。
- 未知字段（项目级与顶层）在 `extra` 中保留，写回时原样输出。

写入：`projects.json.tmp` → 若目标存在复制为 `projects.json.bak` → `rename` 替换。解析失败时绝不写回。

### 3.3 稳定 ID

- 项目项：`p:<fnv1a64(location.key())>`；分组项：`g:<fnv1a64(group)>`，未分组为 `g:_none`。
- 与数组顺序无关，用户编辑文件后选中项仍能对上。

## 4. 协议要点（按 Winc 源码核对）

| 方向 | 方法 | 用途 |
| --- | --- | --- |
| Winc→插件 | `winc/initialize` | `settings`（按设置 key 映射）、`workspace`（`{path, remote}` 或 null） |
| Winc→插件 | `winc/settingsChanged` | `{settings}`，更新 `defaultOpenMode` |
| Winc→插件 | `winc/workspaceChanged` | 参数本身即 `{path, remote}` 或 null |
| Winc→插件 | `winc/pageOpened` / `winc/pageClosed` | `{page, tab}` |
| Winc→插件 | `winc/change` | tree 选中：`{page, id:"tree.main", property:"selected", value:"<item id>"}`；展开：`property:"expanded"` |
| Winc→插件 | `winc/click` | tree 点击：`{id:"tree.main", item}`；按钮：`{id}` |
| Winc→插件 | `winc/action` | `{action:"quick-switch", context}` |
| Winc→插件 | `winc/statusClicked` | `{id:"current"}` |
| 插件→Winc | `winc/render` / `winc/notify` / `winc/setStatus` / `winc/openFile` | 通知（无 id） |
| 插件→Winc（请求） | `winc/showInput` / `winc/showPick` / `winc/openFolder` | 同步等待回复 |
| 插件→Winc（请求，宿主不处理） | `winc/getProjects` 等 | MVP 不调用 |

交互与权限（源码 `code/process.rs`、`code/asks.rs`、`code/folders.rs`）：

- 需要「用户交互后 5 秒窗口」的调用：`showInput`、`showPick`、`openFolder`、`openFile`。按钮点击、树选中、`action`、状态栏点击会授予；`showPick`/`showInput` 在用户确认时会重新授予，因此选完立即 `openFolder` 合法。
- `openFolder` 属请求：先应答（成功 `result: null`），再打开；错误码：`-32006` 主机不可用、`-32007` 不是文件夹、`-32010` 无权（换工作区需要文件权限 `all`，列出的项目或 `projects` 权限覆盖远端主机）。
- `openFile` 是通知，在 5 秒窗口内发出；在编辑器打开本地文件需要 `file` 权限 `all`（数据文件在用户配置目录，不在工作区内）。
- 树的 `selected`/`expanded` 只在插件给出值与上次不同时采用；1 秒内回报的选中值不会把用户的选择弹回；重复 `expanded:true` 不会覆盖用户手动折叠。
- tree 图标支持 `winc:folder` 与相对插件目录的 SVG 路径。

## 5. 清单与权限（`plugin.json`）

- `type: "code"`，`manifestVersion: 1`，`winc: ">=0.4.0"`，`license: "MIT"`，`categories: ["tools"]`。
- `main.command`：Windows/Linux 均指向 `${plugin:dir}/.winc-bin/winc-projects-manager(.exe)`。
- `main.files`：`icons/project.svg`、`icons/project-remote.svg`（树项图标只在代码中引用，需显式列出才会被 `winc plugin pack` 打包）。
- 打包注意：`winc plugin pack` 不打包以点号开头的目录，`.winc-bin/` 不进压缩包；开发插件直接从目录加载可用，分发时需通过 `main.binaries` 发布各平台二进制。
- `main.binaries`（Registry 代码插件要求）：Registry 要求覆盖 `main.platforms` × `{arm64, x64}`，故列出 `windows-x64`、`windows-arm64`、`linux-x64`、`linux-arm64`、`macos-x64`、`macos-arm64` 共 6 个压缩包，URL 须位于 `https://github.com/ZhengqiaoWang/winc-projects-manager/releases/download/<tag>/winc-projects-manager-<os>-<arch>.zip`。压缩包内只需放对应平台的二进制，Winc 安装时解压到插件目录的 `.winc-bin`；清单与 locales/icons 等来自 Registry 固定的 `source.path` 仓库目录。打 tag 或手动触发 `.github/workflows/native.yml` 构建并创建 GitHub Release 后，运行 `scripts/binaries.py <tag>`（或按同样规则回填）写入真实的 `url`/`sha256`/`size` 并提交。已发布的版本及其压缩包不可替换：每个新构建都要提升版本并使用新 tag；工作流只在 Release 不存在时创建，标签必须等于 `v<version>`；脚本同样校验标签并拒绝改动同一标签下已记录的二进制。本地 `winc plugin check` 不要求该字段，winc-registry 校验要求齐全。
- `permissions`：
  - `projects`：`openFolder` 打开任意曾打开过的位置（含其他 SSH 主机）；
  - `{kind:"file", scope:"all"}`：读写配置目录中的 `projects.json` 并在编辑器打开，同时允许打开工作区外的本地文件夹；
  - `{kind:"process", command:"${plugin:dir}/.winc-bin/winc-projects-manager(.exe)"}`：分别声明两个平台文件名，只授权启动插件自带二进制（`winc plugin check` 要求）。
- `contributes.settings`：`defaultOpenMode`，`choice`，选项 `newWindow`/`currentWindow`，默认 `newWindow`。
- `contributes.pages`：`projects`，`where: "sidebar"`，`icon: "icons/projects.svg"`。
- `contributes.keybindings`：`ctrl+alt+p` → `main:zhengqiaowang.winc-projects-manager.quick-switch`（动作名只能用小写字母、数字、`-`、`_`）。

## 6. 代码结构

```
winc-projects-manager/                  # 仓库根目录
  Cargo.toml  Cargo.lock                # Cargo 工作区（成员 plugins/winc-projects-manager）
  README.md  README.zh-CN.md            # 仓库说明（结构、构建、发布、注册）
  LICENSE                               # 仓库许可证（MIT）
  .gitignore                            # /target/、plugins/winc-projects-manager/.winc-bin/
  .cargo/config.toml                     # Windows 目标加 -C target-feature=+crt-static（静态 C 运行时）
  .github/workflows/native.yml          # 检查、4 平台构建、GitHub Release（拒绝覆盖已有 Release）
  scripts/binaries.py                   # 发布后从 Release 附件写入 main.binaries
  tools/mock_winc.py                    # 协议级 mock 宿主冒烟测试（定位插件 .winc-bin）
  docs/winc-project-manager-design.md   # 本文档
  plugins/winc-projects-manager/        # 注册的插件目录（source.path）
    plugin.json                         # 清单（id：zhengqiaowang.winc-projects-manager）
    README.md  README.zh-CN.md          # 插件介绍、用法、数据处理说明
    LICENSE  CHANGELOG.md
    Cargo.toml                          # package winc-projects-manager
    locales/{zh-CN,en-US}.json
    icons/{projects,project,project-remote}.svg
    .winc-bin/winc-projects-manager.exe # 构建产物，不提交，加载开发插件时使用
    src/
      main.rs   # 事件循环、状态、各流程（保存/打开/编辑/刷新/快速切换/状态栏）
      i18n.rs   # Lang（按 locale 选中文/英文）、pick 与 tr! 本地化模板（含单测）
      model.rs  # Location/Project/Doc、宽容解析、分组、稳定 ID、序列化（含单测）
      store.rs  # 数据路径、读取、原子写入+备份、ensure_exists（含单测）
      rpc.rs    # Content-Length 分帧、通知、同步请求、通知排队
      ui.rs     # 侧边栏节点构造：顶栏/错误态/空态/树/详情卡（含单测）
```

## 7. 关键流程

### 7.1 保存当前文件夹

1. 点击 `save_current`（仅当当前文件夹未保存时显示）。
2. 重新读取文件；有错误或无 workspace 则提示并返回。
3. 位置已存在 → 选中该项并提示「项目已存在：别名」。
4. `showInput` 获取别名；取消返回；空串用默认别名。
5. 弹窗后重新读取文件（避免覆盖其他窗口/手工修改），再次检查是否已存在。
6. 追加项目并保存；失败回滚内存；成功选中、提示、更新状态栏、重绘。

### 7.2 打开项目

- 选中项为项目时显示详情卡；`open_new`/`open_current` 分别传 `newWindow: true/false`。
- 本地：`{"path": "...", "newWindow": bool}`；远端：`{"remote": {"host","path"}, "newWindow": bool}`。
- 错误码映射为可读的中文或英文提示（随界面语言）；`-32006` 说明手工添加的远端项目需先由 Winc 打开过该远端文件夹一次以建立 SSH 连接。
- 手工写入的远端项目只有在该 SSH 主机/文件夹已被 Winc 打开过一次后才能由此打开，否则 Winc 拒绝并返回 `-32006`。

### 7.3 快速切换

- `action:"quick-switch"` 或 `statusClicked:"current"` → 重新读取 → 按侧边栏显示顺序（分组优先、未分组最后）构造 `showPick`：
  - `label`：当前项目加 `• ` 前缀，截断 200 字符；
  - `detail`：`分组 · 标签 · 位置`，截断 200 字符；
  - `selected`：当前项目序号（若存在）；
  - 项目超过 1000 个拒绝（`showPick` 上限）。
- 返回 `index` 时按 `defaultOpenMode` 打开；`null` 表示取消。

### 7.4 编辑与刷新

- 编辑：重新读取（即错误态也允许打开供修正）→ `ensure_exists` → `winc/openFile {path, view:"text"}`。
- 刷新：重新读取 → 清理失效选中 → 更新状态栏 → 若页面打开则重绘 → 通知成功/失败。

## 8. 验证

- `cargo test --workspace`：37 个单元测试（解析、中英文错误定位、重复位置报错、往返保留额外字段、分组顺序、稳定 ID、存储备份/损坏不改文件、UI 节点中英文各状态、locale 解析、设置与 workspace 解析、错误码中英文映射）。
- `cargo clippy --workspace --all-targets -- -D warnings`：0 警告；`cargo fmt --all --check` 通过。
- `winc.exe plugin check plugins/winc-projects-manager`：0 errors, 0 warnings。
- `python tools/mock_winc.py`（插件二进制位于 `plugins/winc-projects-manager/.winc-bin/`）：中文场景覆盖初始化、打开页面、保存（showInput）、树选中、新窗口/当前窗口打开（openFolder 请求与参数）、快速切换（showPick + 设置 currentWindow）、取消、编辑（openFile）、损坏文件报错且不覆盖/拒绝保存、修复后刷新、远端打开错误码 `-32006` 提示、`workspaceChanged` 标记当前项目；英文场景（`locale: "en-US"`）覆盖状态栏 `Project: …`、顶栏 `Current: …`、`Edit projects.json`/`Refresh`、`Ungrouped`、详情卡 `Location:`/`Group: … · Tags:`/`Open in New Window`、`showPick` 的 `Open Project` 与说明、`Save Current Folder as Project` 保存流程、`Reloaded projects.json` 以及损坏文件的 `Failed to parse projects.json` + `JSON syntax error`，全部通过。
- 实机加载验证：用户在 Winc 0.4.0 中加载开发插件，体验无问题（改名与中英文界面为之后调整）。

## 9. 后续可做

- 实机加载后视需要调整文案与间距；若需要，可加 `contributes.menus`（编辑器菜单快速切换入口）或窗口内文件变化监听自动刷新。
- 首次发布：提交代码后打 `v0.1.0` 标签（或手动运行 Native 工作流）生成 Release 与 4 个平台压缩包，执行 `python3 -I scripts/binaries.py v0.1.0` 写入 `main.binaries` 并提交，再向 winc-registry 提交 `plugins/zhengqiaowang.winc-projects-manager.toml`（`path = "plugins/winc-projects-manager"`）并附上工作流运行记录。

## 10. 界面语言（中文 / 英文）

- **清单文字**：`locales/zh-CN.json`、`locales/en-US.json` 提供 `plugin.name`、`plugin.description`、`page.projects.title`、设置项标题/说明/选项；Winc 按自己的界面语言解析 `%key%`。
- **运行时文字**：`winc/initialize` 的 `locale` 决定 `Lang`（`zh*` → `Zh`，其余 → `En`，缺省 `En`）。`i18n::Lang::pick(zh, en)` 选固定文字，`tr!` 宏并排写出两种格式模板（如 `tr!(lang, "保存失败：{error}", "Save failed: {error}", error = error)`）。
- **覆盖范围**：侧边栏顶栏、按钮、空态/错误态提示、树的分组名（`未分组` / `Ungrouped`）、详情卡（位置、分组/标签、按钮）、`showInput`/`showPick` 标题与占位符、`winc/notify` 全部提示、状态栏（`项目：…` / `Project: …`）、打开错误码映射，以及 `model.rs`/`store.rs` 的解析与读写错误信息。
- **限制**：Winc 没有单独的「语言变更」通知，运行中的插件进程只在新的 `winc/initialize` 时更新语言，因此切换语言后需让插件重新加载/重启 Winc 才生效（README 已说明）。
- **README**：`README.md` 全英文、`README.zh-CN.md` 全中文，互不混用；插件界面与提示均为对应语言。

## 11. 变更记录

相对 v0.2：

- 插件 id 由 `zhengqiaowang.projects_manager` 改为 `zhengqiaowang.projects-manager`；v0.4 改为 `zhengqiaowang.winc-projects-manager`（带发布者前缀，便于管理；显示名与仓库名仍为 `winc-projects-manager`），快捷键命令相应变为 `main:zhengqiaowang.winc-projects-manager.quick-switch`。
- 删除侧边栏的改名/分组/标签/删除功能（以及对应的 `showInput`/`showPick` 编辑流程与两段式删除按钮）。
- 新增「编辑 projects.json」与「刷新」按钮；错误态允许直接打开数据文件修正。
- 数据目录由 `%APPDATA%\winc\plugin-data\...` 改为 `%APPDATA%\winc-projects-manager\projects.json`（Winc 源码无 `plugin-data` 约定）。
- 动作名 `switch`/`switch` 统一为 `quick-switch`（本地标识只允许小写、数字、`-`、`_`）。
- 权限补充文件 `all` 与两个窄范围 `process` 声明。

v0.4：

- 显示名与仓库名为 `winc-projects-manager`，插件 id 为 `zhengqiaowang.winc-projects-manager`（带发布者前缀）。
- 界面与错误信息支持中文/英文双语，跟随 Winc 界面语言；`locales` 清单文字双语，README 分英文版与中文版。

v0.5（按 winc-registry 插件规范调整结构）：

- 仓库改为规范布局：插件文件全部位于 `plugins/winc-projects-manager/`（清单、README、LICENSE、CHANGELOG、源码、locales、icons），`source.path` 即该目录；根目录新增仓库 README（中英文）、Cargo 工作区、`.github/workflows/native.yml`、`scripts/binaries.py`。
- 插件 README 增加「程序处理的数据」说明（读取、保存与不向其他服务发送数据），并拆分为英文默认 `README.md` 与中文 `README.zh-CN.md`；根 README 说明仓库结构、构建、发布与注册步骤。
- 代码插件发布链路：`native.yml` 在 `v*` 标签或手动触发时构建 Windows、Linux 与 macOS（x64/arm64）六个压缩包并创建 GitHub Release；`scripts/binaries.py <tag>` 校验全部附件齐全后写入 `main.binaries`（`url`/`sha256`/`size`）。
- 插件清单的 `id` 保持 `zhengqiaowang.winc-projects-manager`（两段以上、带发布者前缀，符合 Registry 规则）。

v0.6（按 winc-registry 评审意见调整）：

- 已发布版本不可变：`native.yml` 校验标签等于 `plugin.json` 的 `v<version>`，Release 已存在时报错退出而不再覆盖附件；`scripts/binaries.py` 要求标签与版本一致，且拒绝改动同一标签下已记录的二进制（`url`/`sha256`/`size`）。每次构建必须提升版本并使用新 tag。
- Windows 静态链接 C 运行时：新增 `.cargo/config.toml`，为 `x86_64-pc-windows-msvc` 与 `aarch64-pc-windows-msvc` 设置 `-C target-feature=+crt-static`，生成的 exe 不依赖 `VCRUNTIME140.dll`（本地 `objdump -p` 已确认无 `VCRUNTIME140.dll` / `api-ms-win-crt-*` 导入）。
- v0.1.0 的压缩包保持原样，不再重新构建或替换；静态 C 运行时与发布保护从下一个版本开始生效。
- 注册文件（winc-registry PR #130）的固定提交改为 `1e60e199ce77c47c52d0d2e796d422843f70871c`：该提交的 `main.binaries` 含 `windows-arm64`，四个目标的 `sha256`/`size` 与 v0.1.0 Release 附件逐一核对一致；`9e7f6a9` 缺少 `windows-arm64` 且校验值不匹配。

v0.7（走查反馈）：

- 手工添加的远端项目需先由 Winc 打开过该远端文件夹一次才能打开；`-32006` 错误提示与插件 README 说明该前提。
- `projects.json` 中位置重复的条目改为报解析错误（带两个条目序号与位置），不再静默丢弃第二条，避免保存时连带丢失其别名、分组与标签。

v0.8（0.2.0）：

- 支持 macOS：`platforms` 与 `main.platforms` 增加 `macos`，`main.command` 增加 macos 命令（与 Linux 同为 `.winc-bin/winc-projects-manager`，复用已有 `process` 权限）；`native.yml` 使用 `macos-15`（arm64）与 `macos-15-intel`（x64）原生构建，打包前对二进制做 ad-hoc `codesign`；`scripts/binaries.py` 扩展为 6 个目标。macOS 沿用 `~/.config/winc-projects-manager/projects.json`，避免数据路径迁移。
- 侧边栏新增搜索输入框（`input` 节点 + `winc/input` 事件），按别名、分组、标签、位置过滤已保存项目，按名称与位置过滤最近项目，并在重绘时回填 `value` 保持输入。
- 与 Winc 最近项目互通：初始化时 `winc/getProjects {"watch": true}`，被动接收 `winc/projectsChanged`；侧边栏只读展示并标注「已保存 / 未保存 / 其他窗口打开中 / 已固定」，点击与已保存项目一致——选中后显示详情卡，由用户通过两个打开按钮决定新窗口还是当前窗口；未保存的最近项目并入快速切换列表。不自动写 `projects.json`。
- 详情卡固定在列表上方：根级节点顺序为 `header`、`filter`、`detail`（有选中项时）、`lists`（`grow: true`），已保存项目树与最近项目树都在 `lists` 内独立滚动，项目多时无需滚动即可查看选中项目的信息与打开方式。

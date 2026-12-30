# 项目管理器

[English](README.md) · 简体中文

[Winc](https://winc.si) 的项目管理插件：维护一份本地和 SSH 项目目录清单，在侧边栏按分组和标签浏览，并在新窗口或当前窗口中打开。

项目清单就是一个普通的 JSON 文件，改名、分组、打标签、删除都通过直接编辑该文件完成；侧边栏有一个按钮可以在 Winc 编辑器里打开它。

侧边栏、弹窗、状态栏与提示文案跟随 Winc 的界面语言：Winc 使用中文时显示中文，其他语言时显示英文。

## 环境要求

- Winc 0.4.1 及以上，支持 v1 插件布局（社区代码插件从 0.4.1 起才在插件市场显示）。
- 适用于当前平台的预编译程序（Windows、Linux、macOS 的 x64/arm64）；通过 Registry 安装时由 Winc 从本仓库的 GitHub Release 下载。Windows 版本静态链接 C 运行时，不需要 `VCRUNTIME140.dll` 或 Visual C++ 运行库。
- 不依赖其他外部程序。从源码构建需要 Rust，见[仓库根目录的 README](https://github.com/ZhengqiaoWang/winc-projects-manager/blob/main/README.zh-CN.md)。

## 功能

- **侧边栏项目视图**：按 `group` 分组，每行显示别名、SSH 主机和标签；与当前窗口打开的文件夹匹配的项目前有 `•` 标记。
- **搜索过滤**：侧边栏顶部的搜索框按别名、分组、标签和位置过滤已保存项目，按名称与位置过滤最近项目。
- **Winc 最近项目**：只读区域展示 Winc 的最近项目及其他窗口打开的项目，并标注是否已保存；点击条目与已保存项目一样显示详情卡片，由用户选择打开方式，未保存的最近项目也会出现在快速切换列表中。
- **保存当前文件夹**：当前窗口打开的文件夹还不在清单里时，侧边栏显示 **＋ 保存当前文件夹为项目**，弹窗询问别名（默认取路径最后一段）。
- **打开**：选中已保存或最近项目后，在列表上方固定位置显示详情卡片，提供 **新窗口打开** 和 **当前窗口打开**，都复用 Winc 自带的文件夹打开流程；项目再多也不用滚到底部找打开按钮。
- **快速切换**：按 `Ctrl+Alt+P` 或点击状态栏上的项目名，从可搜索的列表中选择项目。打开方式由设置项 *快速切换的打开方式* 控制（默认 `newWindow`，可改为 `currentWindow`）。
- **编辑 projects.json / 刷新**：点击 **编辑 projects.json** 在编辑器中打开数据文件，改完保存后点击 **刷新** 重新加载。
- **宽容解析**：可以省略别名、把标签写成逗号分隔的字符串、保留未知字段（写回时原样保留），也支持几种简写。JSON 语法、条目有误或位置重复时，侧边栏会显示带序号（条目）的错误信息，修正前不会写入文件。

## 远端项目（SSH）

手工写进 `projects.json` 的远端项目，必须先由 Winc 打开过该远端文件夹一次，让 Winc 建立与该 SSH 主机的连接，之后才能从本插件打开。在此之前 Winc 会拒绝打开请求，插件会提示「SSH 主机不可用或尚未连接」，并建议先在 Winc 中打开一次该远端文件夹。先用 Winc 自带的打开文件夹流程打开一次，之后即可通过侧边栏或快速切换打开。

## 数据文件

| 系统    | 路径                                                          |
| ------- | ------------------------------------------------------------- |
| Windows | `%APPDATA%\winc-projects-manager\projects.json`               |
| Linux   | `$XDG_CONFIG_HOME/winc-projects-manager/projects.json`（或 `~/.config/...`） |
| macOS   | `$XDG_CONFIG_HOME/winc-projects-manager/projects.json`（或 `~/.config/...`） |

设置环境变量 `WINC_PROJECTS_DATA` 可以改用其他文件（开发调试用）。

### 格式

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
    {
      "alias": "本地项目",
      "group": "工作",
      "tags": ["c++"],
      "path": "C:/work/demo"
    },
    {
      "path": "C:/work/scratch"
    }
  ]
}
```

- `path`：本地绝对路径（用正斜杠，或把反斜杠写成 `\\`）。本地项目必需。
- `remote`：SSH 位置，可以写成 `{ "host": "user@host", "path": "/绝对/路径" }`，也可以写成主机名字符串 `"user@host"` 加顶层的 `path`（以 `/` 开头，不能含 `..`）。`path` 和 `remote` 只能二选一。
- `alias`：可省略，默认取路径最后一段。
- `group`：可省略；没有分组的项目归入「未分组」。分组按在文件中首次出现的顺序排列。
- `tags`：可省略；可以写成字符串数组，也可以写成用 `,` 或 `，` 分隔的字符串。会自动去掉空白和重复项。
- 项目和顶层的其他字段在插件写回文件时原样保留。
- 顶层也可以直接是项目数组。同一位置只能出现一次：若两条项目的位置重复，插件会报出两条目的序号并停止写入，直到你手动合并或删除重复条目，避免保存时把第二条项目的别名、分组和标签一起删掉。本地路径比较时会统一斜杠，Windows 下忽略大小写。

插件保存时会先写 `projects.json.tmp`，把旧文件备份为 `projects.json.bak`，再替换 `projects.json`。

## 程序处理的数据

- **从 Winc 读取**：当前文件夹位置（本地路径，或 SSH 主机与路径）、界面语言、插件设置、最近项目列表及各窗口打开的项目（`winc/getProjects` 与 `winc/projectsChanged`），以及通过插件协议发送的侧边栏、点击、输入与选择事件。
- **保存在本机**：只有上面路径中的 `projects.json` 及其同目录下的 `.tmp`、`.bak` 文件，或 `WINC_PROJECTS_DATA` 指定的文件。插件只在保存当前文件夹时写入该文件，你也可以直接编辑它。
- **发送给其他服务**：不发送任何数据。插件不联网、不收集遥测，也不向作者或任何其他服务上传信息。打开项目时，插件请 Winc 打开对应文件夹；本地文件夹与 SSH 连接由 Winc 按你在其中配置的主机处理。

## 界面语言

插件支持简体中文与英文。插件名、页面标题与设置项名称由 Winc 按 `locales/zh-CN.json`、`locales/en-US.json` 解析；侧边栏、弹窗、状态栏与提示文案读取 `winc/initialize` 传入的 `locale`，跟随 Winc 的界面语言。运行中的 Winc 切换语言后，插件在重新加载或重启后生效。

## 权限

- `projects`：通过 `winc/openFolder` 打开文件夹，也允许打开来自其他 SSH 主机的项目。
- `file`（scope `all`）：读写 `projects.json`，并在编辑器中打开它。
- `process`（仅限本插件自带的程序）：允许 Winc 启动插件进程。

## 设置

- **快速切换的打开方式**（`defaultOpenMode`）：`newWindow`（默认）或 `currentWindow`。只影响快速切换；侧边栏的两个按钮始终明确指定打开方式。

## 许可证

MIT。见 [LICENSE](LICENSE)。

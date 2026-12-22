[English](README.md) | [한국어](README.ko.md) | [日本語](README.ja.md) | **简体中文**

# bmo-mail

作为一个拥有独立 API 的服务的邮件：每个登录账户都有自己的邮箱，邮箱从页面上添加，并通过针对每种账户类型的
适配器读取、撰写和监视，首先支持的是 IMAP 和邮件提交（submission）。它自行完成列表的会话归并和分页，在邮件
到达时执行过滤规则，查找发件人的徽标，在账户的撤销时限内暂存已发送的邮件以便撤回，并通过自己的事件流告知
收到了什么、改变了什么。它它自己只调用账户服务，用于确定谁能访问什么以及服务器的委托链（`docs/api.md`，「What the service reaches」）。它的托管工具 `mail` 把某人自己的邮件交给那个人的主管，供其读取与书写：账户、文件夹、标签、邮件列表、单封邮件、单个会话、更改一封邮件的标记、标签或文件夹、撰写附上并发送草稿，以及此人某一天发送的邮件；发送的邮件从那人自己电脑上的 Outlook
读取，或借助可选的页面令牌服务借出的令牌从 Microsoft Graph 读取，途经接收器、代理服务（agency）、节点服务以及该页面令牌服务。每一个条目都只为
这样一个人办事：它所答复的那一轮发言全部出于此人自己；条目不把某个人、某个账户或某个所有者键作为参数，
因此不属于一个人的那一轮发言在读取任何东西之前就会被拒绝。部署的编码工具（harness）通过其 MCP 服务器 `bmo-mail mcp` 和 `bmo-mail-mcp` 技能引入它；控制台则按
`docs/api.md` 的规定，通过服务随清单一同提供的 `client/` 中的包引入其页面。

## 测试

`cargo test` 运行 `tests/` 中服务及其托管工具的行为测试。包的检查是在 `client/` 中运行 `bun run check`：先做类型
检查，再运行浏览器测试，在 Chromium 中对接服务替身操作页面。个人数据规则（`PERSONAL-DATA.md`）由测试台的
`personal-data` 检查保证。构建检查是 `cargo check --all-targets` 和包的类型检查。

## 目录结构

| 目录 | 内容 |
|---|---|
| `src/` | 服务、其客户端、OpenAPI 文档和 MCP 服务器及其命令，是一个拆分为多个模块的 crate |
| `examples/` | `openapi`，按 `docs/openapi.json` 所保存的样子输出 OpenAPI 文档；`tool_schemas`，把托管工具的模式写入其文件夹 |
| `migrations/` | 存储，其表由这些语句按顺序创建 |
| `wording/` | 服务自身的文案，每种语言一个文件 |
| `plugin/` | 编码工具插件的技能 `skills/bmo-mail-mcp/` |
| `skills/` | 本服务的技能，在首次调用其托管工具时交给该会话 |
| `tools/` | 托管工具 `mail/`：其清单、每个条目指定的模式，以及共用的使用手册 |
| `client/` | 控制台插件包：邮件页面，是一个独立的项目 |
| `deploy/` | 服务的用户单元 |
| `docs/` | 关于服务行为的规范文档，以及 OpenAPI 文档 |
| `scripts/` | 与声明一并生成的、把本应用从机器上移除的脚本 |
| `tests/` | 现有的行为测试 |

根目录下有 Cargo 清单、`LICENSE`、`bmo-app.toml`(唯一声明;`testbed.toml`、`install.toml`、`deploy/` 单元与 `scripts/remove.sh` 由它生成)、`rustfmt.toml`、`CLAUDE.md`、`PERSONAL-DATA.md`、
`korean-ledger.json`、`settings.toml`，以及部署所提供的本地设置的示例 `settings.local.toml.example`。

## 控制台插件包

`client/` 以基于 bmo-ui 的控制台包的形式承载邮件页面。它通过 bmo-chat 的控制台接口（`docs/api.md`，
「The console plugin bundle」）遵守 bmo-ui 的控制台插件契约（bmo-ui 的 `docs/console-bundles.md`）：`bun run bundle`
使用 bmo-ui 的包构建工具，从 `client/console/` 构建模块、样式表、文案以及构建所基于的层，服务在其声明生成的
清单旁边提供这些文件。bmo-chat 固定的 bmo-ui 版本和 bmo-text 的 TypeScript 包放在 `client/vendor/` 下，供其自身
安装、类型检查和构建使用，因此克隆仓库后无需其他检出目录。请求和响应体的类型由 `client/shared/openapi.ts`
定义，该文件由 `bun run openapi` 从 `docs/openapi.json` 生成。包的检查是在 `client/` 内运行的 `bun run check`，
包括锁定的安装、类型检查和浏览器测试。

## 文档

| 文档 | 内容 |
|---|---|
| `docs/mail.md` | 邮件的功能：账户、监视器、读取、撰写、过滤、头像和页面 |
| `docs/api.md` | 路由、事件流、客户端、编码工具插件、服务自身的文案、存储、命令、设置和控制台插件包 |
| `docs/openapi.json` | 由服务自身的类型生成的 OpenAPI 3.1 契约 |
| `PERSONAL-DATA.md` | 本仓库中绝不能出现的内容：人的姓名、地址、路径、设备或网络信息，房间成员或公司的信息，真实对话中的任何一行，以及保证这一点的检查 |

## 版本

版本属于整个套件，在构建时从 git 标签读取，健康检查、MCP 服务器和 `--version` 都以此版本作答；crate 的版本只是永不变动的占位值。
如 bmo-chat 的 `docs/conventions.md`「Versions」所述，版本只在所有者宣布的发布时变动：提交、部署或契约变更都
不会改变版本，部署以其提交区分。

**English** | [한국어](README.ko.md) | [日本語](README.ja.md) | [简体中文](README.zh-CN.md)

# bmo-mail

Mail as one service with its own API: each login account's own mailboxes, added from the screen, read, written
and watched through an adapter for each kind of account, IMAP and submission first. It threads and pages lists
itself, runs filter rules as mail arrives, finds sender logos, holds a sent message for the account's undo
span so it can be taken back, and says on its own event stream what came and what changed. It calls the account
service alone, for who reaches what and for its servers' delegation chain (`docs/api.md`, 「What the service
reaches」). Its hosted tool `mail` gives a person's supervisor that person's own mail: the accounts, folders and
labels, a page of messages, one message and one conversation, a message's flags, labels and folder, drafts
written, attached and sent, and what the person sent on a day, read from the
Outlook on their own PC else from Microsoft Graph with a token an optional page-token service lends for them,
through the receiver, agency, the node service and that page-token service. Every entry acts for the person whose
own words the turn it answers holds, and no entry takes a person, an account or an owner key as an argument, so a
turn that is not one person's own is refused before anything is read. A coding harness of the deployment takes the
service through its MCP server, `bmo-mail mcp`, and the `bmo-mail-mcp` skill; a console takes its screen through
the bundle in `client/`, which the service serves with its manifest, as `docs/api.md` states.

## Tests

`cargo test` runs the behaviour tests of the service and its hosted tool, in `tests/`. The bundle's check,
`bun run check` in `client/`, typechecks it and runs its browser tests, which drive the screen in Chromium against
a stand-in of the service. The testbed's `personal-data` check holds the personal-data rule (`PERSONAL-DATA.md`).
The build check is `cargo check --all-targets` and the bundle's typecheck.

## Layout

| Folder | Holds |
|---|---|
| `src/` | The service, its client, its OpenAPI document and its MCP server, with its command, one crate split into its own modules |
| `examples/` | `openapi`, which prints the OpenAPI document as `docs/openapi.json` keeps it, and `tool_schemas`, which writes the hosted tool's schemas into its folder |
| `migrations/` | The store, its tables made by these statements in order |
| `wording/` | The service's own words, one file to a language |
| `plugin/` | The harness plugin's skill, `skills/bmo-mail-mcp/` |
| `skills/` | The service's skill, handed to a session with the first call of its hosted tool |
| `tools/` | The hosted tool, `mail/`: its manifest, the schemas each entry names and the manual they share |
| `client/` | The console plugin bundle: the mail screen, a project of its own |
| `deploy/` | The service's user unit |
| `docs/` | The canonical statements of what the service does, and the OpenAPI document |
| `scripts/` | The application's removal from a machine, generated like the declarations |
| `tests/` | The behaviour tests that stand |

At the root stand the Cargo manifest, `LICENSE`, `bmo-app.toml` (the one manifest, whose generated readings are `testbed.toml`, `install.toml`, the unit under `deploy/` and `scripts/remove.sh`), `rustfmt.toml`, `CLAUDE.md`,
`PERSONAL-DATA.md`, `korean-ledger.json`, `settings.toml` and `settings.local.toml.example`, the example of the
local settings a deployment gives.

## The console plugin bundle

`client/` holds the mail screen as a console bundle on bmo-ui. It keeps bmo-ui's console plugin contract
(bmo-ui's `docs/console-bundles.md`) through bmo-chat's console face (`docs/api.md`, 「The console plugin
bundle」): `bun run bundle` builds the module, the stylesheet, the words and the layer it was built on with
bmo-ui's bundle build, from `client/console/`, and the service serves them beside the manifest its declaration
makes. The bmo-ui release bmo-chat pins and a pack of bmo-text's TypeScript package stand under `client/vendor/`
for its own install, typecheck and build, so a clone needs no other checkout. Its bodies are typed by
`client/shared/openapi.ts`, which `bun run openapi` generates from `docs/openapi.json`. The bundle's check is
`bun run check` inside `client/`: its frozen install, its typecheck and its browser tests.

## Documents

| Document | States |
|---|---|
| `docs/mail.md` | What mail does: the accounts, the watcher, reading, writing, filters, avatars and the screen |
| `docs/api.md` | The routes, the event stream, the client, the harness plugin, the service's own words, the store, the command, the settings and the console plugin bundle |
| `docs/openapi.json` | The OpenAPI 3.1 contract, generated from the service's own types |
| `PERSONAL-DATA.md` | What may never stand in this repository: a person's name, address, path, device or network details, a room member's, a company's, or a line of an actual conversation, and the check that holds it |

## Version

The version is the set's, read off the git tag when a build is made, which the health, the MCP server and
`--version` answer; the crate's version is a placeholder that never moves. It moves only at a release the owner declares, as bmo-chat's
`docs/conventions.md`, 「Versions」, states: a commit, a deploy or a contract change moves none, and a
deployment is told apart by its commit.

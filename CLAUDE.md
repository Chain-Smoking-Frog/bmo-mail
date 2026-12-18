# Working in bmo-mail

## The three standing principles

These hold every bmo repository, and every change here:

(a) each service runs on its own, with no context bleeding in from other repositories: it builds, tests and
runs from its own repository, data and settings, and never reads another repository's code, files, data
folders or tables; (b) services talk to each other only through documented APIs (HTTP routes, events, a
documented command), never by importing another service's code; (c) references run one way: lower code uses
the base, and the base never knows what is below it (no per-provider branch such as `if telegram`, no list of
the units below, no dependency on any service); where two repositories must know the same policy value, the
lowest service in the dependency direction owns it and the ones above read it through that service's API;
and each repository holds only what it uses itself, since the same thing kept in several places is the wrong
structure (archive document #301, 「원칙」).

## The documents come first

- **A document is optional.** Where one is written, it states concise structural facts and goals only, as
  "feature A works through B"; an existing one that says far more may be cut down to that.
- A document states what is true now: no change history, no rationale told through an earlier design, no
  pasted source, signature or config fragment, and no file-and-line pins.

## Boundaries

- **The service calls one other unit, the account service, for the relations that decide who reaches what it
  keeps, for its mail servers' delegation chain and to declare Outlook as a service read on a person's node**
  (`docs/api.md`, 「What the service reaches」). The console in front of the service checks the sign-in, hands the
  screen's requests on, relays the event stream and rings the push; the service checks its bearer token and
  listens on a loopback address (`docs/api.md`, 「Who checks what」). The account service reaches the system
  mail's routes under its own key, or a credential of its own where the key is refused. The hosted tool alone
  calls this service's own routes, the receiver, agency, the account service's relations, the node service and
  the page-token service, and it reaches a mailbox only as the person
  whose own words the turn answers (`docs/api.md`, 「The hosted tool」). Every other unit is reached through its
  API, never through its code, its tables or its files.
- **A client of another service is one module named for that service** under `src/clients/`, holding only
  the calls this repository makes, so it can be swapped for that service's own client.
- **Dependencies:** crates from the registry pinned in `Cargo.toml`, and among other repositories only the
  base libraries `bmo-app-transport`, `bmo-chat`, `bmo-chat-client`, bmo-chat's `bmo-console-face`, `bmo-ui`
  and `bmo-text`, and the receiver's public client `receiver-client`, which this service calls. Another unit is reached over HTTP on the road the transport gives it.
- **The plumbing knows no route.** A route registers itself beside its own answer; adding one changes no
  file but its own.
- **Who reaches an account or a server is the account service's relations alone** (`docs/mail.md`, 「Who
  reaches what」): organisation, person and ownership. No role, key or setting is a rule of its own here.
- **The accounts file is a secret.** Nothing read from it but an account's address reaches a log line or an
  answer (`docs/mail.md`, 「Accounts and credentials」).
- **No lookup table standing in for polymorphism.** A value that differs per kind of view, action or event
  belongs to that kind.
- **No hand-written parser for a general format.** TOML, JSON, MIME, IMAP responses, HTML, DNS records,
  HTTP headers and command lines are read by a maintained library. The accounts file's line syntax is this
  service's own and is read here.

## Language

- Everything in this repository is English: code, comments, strings, tests, documents, commit messages and
  branch names. The exceptions are the service's own words under `wording/` and the screen's language pack
  under `client/i18n/locales/`, a file to a language, each in its own.
- **Hangul the code inherently handles** is written plainly, never as an escape or a character code, and
  each code file's count of lines holding it stands in `korean-ledger.json`; the wording files and the language
  pack are no code files and stand outside it. No other Korean stands in code or tests.
- What the service answers is an English sentence for a log and a snake_case code a screen shows in its own
  language's words (`docs/api.md`, 「Refusals」). The screen's words stand in the bundle's own language pack,
  one key for every code (`docs/api.md`, 「The console plugin bundle」).
- No personal data: no user names, home directories, machine names, internal addresses, mail addresses or
  names of any agent (`PERSONAL-DATA.md`). What the service needs at runtime comes from its settings and the
  accounts file, never from the code.

## Layout

- `Cargo.toml` is the only manifest at the root, one crate split into its own modules, and no directory is
  named after its parent.
- The console plugin bundle stands in `client/`, a project of its own.
- Tests live in `tests/`, one test target, `tests/main.rs`, each file of tests a module of it (bmo-chat's
  `docs/conventions.md`, 「Rust builds」); no test module stands in `src/`. The repository carries the
  behaviour tests standing so far there (README.md); the testbed's `personal-data` check holds the
  personal-data rule.

## The stages of a change

1. **Writing:** the only check is `cargo check --all-targets`, and for the bundle its typecheck.
2. **Review:** read the whole diff against the document governing it, then `cargo fmt --all --check` and
   `cargo clippy --all-targets -- -D warnings`.
3. **Verification:** the tests touched, then the whole suite once, output written to a file and the file
   read. A module's tests run by its name filter, `cargo test --test main <module>::`; the whole suite is
   `cargo test` with the bundle's check.

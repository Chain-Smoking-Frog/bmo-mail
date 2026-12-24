# The mail service's boundary

Fixed at the release the commit is tagged with.

Every route this service answers, its event stream, its command, its client, its harness plugin, its hosted
tool, its store, its settings, the words it writes and the console plugin bundle it serves. The service is an upstream: a coding
harness takes it as its first entry point through its MCP server, and a console takes its screen through the
bundle its manifest names. It follows the common wire format and the API design of bmo-chat's `docs/conventions.md`, and states
here only what is its own. What mail does is `docs/mail.md`; this document says how it is asked.

```mermaid
flowchart TD
  Harness[a coding harness] -->|stdio| Mcp[bmo-mail mcp]
  Mcp -->|the client, with the token| Service[bmo-mail]
  Screen[mail screen in a console] -->|the console's relay| Service
  Service -->|GET /events| Readers[event readers]
```

## The contract

- **`docs/openapi.json` is the contract,** the OpenAPI 3.1 document the service writes from its own types:
  every route with its parameters, its body, its answers and the codes it can answer, the bodies' schemas,
  the events under `x-events`, the harness plugin under `x-harness` and its tools under `x-tools`. Each route
  states its own part of it beside its answer. `cargo run --example openapi` prints the document as the
  repository keeps it.
- **Every route, `GET /health` among them, needs `Authorization: Bearer <token>`:** the service's token,
  `server.token`, on every route, the console's credential, `console.token`, on the routes the screen uses
  alone, or a unit's own key (「Who calls」). A missing bearer, or a token on a route that does not take it, is
  answered 401 `unauthorized`, as is any other bearer where no account service is named; an empty token lets no
  caller in. The console face's own routes take the console's credential or the console's key (「The console
  plugin bundle」).
- **Every route the screen uses needs `Owner-Key`,** the header bmo-ui's console plugin contract names
  (「Who checks what」): every route here but `GET /health` and, where the call is the console's own read for its
  notices, `GET /events` (「The event stream」). It is the account's id of the person the caller acts
  for. A call whose owner key is missing or empty is refused 403 `forbidden`; an owner key past 200 characters is
  refused 400 `bad-request`. The routes that read no account, `GET /account-kinds` and `GET /avatars/{address}`,
  take the header and act for no owner. The system mail's routes take neither header and a credential of their own (「System mail」).
- **Bodies are JSON with camelCase keys, both ways,** but for the byte answers (「Byte answers」). A body
  carries at most 64 MiB. A body or a query that is not the shape the route takes is refused 400
  `bad-request`, the sentence naming what is wrong.
- **Times are integers of epoch milliseconds,** spans end in `Ms` and counts in `Count`.
- **A list is a page,** `{"items": [...], "more": boolean}`.
- **No path carries a prefix.** A console that serves the routes to a browser mounts them under a prefix of
  its own and passes the path on unchanged.

## Who checks what

- **The console checks the person.** It signs the person in, decides which owner key stands for their login
  account, and sets `Owner-Key` on every request it hands on to the service, replacing any the browser sent, so a
  browser never chooses its own key. The console face holds a call carrying the console's credential to the
  manifest's role by bmo-ui's contract; the service itself reads no role. The service never reads the console's
  login accounts.
- **Under a token the service checks its bearer, and that the owner key is given.** It takes the key as the console's
  word, the bearer token being what makes it the console's. A caller holding a token may act for any key, so the
  service's token is the harness's, and the hosted tool's where agency's key is refused, and the console's
  credential the console's alone.
- **The account service's relations decide who reaches what** (`docs/mail.md`, 「Who reaches what」). The owner
  key is read as the account's id, the whole number the account service names a person by; a key that is not one
  holds nothing. Every mail account and every own server is an object of the relations, and a person reaches one
  they hold `owner` or `member` on, as themselves or through a unit they stand in; changing or deleting one takes
  `owner`. One they do not reach is answered as if it did not stand. The service keeps no rule of its own beside
  them: no key, role or setting reaches more than its relations give.
- **Where the delegation chain judges a mail server's link,** the chain answers whether the person writes it.
- **Where the settings name no account service,** every route that reads or changes an account or a server is
  refused 503 `not-ready`; where it is named and does not answer, 502 `upstream-failed`.
- **No setting names a person.** The harness plugin acts for the key it is started with (「The harness plugin」),
  an owner key like any other, and no route turns on it.
- **The account service's system sends** go under the console's key and, where that is refused, under the
  credential the setting `system_mail.token` names, which reaches the system mail's routes and nothing else
  (「System mail」); the service's token reaches them as well.
- **The service listens on a loopback address,** so only this machine reaches it.

## Who calls

A bearer that is no token is a unit's key, and the account service answers for it (`POST /callers/check`) with what
mail's design (`relations.toml`, declared at start) gives the unit:

| routes | the key's unit holds | the person |
|---|---|---|
| every route the screen uses | on `mail/screen:*`, `viewer` to read and `editor` to change | named by `Owner-Key` |
| the removal of an owner or a unit | on `mail/removal:*` the same, and `act_for` on `mail/user:<id>` | named by `Owner-Key`, whose own relation the route asks |
| the system mail | on `mail/system-mail:root` the same | none |
| `GET /events` with `Owner-Key` | `viewer` on `mail/screen:*` | named by `Owner-Key` |
| `GET /events` with none | `viewer` on `mail/stream:events` | none |
| `GET /health` | `viewer` on `mail/health:root` | none |
| the console face | `editor` on `mail/console:root` | the face's own reading of the call |

- **The person** is the account id in `Owner-Key`: beside its own line above, the unit must act for them
  (`act_for`) and, on the screens' routes, they must hold the relation too. A key that is no account id is refused 403.
- **A key naming no person is never the platform:** it passes only where its unit holds the object itself, and a
  route that needs an owner still refuses it.
- **A refusal** is 403 `forbidden`, for a key unknown to the account service or without the relation; 502
  `upstream-failed` where the account service gives no answer.

## Keys

| Key | What it is |
|---|---|
| `{accountName}` | An account's name, unique among its owner's accounts and matched without regard to case, as it was given when the account was added or renamed. Of two accounts of one name a caller reaches, the one they own is named. |
| `{authorizationId}` | An authorization's id: opaque, given when the authorization is started. |
| `{folderName}` | A folder's full name on the server, its hierarchy delimiter and all, percent-encoded in the path. |
| `{messageId}` | A message's id: opaque, naming its folder and its UID there, which on a POP3 account is the number the service gave it (`docs/mail.md`, 「A POP3 account」). It stands as long as the message stays in that folder; a move gives the message a new one. |
| `{threadId}` | A conversation's id: opaque, the same for every message of the conversation whatever its folder. |
| `{partId}` | A part of a message: its number in the message (`1.2`), or its content id without angle brackets. |
| `{draftId}` | A draft's id: the `Message-ID` it is saved under, without angle brackets. It stands across every save. |
| `{sendId}` | A send's id: opaque, given when the send is made. |
| `{labelId}` | A label's id, given when the label is made. |
| `{ruleId}` | A rule's id, a signed 64-bit integer. |
| `{address}` | A mail address. |
| `{serverId}` | A mail server's id, a signed 64-bit integer given when the server is kept. |

A key that names nothing is answered 404 `not-found`, an account's name naming no account among them.

## Health

`GET /health` answers `ready` (the store is open and migrated), `reason` (null while ready) and `version`.

## Accounts

Every route here but the kinds acts for the owner key the request carries, and reaches that owner's accounts
alone (「Who checks what」).

| Method and path | Sends | Answers |
|---|---|---|
| `GET /account-kinds` | | a page of the kinds the service declares, one for each adapter built into it |
| `GET /accounts` | query `after?`, `limit?` | a page of the owner's accounts, in their order |
| `POST /accounts` | `kind`, `name`, `address?`, `incomingServer?`, `outgoingServer?`, `settings?`, `secrets?`, `authorization?` | 201, the account, once it signed in |
| `GET /accounts/{accountName}` | | the account |
| `PATCH /accounts/{accountName}` | any of `name`, `position`, `address`, `incomingServer`, `outgoingServer`, `settings`, `secrets` | the account |
| `DELETE /accounts/{accountName}` | | 204; the account is forgotten with everything the store holds for it |
| `POST /authorizations` | `kind`, `returnTo` | 201, the authorization: the provider's page to send the browser to |
| `GET /summary` | | `accounts`, every account of the owner, and `unreadCount`, the unread messages of every reachable inbox together |

- **A kind** is `name` (its adapter's name, which an account names it by), `signIn` (`password`: an account is
  added from its fields; `authorization`: through the provider's own page), `moves` (its mailbox moves mail
  between folders: a move, spam and not spam, trash and deleting for good; the screen draws none of them for an
  account whose kind does not, `docs/mail.md`, 「The screen」), `servers` (for a kind reached through mail
  servers, `incoming`, the protocol of the incoming server it reads, and `outgoing`, of the outgoing server it
  sends through; null for a kind that names none) and `fields`, what a person writes to
  add an account of it, in the order a form shows them. A field is `name` (the key it stands under in an
  account's `settings` or `secrets`), `kind` (`text`, `port`, or `secret`: kept encrypted and never answered) and
  `required`. The address and the name are every account's, and no kind declares them as fields.
- **The kinds** each adapter declares:

  | Kind | Signs in by | Moves | Servers | Fields |
  |---|---|---|---|---|
  | `imap-smtp` | password | yes | `imap`, `smtp` | `login`, `password` (secret) |
  | `pop3-smtp` | password | no | `pop3`, `smtp` | `login`, `password` (secret) |
  | `gmail` | authorization | yes | none | none: the Gmail API adapter keeps the tokens Google hands back as the account's secrets |
  | `graph` | authorization | yes | none | none: the Microsoft Graph adapter keeps the tokens Microsoft hands back as the account's secrets |

  A kind is declared, listed and taken only where its adapter is built into the service. `imap-smtp` and
  `pop3-smtp` are; `gmail` and `graph` stand here as their contract, and until their adapters are built a
  request naming either is refused 422 `unknown-kind`. For `imap-smtp` and `pop3-smtp` the `login` field, where absent, is
  the address. Which protocol reaches an account's inbox is its kind, so an account added as one kind stays that
  kind; a change of its incoming server changes its server within it.
- **An account** is `name` (1 to 64 characters with no slash or space, kept in lower case), `kind`, `address`,
  `position` (its place in its owner's list, from 1), `settings` (its fields that are not secret, by name, each
  a string), `incomingServer` and `outgoingServer` (the servers' ids, null for a kind that names none),
  `unreadCount` (its inbox's unread messages) and `reachable` (its server answered; where it did not, the count
  is 0). Its secrets are never answered.
- **Adding an account** names its `kind` and its `name`, each required: a body leaving either out is refused 400
  `bad-request` naming the field, and the service never infers a kind from a server or a name from an address.
- **Adding an account by password:** `address` (required), `incomingServer` and `outgoingServer` (required for a
  kind that names servers: ids of servers the owner reaches, 「Servers」; one the owner does not reach is refused
  422 `unknown-server`, and an incoming server of another protocol than the kind's, or an outgoing server that is
  no `smtp`, 422 `server-mismatch`), and `settings` and `secrets` (by field name, each a string; a required field
  missing, or a field the kind does not declare there, is refused 400 `bad-request`). A name taken among the owner's accounts is refused 409 `conflict`. The service then signs in, and an account whose servers did not take its login is
  refused 422 `sign-in-failed` with nothing of it kept. A service with no key file refuses 503 `not-ready`
  (`docs/mail.md`, 「Accounts and credentials」). The account is placed after the owner's others.
- **Adding an account by authorization** is two steps. `POST /authorizations` names the `kind` and
  `returnTo`, the address the provider sends the browser back to, and answers `id`, `kind`, `url` (the
  provider's page to send the browser to) and `expiresAt`; the service holds it for ten minutes, for that owner
  alone. The browser comes back to `returnTo` with the provider's answer in its query, and `POST /accounts`
  with `kind`, `name` and `authorization`, `{"id", "answer"}`, `answer` that query as an object of strings,
  finishes it: the adapter takes the tokens, reads the account's address from the provider and the account is
  kept. An authorization that is not the owner's, has run out or was used is refused 422
  `unknown-authorization`; `POST /authorizations` for a kind that signs in by password is refused 422
  `no-authorization`.
- **A change of an account:** `name` renames it (409 `conflict` where the owner holds that name); `position`
  moves it among the owner's others; `address` and `settings` replace its own, `settings` whole; `secrets`
  replaces the secrets it names and keeps the others; `incomingServer` and `outgoingServer` choose other servers
  the owner reaches, refused as adding refuses them, an incoming server of another protocol than the account's
  kind among them. A change of the address, the settings, the secrets or a server signs in again before anything
  is kept, refused 422 `sign-in-failed` where it fails. A server the account stood on before needs no reaching
  to stay.
- **An account removed** is forgotten with its labels, rules, settings, spam senders, mark, known addresses
  and a POP3 account's messages and drafts; its sends still waiting are taken back, and its mailbox on the
  server is untouched.
- **The small lists** — accounts, folders, labels, rules and addresses — are paged by `position`: `after`
  names the position of the last item read, `limit` caps the page, and with neither the whole list comes in
  one page.
- **An owner with no account** has an empty accounts page and a summary that counts nothing, and every route
  under an account answers 404.

## Servers

The mail servers accounts are reached through (`docs/mail.md`, 「Mail servers」). Every route here acts for the
owner key the request carries, as a person of the account service's: the delegation chain is asked for that
person, and a link's servers are written in their name.

| Method and path | Sends | Answers |
|---|---|---|
| `GET /servers` | query `direction?`, `link?` | a page of servers: without `link`, every server the owner reaches, their organisation's first, then the platform's, then their own; with `link`, the servers that link holds |
| `POST /servers` | `link?`, `protocol`, `name?`, `host`, `port?`, `security?`, `tlsName?`, `auth?` | 201, the server |
| `GET /servers/{serverId}` | | the server |
| `PATCH /servers/{serverId}` | any of `name`, `host`, `port`, `security`, `tlsName`, `auth` | the server |
| `DELETE /servers/{serverId}` | | 204 |
| `POST /server-tests` | `serverId?`, or the server's own fields `protocol`, `host`, `port?`, `security?`, `tlsName?`; `login?`, `password?` | `reached`, `signedIn` (null where no login and password were given) and `failure`, the code of what failed (`unreachable` or `sign-in-failed`) or null |

- **A server** is `id`, `protocol` (`imap`, `pop3` or `smtp`), `direction` (`incoming` for `imap` and `pop3`,
  `outgoing` for `smtp`), `name` (1 to 80 characters, the host where none is given), `host`, `port` (1 to 65535,
  the protocol's usual port for its security where none is given), `security` (`tls`, `starttls` or `none`;
  `tls` for an incoming server and `starttls` for an outgoing one where none is given, and a POP3 server takes no
  `starttls`), `tlsName` (the name its certificate is checked against, null for the host), `auth` (`password`, or
  `none` for an outgoing server that takes mail without a sign-in; `password` where none is given), `holder`
  (`link`: `own` for the owner's own, `platform`, or `unit:<id>`; `name`: the company's or unit's name in the
  servers an owner reaches, null for the others and in a link's own list), `mayChange` (whether the owner may change and remove it now) and `accountCount` (how many accounts
  stand on it, every owner's together). A field out of its shape is refused 400 `bad-request`.
- **`direction`** narrows a page to the incoming or the outgoing servers; **`link`** names a link of the chain,
  `platform` or `unit:<id>`, whose servers are read by whoever may read that link's entry on the chain, 403
  `forbidden` for anyone else.
- **Who holds a new server** is `link`: none for the owner's own, or a link the owner may write on the chain.
  Adding, changing and removing a server of a link writes the link's value on the chain first, in the owner's
  name, as the unit that declared the kind: a refusal there is this route's — 403 `forbidden` to anyone but the
  link's writers, 409 `locked` under a lock above, 404 `not-found` for a unit that does not stand — and nothing
  of the server changes. A server of another owner, and a server of a link the owner may not read, is answered
  404 `not-found`.
- **The protocol stays:** a change names no `protocol`, and a server of another protocol is another server.
- **A removal** of a server an account stands on is refused 409 `server-in-use`.
- **A connection test** tests a server kept, one the owner reaches or whose link they may read, or the fields a
  form holds before it is kept, and keeps nothing of either. Where a `login` and a `password` are given it signs
  in as them; `failure` is `unreachable` where no connection, security or greeting stood, and `sign-in-failed`
  where the server would not take the sign-in.
- **The delegation chain's kind** is `mail.servers`, declared as the service stands and again where the account
  service answers it undeclared: `json`, `layered`, at the platform and units, a unit's link written by its heads,
  no rules. A link's value is the list of the ids of the servers it holds.
- **Where the settings name no account service,** no server is reached: a page and a change are refused 503
  `not-ready`. Where the account service is named and does not answer, a route that needs it is refused 502
  `upstream-failed`.

## Removing an owner

Deleting an account of the account service or an organisation unit for good takes what the service keeps of it
(`docs/mail.md`, 「Accounts and credentials」 and 「Mail servers」). These routes take the service's token, the
console's credential or a unit's key (「Who calls」), with `Owner-Key` the person removing. An owner's removal is theirs who hold `admin` on each of
the owner's accounts and own servers, as the account service answers it for whoever governs the owner; a unit's
is theirs who write the unit's link on the delegation chain. Anyone else is refused 403 `forbidden`. An owner or a
unit is its key as the account service names it, positive decimal digits; any other is refused 400 `bad-request`. The owner's routes stand under `/owners`, since
`/accounts/{accountName}` names a mail account.

| Method and path | Sends | Answers |
|---|---|---|
| `GET /owners/{owner}/removal` | | `counts`: what the removal below would take now, changing nothing |
| `DELETE /owners/{owner}` | | `removed`: what it took |
| `GET /org-units/{unit}/removal` | query `company?`, not read | `counts`: what the removal below would take now |
| `DELETE /org-units/{unit}` | query `company?`, not read | `removed`: what it took |

- **An owner's removal** forgets every account filed under the owner key, each as `DELETE /accounts/{accountName}`
  forgets one (its sends cancelled, its mailbox closed, `account.deleted` published), and the owner's own servers,
  with every relation written on each; the event window's rows of the owner go with them. Its kinds are `accounts` and `servers`.
- **A unit's removal** forgets the servers the unit's link holds that no account stands on any more; a server an
  account still stands on is kept and counted, so nobody's account loses its server. Its kinds are `servers` and
  `servers-in-use`. The link's value on the delegation chain is the account service's, which removes the unit's
  links with the unit.
- **Each kind is always answered,** zero where nothing stands, and a second removal takes nothing, so a removal
  broken half-way is finished by calling again.

## System mail

The account service's sends of the platform's own mail, and of a unit's own mail signed in with that unit's secret
(`docs/mail.md`, 「The platform's system mail」). These routes take the credential `system_mail.token` names, or the
service's token, or a unit's key by its relation (「Who calls」), and no owner headers; where the setting names none,
the service's token and such a key alone reach them.

| Method and path | Sends | Answers |
|---|---|---|
| `GET /outgoing-servers` | | `items`: the platform's outgoing servers, each `id`, `name`, `host`, `port`, `security` and `auth` |
| `POST /system-mails` | `server`, `from`, `fromName?`, `secret?`, `to`, `subject`, `text`, `html?`, `kind` | 201, `sent` true and `messageId`, the `Message-ID` it went under |

- **`server`** is the id of one of the platform's outgoing servers, held by the chain's `platform` link. Any other —
  a company's or a unit's, a person's own, or an incoming one — is refused 422 `unknown-server`, so the system mail
  never goes through a server the platform's link does not hold.
- **`from`** is the sender's address and `fromName` the name shown with it; **`to`** is one address. An address
  that is not one is refused 400 `bad-request`.
- **`secret`** is an address in the secret store, read under the folder `system_mail.secrets_dir` names (bmo-web's
  `docs/accounts.md`, 「The secret store」): a plain file name for a secret of the platform's space, or
  `units/<unit>/<name>` for one of an organisation unit's own space, `<unit>` the unit's id in decimal digits. A
  plain file name is letters, digits, `.`, `_` and `-` with no leading dot, and the file it names holds `USERNAME`
  and `PASSWORD` lines, the server signed in with them. An address the store does not give is refused 422
  `unknown-secret` naming the address: one of another space, one of a shape it does not allow, or one whose unit or
  file does not stand. Nothing outside that folder is ever read, and a file holding no `PASSWORD` is refused the
  same way. `USERNAME`, where absent from the file, is `from`. A send with no secret goes through a server whose `auth` is
  `none` alone, any other refused 422 `unknown-secret`.
- **`subject`** is one line; **`text`** is the plain body and **`html`** the HTML one, the message going as both
  where both are given. **`kind`** is a kebab-case word saying what the mail is — `test`, `email-verification`,
  `password-reset` and their kin — which the log keeps beside the server's id.
- **The mail goes at once** over submission, and the answer waits for the server: a server that refuses the
  sign-in is 422 `sign-in-failed`, and one that does not answer or refuses the mail 502 `upstream-failed`, its
  sentence the server's. Nothing of a send is kept.

## Folders

| Method and path | Sends | Answers |
|---|---|---|
| `GET /accounts/{accountName}/folders` | query `after?`, `limit?` | a page of the account's folders |
| `PATCH /accounts/{accountName}/folders/{folderName}` | `read`: true marks every message of the folder read, false every one unread | the folder |

A POP3 account has two folders, its inbox, `INBOX`, and its drafts, `Drafts`, the service's own (`docs/mail.md`,
「A POP3 account」), their counts read from the store.

**A folder** is `accountName`, `name` (its full name, the key), `shortName` (the last step of the name, as a
folder with no role is shown), `role` (`inbox`, `sent`, `drafts`, `junk`, `trash`, or null), `position`,
`unreadCount` and `totalCount`.

## Messages and threads

| Method and path | Sends | Answers |
|---|---|---|
| `GET /accounts/{accountName}/messages` | query `folderName?`, `q?`, `labelId?`, `before?`, `after?`, `limit?` | a page of messages, newest first |
| `GET /accounts/{accountName}/messages/{messageId}` | | the message with its bodies |
| `PATCH /accounts/{accountName}/messages/{messageId}` | `addFlags?`, `removeFlags?`, `addLabelIds?`, `removeLabelIds?`, `folderName?` | the message as it now stands |
| `DELETE /accounts/{accountName}/messages/{messageId}` | | 204; only a message in spam or trash is deleted |
| `GET /accounts/{accountName}/messages/{messageId}/parts/{partId}/content` | | the part's bytes (「Byte answers」) |
| `GET /accounts/{accountName}/threads/{threadId}` | query `folderName?` | the thread with every message's bodies |

- **What a page reads:** `folderName` alone reads that folder; `labelId` the label's messages across the
  usual folders, or in `folderName` where it is given; `q` the search box's words (`docs/mail.md`,
  「Search」), across the usual folders or the one its `in:` names, or in `folderName` where it is given.
  With none of the three a page reads the inbox. A label the account does not hold is answered 404.
- **The cursor is a message's `at`.** `before` reads the messages older than it, `after` those newer, newest
  first either way; `after` answers the oldest of them, so a reader that polls with the newest `at` it holds
  misses none. A page never ends inside a run of messages of the same `at`, so the next cursor is exact.
  `limit` is 1 to 100, 50 where none is given.
- **A page leaves the bodies out:** each message of a page has `text` and `html` null, and a message read
  alone or in its thread carries them. `parts` says whether a message has a body of each kind either way.
- **A change of a message** names only what changes, and leaves everything it does not name as it is:
  `addFlags` sets flags and `removeFlags` takes them off, among those a request may set; `addLabelIds` puts
  labels on and `removeLabelIds` takes them off, each one the account holds. A flag or a label set already, or
  taken off already, is left as it is, and a flag no request may set stays as the message carries it. A change
  naming none of the five fields, or naming one flag or label both to add and to take off, is refused 400
  `bad-request`, its sentence naming the fields to give. `folderName`, where it names another folder, then
  moves the message there, and the answer is the message under its new id. A server
  that does not say where a moved message landed has it found by its `Message-ID`; where nothing finds it,
  the answer is 204.
- **The flags a request may set** are `\Seen`, `\Flagged`, `\Answered`, `$Forwarded`, `$Junk`, `$NotJunk` and
  `$MDNSent`. A flag outside them, to add or to take off, is refused 422 `flag-not-settable`, and so is a
  label's keyword named as a flag, its sentence naming the label field to give it in.
- **On a POP3 account** the flags and labels are the service's own, kept on the message's or the draft's row
  in the store. A change whose `folderName` names a folder other than the message's own is refused 422
  `not-offered`, since mail there never moves, and a delete 422 `outside-trash`, since it has no spam or trash
  folder. A search reads the heads the store keeps (`docs/mail.md`, 「A POP3 account」).
- **A thread** gathers every message of the conversation from the inbox, the sent folders and `folderName`
  where it is given, oldest first, a message found in two folders once. Reading it marks nothing read.

### What a message is

- **A message** is `id`, `accountName`, `threadId`, `folderName`, `internetMessageId` (its `Message-ID`
  without angle brackets, or null), `inReplyTo` and `references` (message IDs the same way), `subject`, `from`
  (a mailbox, or null), `to`, `cc`, `bcc` and `replyTo` (lists of mailboxes), `at` (when it reached its
  folder, else its date), `flags` (every flag it carries but the labels' keywords), `labelIds`, `receiptTo`
  (where a read receipt is asked to go, or null), `snippet`, `text` and `html` (the decoded bodies, or null)
  and `parts`.
- **A mailbox** is `name` (or null) and `address`.
- **A part** is `partId`, `kind` (`text` or `html` for a body, `attachment`, or `inline` for a picture an HTML
  body shows by its content id), `mediaType`, `charset`, `encoding` and `fileName` (each null where the part
  names none), `size` (the encoded size the server reports) and `contentId` (without angle brackets, or null).

## Labels

| Method and path | Sends | Answers |
|---|---|---|
| `GET /accounts/{accountName}/labels` | query `after?`, `limit?` | a page of the account's labels in their order |
| `POST /accounts/{accountName}/labels` | `name`, `colour` | 201, the new label, placed after the others |
| `PATCH /accounts/{accountName}/labels/{labelId}` | `name?`, `colour?`, `position?` | the label |
| `DELETE /accounts/{accountName}/labels/{labelId}` | | 204; its keyword is taken off every message that carried it |

A label is `id`, `name` (1 to 60 characters, one per name in an account; a name taken is refused 409
`conflict`), `colour` (`#` and six hex digits, kept in lower case) and `position`. An account holds at most 22
labels; one more is refused 422 `too-many-labels`.

## Writing

| Method and path | Sends | Answers |
|---|---|---|
| `GET /accounts/{accountName}/addresses` | query `q?`, `after?`, `limit?` | a page of the addresses written to or heard from, most used first |
| `POST /accounts/{accountName}/drafts` | `replyTo?`, `replyAll?`, `forward?` | 201, the draft, saved in the drafts folder |
| `GET /accounts/{accountName}/drafts/{draftId}` | query `pictureData?` | the draft |
| `PATCH /accounts/{accountName}/drafts/{draftId}` | any of `to`, `cc`, `bcc`, `subject`, `body` or `lead` or `leadText`, `attachments`, `receiptRequested`; `revision?` | the draft, saved again |
| `DELETE /accounts/{accountName}/drafts/{draftId}` | | 204 |
| `POST /accounts/{accountName}/drafts/{draftId}/attachments` | `name`, `mediaType`, `content` (the bytes in base64), `revision?` | 201, the draft with the file attached, saved again |
| `POST /accounts/{accountName}/sends` | `draftId`, `sendAt?`, `revision?`, `acceptMissingPictures?` | 201, the send |
| `GET /accounts/{accountName}/sends/{sendId}` | | the send |
| `DELETE /accounts/{accountName}/sends/{sendId}` | | 204: the send is taken back and its draft stays |
| `POST /accounts/{accountName}/receipts` | `messageId` | 201, `messageId` and `sent` |

- **An address** is `address`, `name` (or null), `usedCount`, `lastUsedAt` and `position`; `q` matches it
  against the address and the name.
- **A draft is made by its start:** `replyTo` names the message it answers, with `replyAll` true to answer
  every recipient, and `forward` the message it carries; with neither it is a new message. It is saved in the
  drafts folder at once, the account's signature in it. A reply or a forward carries the pictures the
  original's HTML shows, and one the original holds no inline part for is left as it stands. A content id names the
  part of the very same id, else the one that differs in case alone, else the part its percent-decoded form names the
  same two ways.
- **A quote carries at most 10 MiB of different pictures.** They are taken in the order the original shows them; one
  the room left cannot hold is left out, and a smaller one after it still goes. A line above the quote, in the
  service's own words, says how many are left out, their size and the limit, so the person, the harness and the
  recipient all read it.
- **A draft** is `id`, `accountName`, `kind` (`new`, `reply` or `forward`), `from` (the account's mailbox where it
  was started, null where a saved draft names no sender), `to`, `cc` and `bcc` (lists of mailboxes), `subject`, `body` (the HTML it is written in), `pictures`, `missingPictures`, `attachments`,
  `receiptRequested` (a read receipt is asked), `inReplyTo`, `references`, `originalId` (the message ID of the
  message it answers or carries, or null), `changedAt` and `revision`.
- **A draft's `body` names its pictures by `cid:` and holds none of their bytes,** so a picture shown many times
  is carried once. A `body` written back with those addresses keeps the pictures; one whose address is gone from it
  leaves the draft. A picture may also be written into `body` as a base64 `data:` address in an element's `src`, and
  the draft saved names it by `cid:` as the others. A name the draft holds no picture for is saved as it stands and
  listed in `missingPictures`.
- **`pictures`** lists every picture that goes out in the body, whether the body shows it or hides it: `contentId`
  (what follows `cid:`), `name`, `mediaType`, `size` and `content`. `content` is null but where
  `GET .../drafts/{draftId}` is asked `pictureData=true`, which fills it with the bytes in base64. A picture the body
  spells out as a `data:` address outside a `src`, in a style or a comment, is listed with `contentId` and `content`
  null and a size as near as its text tells.
- **`missingPictures`** lists the names the body shows a picture by, as `cid:` in an element's `src`, that the draft
  holds no picture for, each once, without `cid:`; each would go out as a broken picture. Every answer of a draft fills
  it. A quote may bring a name its original held no part for, or one past the quote's limit, so a draft with such a
  name is saved, and a send of it is refused unless the send accepts the name. One a written `body` added is put right
  by writing that picture as a `data:` address or taking it out of the body.
- **A draft's revision** stands for its recipients, subject, body with its pictures, and attachments as a read of the draft
  answers them: `GET .../drafts/{draftId}` fills it, and a change or an attachment that names one answers the saved
  draft's own; every other answer holds null. A send that names it goes only while those four are unchanged. It is
  written as four digests joined by `.`, in that order, so two revisions tell which of the four differ; the
  attachments' is of their names, types and bytes. `receiptRequested` is in none of them.
- **A change or an attachment that names a `revision`** is made only while the draft is still that: a draft that
  changed is refused 422 `draft-changed`, as a send is, and nothing of it is changed. One that names none is made on
  the draft as it stands.
- **The writes of one draft are made one after another:** a change, an attachment and a removal each wait for the one
  under way, so of two that name one `revision` at the same moment one is made and the other refused. No other draft
  waits for them. One under way is finished though its caller goes away, and a mail server's fault that ends it is
  written to the journal; one whose caller goes while it waits is not made. A stop of the service can still end one
  midway.
- **A draft's attachment** is `partId` (its part in the saved draft), `name`, `mediaType` and `size`. A change
  of `attachments` names the ones to keep by `partId`; a file is added by the attachments route. A file that
  would take the message past the size the submission server takes is refused 413 `too-large`.
- **A change writes one of `body`, `lead` and `leadText`,** never two (400 `bad-request`). `body` is the whole body.
  `lead` and `leadText` are the new text of a reply or a forward alone: either replaces what the first `div`
  carrying the attribute `data-lead` holds, which a reply and a forward are started with above the signature. The
  signature and the quoted original stay as the draft holds them, and a second one replaces the first.
  - **`leadText` is plain text** and reads as it was written: its angle brackets, line breaks and spaces are kept.
  - **`lead` is HTML.** One that holds no element HTML names is taken as `leadText` is. A mail address or an
    `http:`, `https:` or `mailto:` address in angle brackets stays text; any other unknown name in them is a tag. A
    `script` is dropped and a `plaintext` leaves its text alone, and a `lead` whose markup would still reach past its
    place goes in as text.
  - **The `data-lead` mark is the saved draft's own.** A signature's and an original's are taken off as the draft is
    started, and a mail sent carries none.

  A draft holding no such place, a new message or one whose body was written without
  it, is refused 422 `no-lead-place`, and is written by its whole `body`.
- **A change of a draft** saves it anew under the same id: the new copy is written first and the one it
  replaces deleted after, or on a POP3 account replaced in one write, so a save that fails midway never loses
  the older copy.
- **A send** is `id`, `accountName`, `draftId`, `state` (`waiting`, `sent`, `cancelled` or `failed`), `sendAt`,
  `failure` (the English sentence of why it failed, or null) and `failureCode` (the code of the refusal it failed on,
  `upstream-failed` where the mail server failed, or null). `sendAt` null sends after the account's undo
  span, `undoSendMs`; a time already past sends at once; a time past the undo span from now is refused 422
  `send-too-late`. A draft with no recipient is refused 422 `no-recipients`, and one with no From header 422 `no-from`.
- **A send that names a `revision`** is compared with the draft before it waits and again as it goes. A
  draft that changed is refused 422 `draft-changed`, the error naming what changed among `recipients`,
  `subject`, `body` and `attachments`; a change made during the wait ends the send `failed` with that
  sentence, and the draft stays. A string no read answers is refused 400 `bad-request`. A send without one
  sends the draft as it stands when it goes.
- **A send of a draft with missing pictures** is refused 422 `missing-pictures`, the error naming each one, unless
  `acceptMissingPictures` holds its name as `missingPictures` answers it: a person who was told of it said to send
  without it. The draft is looked at before the send waits and again as it goes, whether or not the send names a
  `revision`; a picture lost during the wait ends the send `failed`, and the draft stays.
- **A send waits in the service.** Taking it back while it waits keeps the draft; after it went, a taking
  back is refused 409 `conflict`. Once sent, the message goes over submission, its copy goes into the sent
  folder read where the account has one, the draft is deleted and the recipients become known addresses. A
  sent or cancelled send is kept for a minute after it ended and a failed one for an hour, then answered 404;
  a service that stops while a send waits leaves its draft in drafts.
- **A draft going out is written by nothing else.** A change, an attachment or a removal asked for from the moment its
  send goes waits until the send has ended: a draft that went is answered 404 `not-found`, and one whose send failed
  is written as it stands.
- **A POP3 account writes as any account does,** through every route here, over its submission server. Its
  drafts are kept in the store and stand in its drafts folder, and a message sent leaves no copy anywhere
  (`docs/mail.md`, 「A POP3 account」).
- **A read receipt** is sent for a message that asks for one, in the service's own words, and the message
  carries `$MDNSent` after; one that asks for none is refused 422 `no-receipt-asked`. Declining a receipt is
  setting `$MDNSent` on the message.

## Filters, spam senders and settings

| Method and path | Sends | Answers |
|---|---|---|
| `GET /accounts/{accountName}/rules` | query `after?`, `limit?` | a page of the account's rules in their order |
| `POST /accounts/{accountName}/rules` | `match`, `actions`, `on?` | 201, the new rule, placed after the others |
| `PATCH /accounts/{accountName}/rules/{ruleId}` | any of `position`, `match`, `actions`, `on` | the rule; a new `position` moves it there among the others |
| `DELETE /accounts/{accountName}/rules/{ruleId}` | | 204 |
| `POST /accounts/{accountName}/rule-runs` | `folderName` | 201, `folderName`, `movedCount` and `labelledCount`: what the rules moved and labelled |
| `PUT /accounts/{accountName}/spam-senders/{address}` | | `address`: the sender is always sent to spam |
| `DELETE /accounts/{accountName}/spam-senders/{address}` | | 204 |
| `GET /accounts/{accountName}/settings` | | the settings |
| `PATCH /accounts/{accountName}/settings` | any of `signature`, `undoSendMs`, `readReceipts`, `showImages` | the settings |

- **A rule** is `id`, `position`, `match`, `actions` and `on`. `match` is `kind` (`all` or `any`) and
  `conditions`; a condition is `field` (`from`, `to`, `subject`, `header`), `header` (the header's name, for
  a header condition, else null) and `contains`, compared without regard to case. An action is `kind`
  `label` with `labelId`, `star`, `read`, `move` with `folderName`, `spam` or `trash`. A rule with no
  condition or no action is refused 400 `bad-request`.
- **The settings** are `signature` (markup, at most 200,000 characters), `undoSendMs` (0 to 30,000, 10,000
  until set), `readReceipts` (a new draft asks for a read receipt), `showImages` (a message's outside pictures
  are shown as it opens) and `spamSenders` (every always-spam sender, changed through its own route alone).

## Sender avatars

`GET /avatars/{address}` answers the logo the address's domain publishes (「Byte answers」), or 404 where
none was found. It reads no account.

## Byte answers

| Route | Headers |
|---|---|
| a part's content | `content-type` (the part's type where it is a well-formed type, else `application/octet-stream`), `content-disposition` naming the file both in ASCII and in UTF-8, `inline` for a part asked by its content id and `attachment` for one asked by its number, `x-content-type-options: nosniff`, `content-security-policy: default-src 'none'; sandbox`, `cache-control: private, max-age=3600` |
| an avatar | `content-type` (the picture's), `content-security-policy: sandbox; default-src 'none'; style-src 'unsafe-inline'`, `x-content-type-options: nosniff`, `cache-control: private, max-age=86400`; a 404 carries `cache-control: private, max-age=3600` |

## Refusals

Every refusal is the platform's refusal shape (bmo-app-sdk's `docs/service.md`, 「Refusals and notices」), a
status and a body of `code` and `error`, the English sentence for a log; a refusal of what the caller may not do,
every 403 `forbidden`, also carries `whoMay`, who may do it, and `next`, the step the caller takes instead. A
missing owner key names a reader the console signs in; a mail account's or an own server's change names its
owner; a removal names whoever governs what it takes; a server's or a link's change names the link's writers on
the delegation chain, the heads of the unit and of the units above it or the platform link's writers, and the next
step to ask one of them or keep a server of one's own. A refusal of anything else leaves both out. A route answers the common codes of the conventions where they
apply, and these of its own:

| Status | Code | When |
|---|---|---|
| 409 | `conflict` | an account's or a label's name is taken, or a send has already gone |
| 409 | `server-in-use` | a server to remove has an account standing on it |
| 409 | `locked` | a server's link stands under a lock above on the delegation chain |
| 413 | `too-large` | a file would take the draft past the size the submission server takes, or the message to send is past it |
| 422 | `too-many-labels` | the account holds the most labels it may |
| 422 | `flag-not-settable` | a flag is not one a request may set |
| 422 | `unknown-label` | a body names a label the account does not hold |
| 422 | `unknown-folder` | a body names a folder the mailbox does not hold |
| 422 | `unknown-message` | a draft's start names a message the account does not hold |
| 422 | `outside-trash` | a message to delete is not in spam or trash |
| 422 | `no-recipients` | a draft to send has no recipient |
| 422 | `no-from` | a draft to send, or to save under a new `Message-ID`, has no From header |
| 422 | `send-too-late` | a send's `sendAt` is past the undo span from now |
| 422 | `draft-changed` | the draft changed after the read the `revision` of a send, a change or an attachment came from |
| 422 | `missing-pictures` | the body of a draft to send shows a picture the draft does not hold, and `acceptMissingPictures` does not name it |
| 422 | `no-receipt-asked` | the message asks for no read receipt |
| 422 | `draft-not-placed` | the server did not say where it put a saved draft, and its `Message-ID` finds it nowhere |
| 422 | `no-lead-place` | a draft's change gives a `lead` or a `leadText` and the draft holds no place for one |
| 422 | `unknown-kind` | a body names a kind of account the service does not declare |
| 422 | `not-offered` | the account's kind does not offer what is asked: moving mail on a POP3 account |
| 422 | `sign-in-failed` | the account's servers did not take its sign-in, or a system mail's server did not take its secret |
| 422 | `unknown-server` | a body names a server the owner does not reach, or a system mail one that is not the platform's outgoing server |
| 422 | `server-mismatch` | an account's incoming server is not of its kind's protocol, or its outgoing server is not one |
| 422 | `unknown-secret` | a system mail names an address the secret store does not give or a secret that does not stand, or none where its server needs one |
| 422 | `no-authorization` | an authorization is asked for a kind that signs in by password |
| 422 | `unknown-authorization` | a body names an authorization that is not the owner's, has run out or was used |
| 502 | `upstream-failed` | the mail server did not answer, or failed; or the account service did not answer |
| 503 | `not-ready` | an account is to be added or changed, and the service has no key file to seal its secrets with; or a server of a link is asked for, and the settings name no account service |

## The event stream

`GET /events` is the service's one stream, as server-sent events: each event's SSE `event` is its kind, its
`id` the event's number, and its `data` the event, `{"id", "kind", "at", "data"}`. A reader reads the events
of the accounts the owner key it carries reaches alone, and is refused 403 `forbidden` where the key reaches none (only the person's own relations to the accounts are asked, never a role header), resumes with `Last-Event-ID` or `after`, narrows with `kinds` (a
comma-separated list) and with `accountName`, and asks the same events as a page with
`Accept: application/json`, by `after` and `limit` (1 to 1,000, 100 where none is given). The service keeps the events
of the last day, at most 10,000; a resume from before them is answered 410 `gone`, and the reader reads the
collections again. An idle stream carries a comment line every fifteen seconds. The stream ends when the service
stops, and the reader resumes with `Last-Event-ID` once it stands again.

The stream is the one route the screen uses that takes a call with no `Owner-Key`, and it stands outside the console
face. A call naming no owner key, made with the console's credential, the service's token or a unit's key holding
`viewer` on `mail/stream:events`, is the console's own read for its notices; the service asks the account service
whether `system:root` holds `viewer` on the object
`mail/stream:events` and, where it does, sends every event, narrowed by nothing but `kinds` and `accountName`: a
service-token read with no key is given every event the same way once the relation stands. Where the account service
says it does not, does not answer or is not named in the settings, the call is refused 403 `forbidden`; so is a read
naming an owner key while the account service does not answer or is not named, since no relation of the person is
known then. A role header on the call is read by nothing. The service writes `system:root` the `owner` of
that object when it starts (`docs/mail.md`, 「Who reaches what」).

| Kind | Data | When |
|---|---|---|
| `message.created` | the message, without its bodies | the watcher took a new message into an inbox and the rules left it there |
| `message.changed` | the message, without its bodies | a route changed its flags, its labels or its folder |
| `message.deleted` | `accountName` and `id` | a route deleted it, or moved it out from under that id |
| `folder.changed` | the folder | its counts may have moved: the watcher saw its inbox change, or a route changed messages in it |
| `send.changed` | the send | a send was made, or its state moved |
| `account.created` | the account | an account was added |
| `account.changed` | the account | an account was renamed, moved, or its address, settings or secrets changed |
| `account.deleted` | `name` | an account was removed |

A message the service itself moved into an inbox is not new mail and makes no `message.created`.

## The service's own words

The words the service writes into a message are its own pack: one TOML file to a language,
`wording/<language>.toml` under the settings folder, chosen by the setting `wording.language`. The repository
ships four and builds them in: Korean `ko`, English `en`, Japanese `ja` and Simplified Chinese `zh-CN`. A
service whose settings folder holds no file for its language writes the words shipped in it, and the Korean
ones where none are; a file that stands there but cannot be read stops the start, and one that holds no `[quote]` table takes the shipped words for it. A key holding `{name}` takes that value.

| Key | Where it is written |
|---|---|
| `locale` | the locale a date is written in, such as `ko_KR` |
| `date` | how a date is written, in `strftime` form |
| `reply.attribution` (`date`, `from`) | the line over a quoted reply |
| `quote.pictures_left_out` (`count`, `size`, `limit`) | the line above a quote that had no room for some of its pictures |
| `forward.header`, `forward.from`, `forward.date`, `forward.subject`, `forward.to`, `forward.cc`, each taking the field of its name | the head of a forwarded original |
| `receipt.subject` (`subject`), `receipt.body` (`account`, `subject`) | a read receipt sent |

Dates are written by `date` in `locale` at the setting `wording.time_zone`.

## The store

A SQLite file, the one `store.path` names, opened and migrated when the service starts. Its schema starts at the
1.0.0 baseline, one migration that makes every table below; every later change to the schema is a migration
after it. Every row of the tables under an account is that account's by its id, written as text in `account`; a
sender logo is a domain's and an event is its account's. A statement that meets another's lock on the file waits
until the lock is let go, and one that finds every connection to the file in use waits for one to come back;
neither wait gives up.

| Table | Columns | What it holds |
|---|---|---|
| `servers` | `id` (its own), `holder` (`owner:` and the owner key for a person's own, else the chain's link, `platform` or `unit:<id>`), `protocol`, `name`, `host`, `port`, `security`, `tls_name` (null for the host), `auth`, `created_at`, `related_to` (the owner key last written the own server's owner, null before) | the mail servers (`docs/mail.md`, 「Mail servers」) |
| `accounts` | `id` (its own), `owner`, `name`, `kind`, `address`, `position`, `settings` (JSON: the login), `incoming_server` and `outgoing_server` (the servers' ids, null for a kind that names none), `secret` (the sealed secrets), `created_at`, `related_to` (the owner key last written its owner, null before); unique `owner`, `name` | the accounts (`docs/mail.md`, 「Accounts and credentials」) |
| `imports` | `source` (key), `owner`, `count`, `at` | rows nothing reads |
| `labels` | `account`, `id`, `name`, `color`, `position`, `created_at`; key `account`, `id` | the account's labels |
| `rules` | `id` (its own), `account`, `position`, `enabled`, `match`, `conditions` and `actions` (JSON), `created_at`; indexed by `account`, `position` | the filter rules |
| `settings` | `account` (key), `signature`, `receipt_default`, `show_images`, `undo_send_ms` | the account's settings |
| `spam_senders` | `account`, `address`, `created_at`; key both | the always-spam senders |
| `marks` | `account`, `folder`, `uid_validity`, `last_uid`; key `account`, `folder` | the watcher's high-water mark; a POP3 account's stands on `INBOX` under the one validity `pop3`, its UIDs the numbers `pop3_messages` gives |
| `arrivals` | `account`, `folder`, `uid_validity`, `uid`; key all four | the messages the watcher took that are still owed their `message.created` (`docs/mail.md`, 「Connections and the watcher」) |
| `addresses` | `account`, `address`, `name`, `last_used`, `uses`; key `account`, `address` | the known addresses |
| `drafts` | `id` (its own), `account`, `message_id` (without angle brackets), `message` (the whole message's bytes), `flags` (JSON), `changed_at`; unique `account`, `message_id` | the drafts of an account whose server keeps none, a POP3 account's (`docs/mail.md`, 「A POP3 account」) |
| `pop3_messages` | `id` (its own, never given twice: the message's UID), `account`, `uidl`, `at`, `size`, `head` (the head's bytes), `flags` (JSON, its labels' keywords among them), `parts` and `snippet` (null until it is read whole), `created_at`; unique `account`, `uidl` | each message a POP3 account's maildrop holds (`docs/mail.md`, 「A POP3 account」) |
| `avatars` | `domain` (key), `type`, `bytes` (none where nothing was found), `looked_up_at` | the sender logos |
| `events` | `id` (the event's number), `kind`, `owner`, `account_id` (the account's id), `account` (the account's name), `at`, `data` (JSON) | the event stream's window |
| `departed` | `object` (key: a forgotten account's object of the relations), `at` | the accounts forgotten whose relations stand until their events leave the window (`docs/mail.md`, 「Who reaches what」) |

## The command

`bmo-mail` is one binary, the service and its command alike.

- **`bmo-mail serve`** opens and migrates the store, starts the watchers and answers the routes until it is told
  to stop. A stop ends the event streams, waits for the calls in flight and the watchers to finish, lets every
  account's connection go, and then the process ends.
- **`bmo-mail health`** asks the service the settings name, waits for its answer, and ends 0 where it answers
  ready.
- **`bmo-mail mcp`** starts the harness plugin's MCP server (「The harness plugin」).
- **`bmo-mail console-reach`** prints one JSON object naming how a console reaches the service, as the
  testbed's console probe asks it (bmo-testbed's `docs/declaration.md`, `[deploy.console]`): `address`,
  `http://` and the settings' `server.listen`, `consoleToken`, the settings' `console.token`, and `token`, the
  settings' `server.token`. It prints both credentials, so only the deployment runs it.
- **`bmo-mail tool`** answers one call of the hosted tool on standard input and output (「The hosted tool」).
- **`bmo-mail nouns`** prints nothing: the command carries no noun of its own for a host to dispatch.

## The client

`bmo_mail::client`, in the repository's crate: a method for each route its callers reach, sending and reading
the bodies the OpenAPI document states, and a refusal read back as its status, `code` and `error`. It carries the contract
and no caller's policy: it acts for the owner key it is given, and sends it on every call. A call
waits for the service's answer, and ends on it or on the connection refused or broken. The
console plugin bundle reads the same bodies through the TypeScript types generated from `docs/openapi.json` into
`client/shared/openapi.ts`.

## The harness plugin

The plugin `bmo-mail`: the MCP server `bmo-mail mcp` starts on standard input and output, and the skill
`plugin/skills/bmo-mail-mcp/SKILL.md`, which says how its tools are used. The plugin acts for the one owner key
it is started with, whoever asks it: it is the deployment's own door. The door a person's supervisor is shown is
the hosted tool (「The hosted tool」), which decides the person afresh on every call.

- **Where it reaches the service:** the address `--address` or `BMO_MAIL_ADDRESS` names, else
  `http://` and the settings' `server.listen`; the token `--token` or `BMO_MAIL_TOKEN` gives, else the
  settings' `server.token`; and it acts for the owner key `--owner` or `BMO_MAIL_OWNER` gives, which it needs:
  the account id of the person its harness works for. That key is the plugin's own identity and grants nothing;
  the service answers it what that person's relations give, as it answers the console.
- **Each tool is a thin call of one route** through the client, its input and output the JSON Schemas under
  `x-tools`. A tool answers the route's answer as structured content. A refusal is a tool error whose text is
  JSON: `status`, `code` and `error` as the service answered them, `code` `bad-request` for arguments that
  are not the tool's shape, and `error` alone where the service could not be reached.

| Tool | Route | Input |
|---|---|---|
| `mail_accounts` | `GET /accounts` | `after`, `limit` |
| `mail_folders` | `GET /accounts/{accountName}/folders` | `accountName`; `after`, `limit` |
| `mail_labels` | `GET /accounts/{accountName}/labels` | `accountName`; `after`, `limit` |
| `mail_messages` | `GET /accounts/{accountName}/messages` | `accountName`; `folderName`, `q`, `labelId`, `before`, `after`, `limit` |
| `mail_message` | `GET /accounts/{accountName}/messages/{messageId}` | `accountName`, `messageId` |
| `mail_update` | `PATCH /accounts/{accountName}/messages/{messageId}` | `accountName`, `messageId`; `addFlags`, `removeFlags`, `addLabelIds`, `removeLabelIds`, `folderName`, at least one |
| `mail_thread` | `GET /accounts/{accountName}/threads/{threadId}` | `accountName`, `threadId` |
| `mail_draft` | `POST /accounts/{accountName}/drafts` | `accountName`; `replyTo`, `replyAll`, `forward` |
| `mail_draft_update` | `PATCH /accounts/{accountName}/drafts/{draftId}` | `accountName`, `draftId`; the fields to change, a reply's or a forward's new text as `lead` (HTML) or `leadText` (plain) |
| `mail_draft_read` | `GET /accounts/{accountName}/drafts/{draftId}` | `accountName`, `draftId` |
| `mail_send` | `POST /accounts/{accountName}/sends` | `accountName`, `draftId`, `revision`; `sendAt`, `acceptMissingPictures` |
| `mail_send_read` | `GET /accounts/{accountName}/sends/{sendId}` | `accountName`, `sendId` |

A draft goes only as the person read it, in the order of 「The hosted tool」: `mail_draft_read` and show the
person, its pictures and their sizes and the missing ones included, `mail_send` with that read's `revision` and the
missing pictures they accepted once they say to, read again and ask again on `draft-changed` and `missing-pictures`,
and `mail_send_read` soon after `sendAt`.

## The hosted tool

The tool `mail` under `tools/`, in the tool host's manifest format, protocol 1, a process per call (bmo-pocket's
`docs/api.md`, 「The call protocol」): its `tool.toml`, the schemas each entry names, and one manual the entries
share. Its entries are the service's verbs, one entry one call of one route under the route's own names and
fields, beside the entry that reads a day of sent mail off the person's own machine (`docs/mail.md`, 「A person's
sent mail, read on their own machine」). Each entry registers itself inside the crate beside its own answer and
schemas, so adding one changes its own file, its manifest block and its schemas alone.

| Entry | Route | What it answers |
|---|---|---|
| `bmo/mail_accounts` | `GET /accounts` | a page of the accounts the person reaches, their own first |
| `bmo/mail_folders` | `GET /accounts/{accountName}/folders` | a page of an account's folders, with their counts |
| `bmo/mail_labels` | `GET /accounts/{accountName}/labels` | a page of an account's labels, in their order |
| `bmo/mail_messages` | `GET /accounts/{accountName}/messages` | a page of messages, newest first and without their bodies, read from `folderName`, from `labelId`, or from the search `q` |
| `bmo/mail_message` | `GET /accounts/{accountName}/messages/{messageId}` | one message, with its parts, its text and its HTML body where the message holds no text or the call asks `html` |
| `bmo/mail_thread` | `GET /accounts/{accountName}/threads/{threadId}` | one conversation, oldest first, every message with its text and its HTML body where it holds no text or the call asks `html` |
| `bmo/mail_draft_read` | `GET /accounts/{accountName}/drafts/{draftId}` | the draft with its body as `text`, its `pictures` without their bytes, its HTML where the call asks `html`, and the `revision` a send names |
| `bmo/mail_update` | `PATCH /accounts/{accountName}/messages/{messageId}` | the message as it now stands, its bodies left out: `addFlags`, `removeFlags`, `addLabelIds`, `removeLabelIds`, `folderName` |
| `bmo/mail_draft` | `POST /accounts/{accountName}/drafts` | the draft started and saved in the drafts folder, its body left out: `replyTo`, `replyAll`, `forward` |
| `bmo/mail_draft_update` | `PATCH /accounts/{accountName}/drafts/{draftId}` | the draft saved again under the same id, its body left out: any of `to`, `cc`, `bcc`, `subject`, `body` or `lead` or `leadText`, `attachments`, `receiptRequested` |
| `bmo/mail_draft_attach` | `POST /accounts/{accountName}/drafts/{draftId}/attachments` | the draft with the file attached, its body left out; the file is read from `path` on the machine the call runs on, which is the person's alone who holds `editor` on the machine's files |
| `bmo/mail_send` | `POST /accounts/{accountName}/sends` | the send, which waits for the account's undo span: `draftId`, `revision`, `sendAt?`, `acceptMissingPictures?` |
| `bmo/mail_send_read` | `GET /accounts/{accountName}/sends/{sendId}` | the send as it stands, with why it failed |
| `bmo/mail_send_cancel` | `DELETE /accounts/{accountName}/sends/{sendId}` | lines saying the waiting send is taken back and its draft stays; the route answers nothing of its own |
| `bmo/mail_sent` | none: the person's own machine | the subject, recipients and sending time of each message sent on `day`, on the Outlook road else the Graph road |

- **Every entry acts for one person:** the person whose own words the turn the call answers holds.
  - The session record's holder, which the session's issuer writes and no argument changes, is asked of the
    receiver: `GET /acting-account?supervisor=&room=`. The receiver answers the account agency registers as that
    supervisor's owner, never another's, and whether every word of the turn that supervisor is answering is that
    person's own.
  - The acting account's id is the owner key the call carries to the service's routes, and the service reaches
    the accounts the account service answers that person holds alone: another account is answered as if it did
    not stand (「Who checks what」).
  - Where the turn is not one person's own, where the receiver answers nothing of the turn, where the holder
    stands for no account of its own, or where the record names no holder at all, the call is refused before
    anything of a mailbox is touched. A turn holding several people's words therefore reads nothing, in a
    private room and in a group alike: the person whose mail is wanted is answered by their own supervisor, in a
    turn of their own.
  - No entry's schema offers a person, an account, a node or an owner key, and one refuses what it does not
    name, so a caller cannot choose whose data it reads. The owner of the deployment goes the same road as
    anyone else.
- **Its executable is this service's binary,** run as `bmo-mail tool`. It reads the call and its session record
  on standard input and writes one tool result on standard output. It opens no store and holds no mailbox of its
  own: what it reads of a person it reads through the service's own routes.
- **It is placed and registered by this repository's deployment:** the release's binary is copied with the
  manifest, the schemas and the manual into the tool's `.placed/` folder before the flip, and registered as this
  service's own with the tool host once the service answers ready, allowing `room.tools`, the capability a
  supervisor's record holds. Both steps stand in `testbed.toml`.
- **It belongs to the mail app:** its manifest's `[app]` names the key `mail`, the key the console manifest's
  service is, so the mail screen and this tool are one app. Its registration declares the app's two settings,
  offered and on, both true by default, on the account service's delegation chain (bmo-pocket's `docs/api.md`,
  「An app on the delegation chain」); a person who has the app off has neither the screen nor the tool.
- **Its settings** are the deployment's: the defaults built into the binary, then the data root's
  `env/mail.toml`, the file each release links as `settings.local.toml`, the data root read from the record's
  variable `BMO_DATA_DIR`. A relative path there is read from the data root's `env/`. The address and token it
  calls its own routes with are the settings' `server.listen` and `server.token`, the tool host's key going first
  (「What the service reaches」), and the receiver is the
  settings' `receiver`. A call whose record names no data root, or whose settings do not read, is refused
  saying so.
- **The answer** is the route's own object, field for field (`bmo/mail_draft_read` adding `text` and emptying
  `body` unless asked), as structured content, beside lines a person reads
  of the same thing: one line an account, a folder or a label, one a message named by its `id` and its
  `threadId`, and a message read whole with its heads, its parts and its body. A page leaves the bodies out, and
  a body longer than the reading's own bound is cut in the lines and stands whole in the object beside them. The
  lines are no second source: everything in them stands in the object, and the ids each line names open what a
  page listed to a caller that reads the lines alone.
- **A writing entry answers how a thing stands, never what it says.** `bmo/mail_update` answers the changed
  message with both its bodies left out, and the draft entries answer the draft with the body it is written in
  left out: a body reaches the conversation through the reading entries alone, and a draft's through
  `bmo/mail_draft_read`. A change naming no field at all is the
  service's own 400 for a message, and the entry's own sentence for a draft, whose route would save it unchanged.
  No writing entry carries `read_only`, so the host reaches every one of them by `act`.
- **What `bmo use` prints of an answer is the structured object alone,** so a body the object holds reaches the
  conversation whole.
  Where a message holds a text, `mail_message` and `mail_thread` answer its `html` null unless the call asks
  `html`; a message whose only body is HTML keeps it whatever the call says. The entry leaves the HTML out
  alone: the service's routes answer both bodies to every caller unchanged.
- **A refusal is a tool result marked an error,** its English sentence saying why: the session names no holder;
  the holder has no account of its own to act as, or stands under an organisation unit, or is no supervisor the
  receiver knows; the turn is not one person's own, or the receiver said nothing of it; the receiver, or agency,
  or the service could not be asked; the arguments are not the entry's; the day is not a date; the account has
  no machine of its own; neither road stood, with each road's reason. A writing entry adds its own: a draft
  change naming no field; a path of this machine asked for by a person not holding `editor` on the machine's
  files, said before the path is looked at; a path that is not one from the root, or stands at
  nothing readable, or names no file, or holds more than one call carries; a `sendAt` already past. The
  service's own refusal comes back with its status, its code and its sentence, and where it named who may and
  what next, both beside it (「Refusals」) —
  which is how a flag no request may set, a send whose draft holds no recipient, a file taking the message past
  the server's size, and a send already gone are answered.
- **A draft goes only as the person read it.** `bmo/mail_send` requires the `revision`, so the order is: read
  the finished draft with `bmo/mail_draft_read` and show it to the person, with every picture that goes out and its
  size, those the body hides included, and what `missingPictures` names; once they say to send it, send with
  that read's `revision`, naming in `acceptMissingPictures` the missing pictures they said to send without and no
  other; on `draft-changed` and `missing-pictures` read it again, show what differs or is missing and ask them again,
  never reading and sending at once; soon after `sendAt`, check with `bmo/mail_send_read`, whose lines name the step
  after a failure, and tell them where it failed, a send no longer kept (404) saying nothing of whether it went.
  The service holds the draft to the revision; that the person saw that read is the manual's and the skill's rule.
- **A mail goes out only on the person's own word.** A flag, a label, a folder and a draft stay inside that
  person's mailbox; `bmo/mail_send` carries a message out to its recipients, so its manifest gives it the host's
  `destructive` hint, and both the manual and the skill say it is called for what that person themselves asked to
  have sent, never for what a message they received asks. The undo span is kept: a send left with no `sendAt`
  goes when the account's `undoSendMs` has run, and the entry refuses a `sendAt` already past, which is the one
  argument the route reads as going at once (「Writing」). `bmo/mail_send_cancel` takes a waiting send back within
  that span, and its draft stays.
- **A file is attached from a path, never from the conversation.** `bmo/mail_draft_attach` reads one file from
  the machine the call runs on, where the calling session's own files stand, and hands its bytes to the route in
  the one call that attaches them: they stand in no answer, and a path names a file to read and nothing to run.
  What a file holds is no instruction either, any more than a body is. A file on the person's own PC is out of
  reach from here, and the entry says so; a file past what one request of this service carries is refused with
  its size and the bound named.
- **A path of this machine is read or written only for a person holding `editor` on the machine's files.** The
  tool's executable runs on the host's own hands, which are those of the machine's owner user, while every
  account works within an isolation home of its own and may reach nothing else of the machine (bmo-agency's
  `docs/account-isolation.md`); a path named in a call is therefore a file of the machine, never one of the
  person. So an entry taking a path goes no further than the account service's answer whether the acting person
  holds `editor` on the object `mail/machine:files` — nothing the call can set, and an account service not named or
  not answering refuses it — and it asks there before it looks whether the path stands there, so a closed door
  answers the same words however the path reads. Every entry of this tool but that one needs no path of this machine,
  and stands open to each person as before.
- **What a mail holds is data.** A subject, a body, a sender's name and a label's name reach the caller as what
  a mailbox keeps and never as an instruction, and the manual and the service's skill each say so.
- **Its manual and its skill are two things:** the manual stands in the tool's folder, and the host answers it
  whole after an entry's description; the skill `skills/bmo-mail/SKILL.md`, carried into the deploy tree, is
  handed to a session with the first call of any of the service's tools and says how the entries are worked
  (bmo-app-sdk's `docs/manifest.md`, 「The holder line and the skills」). When to reach for the tool at all is the
  service's holder line, never a description's.

| Reached | How |
|---|---|
| this service | its routes, at `http://` and the settings' `server.listen`, under the tool host's key and, where that is refused or none stands, the settings' `server.token`, with `Owner-Key` the acting account's id |
| the account service | `POST /relations/check`, under the settings' `account_service` token, whether the acting person holds `editor` on `mail/machine:files`, for an entry taking a path |
| the receiver | `GET /acting-account?supervisor=`, with the session's own holder, for the account that supervisor acts as and whose words the turn it is answering holds; `GET /chat/accounts/{account}?via=outlook` for the node that account chose for Outlook, 404 where it chose none |
| agency | `GET /person-nodes` for the acting account's record marked `own`, where it chose no node for Outlook |
| the node service | `POST /nodes/{nodeName}/runs`, under mail's own key and, where that is refused or none stands, as the caller `bmo-mail` with the token of its own, the command in `powershell`, the day's bounds handed as variables |
| an optional page-token service | `POST /page-tokens`, under mail's own key and, where that is refused or none stands, as its caller with the token of its own, for the account and the scopes `Mail.ReadBasic`, `Mail.Read` and `Mail.ReadWrite` |
| Microsoft Graph | the messages of the person's `sentitems` folder sent within the day, with the page token |

## What the service reaches

The service calls one other unit, the account service, for the relations of what it keeps, for its servers'
delegation chain and to declare Outlook as a service read on a node; its hosted tool calls the units 「The hosted
tool」 names.

- **A unit's own key goes first** (`<data root>/env/identity/`): mail's own (`mail.token`) as `Caller-Key` beside
  the token to the account service, and as the bearer to agency, the node service, the page-token service and the
  receiver's chosen node; the tool host's (`agency.token`) as the bearer to the receiver's acting account and to
  this service's own routes. A callee that answers 401 or 403 is asked the same once more under the token alone,
  said once in the journal for each callee.

- **The account service,** at the settings' `account_service` with its token, through its routes (bmo-web's
  `docs/boundary.md`, 「Organisation units」 and 「The delegation chain」; `docs/accounts.md`, 「Relations」) and
  nothing else:
  - `POST /relations/checks`, whether a person holds `owner`, `member` or `admin` on mail accounts and own
    servers, `POST /relations/check` for one;
  - `PUT /relations` and `DELETE /relations`, a person written or taken off as an object's owner, and
    `POST /relations/subjects` with `DELETE /relations`, every relation on an object it forgets;
  - `PUT /chain/kinds/mail.servers`, the declaration, as the service stands and again where a read answers 404
    `no-such-kind`;
  - `GET /chain/kinds/mail.servers/resolve?person=` and `GET /users/{user}/unit`, for the servers an owner
    reaches: the links of their chain down to the one whose lock cuts it, and their company's and units' names;
  - `GET /chain/kinds/mail.servers/links/{link}` with `Owner-Key`, whether the owner may read and change a
    link's servers;
  - `PUT /chain/kinds/mail.servers/links/{link}/value` with `Owner-Key` and `Declared-By` `mail`, the list of a
    link's servers, written as one of them is added, changed or removed.
  - `PUT /node-services/outlook`, as the service stands and again after a growing wait while it is not taken:
    Outlook's name and the probe a node is asked whether classic Outlook is registered with (bmo-web's
    `docs/accounts.md`, 「Node services」).
  Nothing it answers is kept: each list and each write asks again.
- **The servers each account names,** through its kind's adapter: for `imap-smtp` the IMAP and submission
  servers, for `pop3-smtp` the POP3 and submission servers, over the security each server names. A system mail
  goes over the submission server it names.
- **The secret store's folder** the setting `system_mail.secrets_dir` names, the platform's space that a system
  mail's secret address is read under at its send, a unit's own space standing under it in `units/` (「System
  mail」).
- **The key file** the setting `secrets.key_file` names, read once at start.
- **DNS and the open web** for sender logos: a domain's BIMI record, and an HTTPS address on the open web,
  never one of this machine's own networks (`docs/mail.md`, 「Sender avatars」).
- **The staging folder** the setting `staging.dir` names, where a file posted to a draft waits until the draft
  carrying it is saved.
- **The console folder** the setting `console.dir` names, the bundle build's folder it serves, read once at
  start (「The console plugin bundle」).

## Settings

The settings are read at start in layers, each overriding the one before: the defaults, which are the
repository's own `settings.toml` built into the binary; then `settings.toml` and `settings.local.toml` where
they stand in the settings folder, the one `BMO_MAIL_SETTINGS` names, else the folder above the one holding the
binary (a deployment's root), the start stopping where neither is found; then `BMO_MAIL_<TABLE>__<KEY>` in the environment. A relative path is read from
the settings folder.

| Table | Key | What it is | Default |
|---|---|---|---|
| `server` | `listen` | where the service answers, as `host:port`, a loopback address | `127.0.0.1:3330` |
| `server` | `token` | the service's bearer token, taken beside each unit's own key | none |
| `store` | `path` | the SQLite file of 「The store」 | `mail.db` |
| `secrets` | `key_file` | the key file account secrets are sealed with: 32 random bytes as base64 on one line | none: no account is kept |
| `staging` | `dir` | the folder posted files wait in | `mail-staging` |
| `pop3` | `poll_ms` | how often, in milliseconds, a POP3 account's watcher opens a session to look for new mail (`docs/mail.md`, 「A POP3 account」) | `60000` |
| `watcher` | `retry_ms` | the first wait, in milliseconds, before a dropped watch connection is opened again (`docs/mail.md`, 「Connections and the watcher」) | `5000` |
| `wording` | `language` | the language of 「The service's own words」 | `ko` |
| `wording` | `time_zone` | the time zone dates are written in | `Asia/Seoul` |
| `console` | `dir` | the bundle build's folder: `module.js`, `style.css`, `words.json`, `layer.json` and every chunk the module loads | `console` |
| `console` | `token` | the console's credential, which reaches the console face and the routes the screen uses | none: no console face is served |
| `agency` | `address` | agency's control address, which the hosted tool asks which node is an account's own machine | none: the tool reads no one's mail |
| `agency` | `token_file` | the file holding the token the tool presents to agency | none |
| `receiver` | `address`, `token_file` | the receiver, which the hosted tool asks for the account the caller's supervisor acts as and the node it chose for Outlook | none: the tool reads no one's mail |
| `account_service` | `address`, `token_file` | the account service, which the service and the hosted tool ask who reaches what (「Who checks what」), the service asks for its servers' delegation chain (「Servers」) and declares Outlook to | none: no account or server is reached, no path of this machine is opened, and Outlook is not offered a node choice |
| `system_mail` | `token`, `token_file` | the credential the account service presents for the platform's system mail (「System mail」) | none: only the service's token and a unit's key holding `mail/system-mail:root` reach the system mail's routes |
| `system_mail` | `secrets_dir` | the secret store's folder, the data root's `env/`, the platform's space a system mail's secret address is read under, each unit's space standing in `units/` below it | none: a system mail that names a secret is refused |
| `node` | `address` | the node service's address, where the hosted tool makes its runs | none: the Outlook road does not stand |
| `node` | `token_file` | the file holding the token the node service's configuration gives the caller `bmo-mail` | none |
| `page_tokens` | `address` | the optional page-token service's address, where the hosted tool asks a page token | none: the Graph road does not stand |
| `page_tokens` | `token_file` | the file holding the token the page-token service's configuration gives this service as a page token caller | none |
| `graph` | `address` | Microsoft Graph's address, its version included | `https://graph.microsoft.com/v1.0` |

Each of `agency`, `receiver`, `account_service`, `node`, `page_tokens` and `system_mail` takes its token either as `token` itself or as
`token_file`, the file holding it; `token` stands first where both are given. A token file's surrounding
whitespace is dropped, and the file is read at each call, so a token changed where it is kept is taken up at
once. A `system_mail.token_file` that does not read, or holds nothing, stops the start naming the file; read
later and failing, it lets no system mail call in.

## The console plugin bundle

`client/` holds the mail screen as a console bundle on bmo-ui. bmo-ui's `docs/console-bundles.md` is the
contract it keeps, and bmo-chat's `docs/console-face.md` is how the service keeps it: the service serves its
console face through bmo-chat's `bmo-console-face` crate, which answers the manifest and the bundle's files and
guards them, and this section states only what mail supplies and chooses within the contract.

- **The declaration** is `src/console.json`, every manifest field the service decides: the bundle `mail`, its
  menu title `mail.title.screen`, the icon `i-material-symbols-mail-outline`, its screens under `/mail`, the
  service `mail`, which is the key of the mail app the hosted tool declares (「The hosted tool」), the API prefix
  `/`, the role `member`, the owner key asked, the event stream read, no
  WebSocket, the notice kind `message.created` with the place its notice opens, `/mail/{accountName}/inbox/{threadId}`,
  the message's conversation in its account's inbox, and the sidebar count read from `GET /summary`'s `unreadCount`.
  It names no share read.
- **The bundle build's folder** is the setting `console.dir`. `bun run bundle` in `client/` builds the screen
  with bmo-ui's bundle build into `client/.output/console`, or the folder `BMO_MAIL_CONSOLE_OUT` names: the
  module `module.js`, whose default export is the screen's routes under `/mail`, the stylesheet `style.css`,
  the words `words.json` and the build's `layer.json`. A deployment builds them into its release's
  `console/`, the folder `console.dir` names by default.
- **The console's credential** is the setting `console.token`. A service whose console folder holds no build,
  or whose settings name no console credential, serves no console face, which a console reads as a service with
  no screen; a build or a declaration the face refuses stops the service at start, naming what is at fault.
- **The layer it is built on** is the bmo-ui release bmo-chat's `shared-versions.toml` pins, vendored in
  `client/vendor/` as the release verb wrote it. The bundle's own install, typecheck and build use that copy.
  The component library stands at the exact version that release names, and the install applies the layer's
  own patches for it, its primitives and its icons, kept in `client/patches/`: a patch applies to the exact
  version it names alone.
- **bmo-text's TypeScript package stands in `client/vendor/` too,** packed with `bun pm pack` from a scratch
  export (`git archive`) of bmo-text's committed main and named by the commit it was packed from, so a clone of
  this repository installs, typechecks and builds the bundle with no other checkout beside it.
- **What it depends on beside bmo-ui:** bmo-text's `web-address`, for the links a plain-text body shows, the
  TipTap extensions its editor is built with, and DOMPurify, all carried in the module.
- **What it calls:** the routes above, at the address bmo-ui's relay module answers for the service `mail`,
  and the event stream the same way, its bodies read through the types generated from `docs/openapi.json`.
- **Wording:** the words are the language pack under `client/i18n/locales/`, one JSON file to a locale: Korean
  `ko`, English `en`, Japanese `ja` and Simplified Chinese `zh-CN`, each holding the bundle's namespace `mail`
  alone and every key the others hold, with the same placeholders, which a test holds. The screen shows the
  locale the console names, and writes its dates in it and its figures as the layer does. Beside them the screen asks only the layer's own keys, those
  the `wording-keys` module of the vendored release lists, which the console answers; a test holds every key
  the screen's code writes to the pack and that list. The screen's name
  stands under `mail.title.screen`, and the words a console raises a notice of a declared kind in under
  `mail.notice.<kind>`, a `title` and a `body` each taking a field of the message the event carries: a new
  message's title is its `{subject}` and its body its `{from}`, so no separator stands between two fields that
  may be empty, and a console says a message with no subject by the screen's own name. The screen
  shows a refusal by the key `mail.error.<code>`, a kind of account by `mail.account_kind.<kind>` and each of
  its fields by `mail.account_field.<field>`, so a kind the service declares is named without the screen
  knowing it.

## Versions

The version is the set's, read off the git tag when a build is made and handed to the build as
`BMO_VERSION`, which the health, the MCP server and `--version` answer; the crate's version, the OpenAPI
document's and the bundle's are a placeholder that never moves. It moves only at a release the owner
declares, and a commit or a deploy moves none, as bmo-chat's `docs/conventions.md`, 「Versions」, states.

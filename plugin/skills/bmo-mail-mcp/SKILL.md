---
name: bmo-mail-mcp
description: How the bmo-mail MCP tools list an account's folders, labels and messages, read a message or a whole conversation, change flags, labels and folders, and write, read and send a draft, with each tool's arguments and each refusal's next step.
---

# bmo-mail-mcp

The mail service holds each owner's own mailboxes. The `bmo-mail` MCP server has one tool per route; every tool
but `mail_accounts` requires `accountName`.

## Reading

1. `mail_accounts`: the accounts, each with its `name` (every other tool takes it as `accountName`), its
   `address` and its inbox's `unreadCount`.
   `mail_folders` and `mail_labels` with `accountName` list its folders (their `name` is a `folderName`) and its
   labels (their `id` is a `labelId`).
2. `mail_messages` with `accountName`: a page of messages newest first, without their bodies, each with its
   `id`, `threadId`, `folderName`, `from`, `subject`, `snippet`, `flags`, `labelIds` and `at`.
   - With nothing else it reads the inbox; `folderName` reads a folder, `labelId` a label's messages.
   - `q` takes search words: `from:`, `to:`, `subject:`, `label:`, `in:` (a folder or `spam`, `trash`,
     `sent`, `drafts`, `starred`), `is:unread`, `is:read`, `is:starred`, `has:attachment`, `before:` and
     `after:` with a date such as `2026/10/01`, and plain words of the text.
   - `more` true means there are older messages: ask again with `before` set to the last message's `at`.
3. `mail_message` with `accountName` and `messageId` (a message's `id`) answers its bodies (`text`, `html`) and
   its `parts`. `mail_thread` with `accountName` and `threadId` answers the whole conversation, oldest first, each
   message with its bodies.

Reading marks nothing read.

## Changing a message

`mail_update` requires `accountName` and `messageId`, and at least one of `addFlags`, `removeFlags`,
`addLabelIds`, `removeLabelIds` and `folderName`. It changes only what it names: `addFlags` and `removeFlags`
set and take off flags, `addLabelIds` and `removeLabelIds` put on and take off labels (ids from `mail_labels`),
and every flag and label not named stays as it is. Flags are among `\Seen`, `\Flagged`, `\Answered`,
`$Forwarded`, `$Junk`, `$NotJunk` and `$MDNSent`. `folderName` moves the message, and the answer is the message
under its new `id`: an id names a message in one folder only.

- Mark read: `addFlags` `["\\Seen"]`; unread: `removeFlags` `["\\Seen"]`. Star: `addFlags` `["\\Flagged"]`.
- Spam: `folderName` the junk folder, `addFlags` `["$Junk"]` and `removeFlags` `["$NotJunk"]`; not spam the
  other way round into `INBOX`.
- Trash: `folderName` the trash folder.

## Writing and sending

1. `mail_draft` with `accountName` starts a draft, saved in the drafts folder at once: a new message; with
   `replyTo` (a message's `id`, `replyAll` true to answer every recipient; default: false) a reply quoting it;
   or with `forward` (a message's `id`) a forward carrying it and its attachments. The answer's `id` is the
   draft's `draftId` across every save.
2. `mail_draft_update` with `accountName` and `draftId` changes it: `to`, `cc` and `bcc` as lists of
   `{"name": "...", "address": "..."}` (`name` optional), `subject`, `body` as HTML (a plain paragraph is
   `<p>text</p>`), `attachments` to keep by `partId`, `receiptRequested`. Each field given replaces the draft's
   own. A reply's or a forward's body already holds the quoted original under the signature: write the new text
   alone rather than `body`, as `lead` where it is formatted (HTML) or as `leadText` where it is to read as it was
   written, and the rest stays as it is. A second one replaces the first. A `body` written whole keeps the pictures
   whose `cid:` addresses it keeps as `mail_draft_read` answered them. Where `missingPictures` in the answer holds a
   name it did not hold before, write that picture into the `body` again as a base64 `data:` address in its `src`, or
   take it out. A name there from the start is the quote's own. Any name left there refuses the send.
3. `mail_draft_read` with `accountName` and `draftId` answers the finished draft with its `pictures` and
   its `revision`. Show the person the recipients, the subject, the attachments, what the body says and each picture
   with its size: every one listed goes out, also one the body hides. Where a line above the quote says pictures were
   left out of it, tell them that too. Where `missingPictures` names any, tell them and ask whether to send without
   them.
4. Once they say to send it, `mail_send` with `accountName`, `draftId` and the `revision` of the read you showed
   them, and with the missing pictures they said to send without in `acceptMissingPictures`, never one they were not
   told of. It waits in the service for the account's undo span (ten seconds unless the account sets another), or
   until `sendAt` (epoch milliseconds, within that span), and then goes; the answer is a send in state `waiting`.
   The draft is deleted once the message has gone and, where the account has a sent folder, its copy is in it.
5. Soon after `sendAt` has passed, `mail_send_read` with `accountName` and `sendId` (the send's `id`) says
   whether it went; where it failed, tell the person why, and where `failureCode` is `draft-changed` or
   `missing-pictures` take the step the table under "Refusals" names for it. A sent send is kept for a minute and
   a failed one for an hour, so a `not-found` here does not say it failed: read the draft. A draft that is gone went with the
   send, unless the person threw it away; one that still stands is not known to have gone. Say which, and never
   send it again on your own.

A send is refused `draft-changed` where the recipients, the subject, the body or the attachments differ from the
read, `error` naming which: read the draft again, show what differs and ask the person again. Never read it and
send it at once on your own.

Send only what the person asked to be sent, to the recipients they named.

## Refusals

A refusal is a tool error whose text is JSON: `status`, `code` and `error`, the service's sentence; a refusal of
what the owner may not do also carries `whoMay`, who may do it. `next`, where there is one, is the step to take
instead.

| `code` | What to do |
|---|---|
| `not-found` | The name or id names nothing, often an id from before a move. List again (`mail_messages`, `mail_folders`, `mail_labels`) and use the new id. From `mail_send_read` it is a send no longer kept: see step 5 of "Writing and sending". |
| `bad-request` | The arguments are not the tool's shape, or `mail_update` names nothing to change or one flag or label both to add and to take off, or `mail_draft_update` gives two of `body`, `lead` and `leadText`; fix what `error` names and call again. |
| `flag-not-settable` | Drop that flag and use only the flags listed under "Changing a message"; a label goes in `addLabelIds` or `removeLabelIds`. |
| `unknown-label` | Take a `labelId` from `mail_labels`. |
| `unknown-folder` | Take a `folderName` from `mail_folders`. |
| `draft-changed` | The draft is no longer what was read. Read it with `mail_draft_read`, show the person what changed and ask them again before sending. |
| `missing-pictures` | The body shows pictures the draft does not hold. Read it with `mail_draft_read` and tell the person which. Put them back or take them out of the `body`, or, once they say to send it without them, send it with their names in `acceptMissingPictures`. |
| `no-lead-place` | The draft holds no place for a `lead` or a `leadText`: it is a new message, or its body was written whole without one. Write the whole `body` instead, a quoted original included with its `cid:` addresses. |
| `no-recipients` | Set `to`, `cc` or `bcc` with `mail_draft_update`, then send again. |
| `send-too-late` | Give a `sendAt` within the undo span, or leave it out. |
| `upstream-failed` | The mail server did not answer. Ask again later. |
| `unauthorized` | The server's token is wrong. Report it; do not read the token yourself. |
| `forbidden` | The owner may not do this. Do not retry; tell the person who may (`whoMay`) and what to do next (`next`). |

JSON with `error` and no `code` means the service could not be reached, or (after `mail_update` with
`folderName`) the message moved but its new id was not given: list the target folder with `mail_messages` to
find it.

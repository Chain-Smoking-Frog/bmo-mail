import { relayAddress } from "bmo-ui/app/domain/relay";

import { FLAGGED, JUNK, NOT_JUNK, SEEN } from "../../shared/mail";

import type {
  Draft,
  DraftPatch,
  FolderRole,
  MailAccount,
  MailAccountKind,
  MailAuthorization,
  MailAddress,
  MailFolder,
  MailLabel,
  MailMessage,
  MailMessagePage,
  MailMessagePatch,
  MailRule,
  MailSend,
  MailServer,
  MailServerPatch,
  MailServerTest,
  MailSettings,
  MailSettingsPatch,
  MailSummary,
  MailThread,
  NewDraftAttachment,
  NewMailAccount,
  NewMailSend,
  NewMailServer,
  NewMailServerTest,
  NewRule,
  RulePatch,
} from "../../shared/mail";
import type { MailViewKey } from "./mail";

// The mail service's routes as the screen calls them (docs/api.md), each at the address the console's relay
// answers for the service. Bodies are the members `shared/mail` names; what the screen does with a choice —
// a star, a move to spam, a page of a view — is read here into the route that does it.

const SERVICE = "mail";

// The address of one of the service's routes, complete as given: `$fetch`, a picture's source, a frame and the
// browser's own requests all take it as it stands.
export function mailAddress(path: string): string {
  return relayAddress(SERVICE, path);
}

function segment(key: string): string {
  return encodeURIComponent(key);
}

// A page of a list's items.
interface Page<T> {
  items: T[];
  more: boolean;
}

export async function mailAccounts(): Promise<MailAccount[]> {
  return (await $fetch<Page<MailAccount>>(mailAddress("/accounts"))).items;
}

export async function mailSummary(): Promise<MailSummary> {
  return $fetch<MailSummary>(mailAddress("/summary"));
}

// The owner's own accounts (docs/api.md, 「Accounts」): the kinds the service declares, and an account
// added, changed or removed. Which owner the calls act for is the console's to say, never the screen's.
export async function mailAccountKinds(): Promise<MailAccountKind[]> {
  return (await $fetch<Page<MailAccountKind>>(mailAddress("/account-kinds"))).items;
}

export function addMailAccount(account: NewMailAccount): Promise<MailAccount> {
  return $fetch<MailAccount>(mailAddress("/accounts"), { method: "POST", body: account });
}

export async function removeMailAccount(name: string): Promise<void> {
  await $fetch(mailAddress(`/accounts/${segment(name)}`), { method: "DELETE" });
}

export function startAuthorization(kind: string, returnTo: string): Promise<MailAuthorization> {
  return $fetch<MailAuthorization>(mailAddress("/authorizations"), { method: "POST", body: { kind, returnTo } });
}

// The mail servers the owner reaches (docs/api.md, 「Servers」), their organisation's first, then the platform's,
// then their own; a server of their own added, changed or removed; and a server tested as a form holds it,
// keeping nothing.
export async function mailServers(): Promise<MailServer[]> {
  return (await $fetch<Page<MailServer>>(mailAddress("/servers"))).items;
}

export function addMailServer(server: NewMailServer): Promise<MailServer> {
  return $fetch<MailServer>(mailAddress("/servers"), { method: "POST", body: server });
}

export function changeMailServer(id: number, patch: MailServerPatch): Promise<MailServer> {
  return $fetch<MailServer>(mailAddress(`/servers/${id}`), { method: "PATCH", body: patch });
}

export async function removeMailServer(id: number): Promise<void> {
  await $fetch(mailAddress(`/servers/${id}`), { method: "DELETE" });
}

export function testMailServer(test: NewMailServerTest): Promise<MailServerTest> {
  return $fetch<MailServerTest>(mailAddress("/server-tests"), { method: "POST", body: test });
}

// What a change of messages asks for: flags set and taken off, labels added and taken away, a folder to
// move into.
interface MailChange {
  add?: string[];
  remove?: string[];
  addLabels?: string[];
  removeLabels?: string[];
  folderName?: string;
}

// A change as the route takes it: only the fields it names, each list the members to add or to take off.
function patchOf(change: MailChange): MailMessagePatch {
  const named = (list: string[] | undefined) => (list === undefined || list.length === 0 ? undefined : list);
  const patch: MailMessagePatch = {
    addFlags: named(change.add),
    removeFlags: named(change.remove),
    addLabelIds: named(change.addLabels),
    removeLabelIds: named(change.removeLabels),
    folderName: change.folderName,
  };

  return Object.fromEntries(Object.entries(patch).filter(([, value]) => value !== undefined)) as MailMessagePatch;
}

// The folder of a role, by its name, where the mailbox has one.
export function roleFolder(folders: readonly MailFolder[], role: FolderRole): string | null {
  return folders.find((folder) => folder.role === role)?.name ?? null;
}

// What a page of a view asks the service: a folder by its name, a label, or words, with the unread filter
// as the search word that holds a list to unread mail. A role the mailbox holds in two folders is read as
// the search that stands over both.
export function pageQuery(view: MailViewKey, words: string, unreadOnly: boolean, folders: readonly MailFolder[]): { folderName?: string; q?: string; labelId?: string } {
  const unread = unreadOnly ? "is:unread" : "";
  const join = (...parts: string[]) => parts.filter((part) => part !== "").join(" ");
  const ask: { folderName?: string; q?: string; labelId?: string } = {};

  if (view === "search") {
    ask.q = join(words, unread);
  } else if (view === "starred") {
    ask.q = join("is:starred", unread);
  } else if (view.startsWith("label:")) {
    ask.labelId = view.slice(6);
  } else if (view.startsWith("folder:")) {
    ask.folderName = view.slice(7);
  } else {
    const holding = folders.filter((folder) => folder.role === view);

    if (holding.length === 1) ask.folderName = holding[0]!.name;
    else if (view !== "inbox") ask.q = `in:${view}`;
  }

  if (unread !== "" && ask.q === undefined) ask.q = unread;
  else if (unread !== "" && ask.q !== undefined && !ask.q.includes(unread)) ask.q = join(ask.q, unread);

  return ask;
}

// How long the service is waited for with a draft in hand: what a slow mail server takes, and what is sent going at a
// slow line's pace. Past it the call has failed, so the composer never stands closed to writing for good.
const DRAFT_ANSWER_MS = 60_000;
const SLOW_BYTES_PER_MS = 50;

function patience(bytes: number): number {
  return DRAFT_ANSWER_MS + bytes / SLOW_BYTES_PER_MS;
}

// A call given up on once `ms` pass, its answer read whole by then: the fetcher's own `timeout` ends with the
// answer's headers, and an answer that stops after them would be waited for without end.
async function within<T>(ms: number, call: (signal: AbortSignal) => Promise<T>): Promise<T> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(new DOMException("The service did not answer in time.", "TimeoutError")), ms);

  try {
    return await call(controller.signal);
  } finally {
    clearTimeout(timer);
  }
}

function readAsBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();

    reader.onload = () => {
      const url = String(reader.result);

      resolve(url.slice(url.indexOf(",") + 1));
    };
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}

export function mailApi(account: string) {
  const at = (path: string) => mailAddress(`/accounts/${segment(account)}${path}`);
  const items = async <T>(path: string, query?: Record<string, string | number | undefined>) => (await $fetch<Page<T>>(at(path), { query })).items;
  const body = <T>(method: "POST" | "PUT" | "PATCH", path: string, sent?: unknown, signal?: AbortSignal) => $fetch<T>(at(path), { method, body: sent as Record<string, unknown>, signal });
  const remove = (path: string, signal?: AbortSignal) => $fetch(at(path), { method: "DELETE", signal });

  // One message changed; the answer is the message as it now stands, under its new id where it moved, or
  // null where the server did not say where it landed.
  async function change(message: MailMessage, asked: MailChange): Promise<MailMessage | null> {
    const patch = patchOf(asked);

    if (Object.keys(patch).length === 0) return message;

    const answer = await $fetch<MailMessage | undefined>(at(`/messages/${segment(message.id)}`), { method: "PATCH", body: patch });

    return answer ?? null;
  }

  // A draft whole, with the bytes of the pictures its body names.
  const openDraft = (id: string) => within(DRAFT_ANSWER_MS, (signal) => $fetch<Draft>(at(`/drafts/${segment(id)}`), { query: { pictureData: true }, signal, retry: false }));

  return {
    folders: () => items<MailFolder>("/folders"),
    labels: () => items<MailLabel>("/labels"),
    page: (ask: { folderName?: string; q?: string; labelId?: string }, before: number | null) =>
      $fetch<MailMessagePage>(at("/messages"), { query: { ...ask, ...(before === null ? {} : { before }) } }),
    thread: (threadId: string, folderName: string | null) =>
      $fetch<MailThread>(at(`/threads/${segment(threadId)}`), { query: folderName === null ? {} : { folderName } }),
    change,
    // The same change made to each message, one at a time so a folder is never asked twice at once.
    changeAll: async (messages: readonly MailMessage[], asked: MailChange) => {
      for (const message of messages) await change(message, asked);
    },
    // Each message marked read or unread, those already so passed over.
    markRead: async (messages: readonly MailMessage[], read: boolean) => {
      for (const message of messages) {
        if (message.flags.includes(SEEN) !== read) await change(message, read ? { add: [SEEN] } : { remove: [SEEN] });
      }
    },
    star: async (messages: readonly MailMessage[], on: boolean) => {
      for (const message of messages) await change(message, on ? { add: [FLAGGED] } : { remove: [FLAGGED] });
    },
    // Spam reported: into the junk folder, the learning keyword set; not spam the other way, into the inbox.
    reportSpam: async (messages: readonly MailMessage[], junk: string) => {
      for (const message of messages) await change(message, { add: [JUNK], remove: [NOT_JUNK], folderName: junk });
    },
    reportNotSpam: async (messages: readonly MailMessage[], inbox: string) => {
      for (const message of messages) await change(message, { add: [NOT_JUNK], remove: [JUNK], folderName: inbox });
    },
    deleteForever: async (messages: readonly MailMessage[]) => {
      for (const message of messages) await remove(`/messages/${segment(message.id)}`);
    },
    readFolder: (folderName: string) => body<MailFolder>("PATCH", `/folders/${segment(folderName)}`, { read: true }),
    createLabel: (name: string, colour: string) => body<MailLabel>("POST", "/labels", { name, colour }),
    updateLabel: (id: string, patch: { name?: string; colour?: string; position?: number }) => body<MailLabel>("PATCH", `/labels/${segment(id)}`, patch),
    deleteLabel: (id: string) => remove(`/labels/${segment(id)}`),
    rules: () => items<MailRule>("/rules"),
    createRule: (rule: NewRule) => body<MailRule>("POST", "/rules", rule),
    updateRule: (id: number, patch: RulePatch) => body<MailRule>("PATCH", `/rules/${id}`, patch),
    deleteRule: (id: number) => remove(`/rules/${id}`),
    runRules: (folderName: string) => body<{ folderName: string; movedCount: number; labelledCount: number }>("POST", "/rule-runs", { folderName }),
    settings: () => $fetch<MailSettings>(at("/settings")),
    saveSettings: (patch: MailSettingsPatch) => body<MailSettings>("PATCH", "/settings", patch),
    addSpamSenders: async (addresses: readonly string[]) => {
      for (const address of addresses) await body("PUT", `/spam-senders/${segment(address)}`);
    },
    removeSpamSender: (address: string) => remove(`/spam-senders/${segment(address)}`),
    addresses: (q: string) => items<MailAddress>("/addresses", { q }),
    // A draft started: new, a reply to the message, to all of its recipients, or a forward of it. The answer to a
    // start holds neither its revision nor a picture's bytes, so the draft is read once more.
    startDraft: async (kind: "new" | "reply" | "reply-all" | "forward", message?: MailMessage) => {
      const asked = kind === "new" || message === undefined ? {} : kind === "forward" ? { forward: message.id } : { replyTo: message.id, replyAll: kind === "reply-all" };
      const started = await within(DRAFT_ANSWER_MS, (signal) => body<Draft>("POST", "/drafts", asked, signal));

      return openDraft(started.id);
    },
    openDraft,
    // A change, a file attached and a send each name the revision last read, and are refused where the draft is no
    // longer that.
    saveDraft: (id: string, revision: string, patch: DraftPatch) =>
      within(patience(patch.body?.length ?? 0), (signal) => body<Draft>("PATCH", `/drafts/${segment(id)}`, { ...patch, revision } satisfies DraftPatch, signal)),
    attach: async (id: string, revision: string, file: File) => {
      const sent: NewDraftAttachment = {
        name: file.name,
        mediaType: file.type === "" ? "application/octet-stream" : file.type,
        content: await readAsBase64(file),
        revision,
      };

      return within(patience(file.size), (signal) => body<Draft>("POST", `/drafts/${segment(id)}/attachments`, sent, signal));
    },
    discardDraft: (id: string) => within(DRAFT_ANSWER_MS, (signal) => remove(`/drafts/${segment(id)}`, signal)),
    send: (draftId: string, revision: string, acceptMissingPictures: string[]) =>
      within(DRAFT_ANSWER_MS, (signal) => body<MailSend>("POST", "/sends", { draftId, sendAt: null, revision, acceptMissingPictures } satisfies NewMailSend, signal)),
    sendState: (id: string) => $fetch<MailSend>(at(`/sends/${segment(id)}`)),
    cancelSend: (id: string) => remove(`/sends/${segment(id)}`),
    sendReceipt: (message: MailMessage) => body<{ messageId: string; sent: boolean }>("POST", "/receipts", { messageId: message.id }),
  };
}

export type MailApi = ReturnType<typeof mailApi>;

// Where a part of a message downloads from, by its number, and where a picture its HTML body carries by
// `cid:` is fetched, by its content id.
export function partUrl(account: string, message: Pick<MailMessage, "id">, part: string): string {
  return mailAddress(`/accounts/${segment(account)}/messages/${segment(message.id)}/parts/${segment(part)}/content`);
}

export function cidUrl(account: string, message: Pick<MailMessage, "id">, cid: string): string {
  return partUrl(account, message, cid);
}

// Where a sender's logo is fetched from. The service looks the domain up and fetches it, so the browser
// asks this address and never the sender's own (docs/mail.md, 「Sender avatars」).
export function avatarUrl(address: string): string {
  return mailAddress(`/avatars/${segment(address)}`);
}

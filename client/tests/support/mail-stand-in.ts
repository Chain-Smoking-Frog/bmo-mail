import type { BrowserContext, Route } from "playwright-core";

import type {
  Draft,
  DraftPatch,
  FolderRole,
  MailAccount,
  MailAccountKind,
  MailAddress,
  MailFolder,
  MailLabel,
  MailMessage,
  MailMessagePatch,
  MailRule,
  MailSend,
  MailServer,
  MailServerPatch,
  MailSettings,
  NewMailSend,
  NewDraftAttachment,
  NewMailAccount,
  NewMailServer,
  NewMailServerTest,
} from "../../shared/mail";

// A stand-in for the mail service behind the screen's relay address (docs/api.md): one account of a kind that
// declares whether its mailbox moves mail between folders, holding the role folders a test names and the folders
// of its own it names, the labels it names, a few messages in the inbox, three
// filter rules, the known addresses it names, the drafts the composer writes, each write and send of one held to
// the revision it names, and the sends that wait out the undo span; and the mail servers the owner
// reaches — a company's incoming and outgoing server the account stands on and the platform's outgoing one — with
// the servers of the owner's own added, changed and removed, the connection tests asked and the accounts added on
// them. It keeps what the screen changes, so a page loaded again reads what an earlier one saved, and it answers
// only the routes the list, a conversation, the nav, the settings, the composer and the accounts ask; any other is
// answered 404 and counted, so a test sees a route the screen began asking that the stand-in does not hold.

export const ACCOUNT = "box";

// The company holding the servers the account stands on, by its name on the delegation chain.
const COMPANY = "Example Company";

// A host a connection test does not reach.
export const UNREACHED_HOST = "unreached.example.com";

const ROLE_FOLDERS: Array<Pick<MailFolder, "name" | "role">> = [
  { name: "INBOX", role: "inbox" },
  { name: "Sent", role: "sent" },
  { name: "Drafts", role: "drafts" },
  { name: "Junk", role: "junk" },
  { name: "Trash", role: "trash" },
];

type HeldCall = "read" | "discard" | "attach" | "send";

export interface StandIn {
  // Whether the account's kind moves mail between folders, as the kinds the service declares say; null where the
  // service declares no kind at all.
  moves: boolean | null;
  // The role folders the mailbox holds.
  roles: FolderRole[];
  messages: MailMessage[];
  rules: MailRule[];
  labels: MailLabel[];
  // The account's folders of its own, by name, after the role folders.
  folders: string[];
  // The addresses the service knows, found by the words typed.
  known: MailAddress[];
  drafts: Draft[];
  // What a draft the screen starts holds beside a new message's empty fields, as a reply or a forward does.
  starting: Partial<Draft>;
  // The changes of a draft asked, as they were sent.
  saves: DraftPatch[];
  // Asked before a change of a draft is carried out, which waits for it and is refused where it answers false.
  saving: (patch: DraftPatch) => boolean | Promise<boolean>;
  // Asked before a draft is read or deleted, a file is attached to one, or a send is made, the same way.
  answering: (call: HeldCall) => boolean | Promise<boolean>;
  // How long a send waits before it may go; with none it goes as it is made, else when `passUndoSpan` says so.
  undoSendMs: number;
  // Each send made, with what it was agreed on.
  sends: Array<{ send: MailSend; agreed: NewMailSend }>;
  // Each draft sent, as it stood then.
  sent: Draft[];
  // The owner's accounts, the one above first.
  accounts: MailAccount[];
  // The servers the owner reaches, in the order the service answers them.
  servers: MailServer[];
  // The connection tests asked, as they were sent.
  serverTests: NewMailServerTest[];
  // The accounts added, as they were sent.
  added: NewMailAccount[];
  // The routes asked that the stand-in does not answer, as `METHOD path`.
  unanswered: string[];
}

function message(id: string, subject: string, at: number): MailMessage {
  return {
    id,
    accountName: ACCOUNT,
    threadId: `thread-${id}`,
    folderName: "INBOX",
    references: [],
    subject,
    from: { name: `Sender ${id}`, address: `sender-${id}@example.com` },
    to: [{ name: null, address: "box@example.com" }],
    cc: [],
    bcc: [],
    replyTo: [],
    at,
    flags: ["\\Seen"],
    labelIds: [],
    snippet: `About ${subject.toLowerCase()}`,
    parts: [],
  };
}

function rule(id: number, contains: string): MailRule {
  return { id, position: id, match: { kind: "all", conditions: [{ field: "subject", header: null, contains }] }, actions: [{ kind: "star" }], on: true };
}

export function standIn(): StandIn {
  const now = Date.UTC(2026, 10, 1, 9);

  return {
    moves: null,
    roles: ROLE_FOLDERS.map((one) => one.role!),
    messages: [message("m1", "First note", now), message("m2", "Second note", now - 60_000), message("m3", "Third note", now - 120_000)],
    rules: [rule(1, "alpha"), rule(2, "beta"), rule(3, "gamma")],
    labels: [{ id: "work", name: "Work", colour: "blue", position: 1 }],
    folders: ["Projects"],
    known: [],
    drafts: [],
    starting: {},
    saves: [],
    saving: () => true,
    answering: () => true,
    undoSendMs: 0,
    sends: [],
    sent: [],
    accounts: [{ ...ACCOUNT_BODY }],
    servers: [
      server(1, "imap", "imap.example.com", 993, "tls", COMPANY_HOLDER, 4),
      server(2, "smtp", "smtp.example.com", 587, "starttls", COMPANY_HOLDER, 4),
      server(3, "smtp", "relay.example.net", 465, "tls", { link: "platform", name: null }, 0),
    ],
    serverTests: [],
    added: [],
    unanswered: [],
  };
}

const COMPANY_HOLDER = { link: "unit:7", name: COMPANY };

function server(id: number, protocol: MailServer["protocol"], host: string, port: number, security: MailServer["security"], holder: MailServer["holder"], accountCount: number): MailServer {
  return { id, protocol, direction: protocol === "smtp" ? "outgoing" : "incoming", name: host, host, port, security, tlsName: null, auth: "password", holder, mayChange: holder.link === "own", accountCount };
}

const ACCOUNT_BODY: MailAccount = {
  name: ACCOUNT,
  kind: "imap-smtp",
  address: "box@example.com",
  position: 1,
  settings: {},
  incomingServer: 1,
  outgoingServer: 2,
  unreadCount: 0,
  reachable: true,
};

const SETTINGS: Omit<MailSettings, "undoSendMs"> = { signature: "", readReceipts: false, showImages: false, spamSenders: [] };

const page = <T>(items: T[]) => ({ items, more: false });

const PASSWORD_FIELDS: MailAccountKind["fields"] = [
  { name: "login", kind: "text", required: false },
  { name: "password", kind: "secret", required: true },
];

// The kinds the service declares, where it declares any: the account's own, moving mail or not as the test says,
// and the POP3 kind beside it.
function kinds(state: StandIn): MailAccountKind[] {
  if (state.moves === null) return [];

  return [
    { name: ACCOUNT_BODY.kind, signIn: "password", moves: state.moves, servers: { incoming: "imap", outgoing: "smtp" }, fields: PASSWORD_FIELDS },
    { name: "pop3-smtp", signIn: "password", moves: false, servers: { incoming: "pop3", outgoing: "smtp" }, fields: PASSWORD_FIELDS },
  ];
}

const USUAL_PORTS: Record<MailServer["protocol"], Partial<Record<MailServer["security"], number>>> = {
  imap: { tls: 993, starttls: 143, none: 143 },
  pop3: { tls: 995, none: 110 },
  smtp: { tls: 465, starttls: 587, none: 25 },
};

// A server of the owner's own added, its defaults filled in as the service fills them.
function addServer(state: StandIn, sent: NewMailServer): MailServer {
  const security = sent.security ?? (sent.protocol === "smtp" ? "starttls" : "tls");
  const kept: MailServer = {
    ...server(Math.max(0, ...state.servers.map((one) => one.id)) + 1, sent.protocol, sent.host, sent.port ?? USUAL_PORTS[sent.protocol][security]!, security, { link: "own", name: null }, 0),
    name: sent.name ?? sent.host,
    tlsName: sent.tlsName ?? null,
    auth: sent.auth ?? "password",
  };

  state.servers.push(kept);

  return kept;
}

// What the server routes answer: the servers, an own one added, changed or removed, and a connection test.
function answerServers(state: StandIn, method: string, parts: string[], sent: unknown): Answer | null {
  const [what, id] = parts;
  const found = state.servers.find((one) => String(one.id) === id);

  if (what === "server-tests" && method === "POST") {
    const test = sent as NewMailServerTest;

    state.serverTests.push(test);

    return { status: 200, body: { reached: test.host !== UNREACHED_HOST, signedIn: null, failure: test.host === UNREACHED_HOST ? "unreachable" : null } };
  }

  if (what !== "servers") return null;
  if (method === "GET" && id === undefined) {
    return { status: 200, body: page(state.servers) };
  }
  if (method === "POST" && id === undefined) return { status: 201, body: addServer(state, sent as NewMailServer) };
  if (found === undefined || !found.mayChange) return { status: 404, body: { code: "not-found", error: "No such server." } };
  if (method === "PATCH") {
    Object.assign(found, Object.fromEntries(Object.entries(sent as MailServerPatch).filter(([, value]) => value !== null && value !== undefined)));

    return { status: 200, body: found };
  }
  if (method === "DELETE") {
    if (found.accountCount > 0) return { status: 409, body: { code: "server-in-use", error: "Accounts stand on the server." } };

    state.servers = state.servers.filter((one) => one !== found);

    return { status: 204 };
  }

  return null;
}

// An account added on the servers it names, standing on them from then on.
function addAccount(state: StandIn, sent: NewMailAccount): Answer {
  const incoming = state.servers.find((one) => one.id === sent.incomingServer);
  const outgoing = state.servers.find((one) => one.id === sent.outgoingServer);

  if (incoming === undefined || outgoing === undefined) return { status: 422, body: { code: "unknown-server", error: "No such server." } };

  const address = sent.address ?? "";
  const added: MailAccount = {
    ...ACCOUNT_BODY,
    name: sent.name,
    kind: sent.kind,
    address,
    position: state.accounts.length + 1,
    incomingServer: incoming.id,
    outgoingServer: outgoing.id,
  };

  state.added.push(sent);
  state.accounts.push(added);
  incoming.accountCount += 1;
  outgoing.accountCount += 1;

  return { status: 201, body: added };
}

function folders(state: StandIn): MailFolder[] {
  return [...ROLE_FOLDERS.filter((one) => state.roles.includes(one.role!)), ...state.folders.map((name) => ({ name, role: null }))].map((folder, index) => ({
    accountName: ACCOUNT,
    name: folder.name,
    shortName: folder.name,
    role: folder.role,
    position: index + 1,
    unreadCount: 0,
    totalCount: state.messages.filter((one) => one.folderName === folder.name).length,
  }));
}

// The rules numbered again from 1 in their order, as the service keeps their positions.
function renumber(rules: MailRule[]): MailRule[] {
  return rules.map((one, index) => ({ ...one, position: index + 1 }));
}

type Answer = { status: number; body?: unknown };

type Refusal = { code: string; error: string; next?: string };

const refused = (body: Refusal): Answer => ({ status: 422, body });

// The parts of a draft its revision stands for, in the order the service writes them.
const REVISED: Array<[string, (draft: Draft) => unknown]> = [
  ["recipients", (draft) => [draft.to, draft.cc, draft.bcc]],
  ["subject", (draft) => draft.subject],
  ["body", (draft) => [draft.body, draft.pictures]],
  ["attachments", (draft) => draft.attachments.map((one) => [one.name, one.mediaType, one.size])],
];

function revisionOf(draft: Draft): string {
  return REVISED.map(([, held]) => Bun.hash(JSON.stringify(held(draft))).toString(16).padStart(16, "0")).join(".");
}

// Why a draft no longer is what a write or a send names it as; null where it is, or where none is named.
function changedSince(draft: Draft, revision: string | null | undefined): Refusal | null {
  if (revision === null || revision === undefined) return null;

  const read = revision.split(".");
  const now = revisionOf(draft).split(".");
  const changed = REVISED.map(([part]) => part).filter((_, index) => read[index] !== now[index]);

  return changed.length === 0 ? null : { code: "draft-changed", error: `the draft changed after it was read: ${changed.join(", ")}`, next: "Read the draft again." };
}

// Why a draft is not sent as it stands, judged in the order the service judges it; null where it goes.
function unsendable(draft: Draft, agreed: NewMailSend): Refusal | null {
  const changed = changedSince(draft, agreed.revision);

  if (changed !== null) return changed;
  if (draft.to.length + draft.cc.length + draft.bcc.length === 0) return { code: "no-recipients", error: "a message to send has no recipient" };

  const missing = draft.missingPictures.filter((name) => !(agreed.acceptMissingPictures ?? []).includes(name));

  return missing.length === 0 ? null : { code: "missing-pictures", error: `the body shows pictures the draft does not hold: ${missing.join(", ")}`, next: "Read the draft again." };
}

// A waiting send whose time has come: its draft is sent and let go, or stays with the send failed and its code.
function depart(state: StandIn, { send, agreed }: StandIn["sends"][number]): void {
  const draft = state.drafts.find((one) => one.id === send.draftId);
  const why = draft === undefined ? { code: "not-found", error: "no draft has that id" } : unsendable(draft, agreed);

  if (draft === undefined || why !== null) {
    Object.assign(send, { state: "failed", failure: why!.error, failureCode: why!.code });

    return;
  }

  send.state = "sent";
  state.sent.push(structuredClone(draft));
  state.drafts = state.drafts.filter((one) => one !== draft);
}

// The undo span run out for every send still waiting, as the service's own clock has it.
export function passUndoSpan(state: StandIn): void {
  for (const one of state.sends) {
    if (one.send.state === "waiting") depart(state, one);
  }
}

// A picture as a draft holds it, named by its type and its bytes alone as the service names one.
export function pictureOf(mediaType: string, content: string): Draft["pictures"][number] {
  return { contentId: `picture.${Bun.hash(`${mediaType} ${content}`).toString(16)}@inline.invalid`, name: "image.png", mediaType, size: atob(content).length, content };
}

// A draft's attachments numbered again by their place, as a saved draft's parts are.
function numbered(attachments: Draft["attachments"]): Draft["attachments"] {
  return attachments.map((one, index) => ({ ...one, partId: String(index + 2) }));
}

// A draft's change carried out as the service carries it out: the attachments named are kept, a picture written as its bytes is held and named, one
// whose name is gone from the body is let go, and a name no picture held has is listed.
function change(draft: Draft, { revision: _, attachments, ...fields }: DraftPatch): void {
  Object.assign(draft, fields);

  if (attachments) draft.attachments = numbered(draft.attachments.filter((one) => attachments.some((kept) => kept.partId === one.partId)));

  const held = [...draft.pictures];

  draft.body = draft.body.replace(/src="data:([^;"]+);base64,([^"]*)"/g, (_, mediaType: string, content: string) => {
    const picture = pictureOf(mediaType, content);

    if (!held.some((one) => one.contentId === picture.contentId)) held.push(picture);

    return `src="cid:${picture.contentId}"`;
  });

  const names = [...new Set([...draft.body.matchAll(/src="cid:([^"]*)"/g)].map((one) => one[1]!))];

  draft.pictures = held.filter((one) => names.includes(one.contentId!));
  draft.missingPictures = names.filter((name) => !held.some((one) => one.contentId === name));
}

// A draft as the service answers it: its pictures' bytes come only with the read that asks for them, and its
// revision with a read and with a write that named one.
function answered(draft: Draft, { pictureData = false, revised = false }: { pictureData?: boolean; revised?: boolean }): Draft {
  return { ...draft, pictures: pictureData ? draft.pictures : draft.pictures.map((one) => ({ ...one, content: null })), revision: revised ? revisionOf(draft) : null };
}

// What the stand-in answers one call, by its method, its path past the relay's `/mail` and its query.
function answer(state: StandIn, method: string, path: string, query: URLSearchParams, sent: unknown): Answer | null {
  const parts = path.split("/").filter((part) => part !== "").map(decodeURIComponent);

  if (method === "GET" && path === "/accounts") return { status: 200, body: page(state.accounts) };
  if (method === "POST" && path === "/accounts") return addAccount(state, sent as NewMailAccount);
  if (method === "GET" && path === "/summary") return { status: 200, body: { accounts: state.accounts, unreadCount: 0 } };
  if (method === "GET" && path === "/account-kinds") return { status: 200, body: page(kinds(state)) };

  const serverAnswer = answerServers(state, method, parts, sent);

  if (serverAnswer !== null) return serverAnswer;
  // No sender has a logo, which the service answers as it does a domain it found none for.
  if (method === "GET" && parts[0] === "avatars") return { status: 404, body: { code: "not-found", error: "No logo." } };

  const account = parts[0] === "accounts" ? state.accounts.find((one) => one.name === parts[1]) : undefined;

  if (account === undefined) return null;

  const [, , what, id, under] = parts;

  if (method === "GET" && what === "folders") return { status: 200, body: page(folders(state)) };
  if (method === "GET" && what === "labels") return { status: 200, body: page(state.labels) };
  if (method === "GET" && what === "rules") return { status: 200, body: page(state.rules) };
  if (method === "GET" && what === "settings") return { status: 200, body: { ...SETTINGS, undoSendMs: state.undoSendMs } satisfies MailSettings };
  if (method === "GET" && what === "addresses") {
    const words = (query.get("q") ?? "").toLowerCase();

    return { status: 200, body: page(state.known.filter((one) => `${one.name ?? ""} ${one.address}`.toLowerCase().includes(words))) };
  }

  if (method === "POST" && what === "drafts" && id === undefined) {
    const draft: Draft = {
      id: `d${state.drafts.length + state.sent.length + 1}`,
      accountName: account.name,
      kind: "new",
      from: { name: null, address: account.address },
      to: [],
      cc: [],
      bcc: [],
      subject: "",
      body: "",
      pictures: [],
      missingPictures: [],
      attachments: [],
      receiptRequested: false,
      references: [],
      changedAt: Date.UTC(2026, 10, 1, 9),
      ...state.starting,
    };

    state.drafts.push(draft);

    return { status: 200, body: answered(draft, {}) };
  }

  if ((method === "PATCH" || method === "GET") && what === "drafts" && id !== undefined && under === undefined) {
    const found = state.drafts.find((one) => one.id === id);

    if (found === undefined) return { status: 404, body: { code: "not-found", error: "No such draft." } };

    if (method === "GET") return { status: 200, body: answered(found, { pictureData: query.get("pictureData") === "true", revised: true }) };

    const patch = sent as DraftPatch;
    const changed = changedSince(found, patch.revision);

    if (changed !== null) return refused(changed);

    change(found, patch);

    return { status: 200, body: answered(found, { revised: Boolean(patch.revision) }) };
  }

  if (method === "DELETE" && what === "drafts" && id !== undefined && under === undefined) {
    const found = state.drafts.find((one) => one.id === id);

    if (found === undefined) return { status: 404, body: { code: "not-found", error: "No such draft." } };

    state.drafts = state.drafts.filter((one) => one !== found);

    return { status: 204 };
  }

  if (method === "POST" && what === "drafts" && under === "attachments") {
    const found = state.drafts.find((one) => one.id === id);

    if (found === undefined) return { status: 404, body: { code: "not-found", error: "No such draft." } };

    const file = sent as NewDraftAttachment;
    const changed = changedSince(found, file.revision);

    if (changed !== null) return refused(changed);

    found.attachments = numbered([...found.attachments, { partId: "", name: file.name, mediaType: file.mediaType, size: atob(file.content).length }]);

    return { status: 201, body: answered(found, { revised: Boolean(file.revision) }) };
  }

  if (method === "POST" && what === "sends" && id === undefined) {
    const agreed = sent as NewMailSend;
    const found = state.drafts.find((one) => one.id === agreed.draftId);

    if (found === undefined) return { status: 404, body: { code: "not-found", error: "No such draft." } };

    const why = unsendable(found, agreed);

    if (why !== null) return refused(why);

    const send: MailSend = { id: `s${state.sends.length + 1}`, accountName: account.name, draftId: found.id, state: "waiting", sendAt: Date.now() + state.undoSendMs, failure: null, failureCode: null };
    const made = { ...send };

    state.sends.push({ send, agreed });
    if (state.undoSendMs === 0) passUndoSpan(state);

    return { status: 201, body: made };
  }

  if ((method === "GET" || method === "DELETE") && what === "sends" && id !== undefined) {
    const found = state.sends.find((one) => one.send.id === id)?.send;

    if (found === undefined) return { status: 404, body: { code: "not-found", error: "No such send." } };
    if (method === "GET") return { status: 200, body: found };
    if (found.state !== "waiting") return { status: 409, body: { code: "conflict", error: "the send has already gone" } };

    found.state = "cancelled";

    return { status: 204 };
  }

  if (method === "GET" && what === "messages" && id === undefined) {
    const folderName = query.get("folderName");
    const labelId = query.get("labelId");
    const items = state.messages.filter((one) => (labelId !== null ? one.labelIds.includes(labelId) : one.folderName === (folderName ?? "INBOX")));

    return { status: 200, body: page(items) };
  }

  if (method === "GET" && what === "threads" && id !== undefined) {
    const messages = state.messages.filter((one) => one.threadId === id);

    return { status: 200, body: { id, accountName: ACCOUNT, subject: messages[0]?.subject ?? "", messages } };
  }

  if (method === "PATCH" && what === "messages" && id !== undefined) {
    const found = state.messages.find((one) => one.id === id);

    if (found === undefined) return { status: 404, body: { code: "not-found", error: "No such message." } };

    const patch = sent as MailMessagePatch;
    const changed = (held: string[], add: string[] = [], remove: string[] = []) => [...new Set([...held.filter((one) => !remove.includes(one)), ...add])];

    found.flags = changed(found.flags, patch.addFlags, patch.removeFlags);
    found.labelIds = changed(found.labelIds, patch.addLabelIds, patch.removeLabelIds);
    if (patch.folderName !== undefined && patch.folderName !== null) found.folderName = patch.folderName;

    return { status: 200, body: found };
  }

  if (method === "PATCH" && what === "rules" && id !== undefined) {
    const at = state.rules.findIndex((one) => one.id === Number(id));
    const patch = sent as { position?: number };

    if (at === -1) return { status: 404, body: { code: "not-found", error: "No such rule." } };

    if (patch.position !== undefined) {
      const [moved] = state.rules.splice(at, 1);

      state.rules.splice(Math.min(Math.max(patch.position - 1, 0), state.rules.length), 0, moved!);
    }

    state.rules = renumber(state.rules);

    return { status: 200, body: state.rules.find((one) => one.id === Number(id)) };
  }

  return null;
}

// Which of the calls a test may hold or refuse one is; null where it is none of them.
function heldCall(method: string, path: string): HeldCall | null {
  if (method === "POST" && path.endsWith("/sends")) return "send";
  if (method === "POST" && path.endsWith("/attachments")) return "attach";
  if (!path.includes("/drafts/")) return null;

  return method === "GET" ? "read" : method === "DELETE" ? "discard" : null;
}

// The stand-in put behind the screen's calls in a browser context: every fetch the page makes under the
// relay's `/mail`, the event stream held open with nothing said. A page load under `/mail` is the screen's
// own and goes to the server.
export async function standBehind(context: BrowserContext, state: StandIn): Promise<void> {
  await context.route(
    (url) => url.pathname.startsWith("/mail/"),
    async (route: Route) => {
      const request = route.request();

      if (!["fetch", "xhr", "eventsource", "image"].includes(request.resourceType())) return route.continue();

      const url = new URL(request.url());
      const path = url.pathname.slice("/mail".length);

      if (path === "/events") return route.fulfill({ status: 200, contentType: "text/event-stream", body: ": open\n\n" });

      const body = request.postData();
      const sent: unknown = body === null ? undefined : JSON.parse(body);

      const failed = () => route.fulfill({ status: 502, contentType: "application/json", body: JSON.stringify({ code: "upstream-failed", error: "The server did not answer." }) });

      if (request.method() === "PATCH" && path.startsWith(`/accounts/${ACCOUNT}/drafts/`)) {
        state.saves.push(sent as DraftPatch);

        if (!(await state.saving(sent as DraftPatch))) return failed();
      }

      const call = heldCall(request.method(), path);
      // A read answers what stood as it was asked, however late its answer comes.
      const read = call === "read" ? structuredClone(answer(state, request.method(), path, url.searchParams, sent)) : null;

      if (call !== null && !(await state.answering(call))) return failed();

      const given = read ?? answer(state, request.method(), path, url.searchParams, sent);

      if (given === null) {
        state.unanswered.push(`${request.method()} ${path}`);

        return route.fulfill({ status: 404, contentType: "application/json", body: JSON.stringify({ code: "not-found", error: "Not in the stand-in." }) });
      }

      if (given.body === undefined) return route.fulfill({ status: given.status });

      return route.fulfill({ status: given.status, contentType: "application/json", body: JSON.stringify(given.body) });
    },
  );
}

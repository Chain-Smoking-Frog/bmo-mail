// The flows of the mail screen whose break loses or misplaces what a person keeps (docs/mail.md, 「The screen」,
// 「Writing」 and 「Filters and spam」), driven in Chromium against a stand-in of the service on one standing
// screen: servers and an account added and a server in use not removed, mail moved and labelled by the toolbar
// and by dragging, a rule's place in the order, changed settings asked about before they close, the recipient
// fields, a reply's new text kept apart from its quote and its pictures whole as it is sent, no mail sent without a
// picture unless the person says so, a draft changed elsewhere neither written over nor sent, nothing written where it
// would be lost, a composer kept where a draft read late or twice, a failed send or a change of account would lose or misplace
// its mail, writing that could not be saved kept until the person lets it go, and an account that moves no mail moving
// none.

import { afterAll, beforeAll, expect, test } from "bun:test";

import words from "../../i18n/locales/ko.json";
import { CLOSING_MS, STANDING_MS, drivingBound } from "../support/bounds";
import { ACCOUNT, UNREACHED_HOST, passUndoSpan, pictureOf, standBehind, standIn } from "../support/mail-stand-in";
import { standScreen } from "../support/screen";

import type { Draft } from "../../shared/mail";
import type { StandIn } from "../support/mail-stand-in";
import type { Screen } from "../support/screen";
import type { Locator, Page } from "playwright-core";

let screen: Screen;

beforeAll(async () => {
  screen = await standScreen();
}, STANDING_MS);

afterAll(async () => {
  await screen?.close();
}, CLOSING_MS);

const WIDE = { viewport: { width: 1400, height: 900 }, touch: false };
const PHONE = { viewport: { width: 360, height: 780 }, touch: true };

// A page of the screen's inbox at one width, its list read, handed to `drive` and closed with its context however
// `drive` ends.
async function onScreen(state: StandIn, width: typeof WIDE, drive: (page: Page) => Promise<void>): Promise<void> {
  const context = await screen.context({ viewport: width.viewport, hasTouch: width.touch, isMobile: width.touch });

  try {
    await standBehind(context, state);

    const page = await context.newPage();

    await visit(page, "inbox");
    await drive(page);
    expect(state.unanswered).toEqual([]);
  } finally {
    await screen.release(context);
  }
}

// A view of the screen opened, or the one open loaded again, and waited on until the screen has read what it shows.
async function visit(page: Page, view: string | null): Promise<void> {
  if (view === null) await page.reload();
  else await page.goto(`${screen.origin}/mail/${ACCOUNT}/${encodeURIComponent(view)}`);
  await page.waitForLoadState("networkidle");
}

// What the stand-in keeps, waited on until it holds or the bound passes.
async function saved(holds: () => boolean): Promise<void> {
  for (const deadline = Date.now() + 10_000; !holds(); await Bun.sleep(50)) {
    if (Date.now() > deadline) throw new Error("The stand-in was never told the change.");
  }
}

const rows = (page: Page) => page.locator('[role="row"][data-row]');
const conversation = (state: StandIn, id: string) => state.messages.find((one) => one.id === id)!;

// The select whose control is named so, the open list it stands, that list's search field and a choice of it.
const control = (page: Page, name: string) => page.locator(`button[aria-label="${name}"]`).first();
const openList = (page: Page) => page.locator('[data-slot="content"][data-side]:has([role="listbox"])');
const search = (page: Page) => openList(page).locator("input");
const choice = (page: Page, label: string) => openList(page).getByRole("option", { name: label, exact: true });

async function choose(page: Page, select: Locator, option: Locator): Promise<void> {
  await select.click();
  await option.click();
  await openList(page).waitFor({ state: "detached" });
}

// The mail nav's row of a view: the last such, since the account's own row above the folders links to its inbox.
const navRow = (page: Page, view: string) =>
  page.locator("li", { has: page.locator(`a[href="/mail/${ACCOUNT}/${encodeURIComponent(view)}"]`) }).last();

// The pointer pressed on `from` and carried over `to`, its middle or its lower part, and let go there.
async function carry(page: Page, from: Locator, to: Locator, at: "middle" | "lower" = "middle"): Promise<void> {
  const start = (await from.boundingBox())!;
  const end = (await to.boundingBox())!;

  await page.mouse.move(start.x + start.width / 2, start.y + start.height / 2);
  await page.mouse.down();
  await page.mouse.move(start.x + start.width / 2 + 8, start.y + start.height / 2 + 4, { steps: 2 });
  await page.mouse.move(end.x + end.width / 2, end.y + end.height * (at === "lower" ? 0.8 : 0.5), { steps: 8 });
  await page.mouse.up();
}

test("servers are tested and added, an account is added on them, and a server it stands on is not removed", async () => {
  const ownHost = "mail.example.org";
  const smtpHost = "submit.example.org";
  const address = "new@example.org";
  const state = standIn();

  state.moves = true;

  await onScreen(state, WIDE, async (page) => {
    const dialog = page.getByRole("dialog").filter({ has: page.getByRole("tab", { name: words.mail.label.tab_servers }) });
    const form = page.getByRole("dialog").filter({ has: page.getByRole("button", { name: words.mail.action.server_test }) });
    const open = async () => {
      await page.getByRole("button", { name: words.mail.action.accounts }).last().click();
      await dialog.waitFor();
    };
    const keep = async (host: string) => {
      await form.getByLabel(words.mail.label.server_host).fill(host);
      await form.locator('button[type="submit"]').click();
      await form.waitFor({ state: "detached" });
    };
    const own = dialog.locator("li[data-server]").filter({ hasText: ownHost });

    await open();
    await dialog.getByRole("tab", { name: words.mail.label.tab_servers }).click();
    await dialog.locator("li[data-server]").first().waitFor();
    // A server the person may not change offers neither edit nor removal.
    expect(await dialog.getByRole("button", { name: words.mail.action.server_edit }).count()).toBe(0);
    expect(await dialog.getByRole("button", { name: words.mail.action.server_remove }).count()).toBe(0);

    await dialog.getByRole("button", { name: words.mail.action.server_add }).click();
    await form.getByLabel(words.mail.label.server_host).fill(UNREACHED_HOST);
    await form.getByRole("button", { name: words.mail.action.server_test }).click();
    await form.getByRole("status").filter({ hasText: words.mail.status.server_unreached }).waitFor();
    await form.getByLabel(words.mail.label.server_host).fill(ownHost);
    await form.getByRole("button", { name: words.mail.action.server_test }).click();
    await form.getByRole("status").filter({ hasText: words.mail.status.server_reached }).waitFor();
    await keep(ownHost);
    await own.waitFor();

    await dialog.getByRole("tab", { name: words.mail.label.tab_accounts }).click();
    await dialog.getByLabel(words.mail.label.account_address).fill(address);
    await dialog.getByLabel(words.mail.label.account_name).fill("new");

    const outgoing = control(page, words.mail.label.outgoing_server);

    await choose(page, control(page, words.mail.label.incoming_server), openList(page).getByRole("option").filter({ hasText: ownHost }));
    // The outgoing server is made through the select's new-server entry, which chooses what it keeps.
    await choose(page, outgoing, openList(page).getByRole("option").filter({ hasText: words.mail.label.server_new }));
    await keep(smtpHost);
    await expect(outgoing.innerText()).resolves.toContain(smtpHost);
    await dialog.getByLabel(words.mail.account_field.password).fill("secret");
    await dialog.locator('button[type="submit"]').filter({ hasText: words.mail.action.account_add }).click();
    await saved(() => state.added.length === 1);

    const ownId = state.servers.find((one) => one.host === ownHost)!.id;
    const smtpId = state.servers.find((one) => one.host === smtpHost)!.id;

    expect(state.added[0]).toMatchObject({ kind: "imap-smtp", name: "new", address, incomingServer: ownId, outgoingServer: smtpId, secrets: { password: "secret" } });
    await dialog.waitFor({ state: "detached" });
    await page.waitForURL(/\/mail\/new\/inbox$/);

    await open();
    await dialog.getByRole("tab", { name: words.mail.label.tab_servers }).click();
    await own.getByRole("button", { name: words.mail.action.server_remove }).click();
    await own.getByRole("button", { name: words.mail.action.server_remove_confirm, exact: true }).click();
    await own.getByRole("alert").filter({ hasText: words.mail.error["server-in-use"] }).waitFor();
    expect(state.servers.some((one) => one.id === ownId)).toBe(true);
  });
}, drivingBound(1));

test("the toolbar's selects move and label the chosen mail", async () => {
  const state = standIn();

  await onScreen(state, WIDE, async (page) => {
    await rows(page).nth(1).locator('[role="checkbox"]').click();
    // The label list takes several picks, so it stays open until Esc.
    await control(page, words.mail.label.labels).click();
    await choice(page, "Work").click();
    await saved(() => conversation(state, "m2").labelIds.includes("work"));
    await page.keyboard.press("Escape");
    await openList(page).waitFor({ state: "detached" });

    await choose(page, control(page, words.mail.action.move), choice(page, "Projects"));
    await saved(() => conversation(state, "m2").folderName === "Projects");
  });
}, drivingBound(1));

test("rows dragged onto a folder move there and onto a label take it", async () => {
  const state = standIn();

  await onScreen(state, WIDE, async (page) => {
    await carry(page, rows(page).first(), navRow(page, "folder:Projects"));
    await saved(() => conversation(state, "m1").folderName === "Projects");
    await rows(page).nth(1).waitFor();

    await rows(page).nth(0).locator('[role="checkbox"]').click();
    await rows(page).nth(1).locator('[role="checkbox"]').click();
    await carry(page, rows(page).first(), navRow(page, "label:work"));
    await saved(() => ["m2", "m3"].every((id) => conversation(state, id).labelIds.includes("work")));
    expect(conversation(state, "m1").labelIds).toEqual([]);
  });
}, drivingBound(1));

test("a rule dragged or stepped to another place keeps it after a reload", async () => {
  const state = standIn();

  await onScreen(state, WIDE, async (page) => {
    const rules = page.locator("li[data-rule]");
    const order = () => state.rules.map((one) => one.id).join();
    const settings = async () => {
      await page.getByRole("button", { name: words.mail.action.settings, exact: true }).click();
      await rules.nth(2).waitFor();
    };

    await settings();
    await carry(page, rules.nth(0).locator(":scope > [aria-hidden=true]"), rules.nth(2), "lower");
    await saved(() => order() === "2,3,1");
    await page.waitForFunction(() => document.querySelector("li[data-rule]")?.textContent?.includes("beta") === true);
    await rules.nth(0).getByRole("button", { name: words.mail.action.move_down, exact: true }).click();
    await saved(() => order() === "3,2,1");

    await visit(page, null);
    await settings();
    expect(await rules.evaluateAll((all) => all.map((row) => ["alpha", "beta", "gamma"].find((word) => row.textContent?.includes(word))))).toEqual(["gamma", "beta", "alpha"]);
  });
}, drivingBound(2));

test("changed settings are asked about before they close, and stay as changed where they are kept open", async () => {
  await onScreen(standIn(), PHONE, async (page) => {
    await page.getByRole("button", { name: words.mail.label.role_inbox }).first().click();
    await page.getByRole("button", { name: words.mail.action.settings }).first().click();

    const changed = page.getByRole("dialog").last().getByRole("switch").first();
    const before = await changed.getAttribute("aria-checked");

    await changed.click();

    const dialogs = () => page.locator('[role="dialog"], [role="alertdialog"]').count();
    const standing = await dialogs();
    const until = (count: number) => page.waitForFunction((count) => document.querySelectorAll('[role="dialog"], [role="alertdialog"]').length === count, count, { timeout: 10_000 });

    await page.keyboard.press("Escape");
    await until(standing + 1);
    // Back on the question keeps the settings, with the change still standing.
    await page.goBack();
    await until(standing);
    expect(await changed.getAttribute("aria-checked")).not.toBe(before);
  });
}, drivingBound(1));

test("a recipient field makes addresses of what is typed, pasted or found, and Backspace takes one back", async () => {
  const state = standIn();

  state.known = [{ name: "Fay", address: "fay@example.com", usedCount: 3, lastUsedAt: 0, position: 1 }];

  await onScreen(state, WIDE, async (page) => {
    await page.getByRole("button", { name: words.mail.action.compose }).first().click();
    // The pointer leaves the compose button, so its tooltip does not open over what is driven next.
    await page.mouse.move(0, 0);

    const field = control(page, words.mail.label.to);
    const chips = () => page.locator("[data-address-chip]").evaluateAll((all) => all.map((one) => one.textContent?.trim() ?? ""));
    const typed: string[] = [];
    // Waited on until the chips read as typed, and held to it.
    const chipsAre = async () => {
      await page
        .waitForFunction((expected) => [...document.querySelectorAll("[data-address-chip]")].map((one) => one.textContent?.trim() ?? "").join(" ") === expected, typed.join(" "), { timeout: 10_000 })
        .catch(() => undefined);
      expect(await chips()).toEqual(typed);
    };

    // Ended by a comma and a semicolon on the closed field.
    await field.focus();
    await page.keyboard.type("ann@example.com,");
    await page.keyboard.type("bob@example.com;");
    typed.push("ann@example.com", "bob@example.com");
    await chipsAre();

    // Ended by Enter, and by a comma a phone's keyboard writes, naming no key as it writes it.
    await search(page).pressSequentially("cy@example.com");
    await page.keyboard.press("Enter");
    typed.push("cy@example.com");
    await chipsAre();
    await search(page).pressSequentially("hal@example.com");
    await page.keyboard.insertText(",");
    typed.push("hal@example.com");
    await chipsAre();

    // Left typed as the field is left.
    await search(page).pressSequentially("dee@example.com");
    await page.locator('[role="tooltip"]').first().waitFor({ state: "detached" });
    await page.keyboard.press("Escape");
    await openList(page).waitFor({ state: "detached" });
    typed.push("dee@example.com");
    await chipsAre();

    await field.click();
    await search(page).evaluate((input) => {
      const data = new DataTransfer();

      data.setData("text", "eve@example.com, gus@example.com");
      input.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
    });
    typed.push("eve@example.com", "gus@example.com");
    await chipsAre();

    await search(page).focus();
    await page.keyboard.press("Backspace");
    typed.pop();
    await chipsAre();

    await search(page).pressSequentially("fay");
    await choice(page, "Fay <fay@example.com>").click();
    typed.push("Fay <fay@example.com>");
    await chipsAre();
  });
}, drivingBound(1));

const QUOTED = pictureOf("image/png", btoa("picture bytes"));

// What a draft started as a reply holds, its quote showing the picture `shown` names.
function replying(shown: string, pictures: Draft["pictures"], missingPictures: string[]): Partial<Draft> {
  return {
    kind: "reply",
    to: [{ name: null, address: "sender-m1@example.com" }],
    subject: "Re: First note",
    body: `<div data-lead><p></p></div><p>-- </p><p>The signature</p><p>Someone wrote:</p><blockquote><p>The question</p><img src="cid:${shown}"></blockquote>`,
    pictures,
    missingPictures,
  };
}

// The reply to the first message opened, the page's clock in the test's hand; answers the place for the new text as
// soon as it is on the screen.
async function reply(page: Page): Promise<Locator> {
  await page.clock.install();
  await visit(page, "inbox");
  await rows(page).first().click();
  await page.locator(`button[aria-label="${words.mail.action.reply}"]`).first().click();

  const place = page.locator(".ProseMirror [data-lead] p").first();

  await place.waitFor();

  return place;
}

const sendButton = (page: Page) => page.getByRole("button", { name: words.mail.action.send, exact: true });

test("text written in a reply is saved in the place for it, the signature and the quoted picture under it", async () => {
  const state = standIn();

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);

  await onScreen(state, WIDE, async (page) => {
    const place = await reply(page);

    expect(await page.locator(".ProseMirror blockquote img").getAttribute("src")).toBe(`data:image/png;base64,${QUOTED.content}`);
    await place.click();
    await page.keyboard.press("Backspace");
    await page.keyboard.type("An answer");
    await page.keyboard.press("Escape");
    await saved(() => state.drafts[0]?.body.includes("An answer") === true);

    const [lead, below] = state.drafts[0]!.body.split("</div>");

    expect(lead).toMatch(/^<div data-lead=""><p[^>]*>An answer<\/p>$/);
    expect(below).toMatch(/The signature.*<blockquote>.*The question/);
    expect(below).toContain(`src="cid:${QUOTED.contentId}"`);
    expect(below).not.toContain("data:");
  });
}, drivingBound(2));

// The draft's picture gone from the service, its name left in the body.
function loseThePicture(state: StandIn): void {
  state.drafts[0]!.pictures = [];
  state.drafts[0]!.missingPictures = [QUOTED.contentId!];
}

// The draft's subject and body changed and a file attached by another client.
function changeElsewhere(state: StandIn, draft = state.drafts[0]!): void {
  draft.subject = "Another subject";
  draft.body = draft.body.replace("<p></p>", "<p>Written elsewhere</p>");
  draft.attachments = [{ partId: "2", name: "plan.txt", mediaType: "text/plain", size: 5 }];
}

// The one draft opened from the drafts folder.
async function openDraft(page: Page, state: StandIn): Promise<void> {
  state.messages.push({ ...conversation(state, "m1"), id: "m9", threadId: "thread-m9", folderName: "Drafts", internetMessageId: state.drafts[0]!.id });
  await navRow(page, "drafts").click();
  await rows(page).first().click();
  await sendButton(page).waitFor();
}

// How many of the saves asked carried a picture as its bytes.
const asBytes = (state: StandIn) => state.saves.filter((one) => one.body?.includes("data:")).length;

test("a picture taken off a draft elsewhere is saved again with its bytes before the mail goes", async () => {
  const state = standIn();
  let letGo = () => {};
  const held = new Promise<boolean>((resolve) => (letGo = () => resolve(true)));

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);
  state.saving = (patch) => (patch.body?.includes("data:") ? held : true);

  await onScreen(state, WIDE, async (page) => {
    const place = await reply(page);

    loseThePicture(state);
    await place.click();
    await page.keyboard.type("An answer");
    await page.clock.fastForward(4_000);
    await saved(() => asBytes(state) === 1);

    // Send is pressed while the save that brings the picture back is still under way.
    await sendButton(page).click();
    expect(state.sent).toEqual([]);
    letGo();
    await saved(() => state.sent.length === 1);

    expect(state.sent[0]!.body).toContain("An answer");
    expect(state.sent[0]!.pictures).toEqual([QUOTED]);
    expect(state.sent[0]!.missingPictures).toEqual([]);
    expect(state.saves.length).toBe(2);
  });
}, drivingBound(2));

test("no mail goes where the save that brings a picture back fails, though nothing was written", async () => {
  const state = standIn();

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);
  state.saving = (patch) => !patch.body?.includes("data:");

  await onScreen(state, WIDE, async (page) => {
    await reply(page);
    loseThePicture(state);
    await sendButton(page).click();
    await page.getByText(words.mail.error["upstream-failed"]).first().waitFor();
    expect(asBytes(state)).toBe(1);
    expect(state.sent).toEqual([]);

    state.saving = () => true;
    await sendButton(page).click();
    await saved(() => state.sent.length === 1);
    expect(state.sent[0]!.pictures).toEqual([QUOTED]);
  });
}, drivingBound(2));

// The composer open to writing again, the focus back in the body.
async function writingAgain(page: Page): Promise<void> {
  await page.waitForFunction(() => document.activeElement?.closest(".ProseMirror") !== null && document.activeElement?.closest("[inert]") === null, null, { polling: 20, timeout: 10_000 });
}

// The question asked before a mail goes without the pictures its draft lacks, answered.
async function answerWithout(page: Page, goes: boolean): Promise<void> {
  const question = page.getByRole("dialog", { name: words.mail.title.send_without_pictures.replace("{n}", "1") });

  await question.waitFor();
  if (goes) await question.getByRole("button", { name: words.mail.action.send, exact: true }).click();
  else await page.keyboard.press("Escape");
  await question.waitFor({ state: "hidden" });
}

test("a reply whose original never held a picture goes without it only once the person says so", async () => {
  const state = standIn();

  state.starting = replying("lost@example.com", [], ["lost@example.com"]);

  await onScreen(state, WIDE, async (page) => {
    await (await reply(page)).click();
    await page.keyboard.type("An answer");
    await page.getByText(words.mail.message.pictures_missing.replace("{n}", "1")).waitFor();
    await sendButton(page).click();
    await answerWithout(page, false);
    expect(state.sends).toEqual([]);

    // The question leaves the person where they were writing.
    await writingAgain(page);
    await page.keyboard.type(" and more");
    await sendButton(page).click();
    await answerWithout(page, true);
    await saved(() => state.sent.length === 1);

    expect(state.sent[0]!.body).toContain("An answer and more");
    expect(state.sends[0]!.agreed.acceptMissingPictures).toEqual(["lost@example.com"]);
    expect(state.saves.length).toBe(2);
  });
}, drivingBound(2));

test("a picture lost after the send is taken back, or while it waits, is asked about before the mail goes", async () => {
  const state = standIn();

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);
  state.undoSendMs = 60_000;

  await onScreen(state, WIDE, async (page) => {
    await reply(page);
    await sendButton(page).click();
    await saved(() => state.sends.length === 1);
    loseThePicture(state);
    await page.getByRole("button", { name: words.mail.action.cancel_send, exact: true }).click();
    await page.getByText(words.mail.message.pictures_missing.replace("{n}", "1")).waitFor();
    await sendButton(page).click();
    await answerWithout(page, false);
    expect(state.sends.map((one) => one.send.state)).toEqual(["cancelled"]);

    // The picture is back as the mail is sent, and lost again while it waits.
    state.drafts[0]!.pictures = [QUOTED];
    state.drafts[0]!.missingPictures = [];
    await page.goBack();
    await sendButton(page).waitFor({ state: "hidden" });
    await openDraft(page, state);
    await sendButton(page).click();
    await saved(() => state.sends.length === 2);
    loseThePicture(state);
    passUndoSpan(state);
    expect(state.sends[1]!.send.state).toBe("failed");
    await page.clock.fastForward(63_000);
    await page.getByRole("button", { name: words.mail.action.open_draft, exact: true }).click();
    await sendButton(page).waitFor();
    await sendButton(page).click();
    await answerWithout(page, true);
    await saved(() => state.sends.length === 3);
    passUndoSpan(state);

    expect(state.sent.map((one) => one.missingPictures)).toEqual([[QUOTED.contentId!]]);
    expect(state.saves).toEqual([]);
  });
}, drivingBound(3));

test("a draft changed elsewhere is not sent as it was, and the changed one opened goes with its file", async () => {
  const state = standIn();

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);

  await onScreen(state, WIDE, async (page) => {
    await reply(page);
    changeElsewhere(state);
    await sendButton(page).click();
    await page.getByText(words.mail.message.changed_elsewhere).waitFor();
    expect(await sendButton(page).isDisabled()).toBe(true);
    expect([state.saves.length, state.sends.length]).toEqual([0, 0]);

    await page.getByRole("button", { name: words.mail.action.open_changed, exact: true }).click();
    await page.getByText("plan.txt").waitFor();
    await sendButton(page).click();
    await saved(() => state.sent.length === 1);

    expect(state.sent[0]!.subject).toBe("Another subject");
    expect(state.sent[0]!.body).toContain("Written elsewhere");
    expect(state.sent[0]!.attachments.map((one) => one.name)).toEqual(["plan.txt"]);
    expect(state.sent[0]!.missingPictures).toEqual([]);
    expect(state.saves).toEqual([]);
  });
}, drivingBound(2));

// The draft changed by another client, noticed as Send is pressed, and that client's draft opened and open to writing.
async function openWhatChanged(page: Page, state: StandIn, subject: string): Promise<void> {
  changeElsewhere(state);
  state.drafts[0]!.subject = subject;
  await sendButton(page).click();
  await page.getByRole("button", { name: words.mail.action.open_changed, exact: true }).click();
  await page.waitForFunction(([label, value]) => document.querySelector("[inert] .ProseMirror") === null && document.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)?.value === value, [words.mail.label.subject, subject] as const, { polling: 20 });
}

test("text written the moment a draft is on the screen is saved once and goes with the mail, however late it is sent", async () => {
  const opened = standIn();
  const reopened = standIn();

  for (const state of [opened, reopened]) state.starting = replying(QUOTED.contentId!, [QUOTED], []);

  const writeAndSend = async (page: Page, state: StandIn) => {
    await page.keyboard.type("At once");
    await page.clock.fastForward(5_000);
    await saved(() => state.saves.length === 1);
    await sendButton(page).click();
    await saved(() => state.sent.length === 1);

    expect(state.sent[0]!.body).toContain("At once");
    expect(state.saves.length).toBe(1);
  };

  await onScreen(opened, WIDE, async (page) => {
    await (await reply(page)).click();
    await writeAndSend(page, opened);
  });

  await onScreen(reopened, WIDE, async (page) => {
    await reply(page);
    await openWhatChanged(page, reopened, "Another subject");
    await page.locator(".ProseMirror").focus();
    await writeAndSend(page, reopened);
    expect(reopened.sent[0]!.body).toContain("Written elsewhere");
  });
}, 2 * drivingBound(2));

test("whatever is changed the moment a changed draft is opened is saved, and closing at once saves it too", async () => {
  const state = standIn();

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);

  await onScreen(state, WIDE, async (page) => {
    const subject = page.getByRole("textbox", { name: words.mail.label.subject, exact: true });
    const editor = page.locator(".ProseMirror");
    const changes: Array<{ make: () => Promise<void>; kept: (draft: Draft) => boolean }> = [
      {
        make: () =>
          editor.evaluate((body) => {
            const data = new DataTransfer();

            data.setData("text/plain", "Pasted");
            body.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
          }),
        kept: (draft) => draft.body.includes("Pasted"),
      },
      { make: () => page.getByRole("button", { name: words.mail.action.remove_attachment }).click(), kept: (draft) => draft.attachments.length === 0 },
      { make: () => subject.fill("A subject of my own"), kept: (draft) => draft.subject === "A subject of my own" },
      {
        make: async () => {
          // No tooltip is left for Esc to close in the list's place.
          await page.mouse.move(0, 0);
          await control(page, words.mail.label.to).focus();
          await page.keyboard.type("ann@example.com,");
          await page.locator("[data-address-chip]").nth(1).waitFor();
          await page.locator('[role="tooltip"]').first().waitFor({ state: "detached" });
          await page.keyboard.press("Escape");
          await openList(page).waitFor({ state: "detached" });
        },
        kept: (draft) => draft.to.length === 2,
      },
    ];

    await reply(page);

    for (const [index, { make, kept }] of changes.entries()) {
      await openWhatChanged(page, state, `Another subject ${index}`);
      await make();
      await page.clock.fastForward(5_000);
      await saved(() => kept(state.drafts[0]!));
      expect(state.saves.length).toBe(index + 1);
      await page.getByText(words.mail.status.draft_saved).waitFor();
    }

    await openWhatChanged(page, state, "The last subject");
    await editor.focus();
    await page.keyboard.type("Before closing");
    await page.getByRole("button", { name: "common.action.close", exact: true }).last().click();
    await sendButton(page).waitFor({ state: "detached" });
    expect(state.drafts[0]!.body).toContain("Before closing");
  });
}, drivingBound(2));

test("writing not yet saved outlives a change elsewhere, and is sent with the file attached there", async () => {
  const state = standIn();

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);

  await onScreen(state, WIDE, async (page) => {
    await (await reply(page)).click();
    await page.keyboard.type("An answer");
    changeElsewhere(state);
    // Esc closes the large modal, never the docked panel, and here it closes neither.
    await page.getByRole("button", { name: words.mail.action.maximize, exact: true }).click();
    await page.keyboard.press("Escape");
    await page.getByText(words.mail.message.changed_elsewhere).waitFor();
    expect(await page.locator(".ProseMirror [data-lead]").textContent()).toContain("An answer");
    expect(state.drafts[0]!.body).toContain("Written elsewhere");

    // Opening the changed draft asks first, and Esc keeps the writing.
    await page.getByRole("button", { name: words.mail.action.open_changed, exact: true }).click();
    // The question's words are the layer's, which stand here as their key.
    const question = page.getByRole("dialog", { name: "common.title.discard_changes" });

    await question.waitFor();
    await page.keyboard.press("Escape");
    await question.waitFor({ state: "hidden" });

    await page.getByRole("button", { name: words.mail.action.keep_written, exact: true }).click();
    await page.getByText("plan.txt").waitFor();
    await page.getByText(words.mail.message.changed_elsewhere).waitFor({ state: "hidden" });
    expect(state.sends).toEqual([]);
    await sendButton(page).click();
    await saved(() => state.sent.length === 1);

    expect(state.sent[0]!.subject).toBe("Re: First note");
    expect(state.sent[0]!.body).toContain("An answer");
    expect(state.sent[0]!.body).not.toContain("Written elsewhere");
    expect(state.sent[0]!.attachments.map((one) => one.name)).toEqual(["plan.txt"]);
    expect(state.sent[0]!.pictures).toEqual([QUOTED]);
  });
}, drivingBound(2));

test("a phone's drawer dragged shut comes back where a change elsewhere keeps the writing from being saved", async () => {
  const state = standIn();

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);

  await onScreen(state, PHONE, async (page) => {
    await (await reply(page)).click();
    await page.keyboard.type("An answer");
    changeElsewhere(state);

    const grabber = page.locator("[data-vaul-handle]");
    const place = await grabber.boundingBox();

    await carry(page, grabber, sendButton(page));
    await page.getByText(words.mail.message.changed_elsewhere).waitFor();
    // Past the drawer's own leaving, which would have it off the page by now.
    await page.clock.fastForward(2_000);
    await page.getByRole("button", { name: words.mail.action.keep_written, exact: true }).click();
    await page.getByText("plan.txt").waitFor();
    expect(await page.locator(".ProseMirror [data-lead]").textContent()).toContain("An answer");
    expect(await grabber.boundingBox()).toEqual(place);

    // With nothing left to keep it, the same drag closes it.
    await carry(page, grabber, sendButton(page));
    await sendButton(page).waitFor({ state: "detached" });
    expect(state.drafts[0]!.body).toContain("An answer");
  });
}, drivingBound(2));

test("nothing is written while the mail goes, the composer closes or the draft is read again, and the writing goes on after", async () => {
  const state = standIn();
  let end = (_: boolean) => {};
  let reached = false;
  const hold = () => {
    reached = true;

    return new Promise<boolean>((resolve) => (end = resolve));
  };

  state.moves = true;
  state.starting = replying(QUOTED.contentId!, [QUOTED], []);

  await onScreen(state, WIDE, async (page) => {
    const lead = page.locator(".ProseMirror [data-lead]");
    const failed = page.getByRole("alert").filter({ hasText: words.mail.error["upstream-failed"] });
    // Keys that would answer the conversation, delete it or leave it were they the page's.
    const typeWhileHeld = async () => {
      const address = page.url();

      await saved(() => reached);
      reached = false;
      await page.locator("[inert] .ProseMirror").waitFor();
      await page.keyboard.type("r#jx");
      expect(page.url()).toBe(address);
    };
    const reads = async (text: string) => {
      await writingAgain(page);
      await page.keyboard.type(text.at(-1)!);
      expect(await lead.textContent()).toBe(text);
    };

    await (await reply(page)).click();
    await page.keyboard.type("a");

    // A send refused, and one the service never answers.
    state.answering = hold;
    await sendButton(page).click();
    await typeWhileHeld();
    end(false);
    await failed.waitFor();
    await reads("ab");
    await sendButton(page).click();
    await typeWhileHeld();
    await page.clock.fastForward(61_000);
    await page.getByRole("alert").filter({ hasText: words.mail.error.send_unanswered }).waitFor();
    await reads("abc");
    end(false);

    // A close whose save is refused, and one whose save is never answered.
    for (const [ended, text] of [["refused", "abcd"], ["unanswered", "abcde"]] as const) {
      state.saving = hold;
      await page.getByRole("button", { name: "common.action.close", exact: true }).last().click();
      await typeWhileHeld();
      if (ended === "refused") end(false);
      else await page.clock.fastForward(61_000);
      await page.getByRole("alert").filter({ hasText: ended === "refused" ? words.mail.error["upstream-failed"] : words.mail.error.draft_failed }).waitFor();
      await reads(text);
      end(false);
    }

    // The changed draft read again, refused, never answered and at last answered.
    state.saving = () => true;
    await page.clock.fastForward(4_000);
    await saved(() => state.drafts[0]!.body.includes("abcde"));
    changeElsewhere(state);
    state.drafts[0]!.body = state.drafts[0]!.body.replace("abcde", "Written elsewhere");
    state.answering = () => true;
    await sendButton(page).click();

    const openChanged = page.getByRole("button", { name: words.mail.action.open_changed, exact: true });

    await openChanged.waitFor();
    state.answering = hold;
    await openChanged.click();
    await typeWhileHeld();
    end(false);
    await failed.waitFor();
    await writingAgain(page);
    await openChanged.click();
    await typeWhileHeld();
    await page.clock.fastForward(61_000);
    await page.getByRole("alert").filter({ hasText: words.mail.error.draft_open_failed }).waitFor();
    await writingAgain(page);
    end(false);
    await openChanged.click();
    await typeWhileHeld();
    end(true);
    await openChanged.waitFor({ state: "hidden" });
    await writingAgain(page);
    expect(await lead.textContent()).toBe("Written elsewhere");

    expect(state.drafts.length).toBe(1);
    expect(state.sends).toEqual([]);
    expect(conversation(state, "m1").folderName).toBe("INBOX");
  });
}, drivingBound(2));

// The next answer kept back until `end` says whether it comes, `reached` told once it is asked for.
function heldAnswer() {
  let end = (_: boolean) => {};
  let reached = false;

  return {
    hold: () => {
      reached = true;

      return new Promise<boolean>((resolve) => (end = resolve));
    },
    reached: async () => {
      await saved(() => reached);
      reached = false;
    },
    end: (comes: boolean) => end(comes),
  };
}

const closeButton = (page: Page) => page.getByRole("button", { name: "common.action.close", exact: true }).last();

test("a draft read late takes no place from what is being written, which is saved first or stays", async () => {
  const state = standIn();
  const late = heldAnswer();

  await onScreen(state, WIDE, async (page) => {
    const subject = page.getByRole("textbox", { name: words.mail.label.subject, exact: true });
    const answer = page.locator(`button[aria-label="${words.mail.action.reply}"]`).first();
    // A reply whose draft is read late, and a new message opened and written in before it comes.
    const composeMeanwhile = async (text: string) => {
      state.starting = replying(QUOTED.contentId!, [QUOTED], []);
      state.answering = late.hold;
      await answer.click();
      await late.reached();
      state.starting = {};
      state.answering = () => true;
      await page.locator(`button[aria-label="${words.mail.action.compose}"]:visible`).first().click();
      await subject.fill(text);
    };

    await page.clock.install();
    await visit(page, "inbox");
    await rows(page).first().click();
    await composeMeanwhile("Written meanwhile");
    late.end(true);
    await saved(() => state.drafts[1]!.subject === "Written meanwhile");
    await page.locator(".ProseMirror [data-lead]").waitFor();
    expect(await subject.inputValue()).toBe("Re: First note");
    await writingAgain(page);
    await closeButton(page).click();
    await sendButton(page).waitFor({ state: "detached" });

    await composeMeanwhile("Not saved");
    state.saving = () => false;
    late.end(true);
    await page.getByRole("alert").filter({ hasText: words.mail.error["upstream-failed"] }).waitFor();
    expect(await subject.inputValue()).toBe("Not saved");
  });
}, drivingBound(2));

// A draft pressed twice in the drafts before its first answer comes, that answer let through and written into, then
// handed to `drive` with the second answer, which holds the draft as it stood before the writing.
async function openedTwice(drive: (page: Page, state: StandIn, second: () => Promise<void>) => Promise<void>): Promise<void> {
  const state = standIn();
  const reads: Array<() => void> = [];

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);
  Object.assign(conversation(state, "m1"), { folderName: "Drafts", internetMessageId: "d1" });

  await onScreen(state, WIDE, async (page) => {
    await page.locator(`button[aria-label="${words.mail.action.compose}"]:visible`).first().click();
    await sendButton(page).waitFor();
    await page.clock.install();
    await visit(page, "drafts");
    state.answering = () => new Promise((resolve) => reads.push(() => resolve(true)));

    for (const asked of [1, 2]) {
      await rows(page).first().click();
      await saved(() => reads.length === asked);
    }

    state.answering = () => true;
    reads[0]!();
    await page.locator(".ProseMirror [data-lead] p").first().click();
    await page.keyboard.type("Written");
    await drive(page, state, async () => {
      const answered = page.waitForResponse((one) => one.request().method() === "GET" && one.url().includes("/drafts/d1"));

      reads[1]!();
      await answered;
    });
  });
}

test("a draft opened twice keeps what is being written in it as the second answer comes", async () => {
  await openedTwice(async (page, state, second) => {
    await second();
    await page.keyboard.type(" on");
    expect(await page.locator(".ProseMirror [data-lead]").textContent()).toBe("Written on");
    await page.clock.fastForward(4_000);
    await saved(() => state.drafts[0]!.body.includes("Written on"));
    expect(await page.getByText(words.mail.message.changed_elsewhere).count()).toBe(0);
  });
}, drivingBound(2));

test("a draft opened twice and closed since opens again with what was written in it", async () => {
  await openedTwice(async (page, state, second) => {
    const lead = page.locator(".ProseMirror [data-lead]");

    await closeButton(page).click();
    await sendButton(page).waitFor({ state: "detached" });
    await second();
    await lead.waitFor();
    expect(await lead.textContent()).toBe("Written");
    await lead.locator("p").first().click();
    await page.keyboard.press("End");
    await page.keyboard.type(" on");
    await page.clock.fastForward(4_000);
    await saved(() => state.drafts[0]!.body.includes("Written on"));
  });
}, drivingBound(2));

test("a draft read late leaves the focus to a person searching, and takes it from the composer it replaces", async () => {
  const state = standIn();
  const late = heldAnswer();

  await onScreen(state, WIDE, async (page) => {
    const lead = page.locator(".ProseMirror [data-lead]");
    const find = page.getByRole("textbox", { name: words.mail.placeholder.search, exact: true });
    const composeMeanwhile = async () => {
      state.starting = replying(QUOTED.contentId!, [QUOTED], []);
      state.answering = late.hold;
      await page.locator(`button[aria-label="${words.mail.action.reply}"]`).first().click();
      await late.reached();
      state.starting = {};
      state.answering = () => true;
      await page.locator(`button[aria-label="${words.mail.action.compose}"]:visible`).first().click();
      await sendButton(page).waitFor();
    };

    await page.clock.install();
    await visit(page, "inbox");
    await rows(page).first().click();
    await composeMeanwhile();
    await find.click();
    await page.keyboard.type("fir");
    late.end(true);
    await lead.waitFor();
    await page.clock.runFor(1_000);
    await page.keyboard.type("st");
    expect(await find.inputValue()).toBe("first");
    expect(await lead.textContent()).toBe("");
    await closeButton(page).click();
    await sendButton(page).waitFor({ state: "detached" });

    // The large modal is still on its way out as the draft that replaces it is drawn.
    await composeMeanwhile();
    await page.getByRole("button", { name: words.mail.action.maximize, exact: true }).click();
    await page.locator('[role="dialog"] .ProseMirror').click();
    late.end(true);
    await lead.waitFor();
    await writingAgain(page);
  });
}, drivingBound(2));

test("no mail is sent before every file begun is attached or refused", async () => {
  const state = standIn();
  const files: Array<(comes: boolean) => void> = [];

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);
  state.answering = (call) => (call === "attach" ? new Promise((resolve) => files.push(resolve)) : true);

  await onScreen(state, WIDE, async (page) => {
    const pick = (name: string) => page.locator('input[type="file"][multiple]').setInputFiles({ name, mimeType: "text/plain", buffer: Buffer.from("hello") });

    await reply(page);
    await pick("first.txt");
    await pick("second.txt");
    await saved(() => files.length === 1);
    files.shift()!(true);
    await saved(() => files.length === 1);
    await page.getByText("first.txt").waitFor();
    expect(await sendButton(page).isDisabled()).toBe(true);

    files.shift()!(false);
    await page.getByRole("alert").filter({ hasText: words.mail.error["upstream-failed"] }).waitFor();
    expect(await sendButton(page).isEnabled()).toBe(true);
    expect(state.sends).toEqual([]);
  });
}, drivingBound(2));

test("a composer closed while its mail or its file is on the way stays where that fails, and says why", async () => {
  const state = standIn();
  const held = heldAnswer();

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);

  await onScreen(state, WIDE, async (page) => {
    const failed = page.getByRole("alert").filter({ hasText: words.mail.error["upstream-failed"] });
    const closeAndFail = async () => {
      await held.reached();
      await closeButton(page).click();
      held.end(false);
      await writingAgain(page);
      expect(await failed.isVisible()).toBe(true);
    };

    await (await reply(page)).click();
    state.answering = held.hold;
    await sendButton(page).click();
    await closeAndFail();

    await page.locator('input[type="file"][multiple]').setInputFiles({ name: "notes.txt", mimeType: "text/plain", buffer: Buffer.from("hello") });
    await closeAndFail();

    // The send's own save refused, and the one the close makes after it taken.
    await page.keyboard.type("An answer");
    state.saving = held.hold;
    await sendButton(page).click();
    await held.reached();
    await closeButton(page).click();
    state.saving = () => true;
    held.end(false);
    await saved(() => state.drafts[0]!.body.includes("An answer"));
    await writingAgain(page);
    expect(await failed.isVisible()).toBe(true);
    expect(state.sends).toEqual([]);

    await closeButton(page).click();
    await sendButton(page).waitFor({ state: "detached" });
  });
}, drivingBound(2));

test("no mail is sent while its account is being changed, and none goes by itself where that fails", async () => {
  const state = standIn();
  const held = heldAnswer();
  const second = { ...state.accounts[0]!, name: "second", address: "second@example.com", position: 2 };

  state.accounts.push(second);
  state.starting = replying(QUOTED.contentId!, [QUOTED], []);

  await onScreen(state, WIDE, async (page) => {
    const change = () => choose(page, control(page, words.mail.label.sender), choice(page, second.address));

    await reply(page);
    state.answering = held.hold;
    await change();
    await held.reached();
    expect(await sendButton(page).isDisabled()).toBe(true);
    held.end(false);
    await page.getByRole("alert").filter({ hasText: words.mail.error["upstream-failed"] }).waitFor();
    expect(await sendButton(page).isEnabled()).toBe(true);
    expect(state.sends).toEqual([]);

    state.answering = () => true;
    await change();
    await saved(() => state.drafts.some((one) => one.accountName === second.name) && state.drafts.length === 1);
    await sendButton(page).click();
    await saved(() => state.sent.length === 1);
    expect(state.sent[0]!.accountName).toBe(second.name);
  });
}, drivingBound(2));

test("writing that can be neither saved nor thrown away with its draft goes only once the person says so", async () => {
  const state = standIn();

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);
  state.saving = () => false;
  state.answering = (call) => call !== "discard";

  await onScreen(state, WIDE, async (page) => {
    const lead = page.locator(".ProseMirror [data-lead]");
    const discard = page.getByRole("button", { name: words.mail.action.discard_draft, exact: true });
    const question = page.getByRole("dialog", { name: words.mail.title.close_unsaved });

    await (await reply(page)).click();
    await page.keyboard.type("An answer");
    await page.getByRole("button", { name: "common.action.close", exact: true }).last().click();
    await page.getByRole("alert").filter({ hasText: words.mail.error["upstream-failed"] }).waitFor();
    expect(await lead.textContent()).toBe("An answer");

    await discard.click();
    await question.getByText(words.mail.message.close_unsaved).waitFor();
    await page.keyboard.press("Escape");
    await question.waitFor({ state: "hidden" });
    await writingAgain(page);
    await page.keyboard.type(" kept");
    expect(await lead.textContent()).toBe("An answer kept");

    await discard.click();
    await question.getByRole("button", { name: words.mail.action.close_unsaved, exact: true }).click();
    await sendButton(page).waitFor({ state: "detached" });
    expect(state.drafts.length).toBe(1);
    expect(state.drafts[0]!.body).not.toContain("An answer");
  });
}, drivingBound(2));

test("a phone's composer over a draft deleted elsewhere keeps the writing as it is dragged shut, and is discarded", async () => {
  const state = standIn();

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);

  await onScreen(state, PHONE, async (page) => {
    await (await reply(page)).click();
    await page.keyboard.type("An answer");
    state.drafts = [];
    await carry(page, page.locator("[data-vaul-handle]"), sendButton(page));
    await page.getByRole("alert").filter({ hasText: words.mail.error["not-found"] }).waitFor();
    // Past the drawer's own leaving, which would have it off the page by now.
    await page.clock.fastForward(2_000);
    expect(await page.locator(".ProseMirror [data-lead]").textContent()).toBe("An answer");
    await writingAgain(page);

    await page.getByRole("button", { name: words.mail.action.discard_draft, exact: true }).click();
    await sendButton(page).waitFor({ state: "detached" });
  });
}, drivingBound(2));

test("a read receipt asked for elsewhere stands after a save here, and shows here", async () => {
  const state = standIn();

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);

  await onScreen(state, WIDE, async (page) => {
    await (await reply(page)).click();
    state.drafts[0]!.receiptRequested = true;
    await page.keyboard.type("An answer");
    await page.clock.fastForward(4_000);
    await saved(() => state.drafts[0]!.body.includes("An answer"));
    await page.getByRole("button", { name: words.mail.action.receipt_off, exact: true }).waitFor();
    expect(state.drafts[0]!.receiptRequested).toBe(true);
  });
}, drivingBound(2));

test("a send taken back while another composer has to stay open says where its draft is", async () => {
  const state = standIn();

  state.starting = replying(QUOTED.contentId!, [QUOTED], []);
  state.undoSendMs = 60_000;

  await onScreen(state, WIDE, async (page) => {
    const answer = page.locator(`button[aria-label="${words.mail.action.reply}"]`).first();

    await reply(page);
    await sendButton(page).click();
    await sendButton(page).waitFor({ state: "detached" });
    await answer.click();
    await page.locator(".ProseMirror [data-lead] p").first().click();
    await page.keyboard.type("Another answer");
    changeElsewhere(state, state.drafts[1]!);
    await page.getByRole("button", { name: words.mail.action.cancel_send, exact: true }).click();
    await page.getByText(words.mail.message.draft_not_opened).first().waitFor();

    expect(state.sends.map((one) => one.send.state)).toEqual(["cancelled"]);
    expect(await page.locator(".ProseMirror [data-lead]").textContent()).toBe("Another answer");
  });
}, drivingBound(2));

test("a mail nobody else touched goes at one press, saved only where something was written", async () => {
  const untouched = standIn();
  const written = standIn();

  untouched.starting = replying(QUOTED.contentId!, [QUOTED], []);
  written.starting = replying(QUOTED.contentId!, [QUOTED], []);

  await onScreen(untouched, WIDE, async (page) => {
    await reply(page);
    // The large modal draws the editor anew.
    await page.getByRole("button", { name: words.mail.action.maximize, exact: true }).click();
    await page.locator('[role="dialog"] .ProseMirror [data-lead]').waitFor();
    await page.clock.fastForward(5_000);
    await sendButton(page).click();
    await saved(() => untouched.sent.length === 1);

    expect(untouched.saves).toEqual([]);
  });

  await onScreen(written, WIDE, async (page) => {
    await (await reply(page)).click();
    await page.keyboard.type("An answer");
    await page.clock.fastForward(4_000);
    await saved(() => written.saves.length === 1);
    await page.keyboard.type(" and more");
    await sendButton(page).click();
    await saved(() => written.sent.length === 1);

    expect(written.sent[0]!.body).toContain("An answer and more");
    expect(written.saves.length).toBe(2);
    expect(asBytes(written)).toBe(0);
  });
}, 2 * drivingBound(2));

test("an account that moves no mail has none moved by the `#` key or by a row dragged onto a folder", async () => {
  const state = standIn();

  state.moves = false;
  state.roles = ["inbox", "drafts"];
  state.folders = [];

  await onScreen(state, WIDE, async (page) => {
    await rows(page).first().locator('[role="checkbox"]').click();
    // Keys are handled in the order pressed, so the star the last one sets is saved after anything `#` did.
    await page.locator("body").press("#");
    await page.locator("body").press("j");
    await page.locator("body").press("s");
    await saved(() => state.messages.some((one) => one.flags.includes("\\Flagged")));

    // The label takes the second drag; by then the one let go over the drafts has done whatever it would.
    await carry(page, rows(page).first(), navRow(page, "drafts"));
    await carry(page, rows(page).first(), navRow(page, "label:work"));
    await saved(() => conversation(state, "m1").labelIds.includes("work"));

    expect(state.messages.map((one) => one.folderName)).toEqual(["INBOX", "INBOX", "INBOX"]);
  });
}, drivingBound(1));

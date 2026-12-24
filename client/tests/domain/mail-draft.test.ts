// What another client changed of a draft the composer holds (docs/mail.md, 「Writing」): a change it does not see is
// written over, and an attachment it miscounts is lost.

import { expect, test } from "bun:test";

import { changedParts, receiptWritten, stillAsked, stillShown } from "../../app/domain/mail-draft";

import type { DraftPart } from "../../app/domain/mail-draft";
import type { Draft } from "../../shared/mail";

const file = (partId: string, name = "notes.txt", size = 13) => ({ partId, name, mediaType: "text/plain", size });
const seen: Draft = {
  id: "d1",
  accountName: "box",
  kind: "reply",
  from: { name: null, address: "box@example.com" },
  to: [{ name: null, address: "eve@example.com" }],
  cc: [],
  bcc: [],
  references: [],
  subject: "Re: First note",
  body: '<p>An answer</p><img src="cid:picture.1">',
  attachments: [file("3")],
  pictures: [{ contentId: "picture.1", content: "Zmlyc3Q=", name: "image1.png", mediaType: "image/png", size: 5 }],
  missingPictures: [],
  receiptRequested: false,
  changedAt: 1,
  revision: "a",
};

test("a draft that lost its pictures alone, its files numbered anew, is what the person wrote", () => {
  expect(changedParts(seen, { ...seen, pictures: [], missingPictures: ["picture.1"], attachments: [file("2")], changedAt: 2, revision: "b" })).toEqual([]);
});

test("each part another client changed is named", () => {
  const changes: Array<[Partial<Draft>, DraftPart]> = [
    [{ bcc: [{ name: null, address: "gus@example.com" }] }, "recipients"],
    [{ subject: "Another" }, "subject"],
    [{ body: "<p>Another</p>" }, "body"],
    [{ attachments: [file("3"), file("4", "plan.txt")] }, "attachments"],
    [{ attachments: [file("3", "notes.txt", 14)] }, "attachments"],
  ];

  for (const [change, part] of changes) {
    expect(changedParts(seen, { ...seen, ...change })).toEqual([part]);
  }
  expect(changedParts(seen, { ...seen, subject: "Another", attachments: [] })).toEqual(["subject", "attachments"]);
});

test("a file replaced by one of the same name, type and size is a change of the attachments", () => {
  const read = { ...seen, revision: "1a.2b.3c.4d" };

  expect(changedParts(read, { ...read, revision: "1a.2b.3c.5e" })).toEqual(["attachments"]);
  expect(changedParts(read, { ...read, pictures: [], attachments: [file("2")], revision: "1a.2b.9f.4d" })).toEqual([]);
});

test("a save writes the read-receipt switch only where the person turned it", () => {
  expect(receiptWritten(false, false)).toBeUndefined();
  expect(receiptWritten(true, true)).toBeUndefined();
  expect(receiptWritten(true, false)).toBe(true);
  expect(receiptWritten(false, true)).toBe(false);
});

test("the switch takes what another client set, unless the person turned it since", () => {
  expect(stillAsked(false, false, true)).toBe(true);
  expect(stillAsked(true, true, false)).toBe(false);
  expect(stillAsked(true, false, false)).toBe(true);
  expect(stillAsked(false, true, true)).toBe(false);
});

test("an answer's files stay but for the one taken off the screen meanwhile", () => {
  const before = [file("2", "a.txt"), file("3", "b.txt")];
  const now = [file("4", "a.txt"), file("5", "b.txt"), file("6", "c.txt")];

  expect(stillShown(before, before, now)).toEqual(now);
  expect(stillShown([before[1]!], before, now)).toEqual([now[1]!, now[2]!]);
});

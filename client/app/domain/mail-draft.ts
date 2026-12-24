import type { Draft } from "../../shared/mail";

// Two answers of the service about one draft, held against each other (docs/mail.md, 「Writing」): what another client
// changed between them, and what of the later one the composer takes on.

export type DraftPart = "recipients" | "subject" | "body" | "attachments";

type Attachments = Draft["attachments"];

// The place of the attachments' digest in a revision (docs/api.md, 「Writing」).
const FILES_DIGEST = 3;

const HELD: Record<DraftPart, (draft: Draft) => unknown> = {
  recipients: ({ to, cc, bcc }) => [to, cc, bcc].map((list) => list.map((one) => [one.name ?? null, one.address])),
  subject: ({ subject }) => subject,
  body: ({ body }) => body,
  attachments: ({ attachments, revision }) => [attachments.map((one) => [one.name, one.mediaType, one.size]), revision?.split(".")[FILES_DIGEST]],
};

// The parts that differ. None does where only the pictures the body names came or went.
export function changedParts(seen: Draft, now: Draft): DraftPart[] {
  return (Object.keys(HELD) as DraftPart[]).filter((part) => JSON.stringify(HELD[part](seen)) !== JSON.stringify(HELD[part](now)));
}

// The attachments of a later answer without those taken off the screen since `before`, whose places they keep; one
// past those places was added since.
export function stillShown(shown: Attachments, before: Attachments, now: Attachments): Attachments {
  return now.filter((_, at) => before[at] === undefined || shown.some((one) => one.partId === before[at]!.partId));
}

// The read-receipt switch as a save writes it: nothing where it stands as last read, since a revision does not stand
// for it and a save would undo unseen what another client set.
export function receiptWritten(shown: boolean, seen: boolean): boolean | undefined {
  return shown === seen ? undefined : shown;
}

// The switch after a later answer: the answer's, unless the person turned it since it showed `before`.
export function stillAsked(shown: boolean, before: boolean, now: boolean): boolean {
  return shown === before ? now : shown;
}

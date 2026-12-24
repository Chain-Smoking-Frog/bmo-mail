import type { Draft } from "../../shared/mail";

// Two answers of the service about one draft, held against each other (docs/mail.md, 「Writing」): what another client
// changed between them, and which of the later one's attachments the composer still shows.

export type DraftPart = "recipients" | "subject" | "body" | "attachments";

type Attachments = Draft["attachments"];

const HELD: Record<DraftPart, (draft: Draft) => unknown> = {
  recipients: ({ to, cc, bcc }) => [to, cc, bcc].map((list) => list.map((one) => [one.name ?? null, one.address])),
  subject: ({ subject }) => subject,
  body: ({ body }) => body,
  attachments: ({ attachments }) => attachments.map((one) => [one.name, one.mediaType, one.size]),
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

import type { Draft, DraftPatch } from "../../shared/mail";

// The pictures of a draft's body (docs/mail.md, 「Writing」): the service names each by `cid:` and lists its bytes
// beside the body, and the editor holds each as its own bytes, so one undone back or pasted into another draft is
// never a name without a picture.

type Pictures = Draft["pictures"];

function dataAddress(picture: Pictures[number]): string {
  return `data:${picture.mediaType};base64,${picture.content}`;
}

// The body with each picture it names by `cid:` shown as its bytes, where the draft's answer brought them.
export function withPictureData(body: string, pictures: Pictures): string {
  const shown = new Map(pictures.filter((one) => one.contentId && one.content).map((one) => [`cid:${one.contentId}`, dataAddress(one)]));

  return body.replace(/src="(cid:[^"]*)"/g, (whole, address: string) => (shown.has(address) ? `src="${shown.get(address)}"` : whole));
}

// The way back: each picture the service still holds is named again, and any other goes as its bytes.
export function withPictureNames(body: string, pictures: Pictures): string {
  const named = new Map(pictures.filter((one) => one.contentId && one.content).map((one) => [dataAddress(one), `cid:${one.contentId}`]));

  return body.replace(/src="(data:[^"]*)"/g, (whole, address: string) => (named.has(address) ? `src="${named.get(address)}"` : whole));
}

// Whether the editor's body shows a picture it holds the bytes of.
export function showsPicture(body: string): boolean {
  return /src="data:image\//.test(body);
}

// Those of `held` a draft's answer still holds.
export function stillHeld(held: Pictures, saved: Draft): Pictures {
  return held.filter((one) => saved.pictures.some((kept) => kept.contentId === one.contentId));
}

// Whether a draft's answer lacks a picture the editor shows and holds the bytes of.
export function lacksShown(held: Pictures, saved: Draft): boolean {
  return held.some((one) => one.contentId && one.content && saved.missingPictures.includes(one.contentId));
}

// One save of a draft, `held` the pictures of its last answer, each named where the editor shows it. Where the
// draft has lost one of them since, it is saved once more with every picture as its bytes, which leaves none to
// lose, and with the attachments as the first save left them. `stands` is told each answer.
export async function savePictured(save: (patch: DraftPatch) => Promise<Draft>, patch: DraftPatch, held: Pictures, stands: (saved: Draft) => void): Promise<void> {
  const saved = await save({ ...patch, body: withPictureNames(patch.body ?? "", held) });

  stands(saved);

  if (lacksShown(held, saved)) stands(await save({ ...patch, attachments: saved.attachments }));
}

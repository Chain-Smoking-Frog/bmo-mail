import type { Draft } from "../../shared/mail";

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

// Those of `held` a draft's answer still holds.
export function stillHeld(held: Pictures, saved: Draft): Pictures {
  return held.filter((one) => saved.pictures.some((kept) => kept.contentId === one.contentId));
}

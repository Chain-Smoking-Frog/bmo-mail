// A draft's pictures between the service's names and the editor's bytes (docs/mail.md, 「Writing」): a picture lost
// on the way is lost from the mail that goes out.

import { expect, test } from "bun:test";

import { savePictured, withPictureData, withPictureNames } from "../../app/domain/mail-pictures";

import type { Draft, DraftPatch } from "../../shared/mail";

const picture = (contentId: string | null, content: string | null) => ({ contentId, content, name: "image1.png", mediaType: "image/png", size: 13 });
const held = [picture("picture.1", "Zmlyc3Q="), picture("picture.2", "c2Vjb25k")];

test("a body whose pictures are shown and named again is the body it was", () => {
  const body = '<p>cid:picture.1</p><img src="cid:picture.1"><img src="cid:picture.2" alt="b"><img src="cid:picture.1"><img src="cid:lost">';
  const shown = withPictureData(body, held);

  expect(shown).toBe('<p>cid:picture.1</p><img src="data:image/png;base64,Zmlyc3Q="><img src="data:image/png;base64,c2Vjb25k" alt="b"><img src="data:image/png;base64,Zmlyc3Q="><img src="cid:lost">');
  expect(withPictureNames(shown, held)).toBe(body);
});

test("a picture the service does not hold goes as its bytes", () => {
  const body = '<img src="data:image/png;base64,Zmlyc3Q="><img src="data:image/png;base64,bmV3">';

  expect(withPictureNames(body, [held[1]!, picture(null, null)])).toBe(body);
});

// A draft that no longer holds the pictures of `gone`: every save it is asked, its attachment another part after each.
function draftWithout(gone: string[]) {
  const saves: DraftPatch[] = [];
  const save = (patch: DraftPatch) => {
    const missingPictures = gone.filter((name) => patch.body?.includes(`cid:${name}`));

    saves.push(patch);

    return Promise.resolve({ missingPictures, attachments: [attachment(`${saves.length + 1}`)] } as Draft);
  };

  return { saves, save };
}

const attachment = (partId: string) => ({ partId, name: "notes.txt", mediaType: "text/plain", size: 13 });

test("a picture the draft no longer holds is saved once more as its bytes, with the attachments as they then stand", async () => {
  const { saves, save } = draftWithout(["picture.1"]);
  const body = '<img src="data:image/png;base64,Zmlyc3Q="><img src="data:image/png;base64,c2Vjb25k">';
  const stood: string[] = [];

  await savePictured(save, { body, attachments: [attachment("1")] }, held, (saved) => stood.push(saved.attachments[0]!.partId));

  expect(saves.map((one) => one.body)).toEqual(['<img src="cid:picture.1"><img src="cid:picture.2">', body]);
  expect(saves[1]!.attachments).toEqual([attachment("2")]);
  expect(stood).toEqual(["2", "3"]);
});

test("a name the editor holds no picture for is saved once", async () => {
  const { saves, save } = draftWithout(["lost"]);

  await savePictured(save, { body: '<img src="cid:lost"><img src="data:image/png;base64,Zmlyc3Q=">' }, held, () => undefined);

  expect(saves.length).toBe(1);
});

// A draft's pictures between the service's names and the editor's bytes (docs/mail.md, 「Writing」): a picture lost
// on the way is lost from the mail that goes out.

import { expect, test } from "bun:test";

import { withPictureData, withPictureNames } from "../../app/domain/mail-pictures";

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

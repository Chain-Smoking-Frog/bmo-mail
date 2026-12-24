//! The pictures a message's markup shows (`docs/mail.md`, 「Writing」): the markup names each by `cid:` alone, and
//! its bytes stand once in a list beside it, however often it is shown.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use lol_html::{RewriteStrSettings, element, rewrite_str};
use percent_encoding::percent_decode_str;
use regex::Regex;
use ring::digest::{Context, SHA256};

use crate::mail::{MailMessage, MailPart, OpenedPart, Picture};

/// How many bytes of its SHA-256 a picture is named by.
const NAMED_BY: usize = 16;
/// The right side of every picture's content id: a name reserved never to resolve, so it tells of no server.
const ID_DOMAIN: &str = "inline.invalid";

/// Pictures a quote had no room for: how many, and their bytes together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LeftOut {
  pub count: usize,
  pub size: usize,
}

/// A markup carried: each picture in it named by `cid:`, the pictures it names, each once in the order they are
/// first shown, and those left out.
pub struct Carried {
  pub html: String,
  pub pictures: Vec<Picture>,
  pub left_out: LeftOut,
}

/// The content id a picture is carried under, made from its type and its bytes alone, so one picture has one name
/// wherever and however often it is saved.
fn content_id(kind: &str, content: &[u8]) -> String {
  let mut digest = Context::new(&SHA256);

  digest.update(kind.as_bytes());
  digest.update(&[0]);
  digest.update(content);

  let hex: String = digest.finish().as_ref()[..NAMED_BY].iter().map(|byte| format!("{byte:02x}")).collect();

  format!("picture.{hex}@{ID_DOMAIN}")
}

/// The one of `held` a `cid:` address names: the very id first, else the same without regard to case, else the id
/// the address writes percent-encoded, looked for the same two ways.
fn named<'a, T>(held: &'a [T], cid: &str, id: impl Fn(&T) -> Option<&str>) -> Option<&'a T> {
  let find = |cid: &str| {
    held
      .iter()
      .find(|one| id(one) == Some(cid))
      .or_else(|| held.iter().find(|one| id(one).is_some_and(|id| id.eq_ignore_ascii_case(cid))))
  };

  find(cid).or_else(|| percent_decode_str(cid).decode_utf8().ok().and_then(|cid| find(&cid)))
}

/// The picture of `held` a content id names.
pub fn picture_named<'a>(held: &'a [Picture], cid: &str) -> Option<&'a Picture> {
  named(held, cid, |picture| Some(&picture.cid))
}

/// The suffix a picture's file is named with, by its type.
fn image_suffix(kind: &str) -> &'static str {
  match kind {
    "image/png" => "png",
    "image/jpeg" => "jpg",
    "image/gif" => "gif",
    "image/webp" => "webp",
    "image/svg+xml" => "svg",
    _ => "bin",
  }
}

/// The name of the file a message's picture goes out as, by its place in the list.
pub fn file_name(index: usize, kind: &str) -> String {
  format!("image{}.{}", index + 1, image_suffix(kind))
}

/// What follows a scheme at the head of an address, the scheme in any case.
fn after_scheme<'a>(address: &'a str, scheme: &str) -> Option<&'a str> {
  address
    .get(..scheme.len())
    .filter(|head| head.eq_ignore_ascii_case(scheme))
    .map(|_| &address[scheme.len()..])
}

/// The name a `cid:` address gives a picture, its angle brackets off.
fn cid_named(address: &str) -> Option<&str> {
  after_scheme(address, "cid:").map(|cid| cid.trim_start_matches('<').trim_end_matches('>'))
}

/// A `data:` address of a picture carried as base64: its type and its bytes.
fn data_image(address: &str) -> Option<(String, Vec<u8>)> {
  let rest = after_scheme(address, "data:")?;
  let (kind, data) = rest.split_once(";base64,").or_else(|| rest.split_once(";BASE64,"))?;
  let kind = kind.to_lowercase();
  let subtype = kind.strip_prefix("image/")?;

  if subtype.is_empty()
    || !subtype.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-'))
  {
    return None;
  }

  let clean: String = data.chars().filter(|c| !c.is_whitespace()).collect();
  let content = STANDARD.decode(clean).ok().filter(|content| !content.is_empty())?;

  Some((kind, content))
}

/// A picture spelled out as a `data:` address anywhere in a text: its type, its parameters, and its bytes as they are
/// written, an SVG whole. A pattern and no parser: it looks in styles, attributes and comments alike.
static SPELLED_OUT: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(r#"(?is)data:(image/[a-z0-9.+-]+)([^,"'<>()]*),(<svg.*?</svg>|[^"'<>()]*)"#)
    .expect("the picture pattern reads")
});

/// The pictures still spelled out in a carried markup, where no `src` shows them: the type and the size of each.
pub fn spelled_out(html: &str) -> Vec<(String, usize)> {
  SPELLED_OUT
    .captures_iter(html)
    .map(|picture| {
      let written = &picture[3];
      let size = if picture[2].trim_end().to_ascii_lowercase().ends_with(";base64") {
        written.chars().filter(|c| !c.is_whitespace()).take_while(|c| *c != '=').count() * 3 / 4
      } else {
        percent_decode_str(written).count()
      };

      (picture[1].to_lowercase(), size)
    })
    .collect()
}

/// The pictures met so far on the way through a markup.
struct Carrying {
  limit: Option<usize>,
  size: usize,
  pictures: Vec<Picture>,
  left_out: LeftOut,
  /// The names of every picture met, carried or left out.
  met: HashSet<String>,
}

impl Carrying {
  /// The name of a picture shown, taken into the list where it is new and there is room for it.
  fn meet(&mut self, kind: &str, content: Cow<'_, [u8]>) -> String {
    let cid = content_id(kind, &content);

    if !self.met.insert(cid.clone()) {
      return cid;
    }

    let size = content.len();

    if self.limit.is_some_and(|limit| self.size + size > limit) {
      self.left_out.count += 1;
      self.left_out.size += size;
    } else {
      self.size += size;
      self.pictures.push(Picture {
        cid: cid.clone(),
        kind: kind.to_owned(),
        content: content.into_owned(),
      });
    }

    cid
  }
}

/// The names a markup's elements show a picture by, as `cid:` in their `src`, each once in the order first shown.
pub fn shown_names(html: &str) -> Vec<String> {
  let mut met: HashSet<String> = HashSet::new();
  let mut names = Vec::new();

  rewrite_str(
    html,
    RewriteStrSettings::default()
      .with_strict(false)
      .append_element_content_handler(element!("[src]", |shown| {
        if let Some(src) = shown.get_attribute("src")
          && let Some(cid) = cid_named(&src)
          && met.insert(cid.to_owned())
        {
          names.push(cid.to_owned());
        }

        Ok(())
      })),
  )
  .expect("markup read under no limit and by a handler that changes nothing");

  names
}

/// The inline parts of a message its HTML body shows by content id, each once.
pub fn shown_parts(message: &MailMessage) -> Vec<&MailPart> {
  let shown: HashSet<&str> = shown_names(message.html.as_deref().unwrap_or_default())
    .iter()
    .filter_map(|cid| named(&message.inline, cid, |part| part.cid.as_deref()))
    .map(|part| part.part.as_str())
    .collect();

  message.inline.iter().filter(|part| shown.contains(part.part.as_str())).collect()
}

/// The picture an inline part holds; none where it has no content id or no bytes.
pub fn picture_of(part: &MailPart, opened: OpenedPart) -> Option<Picture> {
  Some(Picture {
    cid: part.cid.clone()?,
    kind: part.kind.clone(),
    content: Some(opened.bytes).filter(|bytes| !bytes.is_empty())?,
  })
}

/// The markup with each picture an element's `src` shows named by `cid:`, and those pictures. One written as a
/// `data:` address is read from it; one named by `cid:` already is asked of `find`, and left as it stands where
/// nothing is found. Of different pictures no more than `limit` bytes together are carried: one past it is left
/// out and counted, and its place in the markup keeps its name.
pub fn carry<'a>(
  html: &str,
  mut find: impl FnMut(&str) -> Option<&'a Picture>,
  limit: Option<usize>,
) -> Carried {
  let mut carrying = Carrying {
    limit,
    size: 0,
    pictures: Vec::new(),
    left_out: LeftOut::default(),
    met: HashSet::new(),
  };
  let mut found: HashMap<String, String> = HashMap::new();
  let html = rewrite_str(
    html,
    RewriteStrSettings::default()
      .with_strict(false)
      .append_element_content_handler(element!("[src]", |shown| {
        let Some(src) = shown.get_attribute("src") else {
          return Ok(());
        };
        let name = if let Some((kind, content)) = data_image(&src) {
          carrying.meet(&kind, Cow::Owned(content))
        } else if let Some(cid) = cid_named(&src) {
          if carrying.met.contains(cid) {
            cid.to_owned()
          } else if let Some(name) = found.get(cid) {
            name.clone()
          } else if let Some(picture) = find(cid) {
            let name = carrying.meet(&picture.kind, Cow::Borrowed(&picture.content));

            found.insert(cid.to_owned(), name.clone());
            name
          } else {
            return Ok(());
          }
        } else {
          return Ok(());
        };

        shown.set_attribute("src", &format!("cid:{name}"))?;

        Ok(())
      })),
  )
  .expect("markup rewritten under no limit and by a handler that sets one valid attribute");

  Carried {
    html,
    pictures: carrying.pictures,
    left_out: carrying.left_out,
  }
}

//! The new text of a reply or a forward (`docs/mail.md`, 「Writing」): the place it stands in, above the signature
//! and the original, and what is written there, which never reaches past it.

use std::cell::Cell;
use std::ops::Range;
use std::sync::LazyLock;

use lol_html::html_content::ContentType;
use lol_html::{RewriteStrSettings, element, rewrite_str};
use scraper::{Html, Selector};

use crate::writing::compose::escape_html;

/// The place a reply's or a forward's new text stands in: an empty line to write on.
pub const EMPTY_LEAD: &str = "<div data-lead><p></p></div>";

/// Every element HTML names, those it once named among them, and the two languages it holds. A name in angle
/// brackets that is none of these is no markup a person meant.
const ELEMENTS: [&str; 138] = [
  "a",
  "abbr",
  "acronym",
  "address",
  "applet",
  "area",
  "article",
  "aside",
  "audio",
  "b",
  "base",
  "basefont",
  "bdi",
  "bdo",
  "bgsound",
  "big",
  "blink",
  "blockquote",
  "body",
  "br",
  "button",
  "canvas",
  "caption",
  "center",
  "cite",
  "code",
  "col",
  "colgroup",
  "data",
  "datalist",
  "dd",
  "del",
  "details",
  "dfn",
  "dialog",
  "dir",
  "div",
  "dl",
  "dt",
  "em",
  "embed",
  "fieldset",
  "figcaption",
  "figure",
  "font",
  "footer",
  "form",
  "frame",
  "frameset",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "head",
  "header",
  "hgroup",
  "hr",
  "html",
  "i",
  "iframe",
  "img",
  "input",
  "ins",
  "kbd",
  "keygen",
  "label",
  "legend",
  "li",
  "link",
  "listing",
  "main",
  "map",
  "mark",
  "marquee",
  "math",
  "menu",
  "meta",
  "meter",
  "nav",
  "nobr",
  "noembed",
  "noframes",
  "noscript",
  "object",
  "ol",
  "optgroup",
  "option",
  "output",
  "p",
  "param",
  "picture",
  "plaintext",
  "pre",
  "progress",
  "q",
  "rb",
  "rp",
  "rt",
  "rtc",
  "ruby",
  "s",
  "samp",
  "script",
  "search",
  "section",
  "select",
  "slot",
  "small",
  "source",
  "span",
  "strike",
  "strong",
  "style",
  "sub",
  "summary",
  "sup",
  "svg",
  "table",
  "tbody",
  "td",
  "template",
  "textarea",
  "tfoot",
  "th",
  "thead",
  "time",
  "title",
  "tr",
  "track",
  "tt",
  "u",
  "ul",
  "var",
  "video",
  "wbr",
  "xmp",
];

/// Whether a text holds markup: an element HTML names, once read as HTML.
pub fn holds_markup(text: &str) -> bool {
  Html::parse_fragment(text)
    .root_element()
    .descendent_elements()
    .skip(1)
    .any(|element| ELEMENTS.contains(&element.value().name()))
}

/// A plain text as one paragraph that reads as it was written: its markup characters escaped, its line breaks and
/// the spaces HTML would drop kept.
pub fn text_html(text: &str) -> String {
  let mut kept = String::with_capacity(text.len());
  let mut spaced = true;

  for c in text.replace("\r\n", "\n").chars() {
    kept.push(if c == ' ' && spaced { '\u{a0}' } else { c });
    spaced = matches!(c, ' ' | '\n');
  }

  let escaped = escape_html(&kept).replace('\n', "<br>").replace('\u{a0}', "&nbsp;");

  format!("<p>{escaped}</p>")
}

/// Whether what stands first in angle brackets is an address a person wrote and no element.
fn is_address(name: &str) -> bool {
  name.contains('@') || ["http:", "https:", "mailto:"].iter().any(|scheme| name.starts_with(scheme))
}

/// A markup with each address in angle brackets written as text.
fn addresses_as_text(html: &str) -> String {
  let mut found: Vec<Range<usize>> = Vec::new();

  rewrite_str(
    html,
    RewriteStrSettings::default()
      .with_strict(false)
      .append_element_content_handler(element!("*", |one| {
        if is_address(&one.tag_name()) {
          found.push(one.source_location().bytes());
        }

        Ok(())
      })),
  )
  .expect("markup read under no limit and by a handler that never fails");

  let mut written = String::with_capacity(html.len());
  let mut at = 0;

  for address in found {
    written.push_str(&html[at..address.start]);
    // An `&` in it may be written as HTML writes one or bare, and a bare `&sect` is no sign of its own.
    written.push_str(&escape_html(&html[address.clone()].replace("&amp;", "&")));
    at = address.end;
  }

  written.push_str(&html[at..]);
  written
}

/// A markup closed as a browser reads it, without what would take in all that follows it: a `script` is dropped, and
/// a `plaintext`, which nothing closes, leaves its text alone.
fn closed(html: &str) -> String {
  let mut read = Html::parse_fragment(html);
  let swallowing: Vec<_> = read
    .root_element()
    .descendent_elements()
    .filter(|element| matches!(element.value().name(), "script" | "plaintext"))
    .map(|element| (element.id(), element.value().name() == "plaintext"))
    .collect();

  for (id, keeps_text) in swallowing {
    let children: Vec<_> = read
      .tree
      .get(id)
      .filter(|_| keeps_text)
      .into_iter()
      .flat_map(|element| element.children().map(|child| child.id()))
      .collect();
    let mut element = read.tree.get_mut(id).expect("the element was just read from this tree");

    for child in children {
      element.insert_id_before(child);
    }

    element.detach();
  }

  read.root_element().inner_html()
}

/// A draft's markup with what stands in its place for new text replaced by `content`; `None` where it holds no such
/// place.
fn placed(html: &str, content: &str) -> Option<String> {
  let found = Cell::new(false);
  let rewritten = rewrite_str(
    html,
    RewriteStrSettings::default()
      .with_strict(false)
      .append_element_content_handler(element!("div[data-lead]", |place| {
        if !found.replace(true) {
          place.set_inner_content(content, ContentType::Html);
        }

        Ok(())
      })),
  )
  .expect("markup rewritten under no limit and by a handler that never fails");

  found.get().then_some(rewritten)
}

/// The place for new text, as an HTML5 parser finds it.
static PLACE: LazyLock<Selector> =
  LazyLock::new(|| Selector::parse("div[data-lead]").expect("the place's selector reads"));

/// A draft's markup as an HTML5 parser, and so a mail reader, takes it, with nothing in its place for new text.
fn read_around_place(html: &str) -> String {
  let mut read = Html::parse_document(html);
  let held: Vec<_> = read
    .select(&PLACE)
    .next()
    .into_iter()
    .flat_map(|place| place.children().map(|child| child.id()))
    .collect();

  for child in held {
    read.tree.get_mut(child).expect("the child was just read from this tree").detach();
  }

  read.html()
}

/// A draft's markup with the new text in its place replaced by `lead` and everything else left as it stands;
/// `None` where the markup holds no such place. A lead holding no markup is taken for text, and so is one whose
/// markup would not end with the place, either as the next change looks for it or as an HTML5 parser reads the draft.
pub fn with_lead(html: &str, lead: &str) -> Option<String> {
  if !holds_markup(lead) {
    return with_lead_text(html, lead);
  }

  let written = placed(html, &closed(&addresses_as_text(lead)))?;
  let emptied = placed(html, "")?;

  if placed(&written, "").as_ref() == Some(&emptied)
    && read_around_place(&written) == read_around_place(&emptied)
  {
    Some(written)
  } else {
    with_lead_text(html, lead)
  }
}

/// A draft's markup with the new text in its place replaced by `text`, which reads there as it was written; `None`
/// where the markup holds no such place.
pub fn with_lead_text(html: &str, text: &str) -> Option<String> {
  placed(html, &text_html(text))
}

/// A markup in which no element is marked as the place for new text any longer.
pub fn unmarked(html: &str) -> String {
  rewrite_str(
    html,
    RewriteStrSettings::default()
      .with_strict(false)
      .append_element_content_handler(element!("[data-lead]", |place| {
        place.remove_attribute("data-lead");

        Ok(())
      })),
  )
  .expect("markup rewritten under no limit and by a handler that never fails")
}

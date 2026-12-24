//! How an entry's answer reads: the lines a person is given beside the object the route answered
//! (`docs/api.md`, 「The hosted tool」). One message, one draft: the same words whether the entry read it or
//! changed it, so a change answers in the shape a reading does. Nothing here holds a rule of its own: every line
//! says a field of the object standing beside it.

use chrono::DateTime;
use chrono_tz::Tz;
use serde::Serialize;
use serde_json::Value;

use crate::wire::{Draft, Mailbox, Message, Page, Part, PartKind};

/// The most characters a reading holds of a body; the whole of it stands in the answer beside the reading.
const LONGEST: usize = 4_000;

/// The answer as a program reads it, beside the lines a person reads.
pub(super) fn written<T: Serialize>(answer: &T) -> Result<Value, String> {
  serde_json::to_value(answer).map_err(|why| format!("the answer does not read: {why}"))
}

/// One message as a page's line: when it reached its folder, who sent it, its subject, what it carries, and the
/// two ids that open it. The body stands in `mail_message` alone.
pub(super) fn heading(message: &Message, zone: Tz) -> String {
  let marks = [
    (!message.flags.iter().any(|flag| flag == "\\Seen")).then_some("unread"),
    message
      .parts
      .iter()
      .any(|part| part.kind == PartKind::Attachment)
      .then_some("attachment"),
  ]
  .into_iter()
  .flatten()
  .collect::<Vec<_>>()
  .join(", ");

  let line = format!(
    "{}  {}/{}  {}  from {}  id: {}  thread: {}",
    at(message.at, zone),
    message.account_name,
    message.folder_name,
    message.subject,
    message.from.as_ref().map(mailbox).unwrap_or_default(),
    message.id,
    message.thread_id
  );

  if marks.is_empty() { line } else { format!("{line}  [{marks}]") }
}

/// One message as it stands: its heads, its flags, its labels and its parts, with no body. The bodies stand in
/// the entries that read them, where a caller wants them.
pub(super) fn standing(message: &Message, zone: Tz) -> Vec<String> {
  let mut lines = vec![
    format!("id: {}  thread: {}", message.id, message.thread_id),
    format!("account: {}  folder: {}", message.account_name, message.folder_name),
    format!("at: {}", at(message.at, zone)),
    format!("subject: {}", message.subject),
  ];

  if let Some(from) = message.from.as_ref().map(mailbox) {
    lines.push(format!("from: {from}"));
  }
  for (head, boxes) in [
    ("to", &message.to),
    ("cc", &message.cc),
    ("bcc", &message.bcc),
    ("replyTo", &message.reply_to),
  ] {
    if !boxes.is_empty() {
      lines.push(format!("{head}: {}", boxes.iter().map(mailbox).collect::<Vec<_>>().join(", ")));
    }
  }
  if !message.flags.is_empty() {
    lines.push(format!("flags: {}", message.flags.join(", ")));
  }
  if !message.label_ids.is_empty() {
    lines.push(format!("labels: {}", message.label_ids.join(", ")));
  }
  if !message.parts.is_empty() {
    lines.push(format!("parts: {}", message.parts.iter().map(part).collect::<Vec<_>>().join("; ")));
  }

  lines
}

/// One message whole: how it stands, and its body.
pub(super) fn whole(message: &Message, zone: Tz) -> Vec<String> {
  let mut lines = standing(message, zone);

  lines.push(String::new());
  lines.push(match (message.text.as_deref(), message.html.as_deref()) {
    (Some(body), _) => shortened(body),
    (None, Some(body)) => format!("the body is HTML:\n{}", shortened(body)),
    (None, None) => "no body".to_owned(),
  });

  lines
}

/// One draft as a person reads it: its ids, its recipients, its subject, what stands attached to it, the
/// pictures that go out in its body and the names in it that no picture has. The body itself is left out:
/// `mail_draft_read` writes its words after these lines.
pub(super) fn drafted(draft: &Draft) -> Vec<String> {
  let mut lines = vec![format!(
    "draft: {}  account: {}  kind: {}",
    draft.id,
    draft.account_name,
    kind_of(draft)
  )];

  lines.push(match &draft.from {
    Some(from) => format!("from: {}", mailbox(from)),
    None => "from: not named".to_owned(),
  });

  for (head, boxes) in [("to", &draft.to), ("cc", &draft.cc), ("bcc", &draft.bcc)] {
    if !boxes.is_empty() {
      lines.push(format!("{head}: {}", boxes.iter().map(mailbox).collect::<Vec<_>>().join(", ")));
    }
  }
  lines.push(format!("subject: {}", draft.subject));

  if draft.attachments.is_empty() {
    lines.push("attachments: none".to_owned());
  } else {
    let held = draft
      .attachments
      .iter()
      .map(|one| format!("{} {} ({} bytes)", one.part_id, one.name, one.size))
      .collect::<Vec<_>>()
      .join("; ");

    lines.push(format!("attachments: {held}"));
  }
  if draft.pictures.is_empty() {
    lines.push("pictures: none".to_owned());
  } else {
    let held = draft
      .pictures
      .iter()
      .map(|one| format!("{} {} ({} bytes)", one.name, one.media_type, one.size))
      .collect::<Vec<_>>()
      .join("; ");

    lines.push(format!("pictures: {held}; each goes out whether the body shows it or hides it"));
  }
  if !draft.missing_pictures.is_empty() {
    let named = draft
      .missing_pictures
      .iter()
      .map(|one| format!("{one:?}"))
      .collect::<Vec<_>>()
      .join(", ");

    lines.push(format!(
      "missing pictures: {named}; the body names them and the draft does not hold them, so a send is refused: tell \
       the person, then put each back into the body or take it out, or, once they say to send it without them, give \
       bmo/mail_send their names in acceptMissingPictures; a quote may name one its original never held or one past \
       the quote's limit"
    ));
  }
  if draft.receipt_requested {
    lines.push("a read receipt is asked".to_owned());
  }

  lines
}

/// What a draft is: a new message, an answer, or a message carried on.
fn kind_of(draft: &Draft) -> &'static str {
  match draft.kind {
    crate::mail::DraftKind::New => "new",
    crate::mail::DraftKind::Reply => "reply",
    crate::mail::DraftKind::Forward => "forward",
  }
}

/// One part of a message as a line writes it.
fn part(part: &Part) -> String {
  let named = part.file_name.as_deref().map_or_else(String::new, |name| format!(" {name}"));

  format!("{} {}{} ({} bytes)", part.part_id, kind(part.kind), named, part.size)
}

/// What a part is, in the word the answer gives it.
fn kind(kind: PartKind) -> &'static str {
  match kind {
    PartKind::Text => "text",
    PartKind::Html => "html",
    PartKind::Attachment => "attachment",
    PartKind::Inline => "inline",
  }
}

/// A body, held to what reads at once; the whole of it stands beside the reading.
pub(super) fn shortened(body: &str) -> String {
  if body.chars().count() <= LONGEST {
    return body.to_owned();
  }
  let cut: String = body.chars().take(LONGEST).collect();

  format!("{cut}\n(the body is cut short here; its whole stands in the answer)")
}

/// A mailbox: the name and the address in angle brackets, the address alone where no name is given.
fn mailbox(box_: &Mailbox) -> String {
  match box_.name.as_deref().map(str::trim) {
    Some(name) if !name.is_empty() => format!("{name} <{}>", box_.address),
    _ => box_.address.clone(),
  }
}

/// A moment as a line writes it, in the zone the service's words keep time in.
pub(super) fn at(at: i64, zone: Tz) -> String {
  DateTime::from_timestamp_millis(at)
    .map(|moment| moment.with_timezone(&zone).format("%Y-%m-%d %H:%M").to_string())
    .unwrap_or_default()
}

/// A page's lines, with the step a reader takes for what stands past them where more does: `step` names the
/// argument to give and the cursor to give it.
pub(super) fn paged<T>(lines: Vec<String>, page: &Page<T>, step: impl Fn(&T) -> String) -> Vec<String> {
  match (page.more, page.items.last()) {
    (true, Some(last)) => {
      let mut lines = lines;

      lines.push(format!("More stand behind these: ask again with {}.", step(last)));

      lines
    }
    _ => lines,
  }
}

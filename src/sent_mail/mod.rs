//! A person's sent mail, read on their own machine (`docs/mail.md`, 「A person's sent mail, read on their own
//! machine」): for the account the call acts for, the node that account chose, then the day's sent mail read on
//! the Outlook road, else on the Graph road, each message's subject, recipients and sending time alone. Who the
//! call acts for, and whether it may act at all, is settled before this is reached (`crate::tool`).

pub mod graph;
pub mod outlook;

use chrono::{DateTime, NaiveDate, NaiveTime, TimeDelta, Utc};
use chrono_tz::Tz;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::clients::Failure;
use crate::clients::agency::Agency;
use crate::clients::receiver::Receiver;
use crate::declared;
use crate::settings::Settings;

/// What the tool is asked.
#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "mail_sent input")]
pub struct SentMailAsk {
  /// The calendar date to read, `YYYY-MM-DD`, in the service's time zone; today there where it is left out.
  #[serde(default)]
  pub day: Option<String>,
}

/// The road a day's sent mail was read on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Road {
  /// The running classic Outlook on the person's machine.
  Outlook,
  /// Microsoft Graph, with the token the page-token service lends for the person.
  Graph,
}

impl std::fmt::Display for Road {
  fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    out.write_str(match self {
      Self::Outlook => "Outlook",
      Self::Graph => "Graph",
    })
  }
}

/// Whether a recipient was written to, copied or blind-copied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RecipientKind {
  To,
  Cc,
  Bcc,
}

impl std::fmt::Display for RecipientKind {
  fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    out.write_str(match self {
      Self::To => "to",
      Self::Cc => "cc",
      Self::Bcc => "bcc",
    })
  }
}

/// One recipient of a sent message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Recipient {
  pub name: String,
  /// The address, an Exchange recipient's SMTP address where one is held; none where the road gave none.
  pub address: Option<String>,
  pub kind: RecipientKind,
}

/// One message sent: its subject, when it was sent and to whom; never its body or its attachments.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SentMessage {
  pub subject: String,
  /// When it was sent, in epoch milliseconds.
  pub sent_at: i64,
  pub recipients: Vec<Recipient>,
}

/// A day's sent mail of the caller's own person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(title = "mail_sent output")]
pub struct SentMail {
  /// The day read, `YYYY-MM-DD`.
  pub day: String,
  pub road: Road,
  /// The person's node it was read on.
  pub node: String,
  /// The messages, in the order they were sent.
  pub messages: Vec<SentMessage>,
}

/// A calendar day in a time zone, from its midnight to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
  pub date: NaiveDate,
  pub from: DateTime<Utc>,
  pub to: DateTime<Utc>,
}

impl Day {
  /// The day `asked` names in `zone`, or the day `now` falls on there where none is asked.
  pub fn of(asked: Option<&str>, zone: Tz, now: DateTime<Utc>) -> Result<Self, String> {
    let date = match asked {
      Some(asked) => NaiveDate::parse_from_str(asked, "%Y-%m-%d")
        .map_err(|_| format!("the day {asked} is not a date written YYYY-MM-DD"))?,
      None => now.with_timezone(&zone).date_naive(),
    };
    let next = date.succ_opt().ok_or_else(|| format!("the day {date} has no next day"))?;

    Ok(Self {
      date,
      from: midnight(date, zone),
      to: midnight(next, zone),
    })
  }
}

/// The moment `date` begins in `zone`: its midnight, or the first moment after a midnight the zone skips.
fn midnight(date: NaiveDate, zone: Tz) -> DateTime<Utc> {
  let start = date.and_time(NaiveTime::MIN);

  (0..=24)
    .find_map(|hours| (start + TimeDelta::hours(hours)).and_local_timezone(zone).earliest())
    .map_or_else(|| start.and_utc(), |moment| moment.with_timezone(&Utc))
}

/// The node the person the `account` stands for reads Outlook on: the one they chose among their own nodes, else
/// the one agency records as their own machine; refused where they chose none and agency records none.
pub async fn node_of(settings: &Settings, account: &str) -> Result<String, String> {
  fn unasked(unit: &'static str) -> impl Fn(Failure) -> String {
    move |why| format!("{unit} could not be asked: {why}")
  }

  let own = declared::own_key(settings).ok();
  let receiver = Receiver::new(&settings.receiver)
    .map_err(unasked("the receiver"))?
    .keyed(declared::unit_key(settings, "agency").ok(), own.clone());

  if let Some(chosen) = receiver
    .chosen_node(account, outlook::DECLARATION.key)
    .await
    .map_err(unasked("the receiver"))?
  {
    return Ok(chosen);
  }

  Agency::new(&settings.agency)
    .map_err(unasked("agency"))?
    .keyed(own)
    .own_node(account)
    .await
    .map_err(unasked("agency"))?
    .ok_or_else(|| format!("the account {account} chose no node for Outlook and has no machine of its own"))
}

/// The day's sent mail of the person the `account` stands for, read on the node they read Outlook on; refused with an English
/// sentence. Who the call acts for, and whether the turn it answers is that person's own, is settled before
/// this is reached (`crate::tool`).
pub async fn read(
  settings: &Settings,
  account: &str,
  ask: &SentMailAsk,
  now: DateTime<Utc>,
) -> Result<SentMail, String> {
  let zone: Tz = settings
    .wording
    .time_zone
    .parse()
    .map_err(|_| format!("the time zone {} is none the tool knows", settings.wording.time_zone))?;
  let day = Day::of(ask.day.as_deref(), zone, now)?;
  let node = node_of(settings, account).await?;

  let own = declared::own_key(settings).ok();
  let (road, mut messages) = match outlook::read(&settings.node, own.clone(), &node, account, &day).await {
    Ok(messages) => (Road::Outlook, messages),
    Err(outlook) => {
      match graph::read(&settings.page_tokens, own, &settings.graph.address, account, &day).await {
        Ok(messages) => (Road::Graph, messages),
        Err(graph) => {
          return Err(format!("neither road stood on {node}: Outlook: {outlook}; Graph: {graph}"));
        }
      }
    }
  };
  messages.sort_by_key(|message| message.sent_at);

  Ok(SentMail {
    day: day.date.to_string(),
    road,
    node,
    messages,
  })
}

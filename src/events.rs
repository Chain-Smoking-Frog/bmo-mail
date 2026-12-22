//! The event stream (`docs/api.md`, 「The event stream」): each event numbered and kept in the store for a day,
//! at most 10,000, so a reader resumes where it stopped; served as server-sent events, or as a page to a
//! reader asking for JSON. Each event is of one account, and a reader reads the events of the accounts the
//! account service answers its owner key reaches (`docs/mail.md`, 「Who reaches what」).

use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::sse::{Event as Sent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use futures::{StreamExt, stream};
use serde::Serialize;
use sqlx::SqlitePool;
use tokio::sync::{broadcast, watch};
use tokio_stream::wrappers::BroadcastStream;

use crate::accounts::Account;
use crate::fault::MailFault;
use crate::http::{Answer, Call, GONE, Guard, Operation, Refused, Route, answer, inline, schema};
use crate::relations::{Hold, Relations, account_object};
use crate::wire::{Event, EventQuery, Page};

// How many live events a slow reader may fall behind before it misses the oldest of them; it resumes from the
// store when it reconnects.
const BACKLOG: usize = 256;
// How long an idle stream waits before it carries a comment line, so a proxy holds it open.
const IDLE: Duration = Duration::from_secs(15);
/// The window of events the store keeps: a day, and at most this many.
pub const KEPT_MS: i64 = 24 * 60 * 60 * 1000;
const KEPT_COUNT: i64 = 10_000;
// A page's size where none is asked, and the most one holds.
const PAGE: u32 = 100;
const MOST_PAGE: u32 = 1_000;

/// An event, and the account it is of with the name it is known by, as the broadcast carries it.
#[derive(Clone, Debug)]
struct Published {
  event: Event,
  account_id: i64,
  account: String,
}

/// The account an event is of: its id, the owner key it is filed under and its name.
#[derive(Clone, Copy, Debug)]
pub struct About<'a> {
  pub id: i64,
  pub owner: &'a str,
  pub name: &'a str,
}

impl<'a> From<&'a Account> for About<'a> {
  fn from(account: &'a Account) -> Self {
    Self {
      id: account.id,
      owner: &account.owner,
      name: &account.name,
    }
  }
}

/// The stream's window in the store, the broadcast of what is published now, and the word that the service
/// stops, which ends every stream.
#[derive(Debug)]
pub struct Events {
  pool: SqlitePool,
  sender: broadcast::Sender<Published>,
  closing: watch::Sender<bool>,
}

/// What a reader narrows the stream to: the events of the accounts its owner key reaches, and of those the kinds
/// and the account it asks. Whether it reaches an account is asked of the account service the first time one of
/// the account's events is met, and kept for the rest of the reading. A reader naming no key is the platform's
/// own, whose relation to the stream was checked as it opened, and reaches every account's events.
struct Narrowing {
  relations: Relations,
  key: Option<String>,
  kinds: Option<Vec<String>>,
  account: Option<String>,
  reached: Mutex<HashMap<i64, bool>>,
}

impl Narrowing {
  fn of(relations: Relations, key: Option<String>, query: &EventQuery) -> Self {
    Self {
      relations,
      key,
      kinds: query.kinds.as_deref().map(|kinds| {
        kinds
          .split(',')
          .map(str::trim)
          .filter(|kind| !kind.is_empty())
          .map(str::to_owned)
          .collect()
      }),
      account: query.account_name.as_deref().map(str::to_lowercase),
      reached: Mutex::new(HashMap::new()),
    }
  }

  /// Asks, in one batch, whether the reader reaches each account of these ids not asked about yet.
  async fn learn(&self, ids: impl IntoIterator<Item = i64>) -> Result<(), MailFault> {
    let Some(key) = &self.key else {
      return Ok(());
    };
    let unknown: Vec<i64> = {
      let reached =
        self.reached.lock().map_err(|_| MailFault::server("the event reader's memory broke"))?;
      let mut unknown: Vec<i64> = ids.into_iter().filter(|id| !reached.contains_key(id)).collect();

      unknown.sort_unstable();
      unknown.dedup();
      unknown
    };

    if unknown.is_empty() {
      return Ok(());
    }

    let objects: Vec<String> = unknown.iter().map(|id| account_object(*id)).collect();
    let holds = self.relations.holds(key, &objects).await?;

    if let Ok(mut reached) = self.reached.lock() {
      reached.extend(unknown.into_iter().zip(holds.into_iter().map(Hold::reaches)));
    }

    Ok(())
  }

  /// Whether the reader reaches any account asked about by `learn`; a reader naming no key is the platform's own,
  /// whose relation was checked as it opened.
  fn reaches_any(&self) -> bool {
    self.key.is_none() || self.reached.lock().is_ok_and(|reached| reached.values().any(|reached| *reached))
  }

  /// Whether the narrowing admits an event of `kind` of the account of `id` and `account`, once `learn` asked
  /// about it; an event of no account is admitted to nobody.
  fn admits(&self, kind: &str, id: Option<i64>, account: Option<&str>) -> bool {
    let kind_admitted = self.kinds.as_ref().is_none_or(|kinds| kinds.iter().any(|one| one == kind));
    let account_admitted = self.account.as_deref().is_none_or(|wanted| account == Some(wanted));
    let reached = self.key.is_none()
      || id.is_some_and(|id| {
        self.reached.lock().ok().and_then(|reached| reached.get(&id).copied()).unwrap_or(false)
      });

    kind_admitted && account_admitted && reached
  }
}

/// A row of the event window: its number, kind, account's id, account, time and data.
type EventRow = (i64, String, Option<i64>, Option<String>, i64, String);

/// Why a reader cannot resume where it asked.
struct Gone;

impl Events {
  pub fn new(pool: SqlitePool) -> Self {
    Self {
      pool,
      sender: broadcast::channel(BACKLOG).0,
      closing: watch::channel(false).0,
    }
  }

  /// Ends every stream being read, as the service stops, so a stop waits on no reader.
  pub fn close(&self) {
    self.closing.send_replace(true);
  }

  /// Resolves once the streams are closed.
  fn closed(&self) -> impl Future<Output = ()> + use<> {
    let mut closing = self.closing.subscribe();

    async move {
      let _ = closing.wait_for(|closed| *closed).await;
    }
  }

  /// The window's rows of one owner key let go of, as the owner is removed for good.
  pub async fn forget_owner(&self, owner: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM events WHERE owner = ?")
      .bind(owner)
      .execute(&self.pool)
      .await?;
    Ok(())
  }

  /// Publishes an event of `kind` about `data`, the member it is of, under the account it belongs to. An event
  /// that cannot be kept is said in the log and published to nobody, since a reader resuming would never find
  /// it.
  pub async fn publish(&self, kind: &'static str, about: About<'_>, data: &impl Serialize) {
    let data = match serde_json::to_value(data) {
      Ok(data) => data,
      Err(why) => {
        eprintln!("mail: an event's data could not be written as JSON: {why}");
        return;
      }
    };
    let at = chrono::Utc::now().timestamp_millis();
    let kept = sqlx::query_scalar::<_, i64>(
      "INSERT INTO events (kind, owner, account_id, account, at, data) VALUES (?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(kind)
    .bind(about.owner)
    .bind(about.id)
    .bind(about.name)
    .bind(at)
    .bind(data.to_string())
    .fetch_one(&self.pool)
    .await;
    let id = match kept {
      Ok(id) => id,
      Err(why) => {
        eprintln!("mail: an event could not be kept: {why}");
        return;
      }
    };
    let trimmed = sqlx::query("DELETE FROM events WHERE at < ? OR id <= ?")
      .bind(at - KEPT_MS)
      .bind(id - KEPT_COUNT)
      .execute(&self.pool)
      .await;

    if let Err(why) = trimmed {
      eprintln!("mail: the event window could not be trimmed: {why}");
    }

    let _ = self.sender.send(Published {
      event: Event {
        id,
        kind: kind.to_owned(),
        at,
        data,
      },
      account_id: about.id,
      account: about.name.to_owned(),
    });
  }

  /// The accounts the window holds events of, which a person may still reach after the account is forgotten.
  async fn account_ids(&self) -> Result<Vec<i64>, MailFault> {
    Ok(
      sqlx::query_scalar("SELECT DISTINCT account_id FROM events WHERE account_id IS NOT NULL")
        .fetch_all(&self.pool)
        .await?,
    )
  }

  /// The events after `after` the narrowing admits, from the oldest kept where it names none, at most
  /// `limit`, and whether more stand past them; gone where the window no longer holds the events right after
  /// `after`.
  async fn read(
    &self,
    after: Option<i64>,
    narrowing: &Narrowing,
    limit: u32,
  ) -> Result<Result<(Vec<Event>, bool), Gone>, MailFault> {
    let first: Option<i64> = sqlx::query_scalar("SELECT MIN(id) FROM events").fetch_one(&self.pool).await?;
    let last: Option<i64> = sqlx::query_scalar("SELECT seq FROM sqlite_sequence WHERE name = 'events'")
      .fetch_optional(&self.pool)
      .await?;
    let first_kept = first.unwrap_or(last.unwrap_or(0) + 1);
    let after = match after {
      Some(after) if after + 1 < first_kept => return Ok(Err(Gone)),
      Some(after) => after,
      None => first_kept - 1,
    };

    let rows: Vec<EventRow> =
      sqlx::query_as("SELECT id, kind, account_id, account, at, data FROM events WHERE id > ? ORDER BY id")
        .bind(after)
        .fetch_all(&self.pool)
        .await?;

    narrowing
      .learn(rows.iter().filter_map(|(_, _, account_id, _, _, _)| *account_id))
      .await?;

    let mut events = Vec::new();
    let mut more = false;

    for (id, kind, account_id, account, at, data) in rows {
      if !narrowing.admits(&kind, account_id, account.as_deref()) {
        continue;
      }

      if events.len() >= limit as usize {
        more = true;
        break;
      }

      events.push(Event {
        id,
        kind,
        at,
        data: serde_json::from_str(&data)
          .map_err(|why| MailFault::server(format!("the event {id} keeps data that is not JSON: {why}")))?,
      });
    }

    Ok(Ok((events, more)))
  }
}

/// `GET /events`: the stream, or a page of it.
pub struct EventStream;

/// Where a reader resumes: `Last-Event-ID` where it sent one, else `after`, else from now on.
fn resumed_after(headers: &HeaderMap, query: &EventQuery) -> Option<i64> {
  headers
    .get("last-event-id")
    .and_then(|value| value.to_str().ok())
    .and_then(|value| value.trim().parse::<i64>().ok())
    .or(query.after)
}

fn sent(event: &Event) -> Result<Sent, Infallible> {
  let data = serde_json::to_string(event).unwrap_or_default();

  Ok(Sent::default().event(event.kind.clone()).id(event.id.to_string()).data(data))
}

fn unviewed() -> Refused {
  Refused::forbidden("the request names no owner key, and the platform does not view the event stream")
    .who_may("a call naming the owner it acts for in Owner-Key, or the platform where it holds viewer on mail/stream:events")
    .next("Call through the console, which sets Owner-Key, or name the owner key in Owner-Key.")
}

fn unreached() -> Refused {
  Refused::forbidden("the owner key reaches no account, so there is no event of the stream it may read")
    .who_may("a person holding owner or member on a mail account, or a unit they stand in")
    .next("Ask the account's owner to give the person member on it.")
}

/// A relation check of the stream that came to no answer: the account service is not named or did not answer, and
/// what no relation allows is refused 403 like any other read it does not allow.
fn unchecked(_fault: MailFault) -> Refused {
  Refused::forbidden("the account service gave no answer to a relation of the event stream, so none is read")
    .who_may("a person holding owner or member on a mail account, or the platform where it holds viewer on mail/stream:events")
    .next("Read again once the account service answers.")
}

fn gone() -> Refused {
  Refused::new(StatusCode::GONE, GONE, "the events after that number are no longer kept")
}

impl Route for EventStream {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/events";
  const OPERATION: Operation = Operation {
    id: "listEvents",
    summary: "The service's one event stream (SSE), or a page of it with Accept: application/json.",
    tag: "events",
    keys: &[],
    query: Some(inline::<EventQuery>),
    body: None,
    status: 200,
    answer: Answer::Events(schema::<Page<Event>>),
    codes: &["gone"],
    guard: Guard::Stream,
  };

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let query: EventQuery = call.query()?;
    let headers = call.request.headers();
    let standing = Arc::clone(call.standing());
    let key = call.owner_if_named()?;

    if key.is_none() && !standing.relations.platform_views_events().await.map_err(unchecked)? {
      return Err(unviewed());
    }

    let narrowing = Arc::new(Narrowing::of(standing.relations.clone(), key, &query));
    let events = &standing.events;

    if narrowing.key.is_some() {
      let mut ids: Vec<i64> = standing.accounts.all().await?.iter().map(|account| account.id).collect();

      ids.extend(events.account_ids().await?);
      narrowing.learn(ids).await.map_err(unchecked)?;

      if !narrowing.reaches_any() {
        return Err(unreached());
      }
    }

    let paged = headers
      .get(header::ACCEPT)
      .and_then(|value| value.to_str().ok())
      .is_some_and(|accept| accept.contains("application/json"));

    if paged {
      let limit = query.limit.unwrap_or(PAGE).clamp(1, MOST_PAGE);
      let read = events.read(query.after, &narrowing, limit).await?;
      let (items, more) = read.map_err(|Gone| gone())?;

      return Ok(answer(StatusCode::OK, &Page { items, more }));
    }

    // The live events are listened to before the window is read, so none published between the two is lost;
    // one read in both is sent once.
    let live = BroadcastStream::new(events.sender.subscribe());
    let backlog = match resumed_after(headers, &query) {
      None => Vec::new(),
      Some(after) => {
        let read = events.read(Some(after), &narrowing, u32::MAX).await?;

        read.map_err(|Gone| gone())?.0
      }
    };
    let mut last = backlog.last().map_or(i64::MIN, |event| event.id);
    let live = live.filter_map(move |published| {
      let fresh = published.ok().filter(|published| published.event.id > last);
      let narrowing = Arc::clone(&narrowing);

      if let Some(published) = &fresh {
        last = published.event.id;
      }

      async move {
        let published = fresh?;

        narrowing.learn([published.account_id]).await.ok()?;

        narrowing
          .admits(&published.event.kind, Some(published.account_id), Some(&published.account))
          .then(|| sent(&published.event))
      }
    });
    let stream = stream::iter(backlog.iter().map(sent).collect::<Vec<_>>())
      .chain(live)
      .take_until(events.closed());

    Ok(Sse::new(stream).keep_alive(KeepAlive::new().interval(IDLE)).into_response())
  }
}

crate::route!(EventStream);

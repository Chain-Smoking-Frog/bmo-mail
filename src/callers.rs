//! A call under a unit's own key (`docs/api.md`, 「Who calls」): the account service answers what the unit holds, and
//! for a route of a person also whether it acts for them. A key naming no person is let in only where the unit holds
//! the route's object itself, and is never the platform.

use axum::http::Method;

use crate::declared::NAMESPACE;
use crate::http::{Guard, Refused, Standing};
use crate::relations::{self, ACT_FOR, EDITOR, STREAM_EVENTS, VIEWER};

/// The routes of the screens and the tool.
pub const SCREENS: &str = "mail/screen:*";
/// The removal of an owner or a unit.
pub const REMOVAL: &str = "mail/removal:*";
/// The platform's system mail.
pub const SYSTEM_MAIL: &str = "mail/system-mail:root";
/// The health route.
pub const HEALTH: &str = "mail/health:root";
/// The console's own standing: the key holding it is the console's, whose routes the face guards.
pub const CONSOLE: &str = "mail/console:root";

/// Nothing where the unit behind `key` may make this call: `owner` is what its `Owner-Key` names.
pub async fn admit(
  standing: &Standing,
  key: &str,
  guard: Guard,
  method: &Method,
  owner: Option<&str>,
) -> Result<(), Refused> {
  let changing = if matches!(*method, Method::GET | Method::HEAD) { VIEWER } else { EDITOR };
  let person = || {
    owner
      .map(|owner| {
        relations::subject(owner).ok_or_else(|| refused("the key holds nothing for that owner key"))
      })
      .transpose()
  };

  match guard {
    Guard::Token => hold(standing, key, VIEWER, HEALTH, None).await,
    Guard::Screen => hold(standing, key, changing, SCREENS, person()?.as_deref()).await,
    // No person holds a removal: the unit holds it and acts for the person, whose own relation the route asks.
    Guard::Console => {
      hold(standing, key, changing, REMOVAL, None).await?;

      match person()? {
        Some(person) => hold(standing, key, ACT_FOR, &format!("{NAMESPACE}/{person}"), None).await,
        None => Ok(()),
      }
    }
    Guard::SystemMail => hold(standing, key, changing, SYSTEM_MAIL, None).await,
    Guard::Stream => match person()? {
      Some(person) => hold(standing, key, VIEWER, SCREENS, Some(&person)).await,
      None => hold(standing, key, VIEWER, STREAM_EVENTS, None).await,
    },
  }
}

async fn hold(
  standing: &Standing,
  key: &str,
  relation: &'static str,
  object: &str,
  acting_for: Option<&str>,
) -> Result<(), Refused> {
  let asked = |person| standing.relations.caller_holds(key, relation, object, person);
  let held = match acting_for {
    None => asked(None).await?,
    // The person's own check never reads the unit's line, so the unit's is asked beside it.
    Some(person) => {
      let (own, theirs) = tokio::join!(asked(None), asked(Some(person)));

      own? && theirs?
    }
  };

  if held {
    Ok(())
  } else {
    Err(refused(&format!("the call's key does not hold {relation} on {object}")))
  }
}

fn refused(why: &str) -> Refused {
  Refused::forbidden(why)
    .who_may("a unit whose design gives its key the relation, for a person it acts for")
    .next("Call with a key the account service holds the relation for.")
}

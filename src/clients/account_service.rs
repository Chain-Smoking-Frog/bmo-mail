//! The account service: the node service it reads declared to it (bmo-web's `docs/accounts.md`, 「Node
//! services」), `PUT /node-services/{key}`, so a person chooses among their own nodes the one it is read on; and
//! the platform's relations (bmo-web's `docs/accounts.md`, 「Relations」), written, removed and asked through
//! `PUT` and `DELETE /relations`, `POST /relations/checks` and `POST /relations/subjects`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Failure, Reach};
use crate::client::segment;
use crate::settings::Upstream;

/// The unit's name in a sentence.
const NAME: &str = "the account service";

/// How a node is asked whether it holds what the service reads there: a command for each shell, exiting 0 where
/// it does and 1 where it does not, and what the person installs where it does not.
#[derive(Serialize)]
pub struct Probe {
  pub powershell: &'static str,
  pub missing: &'static str,
}

/// A service this unit reads on a person's own node.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeServiceDeclaration {
  pub key: &'static str,
  /// The name it is shown by in every language.
  pub label: &'static str,
  pub node_probe: Probe,
}

/// One relation: a subject, `user:<id>` or `unit:<id>`, holding a relation on an object.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Relation {
  pub subject: String,
  pub relation: &'static str,
  pub object: String,
}

#[derive(Serialize)]
struct Checks<'a> {
  checks: &'a [Relation],
}

#[derive(Deserialize)]
struct Checked {
  allowed: Vec<bool>,
}

#[derive(Serialize)]
struct Holding<'a> {
  relation: &'static str,
  object: &'a str,
}

#[derive(Deserialize)]
struct Holders {
  subjects: Vec<String>,
}

/// The account service's node-service and relation routes.
#[derive(Clone)]
pub struct AccountService(Reach);

impl AccountService {
  pub fn new(upstream: &Upstream) -> Result<Self, Failure> {
    Reach::of(NAME, upstream).map(Self)
  }

  /// The same, naming the asking unit by its `key`.
  pub fn keyed(self, key: Option<String>) -> Self {
    Self(self.0.naming(key))
  }

  /// Declares `service`, or declares it again as it stands.
  pub async fn declare(&self, service: &NodeServiceDeclaration) -> Result<(), Failure> {
    let _: Value = self.0.put(&format!("/node-services/{}", segment(service.key)), service).await?;

    Ok(())
  }

  /// Whether each relation holds, in the order asked.
  pub async fn check(&self, checks: &[Relation]) -> Result<Vec<bool>, Failure> {
    if checks.is_empty() {
      return Ok(Vec::new());
    }

    let checked: Checked = self.0.post("/relations/checks", &Checks { checks }).await?;

    if checked.allowed.len() == checks.len() {
      Ok(checked.allowed)
    } else {
      Err(Failure::Unreadable(format!("{NAME} answered another number of checks than were asked")))
    }
  }

  /// Whether the unit `key` belongs to holds `relation` on `object`, and for `acting_for`, a person `user:<id>`,
  /// also whether it acts for them and they hold it: `POST /callers/check`. A key it does not know holds nothing.
  pub async fn caller_holds(
    &self,
    key: &str,
    relation: &str,
    object: &str,
    acting_for: Option<&str>,
  ) -> Result<bool, Failure> {
    #[derive(Serialize)]
    struct Asked<'a> {
      key: &'a str,
      relation: &'a str,
      object: &'a str,
      #[serde(rename = "for", skip_serializing_if = "Option::is_none")]
      acting_for: Option<&'a str>,
    }

    #[derive(Deserialize)]
    struct Verdict {
      holds: bool,
    }

    let asked = Asked {
      key,
      relation,
      object,
      acting_for,
    };
    let verdict: Verdict = self.0.post("/callers/check", &asked).await?;

    Ok(verdict.holds)
  }

  /// Writes a relation; one that stands already changes nothing.
  pub async fn write(&self, relation: &Relation) -> Result<(), Failure> {
    let _: Value = self.0.put("/relations", relation).await?;

    Ok(())
  }

  /// Removes a relation; one that does not stand changes nothing.
  pub async fn remove(&self, relation: &Relation) -> Result<(), Failure> {
    let _: Value = self.0.delete("/relations", relation).await?;

    Ok(())
  }

  /// Who holds `relation` on `object`, each `user:<id>` or `unit:<id>`.
  pub async fn holders(&self, relation: &'static str, object: &str) -> Result<Vec<String>, Failure> {
    let holders: Holders = self.0.post("/relations/subjects", &Holding { relation, object }).await?;

    Ok(holders.subjects)
  }
}

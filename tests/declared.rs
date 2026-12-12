//! What mail declares to the account service: its own `relations.toml` read, the lines held to mail's own
//! namespace and to the subjects a declaration may name, the declaration made under mail's key, asked again while
//! the account service fails and given up where it refuses (`docs/api.md`, 「Who calls」).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bmo_mail::declared::{declare, lines};
use bmo_mail::settings::Settings;

use crate::relations::keys;
use crate::support::{KEY_OWN, keep_key, stand_accounts};

fn scratch(name: &str) -> PathBuf {
  let folder = std::env::temp_dir().join(format!("bmo-mail-declared-{}-{name}", std::process::id()));
  let _ = std::fs::remove_dir_all(&folder);
  std::fs::create_dir_all(&folder).expect("the scratch folder is made");

  folder
}

fn settings(folder: &Path, address: String) -> Settings {
  let mut given: HashMap<String, String> =
    keys(address).into_iter().map(|(key, value)| (key.to_owned(), value)).collect();

  given.insert("BMO_MAIL_SERVER__DATA_ROOT".to_owned(), folder.join("data").display().to_string());

  Settings::read(folder, Some(given)).expect("the settings are read")
}

#[test]
fn every_line_stands_in_mails_own_namespace_with_a_subject_a_declaration_may_name() {
  let lines = lines().expect("relations.toml reads");

  assert!(!lines.is_empty());

  for line in &lines {
    let (namespace, rest) = line.object.split_once('/').expect("an object is <namespace>/<kind>:<id>");
    let (_, id) = rest.split_once(':').expect("an object is <namespace>/<kind>:<id>");
    let subject = line.subject.as_str();
    let service = subject.strip_prefix("service:").is_some_and(|name| !name.is_empty());

    assert_eq!(namespace, "mail", "{}", line.object);
    assert!(!line.why.trim().is_empty(), "{} has no why", line.object);
    assert!(service || ["public:anyone", "user:*", "system:root"].contains(&subject), "{subject}");

    if id == "*" {
      assert!(
        ["viewer", "editor", "member", "act_for"].contains(&line.relation.as_str()),
        "{}",
        line.object
      );
    }
    if line.relation == "act_for" {
      assert!(service && line.object == "mail/user:*", "{subject} {}", line.object);
    }
  }
}

#[tokio::test]
async fn mail_declares_its_lines_under_its_key_asking_again_while_the_account_service_fails() {
  let folder = scratch("declare");
  let (accounts, stood) = stand_accounts().await;

  keep_key(&folder, KEY_OWN);
  stood.keys.lock().unwrap().declare_answers.extend([503, 500]);

  declare(&settings(&folder, accounts), Duration::ZERO)
    .await
    .expect("the third ask is taken");

  let stood = stood.keys.lock().unwrap();

  assert_eq!(stood.declare_calls, 3);
  assert_eq!(stood.declared, [("mail".to_owned(), lines().unwrap().len())]);
}

#[tokio::test]
async fn a_refused_declaration_and_mail_with_no_key_ask_no_further() {
  let folder = scratch("refused");
  let (accounts, stood) = stand_accounts().await;
  let settings = settings(&folder, accounts);

  assert!(declare(&settings, Duration::ZERO).await.is_err_and(|why| why.contains("key")));
  assert_eq!(stood.keys.lock().unwrap().declare_calls, 0);

  keep_key(&folder, KEY_OWN);
  stood.keys.lock().unwrap().declare_answers.push_back(400);

  assert!(declare(&settings, Duration::ZERO).await.is_err_and(|why| why.contains("400")));
  assert_eq!(stood.keys.lock().unwrap().declare_calls, 1);
}

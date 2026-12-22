//! The settings read at start: a credential file that is named and does not read stops the start naming it.

use std::collections::HashMap;

use bmo_mail::settings::{Settings, SettingsError};

use crate::support::scratch;

fn environment(pairs: &[(&str, &str)]) -> HashMap<String, String> {
  let mut all = HashMap::from([("BMO_MAIL_SERVER__TOKEN".to_owned(), "test-token".to_owned())]);

  all.extend(pairs.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())));
  all
}

#[test]
fn a_system_mail_token_file_that_does_not_read_stops_the_start_naming_the_file() {
  let folder = scratch("settings", "token-file");
  let named = environment(&[("BMO_MAIL_SYSTEM_MAIL__TOKEN_FILE", "system.token")]);
  let file = folder.join("system.token");

  match Settings::read(&folder, Some(named.clone())) {
    Err(SettingsError::SystemMailToken { file: said, .. }) => assert_eq!(said, file),
    other => panic!("the missing file was not refused: {other:?}"),
  }

  std::fs::write(&file, "  \n").expect("the file is written");

  let empty = Settings::read(&folder, Some(named.clone())).unwrap_err().to_string();

  assert!(empty.contains(&file.display().to_string()) && empty.contains("empty"), "{empty}");

  std::fs::write(&file, "tester-token\n").expect("the file is written");

  let settings = Settings::read(&folder, Some(named)).expect("a file that reads stands");

  assert_eq!(settings.system_mail.credential().expect("it reads"), Some("tester-token".to_owned()));

  std::fs::remove_file(&file).expect("the file goes");

  assert!(
    settings
      .system_mail
      .credential()
      .unwrap_err()
      .to_string()
      .contains(&file.display().to_string())
  );

  let none = Settings::read(&folder, Some(environment(&[]))).expect("no file named stands");

  assert_eq!(none.system_mail.credential().expect("none is not a failure"), None);

  let _ = std::fs::remove_dir_all(&folder);
}

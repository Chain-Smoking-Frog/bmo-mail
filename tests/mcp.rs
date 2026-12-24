//! The tools the plugin lists, each input and output a schema carrying the definitions it uses and no other.

use bmo_mail::client::MailClient;
use bmo_mail::mcp::{MailServer, ToolFailure, tools};
use serde_json::{Value, json};

/// Fails unless the schema's `$defs` are exactly the ones its body refers to, directly or through each other.
fn assert_only_used_definitions(schema: &Value, what: &str) {
  let empty = serde_json::Map::new();
  let definitions = schema["$defs"].as_object().unwrap_or(&empty);
  let mut body = schema.clone();
  body.as_object_mut().unwrap().remove("$defs");
  let mut reached: Vec<String> = Vec::new();
  let mut pending = vec![body];
  while let Some(value) = pending.pop() {
    let mut found = Vec::new();
    collect_references(&value, &mut found);
    for reference in found {
      let name = reference
        .strip_prefix("#/$defs/")
        .unwrap_or_else(|| panic!("{what}: {reference} is not a definition of the schema"));
      let definition = definitions
        .get(name)
        .unwrap_or_else(|| panic!("{what}: {name} is referred to but not defined"));
      if !reached.iter().any(|known| known == name) {
        reached.push(name.to_owned());
        pending.push(definition.clone());
      }
    }
  }
  let mut defined: Vec<&String> = definitions.keys().collect();
  defined.sort();
  reached.sort();
  assert_eq!(
    defined,
    reached.iter().collect::<Vec<_>>(),
    "{what}: its definitions are not exactly the ones it uses"
  );
}

fn collect_references(value: &Value, found: &mut Vec<String>) {
  match value {
    Value::Object(object) => {
      if let Some(Value::String(reference)) = object.get("$ref") {
        found.push(reference.clone());
      }
      object.values().for_each(|value| collect_references(value, found));
    }
    Value::Array(values) => values.iter().for_each(|value| collect_references(value, found)),
    _ => {}
  }
}

#[test]
fn every_listed_schema_carries_exactly_the_definitions_it_uses() {
  let listed = MailServer::new(MailClient::new("http://127.0.0.1:9", "x")).listed();

  assert!(!listed.is_empty(), "the server lists no tool");
  for tool in listed {
    let input = Value::Object(tool.input_schema.as_ref().clone());
    let output =
      Value::Object(tool.output_schema.expect("a listed tool has an output schema").as_ref().clone());

    assert_only_used_definitions(&input, &format!("{} input", tool.name));
    assert_only_used_definitions(&output, &format!("{} output", tool.name));
  }
}

#[tokio::test]
async fn a_send_without_a_revision_is_refused_before_any_route_is_asked() {
  let send = tools()
    .into_iter()
    .find(|tool| tool.name == "mail_send")
    .expect("the server lists mail_send");
  let asked = json!({ "accountName": "box", "draftId": "d1" });
  // Nothing listens there, so a call that reached for a route would answer `Client`.
  let answered = send.call(MailClient::new("http://127.0.0.1:9", "x"), asked).await;

  assert!(
    matches!(&answered, Err(ToolFailure::Arguments(why)) if why.contains("revision")),
    "{answered:?}"
  );
}

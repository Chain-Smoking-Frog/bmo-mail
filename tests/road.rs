//! The road mail's calls to another unit travel: the unit's socket beside its port where one answers on
//! this machine, its address everywhere else (`docs/api.md`, 「What the service reaches」).
//!
//! Every unit's client stands on one `Reach`, which builds its client from the address the settings name,
//! so the road is checked from that one place: a stand-in unit answers the receiver's read of the account
//! a supervisor acts as with the road it was reached by.

use axum::Router;
use axum::routing::get;
use bmo_mail::clients::receiver::Receiver;
use bmo_mail::settings::Upstream;
use receiver_client::ActingAccount;
use std::path::PathBuf;

/// The accounts the stand-ins give, which say the road a call took.
const ADDRESS: i64 = 1;
const SOCKET: i64 = 2;

/// A stand-in unit, answering the receiver's read with the road it was reached by.
fn answered_on(road: i64) -> Router {
  Router::new().route(
    "/acting-account",
    get(move || async move {
      axum::Json(ActingAccount {
        supervisor: None,
        account: road,
        administrator: false,
        personal_round: None,
        folders: None,
      })
    }),
  )
}

/// The road the stand-in named, which its answer carries as the account it gave.
async fn road_a_call_took(base: &str) -> i64 {
  let upstream = Upstream {
    address: base.to_owned(),
    token: "unit-token".to_owned(),
    token_file: None::<PathBuf>,
  };
  let acting = Receiver::new(&upstream)
    .expect("the settings name the unit")
    .acting_for("agent", None)
    .await
    .expect("the unit answered");

  acting.account
}

#[tokio::test]
async fn a_call_to_a_unit_with_a_socket_beside_its_port_is_answered_on_that_socket() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let sockets = bmo_app_transport::beside(&listener);
  let held = sockets.into_iter().next().expect("the socket beside the port");
  // The road is answered by the listener and the path kept by its standing: the test serves on the
  // one and clears the other once its own assertion has run.
  let (on_socket, standing) = held.into_parts();
  let over_address = tokio::spawn(async move { axum::serve(listener, answered_on(ADDRESS)).await });
  let over_socket = tokio::spawn(async move { axum::serve(on_socket, answered_on(SOCKET)).await });

  let said = road_a_call_took(&base).await;

  assert_eq!(said, SOCKET, "the call reached the unit by its socket");
  over_address.abort();
  over_socket.abort();
  drop(standing);
}

#[tokio::test]
async fn a_call_to_a_unit_with_no_socket_beside_its_port_is_answered_on_its_address() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  if let Some(standing) = bmo_app_transport::path_for(&base) {
    let _ = std::fs::remove_file(standing);
  }
  let over_address = tokio::spawn(async move { axum::serve(listener, answered_on(ADDRESS)).await });

  let said = road_a_call_took(&base).await;

  assert_eq!(said, ADDRESS, "with no socket the address carries the call");
  over_address.abort();
}

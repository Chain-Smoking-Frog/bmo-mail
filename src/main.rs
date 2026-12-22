//! `bmo-mail`: the service and its command in one binary (`docs/api.md`, 「The command」).

use std::process::ExitCode;

use bmo_mail::NOUNS;
use bmo_mail::client::MailClient;
use bmo_mail::settings::Settings;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "bmo-mail", version = bmo_mail::VERSION, about = "Mailboxes read, written and watched behind one API")]
struct Command {
  #[command(subcommand)]
  word: Word,
}

#[derive(Subcommand)]
enum Word {
  /// Opens the store, starts the watchers and answers the routes.
  Serve,
  /// Whether the service the settings name answers ready; ends 0 where it does.
  Health,
  /// The harness plugin's MCP server on standard input and output, calling the service through its client.
  Mcp {
    /// The service's address; `http://` and the settings' `server.listen` where none is given.
    #[arg(long, env = "BMO_MAIL_ADDRESS")]
    address: Option<String>,
    /// The service's bearer token; the settings' `server.token` where none is given.
    #[arg(long, env = "BMO_MAIL_TOKEN")]
    token: Option<String>,
    /// The owner key the tools act for: the account id of the person the plugin's harness works for. It grants
    /// nothing; the service answers that key what its relations give it.
    #[arg(long, env = "BMO_MAIL_OWNER")]
    owner: String,
  },
  /// How a console reaches the service, as one JSON object the testbed's console probe reads; it prints both
  /// credentials, so only the deployment runs it.
  ConsoleReach,
  /// Answers one call of the hosted tool, protocol 1, read on standard input, on standard output.
  Tool,
  /// The nouns this command carries for a host to dispatch, one a line: none.
  Nouns,
}

#[tokio::main]
async fn main() -> ExitCode {
  // Every TLS connection the service opens, to the mail servers and to the open web, runs on one crypto
  // provider, chosen here before any is opened.
  let _ = tokio_rustls::rustls::crypto::ring::default_provider().install_default();

  // Usage the command does not take ends 1; help and the version end 0.
  let command = match Command::try_parse() {
    Ok(command) => command,
    Err(why) => {
      let _ = why.print();
      return if why.use_stderr() { ExitCode::FAILURE } else { ExitCode::SUCCESS };
    }
  };

  if let Word::Nouns = command.word {
    NOUNS.iter().for_each(|noun| println!("{noun}"));
    return ExitCode::SUCCESS;
  }

  // The hosted tool reads the deployment's settings from the data root its call's record names.
  if let Word::Tool = command.word {
    let mut input = String::new();

    if let Err(why) = std::io::Read::read_to_string(&mut std::io::stdin(), &mut input) {
      eprintln!("bmo-mail: the call could not be read: {why}");
      return ExitCode::FAILURE;
    }
    println!("{}", bmo_mail::tool::answer(&input, chrono::Utc::now()).await);

    return ExitCode::SUCCESS;
  }

  let settings = match Settings::load() {
    Ok(settings) => settings,
    Err(why) => {
      eprintln!("bmo-mail: {why}");
      return ExitCode::FAILURE;
    }
  };
  let done = match command.word {
    Word::Serve => bmo_mail::serve(settings).await,
    Word::Health => bmo_mail::health::ask(&settings).await,
    Word::Mcp {
      address,
      token,
      owner,
    } => {
      let address = address.unwrap_or_else(|| format!("http://{}", settings.server.listen));
      let token = token.unwrap_or_else(|| settings.server.token.clone());

      bmo_mail::mcp::serve(MailClient::new(address, token).acting_for(owner)).await
    }
    Word::ConsoleReach => {
      println!("{}", bmo_mail::console::reach(&settings));
      Ok(())
    }
    Word::Nouns => Ok(()),
    Word::Tool => unreachable!("the tool is answered before the settings are read"),
  };

  match done {
    Ok(()) => ExitCode::SUCCESS,
    Err(why) => {
      eprintln!("bmo-mail: {why}");
      ExitCode::FAILURE
    }
  }
}

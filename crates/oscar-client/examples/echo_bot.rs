//! A bot that answers every message with the same text and logs everything
//! else that happens.
//!
//! ```sh
//! cargo run -p oscar-client --example echo_bot -- 127.0.0.1 5190 100001 secret
//! ```

use oscar_client::{Client, Config, Credentials, Event, Status, Uin};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let [host, port, uin, password] = args.as_slice() else {
        eprintln!("usage: echo_bot <host> <port> <uin> <password>");
        std::process::exit(2);
    };
    let uin: Uin = uin.parse()?;

    let config = Config::new(host.clone(), port.parse()?).with_initial_status(Status::FreeForChat);
    let (client, mut events) =
        Client::connect(config, Credentials::new(uin, password.clone())).await?;
    println!("signed on as {}", client.uin());

    while let Some(event) = events.recv().await {
        match event {
            Event::MessageReceived(message) => {
                println!("{}: {}", message.from, message.text);
                // answer from a separate task so a slow reply never blocks
                // the event loop
                let client = client.clone();
                tokio::spawn(async move {
                    if let Err(e) = client.send_message(message.from, message.text).await {
                        eprintln!("reply failed: {e}");
                    }
                });
            }
            Event::AuthorizationRequested { uin, reason } => {
                println!("{uin} asks for authorization: {reason}");
                client.respond_authorization(uin, true, "welcome").await?;
            }
            Event::RosterLoaded(roster) => {
                println!("contact list: {} contacts", roster.contacts().len());
            }
            Event::Connected { uin, status } => println!("connected as {uin} ({status:?})"),
            Event::Reconnecting { attempt, delay } => {
                println!("reconnecting #{attempt} in {delay:?}");
            }
            Event::Disconnected { reason } => println!("disconnected: {reason:?}"),
            other => println!("{other:?}"),
        }
    }
    Ok(())
}

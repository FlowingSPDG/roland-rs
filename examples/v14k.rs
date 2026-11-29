//! Minimal V-1-4K example: log in, switch PGM, CUT, then print poll events.
//!
//! ```text
//! cargo run --example v14k -- 192.168.0.10 12345678
//! ```

use std::time::{Duration, Instant};

use roland_rs::devices::v14k::{command, types::Source, SessionConfig};
use roland_rs::V14kClient;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let host = args.next().unwrap_or_else(|| "192.168.0.10".to_string());
    let password = args.next().unwrap_or_else(|| "00000000".to_string());

    let config = SessionConfig {
        password,
        fetch_memory_names: false,
        ..SessionConfig::default()
    };
    let mut client = V14kClient::connect(&host, config)?;
    client.login(Duration::from_secs(5))?;
    println!("logged in");

    let (model, version) = client.ver()?;
    println!("{model} firmware {version}");

    client.execute(command::pgm(Source::Hdmi1), Duration::from_secs(2))?;
    client.execute(command::cut(), Duration::from_secs(2))?;
    println!("PGM set to HDMI1 and CUT performed");

    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if let Some(event) = client.next_event(Duration::from_millis(500))? {
            println!("{event}");
        }
    }
    Ok(())
}

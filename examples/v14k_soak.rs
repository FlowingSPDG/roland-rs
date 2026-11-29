//! V-1-4K soak test: keep polling for hours and report drift / stalls.
//!
//! ```text
//! cargo run --features tokio --example v14k_soak -- 192.168.0.10 12345678 --hours 24
//! cargo run --features tokio --example v14k_soak -- 192.168.0.10 12345678 --hours 1 --write
//! ```
//!
//! Every minute it prints the elapsed time, reconnect count, poll state and the
//! number of pending (unanswered) commands. A healthy run keeps
//! `pending` near zero, never stalls and reconnects only when the device or the
//! network actually drops. With `--write` it also re-sends the current
//! transition settings every ten minutes to exercise the write path.

use std::time::{Duration, Instant};

use roland_rs::devices::v14k::types::{TransitionKind, TransitionTarget, TransitionTime};
use roland_rs::devices::v14k::{command, SessionConfig};
use roland_rs::{AsyncV14kClient, V14kError};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let host = args.next().unwrap_or_else(|| "192.168.0.10".to_string());
    let password = args.next().unwrap_or_else(|| "00000000".to_string());

    let mut hours = 1.0_f64;
    let mut write = false;
    let mut rest = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--hours" => {
                if let Some(value) = args.next() {
                    hours = value.parse().unwrap_or(1.0);
                }
            }
            "--write" => write = true,
            other => rest.push(other.to_string()),
        }
    }
    let _ = rest;

    let deadline = Instant::now() + Duration::from_secs_f64(hours * 3600.0);
    let started = Instant::now();
    let mut reconnects = 0u32;
    let mut errors = 0u32;
    let mut last_report = Instant::now();
    let mut last_write = Instant::now();
    let mut backoff = 1u64;

    println!("soak: host={host} duration={hours}h write={write} started={started:?}");

    'outer: loop {
        if Instant::now() >= deadline {
            break;
        }
        let config = SessionConfig {
            password: password.clone(),
            ..SessionConfig::default()
        };
        let mut client = match AsyncV14kClient::connect(&host, config).await {
            Ok(client) => client,
            Err(err) => {
                errors += 1;
                println!("connect failed: {err}; retrying in {backoff}s");
                tokio::time::sleep(Duration::from_secs(backoff)).await;
                backoff = (backoff * 2).min(30);
                continue;
            }
        };
        if let Err(err) = client.login(Duration::from_secs(8)).await {
            errors += 1;
            match err {
                V14kError::Authentication(reason) => {
                    println!("authentication failed ({reason}); stopping");
                    break 'outer;
                }
                other => {
                    println!("login failed: {other}; retrying in {backoff}s");
                    tokio::time::sleep(Duration::from_secs(backoff)).await;
                    backoff = (backoff * 2).min(30);
                    continue;
                }
            }
        }
        backoff = 1;
        if let Ok((model, version)) = client.ver().await {
            println!("connected to {model} firmware {version}");
        }

        loop {
            if Instant::now() >= deadline {
                println!("soak finished");
                break 'outer;
            }
            let mut events = Vec::new();
            match client.step(Duration::from_millis(100), &mut events).await {
                Ok(()) => {
                    if write && last_write.elapsed() >= Duration::from_secs(600) {
                        last_write = Instant::now();
                        let _ = client
                            .execute(
                                command::transition_kind(TransitionKind::Mix),
                                Duration::from_secs(3),
                            )
                            .await;
                        let _ = client
                            .execute(
                                command::transition_time(
                                    TransitionTarget::Mix,
                                    TransitionTime::new(10).unwrap_or_else(|_| unreachable!()),
                                ),
                                Duration::from_secs(3),
                            )
                            .await;
                    }
                    if last_report.elapsed() >= Duration::from_secs(60) {
                        last_report = Instant::now();
                        let state = client.state();
                        println!(
                            "t={:>5}s reconnects={reconnects} errors={errors} pending={} pgm={:?} tally_hdmi1={:?} fader={:?}",
                            started.elapsed().as_secs(),
                            client.session().pending_len(),
                            state.pgm,
                            state.tally[0],
                            state.video_fader,
                        );
                    }
                }
                Err(V14kError::Authentication(reason)) => {
                    println!("authentication failed mid-session ({reason}); stopping");
                    break 'outer;
                }
                Err(err) => {
                    errors += 1;
                    reconnects += 1;
                    println!(
                        "connection lost ({err}) after {}s; reconnecting in {backoff}s",
                        started.elapsed().as_secs()
                    );
                    tokio::time::sleep(Duration::from_secs(backoff)).await;
                    backoff = (backoff * 2).min(30);
                    continue 'outer;
                }
            }
        }
    }

    Ok(())
}

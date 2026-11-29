//! V-1-4K hardware probe.
//!
//! Prints the raw login exchange, then asks every documented query (plus the
//! queries the Companion module never used) so that undocumented replies,
//! alternate spellings and unsupported commands can be recorded in
//! `docs/v14k-protocol-notes.md`.
//!
//! ```text
//! cargo run --features tokio --example v14k_hwcheck -- 192.168.0.10 12345678
//! cargo run --features tokio --example v14k_hwcheck -- 192.168.0.10 12345678 --hidden
//! cargo run --features tokio --example v14k_hwcheck -- 192.168.0.10 12345678 --hidden --write
//! ```
//!
//! Without `--write` the tool only sends read-only queries. `--write` adds a few
//! commands that rewrite the current value (`TRS:MIX;`, `TIM:MIX,10;`,
//! `ROISW:OFF;`) and a PST/B 1 panel-button press/release; it never changes the
//! program output. `--hidden` adds the SysEx-only probes listed in
//! `docs/v14k-hidden-features.md` (meters, wipe/PinP settings, panel lock,
//! memory save/fade, direct memory reads).

use std::time::{Duration, Instant};

use roland_rs::devices::v14k::address::memory_name_address;
use roland_rs::devices::v14k::command::{self, panel_button, V14kCommand};
use roland_rs::devices::v14k::types::{
    AudioBus, AudioInput, Camera, InputChannel, InputScan, MeterSource, OnOff, OutputPort, Roi,
    Source, TransitionKind, TransitionTarget, TransitionTime,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const LOGIN_TIMEOUT: Duration = Duration::from_secs(8);
const PROBE_GAP: Duration = Duration::from_millis(300);
const READ_SLICE: Duration = Duration::from_millis(200);

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let host = args.next().unwrap_or_else(|| "192.168.0.10".to_string());
    let password = args.next().unwrap_or_else(|| "00000000".to_string());
    let mut write = false;
    let mut hidden = false;
    for arg in args {
        match arg.as_str() {
            "--write" => write = true,
            "--hidden" => hidden = true,
            other => eprintln!("ignoring unknown argument {other}"),
        }
    }

    let started = Instant::now();
    let mut stream = TcpStream::connect((host.as_str(), 8023)).await?;
    stream.set_nodelay(true)?;
    println!(
        "{} connected, waiting for the password prompt",
        stamp(started)
    );

    let banner = read_until(&mut stream, started, "password", LOGIN_TIMEOUT).await?;
    if !banner {
        eprintln!("no password prompt (does the device have a password set?)");
    }
    send_password(&mut stream, started, &password).await?;
    if !read_until(&mut stream, started, "welcome", LOGIN_TIMEOUT).await? {
        eprintln!("no welcome banner; login likely failed");
        return Ok(());
    }
    println!("{} logged in", stamp(started));

    println!("\n== documented queries ==");
    let probes = probes();
    let mut answered = 0usize;
    let mut silent = Vec::new();
    for (label, command) in &probes {
        send(&mut stream, started, command).await?;
        let chunks = read_for(&mut stream, started, PROBE_GAP).await?;
        if chunks.iter().all(|chunk| chunk.is_empty()) {
            silent.push(*label);
        } else {
            answered += 1;
        }
    }

    if hidden {
        println!("\n== hidden-feature probes (read only) ==");
        let hidden = hidden_probes();
        for (label, command) in &hidden {
            send(&mut stream, started, command).await?;
            let chunks = read_for(&mut stream, started, PROBE_GAP).await?;
            if chunks.iter().all(|chunk| chunk.is_empty()) {
                silent.push(*label);
            } else {
                answered += 1;
            }
        }
    }

    println!("\n== tally auto-send ==");
    send(&mut stream, started, &command::tally_auto_send_on()).await?;
    println!("waiting 5 s for unsolicited DTH:0C01xx pushes…");
    let pushes = read_for(&mut stream, started, Duration::from_secs(5)).await?;
    if pushes.iter().all(|chunk| chunk.is_empty()) {
        println!("no unsolicited tally pushes observed");
    }
    send(&mut stream, started, &command::tally()).await?;
    let _ = read_for(&mut stream, started, PROBE_GAP).await?;

    if write {
        println!("\n== safe writes ==");
        let writes = [
            command::transition_kind(TransitionKind::Mix),
            command::transition_time(
                TransitionTarget::Mix,
                TransitionTime::new(10).unwrap_or_else(|_| unreachable!()),
            ),
            command::roi_mode(OnOff::Off),
            command::input_scan(InputScan::Normal),
        ];
        for command in &writes {
            send(&mut stream, started, command).await?;
            let _ = read_for(&mut stream, started, PROBE_GAP).await?;
        }

        println!("panel emulation: PST/B 1 press and release (preview bus only)");
        for command in [
            command::panel_button_press(panel_button::PST_B_1).unwrap_or_else(|_| unreachable!()),
            command::panel_button_release(panel_button::PST_B_1).unwrap_or_else(|_| unreachable!()),
        ] {
            send(&mut stream, started, &command).await?;
            let _ = read_for(&mut stream, started, Duration::from_millis(150)).await?;
        }
    }

    println!("\n== summary ==");
    println!(
        "documented/extended probes answered: {answered}/{}",
        probes.len()
    );
    if silent.is_empty() {
        println!("every probe answered");
    } else {
        println!("no reply to: {}", silent.join(", "));
    }
    Ok(())
}

/// Probes for the features listed in `docs/v14k-hidden-features.md`.
///
/// All of them are read only; a missing reply means the firmware does not
/// implement the command/address.
fn hidden_probes() -> Vec<(&'static str, V14kCommand)> {
    let mut probes = vec![
        ("MTRLV:PFL", command::meter_levels(MeterSource::Pfl)),
        ("MTRLV:AFL", command::meter_levels(MeterSource::Afl)),
        (
            "MTRCH:0",
            command::meter_channel(0).unwrap_or_else(|_| unreachable!()),
        ),
        (
            "MTRCH:21",
            command::meter_channel(21).unwrap_or_else(|_| unreachable!()),
        ),
        ("GRLV", command::compressor_gain_levels()),
        (
            "GRCH:0",
            command::compressor_gain_channel(0).unwrap_or_else(|_| unreachable!()),
        ),
        ("AMLV", command::automix_levels()),
        (
            "AMCH:0",
            command::automix_channel(0).unwrap_or_else(|_| unreachable!()),
        ),
        ("SPLV", command::signal_peak_levels()),
        (
            "SPCH:0",
            command::signal_peak_channel(0).unwrap_or_else(|_| unreachable!()),
        ),
        (
            "AUXLV:AUX1",
            command::aux_levels(AudioBus::Aux1).unwrap_or_else(|_| unreachable!()),
        ),
        (
            "AUXLV:AUX2",
            command::aux_levels(AudioBus::Aux2).unwrap_or_else(|_| unreachable!()),
        ),
        (
            "AUXCH:0",
            command::aux_channel(0).unwrap_or_else(|_| unreachable!()),
        ),
        (
            "AUXCH:13",
            command::aux_channel(13).unwrap_or_else(|_| unreachable!()),
        ),
        (
            "QVISRC:0",
            command::qvisrc(0).unwrap_or_else(|_| unreachable!()),
        ),
        ("QVIST:HDMI1", command::qinput_signal(Source::Hdmi1)),
        (
            "QVIS:INPUT1",
            command::qinput_assign(InputChannel::new(1).unwrap_or_else(|_| unreachable!())),
        ),
        ("QIAL:XLR1", command::qaudio_input_level(AudioInput::Xlr1)),
        ("QOAL:MAIN", command::qaudio_output_level(AudioBus::Main)),
        ("QIAM:HDMI1", command::qaudio_input_mute(AudioInput::Hdmi1)),
        ("QOAM:MAIN", command::qaudio_output_mute(AudioBus::Main)),
        ("QADT:HDMI1", command::qaudio_input_delay(AudioInput::Hdmi1)),
        ("QIAS:XLR1", command::qaudio_input_solo(AudioInput::Xlr1)),
        (
            "QCAMPTS:CAMERA1",
            command::qcamera_pt_speed(Camera::new(1).unwrap_or_else(|_| unreachable!())),
        ),
        (
            "QCAMAFC:CAMERA1",
            command::qcamera_auto_focus(Camera::new(1).unwrap_or_else(|_| unreachable!())),
        ),
        (
            "QCAMAEP:CAMERA1",
            command::qcamera_auto_exposure(Camera::new(1).unwrap_or_else(|_| unreachable!())),
        ),
        (
            "QCAMPR:CAMERA1",
            command::qcamera_preset(Camera::new(1).unwrap_or_else(|_| unreachable!())),
        ),
    ];
    probes.extend([
        (
            "RQH:001204 fader base",
            command::rqh(roland_rs::devices::v14k::address::FADER_BASE, 1),
        ),
        (
            "RQH:020105 panel op",
            command::rqh(roland_rs::devices::v14k::address::PANEL_OPERATION, 1),
        ),
        (
            "RQH:020109 fade time",
            command::rqh(roland_rs::devices::v14k::address::OUTPUT_FADE_TIME, 1),
        ),
        (
            "RQH:000B02 wipe type",
            command::rqh(roland_rs::devices::v14k::address::WIPE_TYPE, 1),
        ),
        (
            "RQH:020200 panel lock",
            command::rqh(roland_rs::devices::v14k::address::PANEL_LOCK_BASE, 1),
        ),
        (
            "RQH:000C02 PinP type",
            command::rqh(addr(0x00, 0x0C, 0x02), 1),
        ),
        (
            "RQH:000C07 PinP size",
            command::rqh(addr(0x00, 0x0C, 0x07), 2),
        ),
        (
            "RQH:0A0000 memory ctrl",
            command::rqh(addr(0x0A, 0x00, 0x00), 5),
        ),
        (
            "RQH:020303 mem fade",
            command::rqh(roland_rs::devices::v14k::address::MEMORY_FADE_TIME, 1),
        ),
        (
            "RQH:020400 mem exist",
            command::rqh(addr(0x02, 0x04, 0x00), 8),
        ),
        (
            "RQH:100000 mem1 head",
            command::rqh(addr(0x10, 0x00, 0x00), 12),
        ),
        (
            "RQH:020100 system",
            command::rqh(addr(0x02, 0x01, 0x00), 10),
        ),
        (
            "RQH:013008 mix weight",
            command::rqh(addr(0x01, 0x30, 0x08), 1),
        ),
        (
            "RQH:013000 audio follow",
            command::rqh(addr(0x01, 0x30, 0x00), 1),
        ),
        (
            "RQH:020802 scan time",
            command::rqh(addr(0x02, 0x08, 0x02), 1),
        ),
        (
            "RQH:600000 mem1 name",
            command::rqh(memory_name_address(0, 0), 8),
        ),
    ]);
    probes
}

fn probes() -> Vec<(&'static str, V14kCommand)> {
    let mut probes = vec![
        ("VER", command::ver()),
        ("TLY", command::tally()),
        ("QPGM", command::qpgm()),
        ("QPST", command::qpst()),
        ("QVFL", command::qvideo_fader()),
        ("QATG", command::qauto_transition()),
        ("QTRS", command::qtransition_kind()),
        ("QTIM:MIX", command::qtransition_time(TransitionTarget::Mix)),
        (
            "QTIM:DSK1",
            command::qtransition_time(TransitionTarget::Dsk1),
        ),
        ("QFTB", command::qoutput_fade()),
        ("QPPS:PinP1", command::qpinp_pgm()),
        ("QPPW:PinP1", command::qpinp_pvw()),
        ("QDSK:DSK1", command::qdsk_pgm()),
        ("QDVW:DSK1", command::qdsk_pvw()),
        ("QDSS:DSK1", command::qdsk_source()),
        ("QSPS:SPLIT1", command::qsplit()),
        ("QROISW", command::qroi_mode()),
        ("QVOS:HDMI3", command::qoutput_assign(OutputPort::HDMI3)),
        ("QVOS:HDMI4", command::qoutput_assign(OutputPort::HDMI4)),
        ("QMEM", command::qmemory()),
        ("QASW", command::qauto_switching()),
        ("QATM", command::qauto_mixing()),
    ];
    probes.extend([
        ("QKYL:DSK1", command::qdsk_level()),
        ("QKYG:DSK1", command::qdsk_gain()),
        ("QHDCP", command::qhdcp()),
        ("QTPT", command::qtest_pattern()),
        ("QTTN", command::qtest_tone()),
        ("QBSY", command::qbusy()),
        ("QPIP:PinP1", command::qpinp_position()),
        ("QSPT:SPLIT1", command::qsplit_position()),
        ("QROIZM:ROI1", command::qroi_zoom(Roi::ROI1)),
        ("QROIPT:ROI1", command::qroi_position(Roi::ROI1)),
        (
            "QIAL:XLR1",
            command::qaudio_input_level(roland_rs::devices::v14k::types::AudioInput::Xlr1),
        ),
        (
            "QOAL:MAIN",
            command::qaudio_output_level(roland_rs::devices::v14k::types::AudioBus::Main),
        ),
        (
            "QIAM:HDMI1",
            command::qaudio_input_mute(roland_rs::devices::v14k::types::AudioInput::Hdmi1),
        ),
        (
            "QOAM:MAIN",
            command::qaudio_output_mute(roland_rs::devices::v14k::types::AudioBus::Main),
        ),
        (
            "QADT:HDMI1",
            command::qaudio_input_delay(roland_rs::devices::v14k::types::AudioInput::Hdmi1),
        ),
        (
            "QHPF:HDMI1",
            command::qaudio_input_hpf(roland_rs::devices::v14k::types::AudioInput::Hdmi1),
        ),
        (
            "QGATE:HDMI1",
            command::qaudio_input_gate(roland_rs::devices::v14k::types::AudioInput::Hdmi1),
        ),
        (
            "QIAS:XLR1",
            command::qaudio_input_solo(roland_rs::devices::v14k::types::AudioInput::Xlr1),
        ),
        (
            "QAOS:HDMI1",
            command::qaudio_output_assign(roland_rs::devices::v14k::types::AudioPort::Hdmi1),
        ),
        (
            "QVIS:INPUT1",
            command::qinput_assign(InputChannel::new(1).unwrap_or_else(|_| unreachable!())),
        ),
        (
            "QVISRC:0",
            command::qvisrc(0).unwrap_or_else(|_| unreachable!()),
        ),
        ("QVIST:HDMI1", command::qinput_signal(Source::Hdmi1)),
        ("ACS", command::acs()),
        ("RQH:600000", command::rqh(memory_name_address(0, 0), 1)),
    ]);
    probes
}

fn addr(high: u8, mid: u8, low: u8) -> roland_rs::Address {
    roland_rs::Address::new(high, mid, low)
}

fn stamp(started: Instant) -> String {
    format!("+{:>6}ms", started.elapsed().as_millis())
}

fn escape(bytes: &[u8]) -> String {
    let mut out = String::new();
    for &byte in bytes {
        match byte {
            b'\r' => out.push_str("\\r"),
            b'\n' => out.push_str("\\n"),
            b'\t' => out.push_str("\\t"),
            0x02 => out.push_str("\\x02"),
            0x06 => out.push_str("\\x06"),
            0x20..=0x7E => out.push(char::from(byte)),
            other => out.push_str(&format!("\\x{other:02X}")),
        }
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

async fn send(
    stream: &mut TcpStream,
    started: Instant,
    command: &V14kCommand,
) -> std::io::Result<()> {
    let bytes = command.encode_bytes();
    println!("{} TX \"{}\"", stamp(started), escape(&bytes));
    stream.write_all(&bytes).await?;
    stream.flush().await
}

async fn send_password(
    stream: &mut TcpStream,
    started: Instant,
    password: &str,
) -> std::io::Result<()> {
    let mut bytes = password.as_bytes().to_vec();
    bytes.push(b'\n');
    println!("{} TX \"{}\"", stamp(started), escape(&bytes));
    stream.write_all(&bytes).await?;
    stream.flush().await
}

/// Read everything that arrives within `window`, logging each chunk.
async fn read_for(
    stream: &mut TcpStream,
    started: Instant,
    window: Duration,
) -> std::io::Result<Vec<Vec<u8>>> {
    let deadline = Instant::now() + window;
    let mut chunks = Vec::new();
    let mut buf = [0u8; 1024];
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match tokio::time::timeout(remaining.min(READ_SLICE), stream.read(&mut buf)).await {
            Err(_) => {}
            Ok(Ok(0)) => {
                println!("{} peer closed the connection", stamp(started));
                break;
            }
            Ok(Ok(n)) => {
                let chunk = buf[..n].to_vec();
                println!("{} RX \"{}\"", stamp(started), escape(&chunk));
                println!("{}    hex {}", stamp(started), hex(&chunk));
                chunks.push(chunk);
            }
            Ok(Err(err)) => return Err(err),
        }
    }
    Ok(chunks)
}

/// Wait until the accumulated text contains `marker` (ASCII case-insensitive).
async fn read_until(
    stream: &mut TcpStream,
    started: Instant,
    marker: &str,
    timeout: Duration,
) -> std::io::Result<bool> {
    let deadline = Instant::now() + timeout;
    let mut accumulated = Vec::new();
    while Instant::now() < deadline {
        let chunks = read_for(stream, started, Duration::from_millis(250)).await?;
        for chunk in chunks {
            accumulated.extend_from_slice(&chunk);
        }
        let text = String::from_utf8_lossy(&accumulated).to_ascii_lowercase();
        if text.contains(&marker.to_ascii_lowercase()) {
            return Ok(true);
        }
    }
    Ok(false)
}

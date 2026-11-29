//! Synchronous LAN client for the Roland V-1-4K.
//!
//! The client is a thin driver around [`V14kSession`](roland_core::devices::v14k::V14kSession):
//! the session owns the login sequence, the poll plan and the reply routing,
//! while this type moves bytes between the session and a `TcpStream`.
//!
//! Only one TCP connection at a time is expected. Close the V-1-4K RCS / Remote
//! application, or expect the device to refuse the login, when both are used.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use roland_core::devices::v14k::{
    command, AuthFailure, Event, LoginState, SessionConfig, V14kCommand, V14kSession, V14kState,
    TCP_PORT,
};

/// Error returned by the V-1-4K clients.
#[derive(Debug)]
pub enum V14kError {
    /// Protocol or session error.
    Protocol(roland_core::devices::v14k::Error),
    /// Socket error.
    Io(std::io::Error),
    /// The device closed the connection.
    ConnectionClosed,
    /// The operation did not complete before the deadline.
    Timeout,
    /// Authentication failed; the session will not retry.
    Authentication(AuthFailure),
}

impl std::fmt::Display for V14kError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Protocol(err) => write!(f, "protocol error: {err}"),
            Self::Io(err) => write!(f, "I/O error: {err}"),
            Self::ConnectionClosed => f.write_str("connection closed"),
            Self::Timeout => f.write_str("timed out"),
            Self::Authentication(reason) => write!(f, "authentication failed: {reason}"),
        }
    }
}

impl std::error::Error for V14kError {}

impl From<roland_core::devices::v14k::Error> for V14kError {
    fn from(value: roland_core::devices::v14k::Error) -> Self {
        Self::Protocol(value)
    }
}

impl From<std::io::Error> for V14kError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

/// Synchronous V-1-4K client (TCP 8023, password login, poll plan).
pub struct V14kClient {
    stream: TcpStream,
    session: V14kSession,
    started: Instant,
    read_buf: [u8; 512],
    pending_events: VecDeque<Event>,
}

impl V14kClient {
    /// Connect to a V-1-4K on the default LAN CONTROL port (8023).
    pub fn connect(host: &str, config: SessionConfig) -> Result<Self, V14kError> {
        Self::connect_on_port(host, TCP_PORT, config)
    }

    /// Connect on a custom TCP port.
    pub fn connect_on_port(
        host: &str,
        port: u16,
        config: SessionConfig,
    ) -> Result<Self, V14kError> {
        let stream = TcpStream::connect(format!("{host}:{port}"))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_millis(100)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        Ok(Self {
            stream,
            session: V14kSession::new(config),
            started: Instant::now(),
            read_buf: [0u8; 512],
            pending_events: VecDeque::new(),
        })
    }

    /// Cached device state.
    pub fn state(&self) -> &V14kState {
        self.session.state()
    }

    /// Login phase.
    pub fn login_state(&self) -> LoginState {
        self.session.login_state()
    }

    /// Access the underlying session (for configuration and diagnostics).
    pub fn session(&self) -> &V14kSession {
        &self.session
    }

    /// Milliseconds since the client was created.
    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// Run the login exchange (password prompt → welcome) until it completes.
    pub fn login(&mut self, timeout: Duration) -> Result<(), V14kError> {
        let deadline = Instant::now() + timeout;
        let mut events = Vec::new();
        loop {
            self.step(Duration::from_millis(100), &mut events)?;
            events.clear();
            match self.session.login_state() {
                LoginState::Ready => return Ok(()),
                LoginState::Failed(reason) => return Err(V14kError::Authentication(reason)),
                _ => {}
            }
            if Instant::now() >= deadline {
                return Err(V14kError::Timeout);
            }
        }
    }

    /// Queue a command. It is written by the next [`Self::step`] call.
    pub fn enqueue(&mut self, command: V14kCommand) -> Result<(), V14kError> {
        self.session.enqueue(command).map_err(V14kError::from)
    }

    /// Drive one I/O step: write every command that is currently due, then read
    /// once (waiting up to `timeout`).
    ///
    /// Events observed while processing the read are appended to `out`.
    pub fn step(&mut self, timeout: Duration, out: &mut Vec<Event>) -> Result<(), V14kError> {
        let now = self.now_ms();
        while let Some(command) = self.session.next_command(now) {
            self.stream.write_all(&command.encode_bytes())?;
        }
        self.stream.flush()?;

        if let LoginState::Failed(reason) = self.session.login_state() {
            return Err(V14kError::Authentication(reason));
        }

        self.stream.set_read_timeout(Some(timeout))?;
        match self.stream.read(&mut self.read_buf) {
            Ok(0) => return Err(V14kError::ConnectionClosed),
            Ok(n) => {
                let chunk = self.read_buf[..n].to_vec();
                self.session.feed(&chunk, now)?;
            }
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut => {}
            Err(err) => return Err(V14kError::Io(err)),
        }

        while let Some(event) = self.session.next_event() {
            out.push(event);
        }
        Ok(())
    }

    /// Send a command and wait for its acknowledgement (or an `ERR:` reply).
    ///
    /// Poll queries also resolve, so the returned event list may contain state
    /// updates that arrived meanwhile.
    pub fn execute(
        &mut self,
        command: V14kCommand,
        timeout: Duration,
    ) -> Result<Vec<Event>, V14kError> {
        let expected = command.encode_body();
        self.enqueue(command)?;
        let deadline = Instant::now() + timeout;
        let mut events: Vec<Event> = self.pending_events.drain(..).collect();
        let mut index = 0usize;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(V14kError::Timeout);
            }
            self.step(remaining.min(Duration::from_millis(50)), &mut events)?;
            for event in &events[index..] {
                if is_completion(event, &expected) {
                    return Ok(events);
                }
            }
            index = events.len();
        }
    }

    /// Read and dispatch the next event, or `None` when nothing arrived before
    /// `timeout`.
    pub fn next_event(&mut self, timeout: Duration) -> Result<Option<Event>, V14kError> {
        if let Some(event) = self.pending_events.pop_front() {
            return Ok(Some(event));
        }
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            let mut events = Vec::new();
            self.step(remaining.min(Duration::from_millis(50)), &mut events)?;
            let mut iter = events.into_iter();
            let first = iter.next();
            self.pending_events.extend(iter);
            if first.is_some() {
                return Ok(first);
            }
        }
    }

    /// `VER;` → `(product, version)`.
    pub fn ver(&mut self) -> Result<(String, String), V14kError> {
        let events = self.execute(command::ver(), Duration::from_secs(2))?;
        for event in events {
            if let Event::Version { product, version } = event {
                return Ok((product, version));
            }
        }
        Err(V14kError::Timeout)
    }
}

/// `true` when `event` completes the command that produced `expected`.
pub(crate) fn is_completion(event: &Event, expected: &str) -> bool {
    match event {
        Event::Ack {
            command: Some(command),
        } => command == expected,
        Event::Err { .. } => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_matches_ack_of_the_same_command() {
        let event = Event::Ack {
            command: Some("CUT;".to_string()),
        };
        assert!(is_completion(&event, "CUT;"));
        assert!(!is_completion(&event, "PGM:HDMI1;"));
    }

    #[test]
    fn any_error_completes_the_wait() {
        let event = Event::Err {
            code: roland_core::devices::v14k::DeviceError::OutOfRange,
            command: Some("PGM:HDMI1;".to_string()),
        };
        assert!(is_completion(&event, "PGM:HDMI1;"));
    }
}

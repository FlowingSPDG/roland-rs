//! Tokio client for the Roland V-1-4K (enable the `tokio` feature).
//!
//! [`AsyncV14kClient`] owns a [`V14kSession`] and a Tokio `TcpStream`. The
//! caller drives it with [`AsyncV14kClient::step`], which writes any command the
//! session wants to send and then reads once with a timeout. That shape fits a
//! Stream Deck plugin `select!` loop: call `step` every tick, forward the events
//! to the UI, and queue key presses with [`AsyncV14kClient::enqueue`].

use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use roland_core::devices::v14k::{
    command, AuthFailure, Event, LoginState, SessionConfig, V14kCommand, V14kSession, V14kState,
    TCP_PORT,
};

use crate::v14k_client::{is_completion, V14kError};

/// Asynchronous V-1-4K client.
pub struct AsyncV14kClient {
    stream: TcpStream,
    session: V14kSession,
    started: Instant,
    read_buf: [u8; 512],
}

impl AsyncV14kClient {
    /// Connect to a V-1-4K on the default LAN CONTROL port (8023).
    pub async fn connect(host: &str, config: SessionConfig) -> Result<Self, V14kError> {
        Self::connect_on_port(host, TCP_PORT, config).await
    }

    /// Connect on a custom TCP port.
    pub async fn connect_on_port(
        host: &str,
        port: u16,
        config: SessionConfig,
    ) -> Result<Self, V14kError> {
        let stream = TcpStream::connect(format!("{host}:{port}")).await?;
        stream.set_nodelay(true)?;
        Ok(Self {
            stream,
            session: V14kSession::new(config),
            started: Instant::now(),
            read_buf: [0u8; 512],
        })
    }

    /// Connect and complete the login exchange.
    pub async fn connect_and_login(
        host: &str,
        config: SessionConfig,
        timeout: Duration,
    ) -> Result<Self, V14kError> {
        let mut client = Self::connect(host, config).await?;
        client.login(timeout).await?;
        Ok(client)
    }

    /// Cached device state.
    pub fn state(&self) -> &V14kState {
        self.session.state()
    }

    /// Login phase.
    pub fn login_state(&self) -> LoginState {
        self.session.login_state()
    }

    /// Access the underlying session.
    pub fn session(&self) -> &V14kSession {
        &self.session
    }

    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// Run the login exchange until it completes.
    pub async fn login(&mut self, timeout: Duration) -> Result<(), V14kError> {
        let deadline = Instant::now() + timeout;
        let mut events = Vec::new();
        loop {
            self.step(Duration::from_millis(100), &mut events).await?;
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

    /// Queue a command; it is written by the next [`Self::step`].
    pub fn enqueue(&mut self, command: V14kCommand) -> Result<(), V14kError> {
        self.session.enqueue(command).map_err(V14kError::from)
    }

    /// Write every command that is due, then read once with `timeout`.
    pub async fn step(&mut self, timeout: Duration, out: &mut Vec<Event>) -> Result<(), V14kError> {
        let now = self.now_ms();
        while let Some(command) = self.session.next_command(now) {
            self.stream.write_all(&command.encode_bytes()).await?;
        }
        self.stream.flush().await?;

        if let LoginState::Failed(reason) = self.session.login_state() {
            return Err(V14kError::Authentication(reason));
        }

        let mut chunk = self.read_buf;
        match tokio::time::timeout(timeout, self.stream.read(&mut chunk)).await {
            Err(_) => {}
            Ok(Ok(0)) => return Err(V14kError::ConnectionClosed),
            Ok(Ok(n)) => {
                let data = chunk[..n].to_vec();
                self.session.feed(&data, now)?;
            }
            Ok(Err(err)) => return Err(V14kError::Io(err)),
        }

        while let Some(event) = self.session.next_event() {
            out.push(event);
        }
        Ok(())
    }

    /// Send a command and wait for its acknowledgement or an `ERR:` reply.
    pub async fn execute(
        &mut self,
        command: V14kCommand,
        timeout: Duration,
    ) -> Result<Vec<Event>, V14kError> {
        let expected = command.encode_body();
        self.enqueue(command)?;
        let deadline = Instant::now() + timeout;
        let mut events = Vec::new();
        let mut index = 0usize;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(V14kError::Timeout);
            }
            self.step(remaining.min(Duration::from_millis(50)), &mut events)
                .await?;
            for event in &events[index..] {
                if is_completion(event, &expected) {
                    return Ok(events);
                }
            }
            index = events.len();
        }
    }

    /// Wait for the next event.
    pub async fn next_event(&mut self, timeout: Duration) -> Result<Option<Event>, V14kError> {
        let deadline = Instant::now() + timeout;
        let mut events = Vec::new();
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            self.step(remaining.min(Duration::from_millis(50)), &mut events)
                .await?;
            if let Some(event) = events.first().cloned() {
                return Ok(Some(event));
            }
        }
    }

    /// `VER;` → `(product, version)`.
    pub async fn ver(&mut self) -> Result<(String, String), V14kError> {
        let events = self.execute(command::ver(), Duration::from_secs(2)).await?;
        for event in events {
            if let Event::Version { product, version } = event {
                return Ok((product, version));
            }
        }
        Err(V14kError::Timeout)
    }

    /// `true` when the device asked for the password again and the session gave
    /// up; callers usually translate this into an "authentication failure"
    /// status instead of reconnecting.
    pub fn auth_failed(&self) -> Option<AuthFailure> {
        match self.session.login_state() {
            LoginState::Failed(reason) => Some(reason),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use roland_core::devices::v14k::types::{Source, TallyState};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_stub() -> (u16, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            socket.write_all(b"\x02Enter password: \n").await.unwrap();
            let mut password = vec![0u8; 32];
            let n = socket.read(&mut password).await.unwrap();
            assert!(password[..n].ends_with(b"\n"));
            assert_eq!(&password[..n], b"12345678\n");
            socket.write_all(b"Welcome to V-1-4K.\n").await.unwrap();

            let mut buffer = Vec::new();
            let mut chunk = [0u8; 512];
            loop {
                let n = socket.read(&mut chunk).await.unwrap();
                if n == 0 {
                    break;
                }
                buffer.extend_from_slice(&chunk[..n]);
                while let Some(position) = buffer.iter().position(|&byte| byte == b'\n') {
                    let line: Vec<u8> = buffer.drain(..=position).collect();
                    let text = String::from_utf8_lossy(&line).to_string();
                    let reply: &[u8] = if text.contains("CUT;") || text.contains("DTH:0C0100") {
                        b"\x02ACK;\n"
                    } else if text.contains("QPGM;") {
                        b"\x02PGM:HDMI2,INPUT1;\n"
                    } else if text.contains("TLY;") {
                        b"\x02TLY:0,1,0,0,0,0,0,0,0,0,0,0,0,0,0;\n"
                    } else {
                        b"\x02ACK;\n"
                    };
                    if socket.write_all(reply).await.is_err() {
                        return;
                    }
                }
            }
        });
        (port, handle)
    }

    #[tokio::test]
    async fn logs_in_cuts_and_learns_pgm_from_the_poll() {
        let (port, server) = spawn_stub().await;
        let config = SessionConfig {
            password: "12345678".to_string(),
            fetch_memory_names: false,
            poll_interval_ms: 200,
            ..SessionConfig::default()
        };
        let mut client = AsyncV14kClient::connect_on_port("127.0.0.1", port, config)
            .await
            .unwrap();
        client.login(Duration::from_secs(5)).await.unwrap();
        assert!(client.login_state().is_ready());

        let events = client
            .execute(command::cut(), Duration::from_secs(2))
            .await
            .unwrap();
        assert!(events.iter().any(|event| matches!(
            event,
            Event::Ack { command: Some(command) } if command == "CUT;"
        )));

        let deadline = Instant::now() + Duration::from_secs(5);
        while client.state().pgm != Some(Source::Hdmi2)
            || client.state().tally[1] != TallyState::Program
        {
            assert!(Instant::now() < deadline, "PGM was never learned");
            let mut events = Vec::new();
            client
                .step(Duration::from_millis(50), &mut events)
                .await
                .unwrap();
        }
        assert_eq!(client.state().pgm, Some(Source::Hdmi2));
        assert_eq!(client.state().tally[1], TallyState::Program);

        drop(client);
        server.abort();
    }

    #[tokio::test]
    async fn rejected_password_stops_the_login() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            loop {
                if socket.write_all(b"Enter password: \n").await.is_err() {
                    return;
                }
                let mut buf = [0u8; 32];
                if socket.read(&mut buf).await.unwrap_or(0) == 0 {
                    return;
                }
            }
        });

        let config = SessionConfig {
            password: "00000000".to_string(),
            auth_max_attempts: 1,
            ..SessionConfig::default()
        };
        let mut client = AsyncV14kClient::connect_on_port("127.0.0.1", port, config)
            .await
            .unwrap();
        let error = client.login(Duration::from_secs(3)).await.unwrap_err();
        assert!(matches!(
            error,
            V14kError::Authentication(roland_core::devices::v14k::AuthFailure::Rejected)
        ));
        server.abort();
    }
}

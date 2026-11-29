//! Sans-I/O session: login state machine, polling plan, reply routing.
//!
//! [`V14kSession`] never touches a socket and never reads the clock. The caller
//! feeds received bytes together with a monotonic millisecond timestamp, and
//! asks for the next command to send:
//!
//! ```no_run
//! use roland_core::devices::v14k::session::{SessionConfig, V14kSession};
//!
//! let mut session = V14kSession::new(SessionConfig {
//!     password: "12345678".to_string(),
//!     ..SessionConfig::default()
//! });
//! // socket.read(&mut buf) / socket.write_all(cmd.encode_bytes())
//! # let (now_ms, chunk): (u64, &[u8]) = (0, b"");
//! session.feed(chunk, now_ms).unwrap();
//! while let Some(event) = session.next_event() {
//!     println!("{event:?}");
//! }
//! while let Some(command) = session.next_command(now_ms) {
//!     println!("{}", command.encode_line());
//! }
//! ```
//!
//! The login sequence follows the device behaviour measured on firmware 1.x:
//! the switcher prints a password prompt, the client answers with the 8-digit
//! password followed by `LF` (no semicolon), and the device prints
//! `Welcome to V-1-4K.` on success. A rejected password is retried at most
//! [`SessionConfig::auth_max_attempts`] times because every failed attempt
//! makes the device wait longer before prompting again.

use alloc::collections::VecDeque;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;

use super::command::{self, V14kCommand};
use super::error::{AuthFailure, Error};
use super::parse::{parse_line, DeviceError, Segment};
use super::state::{StateUpdate, V14kState};
use super::types::{InputChannel, OnOff, Source, TallyState};
use super::TALLY_COUNT;

/// Text printed by the device before the password prompt.
pub const PASSWORD_PROMPT: &str = "password";

/// Text printed by the device after a successful login.
pub const WELCOME_BANNER: &str = "Welcome";

/// Session behaviour knobs.
#[derive(Debug, Clone)]
pub struct SessionConfig {
    /// Network password (8 characters; may be empty when none is configured).
    pub password: String,
    /// Delay between two polling cycles, in milliseconds (default 3000).
    pub poll_interval_ms: u32,
    /// Minimum gap between two outbound commands, in milliseconds.
    ///
    /// The official SysEx notes require at least 20 ms between consecutive
    /// frames; 50 ms keeps the 19-query poll cycle comfortably inside a
    /// 3-second interval.
    pub poll_gap_ms: u32,
    /// Enable the periodic state poll (default `true`).
    pub poll_enabled: bool,
    /// Enable unsolicited tally pushes after login (`DTH:0C0100,01;`).
    pub tally_auto_send: bool,
    /// Read the 64 scene-memory name characters once after login.
    pub fetch_memory_names: bool,
    /// Add the queries that the official document lists but the Companion
    /// module never polled (DSK level/gain, HDCP, test pattern/tone, busy).
    ///
    /// Leave this off until `examples/v14k_hwcheck.rs` has confirmed they are
    /// answered by the device in use.
    pub extended_queries: bool,
    /// Maximum accepted response line length.
    pub max_line_len: usize,
    /// Maximum password attempts before the session gives up.
    pub auth_max_attempts: u8,
    /// Age after which an unanswered command is forgotten, in milliseconds.
    pub pending_ttl_ms: u32,
    /// Maximum number of unanswered commands tracked for `ERR` attribution.
    pub max_pending: usize,
    /// Maximum number of queued user commands.
    pub max_user_queue: usize,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            password: String::new(),
            poll_interval_ms: 3000,
            poll_gap_ms: 50,
            poll_enabled: true,
            tally_auto_send: true,
            fetch_memory_names: true,
            extended_queries: false,
            max_line_len: 4096,
            auth_max_attempts: 3,
            pending_ttl_ms: 2000,
            max_pending: 256,
            max_user_queue: 64,
        }
    }
}

impl SessionConfig {
    /// Clamp fields into their supported ranges.
    fn normalized(mut self) -> Self {
        self.poll_interval_ms = self.poll_interval_ms.max(200);
        self.poll_gap_ms = self.poll_gap_ms.max(20);
        self.max_line_len = self.max_line_len.max(64);
        self.auth_max_attempts = self.auth_max_attempts.clamp(1, 10);
        self.max_pending = self.max_pending.max(8);
        self.max_user_queue = self.max_user_queue.max(8);
        while self.password.len() > super::PASSWORD_LEN {
            self.password.pop();
        }
        self
    }
}

/// Where the login sequence currently is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginState {
    /// Waiting for the device's password prompt.
    AwaitPrompt,
    /// The prompt was seen; the password will be sent by
    /// [`V14kSession::next_command`].
    AwaitPassword,
    /// Password sent; waiting for the welcome banner.
    AwaitWelcome,
    /// Logged in.
    Ready,
    /// Authentication failed; the session stopped retrying.
    Failed(AuthFailure),
}

impl LoginState {
    /// `true` once the session may send control commands.
    pub const fn is_ready(self) -> bool {
        matches!(self, Self::Ready)
    }
}

/// Events delivered to the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The device asked for a password.
    LoginPrompt,
    /// Login succeeded and the poll plan was started.
    LoggedIn,
    /// Login failed and will not be retried automatically.
    AuthFailed(AuthFailure),
    /// `ACK;` (or raw `0x06`) resolved a pending command.
    Ack {
        /// Command text the acknowledgement answers, when known.
        command: Option<String>,
    },
    /// `ERR:<n>;` reported by the device.
    Err {
        /// Parsed device error.
        code: DeviceError,
        /// Oldest unanswered command, which is the most likely origin.
        command: Option<String>,
    },
    /// A cached state field changed.
    State(&'static str),
    /// The full tally list changed.
    Tally([TallyState; TALLY_COUNT]),
    /// Product / firmware version reported.
    Version {
        /// Product name.
        product: String,
        /// Firmware version.
        version: String,
    },
    /// One scene-memory name character arrived.
    MemoryName {
        /// 0-based slot.
        slot: u8,
        /// 0-based character index.
        ch: u8,
        /// Stored byte.
        byte: u8,
    },
    /// The last-loaded scene memory changed.
    LastMemory(u8),
    /// A reply segment the session does not model (logged, not fatal).
    Unsolicited {
        /// Reply prefix.
        prefix: String,
        /// Raw segment.
        raw: String,
    },
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LoginPrompt => f.write_str("login prompt"),
            Self::LoggedIn => f.write_str("logged in"),
            Self::AuthFailed(reason) => write!(f, "auth failed: {reason}"),
            Self::Ack {
                command: Some(command),
            } => write!(f, "ACK {command}"),
            Self::Ack { command: None } => f.write_str("ACK"),
            Self::Err {
                code,
                command: Some(command),
            } => write!(f, "{code} in reply to {command}"),
            Self::Err {
                code,
                command: None,
            } => write!(f, "{code}"),
            Self::State(field) => write!(f, "state {field}"),
            Self::Tally(_) => f.write_str("tally"),
            Self::Version { product, version } => write!(f, "version {product} {version}"),
            Self::MemoryName { slot, ch, byte } => {
                write!(f, "memory {slot} char {ch} = {byte:#04X}")
            }
            Self::LastMemory(slot) => write!(f, "last memory {slot}"),
            Self::Unsolicited { prefix, raw } => write!(f, "unhandled {prefix}: {raw}"),
        }
    }
}

/// The ordered poll queries.
#[derive(Debug, Clone)]
pub struct PollPlan {
    startup: VecDeque<V14kCommand>,
    queries: Vec<V14kCommand>,
    index: usize,
}

impl PollPlan {
    /// Build the default plan.
    pub fn new(config: &SessionConfig) -> Self {
        let mut startup = VecDeque::new();
        if config.tally_auto_send {
            startup.push_back(command::tally_auto_send_on());
        }
        if config.fetch_memory_names {
            for request in command::memory_name_requests() {
                startup.push_back(request);
            }
        }

        let mut queries = default_queries();
        if config.extended_queries {
            queries.extend(extended_queries());
        }

        Self {
            startup,
            queries,
            index: 0,
        }
    }

    /// The steady-state queries, in wire order.
    pub fn queries(&self) -> &[V14kCommand] {
        &self.queries
    }

    /// `true` while one-shot startup commands are still queued.
    pub fn has_startup(&self) -> bool {
        !self.startup.is_empty()
    }

    /// Number of queries in one cycle.
    pub fn cycle_len(&self) -> usize {
        self.queries.len()
    }

    /// Take the next command and advance the plan.
    ///
    /// The boolean is `true` when the returned command completed a full poll
    /// cycle.
    pub fn next_query(&mut self) -> Option<(V14kCommand, bool)> {
        if let Some(command) = self.startup.pop_front() {
            return Some((command, false));
        }
        let command = self.queries.get(self.index).cloned()?;
        self.index += 1;
        let finished = self.index >= self.queries.len();
        if finished {
            self.index = 0;
        }
        Some((command, finished))
    }

    fn reset(&mut self, config: &SessionConfig) {
        *self = Self::new(config);
    }
}

/// Steady-state queries, matching the Companion module's poll list.
fn default_queries() -> Vec<V14kCommand> {
    alloc::vec![
        command::qpgm(),
        command::qpst(),
        command::tally(),
        command::qvideo_fader(),
        command::qauto_transition(),
        command::qtransition_kind(),
        command::qoutput_fade(),
        command::qpinp_pgm(),
        command::qpinp_pvw(),
        command::qdsk_pgm(),
        command::qdsk_pvw(),
        command::qdsk_source(),
        command::qsplit(),
        command::qroi_mode(),
        command::qoutput_assign(super::types::OutputPort::HDMI3),
        command::qoutput_assign(super::types::OutputPort::HDMI4),
        command::qmemory(),
        command::qauto_switching(),
        command::qauto_mixing(),
    ]
}

/// Opt-in queries that must be confirmed on hardware first.
fn extended_queries() -> Vec<V14kCommand> {
    alloc::vec![
        command::qdsk_level(),
        command::qdsk_gain(),
        command::qhdcp(),
        command::qtest_pattern(),
        command::qtest_tone(),
        command::qbusy(),
        command::qinput_assign(InputChannel::ALL[0]),
        command::qinput_signal(Source::Hdmi1),
    ]
}

#[derive(Debug, Clone)]
struct Pending {
    command: String,
    prefix: Option<&'static str>,
    sent_ms: u64,
}

/// Sans-I/O V-1-4K session.
pub struct V14kSession {
    config: SessionConfig,
    line: Vec<u8>,
    events: VecDeque<Event>,
    state: V14kState,
    login: LoginState,
    attempts: u8,
    pending: VecDeque<Pending>,
    user_queue: VecDeque<V14kCommand>,
    poll: PollPlan,
    last_send_ms: Option<u64>,
    poll_ready_at_ms: u64,
}

impl V14kSession {
    /// Create a session. The caller feeds bytes and pulls commands.
    pub fn new(config: SessionConfig) -> Self {
        let config = config.normalized();
        let poll = PollPlan::new(&config);
        Self {
            config,
            line: Vec::new(),
            events: VecDeque::new(),
            state: V14kState::default(),
            login: LoginState::AwaitPrompt,
            attempts: 0,
            pending: VecDeque::new(),
            user_queue: VecDeque::new(),
            poll,
            last_send_ms: None,
            poll_ready_at_ms: 0,
        }
    }

    /// Active configuration.
    pub fn config(&self) -> &SessionConfig {
        &self.config
    }

    /// Cached state.
    pub fn state(&self) -> &V14kState {
        &self.state
    }

    /// Current login phase.
    pub fn login_state(&self) -> LoginState {
        self.login
    }

    /// Number of commands waiting for an answer (diagnostics).
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// Number of queued user commands.
    pub fn user_queue_len(&self) -> usize {
        self.user_queue.len()
    }

    /// Reset everything for a fresh connection.
    pub fn reset(&mut self) {
        self.line.clear();
        self.events.clear();
        self.state.clear();
        self.login = LoginState::AwaitPrompt;
        self.attempts = 0;
        self.pending.clear();
        self.user_queue.clear();
        self.poll.reset(&self.config);
        self.last_send_ms = None;
        self.poll_ready_at_ms = 0;
    }

    /// Queue a user command. Only valid once logged in.
    pub fn enqueue(&mut self, command: V14kCommand) -> Result<(), Error> {
        if !self.login.is_ready() {
            return Err(match self.login {
                LoginState::Failed(reason) => Error::AuthFailed(reason),
                _ => Error::NotReady,
            });
        }
        if self.user_queue.len() >= self.config.max_user_queue {
            return Err(Error::QueueFull);
        }
        self.user_queue.push_back(command);
        Ok(())
    }

    /// Apply a local (optimistic) ROI mode change; the device never echoes it.
    pub fn set_roi_mode_optimistic(&mut self, state: OnOff) {
        self.state.set_roi_mode_optimistic(state);
        self.events.push_back(Event::State("roi_mode"));
    }

    /// Pop the next event.
    pub fn next_event(&mut self) -> Option<Event> {
        self.events.pop_front()
    }

    /// Number of queued events.
    pub fn event_len(&self) -> usize {
        self.events.len()
    }

    /// Feed received bytes.
    pub fn feed(&mut self, chunk: &[u8], now_ms: u64) -> Result<(), Error> {
        self.prune_pending(now_ms);

        // Strip flow control and treat a bare ACK byte as an acknowledgement.
        let mut ack_bytes = 0usize;
        for &byte in chunk {
            match byte {
                0x06 => ack_bytes += 1,
                0x11 | 0x13 => {}
                other => self.line.push(other),
            }
        }
        for _ in 0..ack_bytes {
            self.handle_ack();
        }

        if self.line.len() > self.config.max_line_len {
            self.line.clear();
            return Err(Error::LineTooLong);
        }

        if !self.login.is_ready() && !matches!(self.login, LoginState::Failed(_)) {
            self.detect_login(now_ms);
        }

        while let Some(line) = self.pop_line() {
            let text = String::from_utf8_lossy(&line).into_owned();
            let segments = parse_line(&text);
            if segments.is_empty() {
                continue;
            }
            for segment in segments {
                self.handle_segment(segment);
            }
        }

        if self.line.len() > self.config.max_line_len {
            self.line.clear();
            return Err(Error::LineTooLong);
        }
        Ok(())
    }

    /// Ask for the next command to send at `now_ms`.
    ///
    /// The login password is returned first; then queued user commands; then
    /// the poll plan. At most one command is returned per call and the caller is
    /// responsible for actually writing it.
    pub fn next_command(&mut self, now_ms: u64) -> Option<V14kCommand> {
        self.prune_pending(now_ms);

        if self.login == LoginState::AwaitPassword {
            self.attempts = self.attempts.saturating_add(1);
            self.login = LoginState::AwaitWelcome;
            self.last_send_ms = Some(now_ms);
            return Some(V14kCommand::Plain(self.config.password.clone()));
        }

        if !self.login.is_ready() {
            return None;
        }

        // Keep consecutive commands apart; the device tolerates ~20 ms and the
        // official SysEx notes ask for at least that.
        if let Some(last) = self.last_send_ms {
            if now_ms.saturating_sub(last) < u64::from(self.config.poll_gap_ms) {
                return None;
            }
        }

        if let Some(command) = self.user_queue.pop_front() {
            self.register_pending(&command, now_ms);
            return Some(command);
        }

        if self.config.poll_enabled && now_ms >= self.poll_ready_at_ms {
            if let Some((command, finished_cycle)) = self.poll.next_query() {
                self.register_pending(&command, now_ms);
                if finished_cycle {
                    self.poll_ready_at_ms =
                        now_ms.saturating_add(u64::from(self.config.poll_interval_ms));
                }
                return Some(command);
            }
        }

        None
    }

    fn handle_segment(&mut self, segment: Segment<'_>) {
        match segment {
            Segment::Ack => self.handle_ack(),
            Segment::Err(code) => {
                let command = self.pending.pop_front().map(|entry| entry.command);
                self.events.push_back(Event::Err { code, command });
            }
            Segment::Data(data) => {
                let update = self.state.apply(&data);
                match update {
                    StateUpdate::Tally => {
                        self.events.push_back(Event::Tally(self.state.tally));
                    }
                    StateUpdate::Version => {
                        self.events.push_back(Event::Version {
                            product: self.state.model.clone().unwrap_or_default(),
                            version: self.state.version.clone().unwrap_or_default(),
                        });
                    }
                    StateUpdate::MemoryName { slot, ch, byte } => {
                        self.events.push_back(Event::MemoryName { slot, ch, byte });
                        self.resolve_value(&data);
                    }
                    StateUpdate::LastMemory => {
                        if let Some(slot) = self.state.last_memory {
                            self.events.push_back(Event::LastMemory(slot.number()));
                        }
                        self.resolve_value(&data);
                    }
                    StateUpdate::Field(name) => {
                        self.events.push_back(Event::State(name));
                        self.resolve_value(&data);
                    }
                    StateUpdate::Ignored => {
                        // Anything we cannot model is reported so protocol drift
                        // is visible; DTH replies without a known address are
                        // simply noise.
                        if data.prefix() != "DTH" {
                            self.events.push_back(Event::Unsolicited {
                                prefix: data.prefix().to_string(),
                                raw: data.raw().to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    fn handle_ack(&mut self) {
        // Resolve the oldest command that expected a plain ACK.
        let position = self.pending.iter().position(|entry| entry.prefix.is_none());
        match position {
            Some(index) => {
                if let Some(entry) = self.pending.remove(index) {
                    self.events.push_back(Event::Ack {
                        command: Some(entry.command),
                    });
                }
            }
            None => self.events.push_back(Event::Ack { command: None }),
        }
    }

    fn resolve_value(&mut self, data: &super::parse::Data<'_>) {
        let prefix = data.prefix();
        let position = self
            .pending
            .iter()
            .position(|entry| entry.prefix == Some(prefix));
        if let Some(index) = position {
            if let Some(entry) = self.pending.remove(index) {
                self.events.push_back(Event::Ack {
                    command: Some(entry.command),
                });
            }
        }
    }

    fn register_pending(&mut self, command: &V14kCommand, now_ms: u64) {
        if self.pending.len() >= self.config.max_pending {
            self.pending.pop_front();
        }
        self.pending.push_back(Pending {
            command: command.encode_body(),
            prefix: command.expected_prefix(),
            sent_ms: now_ms,
        });
        self.last_send_ms = Some(now_ms);
    }

    fn prune_pending(&mut self, now_ms: u64) {
        let ttl = u64::from(self.config.pending_ttl_ms);
        while let Some(front) = self.pending.front() {
            if now_ms.saturating_sub(front.sent_ms) <= ttl {
                break;
            }
            self.pending.pop_front();
        }
    }

    /// Inspect the raw buffer for the login banner.
    ///
    /// Only the banner line is removed so that any command reply that arrived in
    /// the same TCP segment is still parsed afterwards.
    fn detect_login(&mut self, now_ms: u64) {
        // Only inspect a bounded prefix: the banner is short and the buffer may
        // hold partial command text.
        let probe_len = self.line.len().min(256);
        let probe = String::from_utf8_lossy(&self.line[..probe_len]).into_owned();

        if probe.contains(WELCOME_BANNER) {
            self.drain_through_banner(WELCOME_BANNER);
            self.login = LoginState::Ready;
            self.poll_ready_at_ms = now_ms;
            self.events.push_back(Event::LoggedIn);
            return;
        }

        let lower = probe.to_ascii_lowercase();
        if lower.contains(PASSWORD_PROMPT) {
            if self.attempts >= self.config.auth_max_attempts {
                self.line.clear();
                let reason = if self.config.password.is_empty() {
                    AuthFailure::NotSet
                } else {
                    AuthFailure::Rejected
                };
                self.login = LoginState::Failed(reason);
                self.events.push_back(Event::AuthFailed(reason));
            } else {
                self.drain_through_banner(PASSWORD_PROMPT);
                self.login = LoginState::AwaitPassword;
                self.events.push_back(Event::LoginPrompt);
            }
        }
    }

    /// Drop the buffer up to and including the newline that terminates the line
    /// containing `marker` (case-insensitive scan is done by the caller for the
    /// prompt, so the marker comparison here ignores ASCII case).
    fn drain_through_banner(&mut self, marker: &str) {
        let probe = String::from_utf8_lossy(&self.line).into_owned();
        let lower = probe.to_ascii_lowercase();
        let needle = marker.to_ascii_lowercase();
        let Some(position) = lower.find(&needle) else {
            self.line.clear();
            return;
        };
        let end = match self.line[position..].iter().position(|&byte| byte == b'\n') {
            Some(offset) => position + offset + 1,
            None => self.line.len(),
        };
        self.line.drain(..end.min(self.line.len()));
    }

    fn pop_line(&mut self) -> Option<Vec<u8>> {
        let position = self.line.iter().position(|&byte| byte == b'\n')?;
        let line: Vec<u8> = self.line.drain(..=position).collect();
        Some(line.into_iter().filter(|&byte| byte != b'\n').collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::v14k::types::{MemorySlot, Roi, TransitionTarget};

    const GAP: u64 = 50;

    fn session() -> V14kSession {
        V14kSession::new(SessionConfig {
            password: "12345678".to_string(),
            ..SessionConfig::default()
        })
    }

    fn quiet_session() -> V14kSession {
        V14kSession::new(SessionConfig {
            poll_enabled: false,
            tally_auto_send: false,
            fetch_memory_names: false,
            password: "p".to_string(),
            ..SessionConfig::default()
        })
    }

    /// Run the login exchange and return the time of the welcome banner.
    fn login(session: &mut V14kSession, now_ms: u64) -> u64 {
        session.feed(b"Enter password: \n", now_ms).unwrap();
        assert_eq!(session.login_state(), LoginState::AwaitPassword);
        let command = session.next_command(now_ms).unwrap();
        let mut expected = session.config().password.clone();
        expected.push('\n');
        assert_eq!(command.encode_line(), expected);
        session.feed(b"\x02Welcome to V-1-4K.\n", now_ms).unwrap();
        assert!(session.login_state().is_ready());
        now_ms
    }

    fn drain_events(session: &mut V14kSession) -> Vec<Event> {
        let mut out = Vec::new();
        while let Some(event) = session.next_event() {
            out.push(event);
        }
        out
    }

    #[test]
    fn login_sequence_sends_password_without_semicolon() {
        let mut session = session();
        session.feed(b"Enter pass", 1).unwrap();
        assert!(session.next_command(1).is_none());
        session.feed(b"word: \n", 2).unwrap();
        assert_eq!(session.login_state(), LoginState::AwaitPassword);
        let command = session.next_command(2).unwrap();
        assert_eq!(command.encode_line(), "12345678\n");
        assert_eq!(session.login_state(), LoginState::AwaitWelcome);

        session.feed(b"Welcome to V-1-4K.\r\n", 3).unwrap();
        assert_eq!(session.login_state(), LoginState::Ready);
        let events = drain_events(&mut session);
        assert!(events.contains(&Event::LoginPrompt));
        assert!(events.contains(&Event::LoggedIn));
    }

    #[test]
    fn login_keeps_replies_that_follow_the_banner() {
        let mut session = quiet_session();
        session.feed(b"Enter password: \n", 0).unwrap();
        assert!(session.next_command(0).is_some());
        session
            .feed(b"Welcome to V-1-4K.\nPGM:HDMI2;\n", 10)
            .unwrap();
        assert!(session.login_state().is_ready());
        assert_eq!(session.state().pgm, Some(Source::Hdmi2));
    }

    #[test]
    fn auth_failure_stops_after_max_attempts() {
        let mut session = V14kSession::new(SessionConfig {
            password: "00000000".to_string(),
            auth_max_attempts: 2,
            ..SessionConfig::default()
        });
        for _ in 0..2 {
            session.feed(b"Enter password:", 1).unwrap();
            assert!(session.next_command(1).is_some());
        }
        session.feed(b"Enter password:", 2).unwrap();
        assert_eq!(
            session.login_state(),
            LoginState::Failed(AuthFailure::Rejected)
        );
        assert!(session.next_command(3).is_none());
        let events = drain_events(&mut session);
        assert!(events.contains(&Event::AuthFailed(AuthFailure::Rejected)));
    }

    #[test]
    fn empty_password_reports_not_set() {
        let mut session = V14kSession::new(SessionConfig {
            auth_max_attempts: 1,
            ..SessionConfig::default()
        });
        session.feed(b"Enter password:", 1).unwrap();
        let command = session.next_command(1).unwrap();
        assert_eq!(command.encode_line(), "\n");
        session.feed(b"Enter password:", 2).unwrap();
        assert_eq!(
            session.login_state(),
            LoginState::Failed(AuthFailure::NotSet)
        );
    }

    #[test]
    fn startup_sends_tally_subscription_then_memory_names() {
        let mut session = session();
        login(&mut session, 0);
        let first = session.next_command(GAP).unwrap();
        assert_eq!(first.encode_line(), "DTH:0C0100,01;\n");
        let second = session.next_command(GAP * 2).unwrap();
        assert_eq!(second.encode_line(), "RQH:600000,000001;\n");
    }

    #[test]
    fn user_commands_are_sent_before_polling() {
        let mut session = quiet_session();
        login(&mut session, 0);
        session
            .enqueue(crate::devices::v14k::command::cut())
            .unwrap();
        let command = session.next_command(GAP).unwrap();
        assert_eq!(command.encode_line(), "CUT;\n");
        assert_eq!(session.pending_len(), 1);
        session.feed(b"ACK;\n", GAP * 2).unwrap();
        assert_eq!(session.pending_len(), 0);
        let events = drain_events(&mut session);
        assert!(events.contains(&Event::Ack {
            command: Some("CUT;".to_string())
        }));
    }

    #[test]
    fn enqueue_requires_login() {
        let mut session = session();
        assert_eq!(
            session.enqueue(crate::devices::v14k::command::cut()),
            Err(Error::NotReady)
        );
    }

    #[test]
    fn error_is_attributed_to_the_oldest_pending_command() {
        let mut session = quiet_session();
        login(&mut session, 0);
        session
            .enqueue(crate::devices::v14k::command::pgm(Source::Hdmi1))
            .unwrap();
        session.next_command(GAP).unwrap();
        session.feed(b"ERR:5;\n", GAP * 2).unwrap();
        let events = drain_events(&mut session);
        assert!(events.contains(&Event::Err {
            code: DeviceError::OutOfRange,
            command: Some("PGM:HDMI1;".to_string()),
        }));
    }

    #[test]
    fn value_reply_updates_state_and_resolves_pending() {
        let mut session = quiet_session();
        login(&mut session, 0);
        session
            .enqueue(crate::devices::v14k::command::qpgm())
            .unwrap();
        session.next_command(GAP).unwrap();
        session.feed(b"PGM:HDMI3,INPUT1;\n", GAP * 2).unwrap();
        assert_eq!(session.state().pgm, Some(Source::Hdmi3));
        assert_eq!(session.pending_len(), 0);
        let events = drain_events(&mut session);
        assert!(events.contains(&Event::State("pgm")));
    }

    #[test]
    fn unsolicited_tally_push_does_not_consume_pending() {
        let mut session = quiet_session();
        login(&mut session, 0);
        session
            .enqueue(crate::devices::v14k::command::qpgm())
            .unwrap();
        session.next_command(GAP).unwrap();
        session.feed(b"DTH:0C0100,01;\n", GAP * 2).unwrap();
        assert_eq!(session.pending_len(), 1, "tally push must not resolve QPGM");
        assert_eq!(session.state().tally[0], TallyState::Program);
    }

    #[test]
    fn poll_cycle_uses_the_documented_order() {
        let mut session = V14kSession::new(SessionConfig {
            tally_auto_send: false,
            fetch_memory_names: false,
            password: "p".to_string(),
            ..SessionConfig::default()
        });
        login(&mut session, 0);
        let mut commands = Vec::new();
        for tick in 0..19u64 {
            commands.push(
                session
                    .next_command(GAP + tick * GAP)
                    .unwrap()
                    .encode_body(),
            );
        }
        assert_eq!(commands[0], "QPGM;");
        assert_eq!(commands[1], "QPST;");
        assert_eq!(commands[2], "TLY;");
        assert_eq!(commands[3], "QVFL;");
        assert!(commands.contains(&"QROISW;".to_string()));
        assert!(commands.contains(&"QVOS:HDMI3;".to_string()));
        assert_eq!(commands[18], "QATM;");
    }

    #[test]
    fn poll_waits_for_the_interval_after_a_cycle() {
        let mut session = V14kSession::new(SessionConfig {
            tally_auto_send: false,
            fetch_memory_names: false,
            poll_interval_ms: 3000,
            password: "p".to_string(),
            ..SessionConfig::default()
        });
        login(&mut session, 0);
        for tick in 0..19u64 {
            assert!(session.next_command(GAP + tick * GAP).is_some());
        }
        let last = GAP + 18 * GAP;
        assert!(session.next_command(last + GAP * 4).is_none());
        assert!(session.next_command(last + 3000).is_some());
    }

    #[test]
    fn memory_name_characters_are_assembled() {
        let mut session = session();
        login(&mut session, 0);
        session.feed(b"DTH:600000,43;\n", 1).unwrap();
        session.feed(b"DTH:600001,41;\n", 1).unwrap();
        session.feed(b"DTH:600002,4D;\n", 1).unwrap();
        let name = session.state().names.get(MemorySlot::new(1).unwrap());
        assert_eq!(name, "CAM");
    }

    #[test]
    fn split_chunks_and_multiple_segments() {
        let mut session = quiet_session();
        login(&mut session, 0);
        session.feed(b"\x02PGM:HD", 2).unwrap();
        session
            .feed(b"MI1;\n\x02TLY:1,0,0,0,0,0,0,0,0,0,0,0,0,0,0;", 2)
            .unwrap();
        assert_eq!(session.state().pgm, Some(Source::Hdmi1));
        // The TLY line has no LF yet.
        assert_eq!(session.state().tally[0], TallyState::Off);
        session.feed(b"\n", 3).unwrap();
        assert_eq!(session.state().tally[0], TallyState::Program);
    }

    #[test]
    fn raw_ack_byte_is_an_acknowledgement() {
        let mut session = quiet_session();
        login(&mut session, 0);
        session
            .enqueue(crate::devices::v14k::command::cut())
            .unwrap();
        session.next_command(GAP).unwrap();
        session.feed(&[0x06], GAP * 2).unwrap();
        assert_eq!(session.pending_len(), 0);
    }

    #[test]
    fn pending_entries_expire() {
        let mut session = V14kSession::new(SessionConfig {
            poll_enabled: false,
            tally_auto_send: false,
            fetch_memory_names: false,
            pending_ttl_ms: 100,
            password: "p".to_string(),
            ..SessionConfig::default()
        });
        login(&mut session, 0);
        session
            .enqueue(crate::devices::v14k::command::cut())
            .unwrap();
        session.next_command(GAP).unwrap();
        assert_eq!(session.pending_len(), 1);
        session.feed(b"", 500).unwrap();
        assert_eq!(session.pending_len(), 0);
    }

    #[test]
    fn reset_restarts_the_login_sequence() {
        let mut session = session();
        login(&mut session, 0);
        assert_eq!(session.login_state(), LoginState::Ready);
        session.reset();
        assert_eq!(session.login_state(), LoginState::AwaitPrompt);
        assert!(session.state().pgm.is_none());
    }

    #[test]
    fn optimistic_roi_mode_emits_state_event() {
        let mut session = session();
        session.set_roi_mode_optimistic(OnOff::On);
        assert_eq!(session.state().roi_mode, Some(OnOff::On));
        assert_eq!(session.next_event(), Some(Event::State("roi_mode")));
    }

    #[test]
    fn extended_queries_are_opt_in() {
        let base = PollPlan::new(&SessionConfig::default());
        assert_eq!(base.cycle_len(), 19);
        let extended = PollPlan::new(&SessionConfig {
            extended_queries: true,
            ..SessionConfig::default()
        });
        assert!(extended.cycle_len() > 19);
        assert!(extended
            .queries()
            .iter()
            .any(|command| command.encode_body() == "QKYL:DSK1;"));
    }

    #[test]
    fn roi_token_is_built_for_commands() {
        assert_eq!(
            crate::devices::v14k::command::qroi_position(Roi::ROI2).encode_body(),
            "QROIPT:ROI2;"
        );
        assert_eq!(
            crate::devices::v14k::command::qtransition_time(TransitionTarget::Dsk1).encode_body(),
            "QTIM:DSK1;"
        );
    }
}

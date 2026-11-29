//! Error types for V-1-4K control.
//!
//! The shared [`RolandError`](crate::RolandError) stays untouched so the
//! V-60HD / V-160HD modules keep their existing error surface.

use core::fmt;

use crate::RolandError;

use super::parse::DeviceError;

/// Reason a login attempt was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthFailure {
    /// No network password is configured on the device (or the empty
    /// password was rejected).
    NotSet,
    /// The password was rejected.
    Rejected,
}

impl fmt::Display for AuthFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSet => f.write_str("Password not set"),
            Self::Rejected => f.write_str("Password rejected"),
        }
    }
}

/// Errors returned by the V-1-4K codec and session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A parameter or index was outside the documented range.
    OutOfRange,
    /// A wire token could not be parsed.
    InvalidValue,
    /// A response did not have the expected shape.
    InvalidResponse,
    /// Received bytes were not valid UTF-8.
    InvalidUtf8,
    /// A response line exceeded the configured maximum length.
    LineTooLong,
    /// A command was submitted before the login sequence completed.
    NotReady,
    /// The outbound queue is full.
    QueueFull,
    /// Authentication failed; the session stopped retrying.
    AuthFailed(AuthFailure),
    /// The device answered `ERR:n;`.
    Device(DeviceError),
}

impl From<RolandError> for Error {
    fn from(value: RolandError) -> Self {
        match value {
            RolandError::OutOfRange => Self::OutOfRange,
            RolandError::InvalidValue => Self::InvalidValue,
            RolandError::InvalidResponse | RolandError::InvalidAddress => Self::InvalidResponse,
            RolandError::SyntaxError
            | RolandError::Invalid
            | RolandError::NoStx
            | RolandError::UnknownError(_) => Self::InvalidResponse,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfRange => f.write_str("parameter out of range"),
            Self::InvalidValue => f.write_str("invalid value"),
            Self::InvalidResponse => f.write_str("invalid response"),
            Self::InvalidUtf8 => f.write_str("response is not valid UTF-8"),
            Self::LineTooLong => f.write_str("response line too long"),
            Self::NotReady => f.write_str("session is not logged in"),
            Self::QueueFull => f.write_str("outbound queue is full"),
            Self::AuthFailed(reason) => write!(f, "authentication failed: {reason}"),
            Self::Device(err) => write!(f, "device error: {err}"),
        }
    }
}

/// Error from an async/sync client wrapping [`Error`] plus the transport error.
#[derive(Debug)]
pub enum SessionError<E> {
    /// Protocol / session error.
    Protocol(Error),
    /// Transport (socket) error.
    Backend(E),
    /// The operation timed out.
    Timeout,
}

impl<E> From<Error> for SessionError<E> {
    fn from(value: Error) -> Self {
        Self::Protocol(value)
    }
}

impl<E: fmt::Display> fmt::Display for SessionError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Protocol(err) => write!(f, "{err}"),
            Self::Backend(err) => write!(f, "transport error: {err}"),
            Self::Timeout => f.write_str("timed out"),
        }
    }
}

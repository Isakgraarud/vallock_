use crate::object::{ObjectId, ObjectIdError};
use std::path::PathBuf;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    /// (Io) A filesystem operation on `path` failed (read, write, create, rename…).
    #[error("could not {action} {}: {source}", path.display())]
    IoError {
        action: &'static str,
        path: PathBuf,
        source: std::io::Error,
    },

    #[error(transparent)]
    InvalidObjectId(#[from] ObjectIdError),

    #[error("Object {id} is corrupted: {reason}")]
    CorruptedObject { id: ObjectId, reason: String },

    #[error("no .vallock directory found")]
    RepositoryNotFound,

    #[error("expected {expected} bytes but read {actual}")]
    SizeMismatch { expected: u64, actual: u64 },

    #[error("could not read stream: {0}")]
    ReadStream(#[source] std::io::Error),
}

impl Error {
    /// Build an `Io` error that remembers which file failed.
    pub fn io(action: &'static str, path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::IoError {
            action,
            path: path.into(),
            source,
        }
    }
}

/// `Result<T>` means `Result<T, vallock::Error>`.
pub type Result<T, E = Error> = std::result::Result<T, E>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;
    use std::path::Path;

    // ---- IoError ----

    #[test]
    fn io_error_message_shows_action_and_path() {
        let err = Error::io(
            "read",
            ".vallock/HEAD",
            std::io::Error::from(ErrorKind::NotFound),
        );
        let message = err.to_string();
        assert!(
            message.starts_with("could not read .vallock/HEAD: "),
            "got: {message}"
        );
    }

    #[test]
    fn io_error_from_real_missing_file() {
        let missing_file = Path::new("path/to/file/that_does_not_exist");
        let err = std::fs::read(missing_file)
            .map_err(|e| Error::io("read", missing_file, e))
            .unwrap_err();

        match err {
            Error::IoError {
                action,
                path,
                source,
            } => {
                assert_eq!(action, "read");
                assert_eq!(path, missing_file);
                assert_eq!(source.kind(), ErrorKind::NotFound);
            }
            other => panic!("{:?}", other),
        }
    }

    #[test]
    fn io_error_keeps_the_original_cause() {
        let err = Error::io(
            "write",
            "file",
            std::io::Error::from(ErrorKind::PermissionDenied),
        );
        assert!(std::error::Error::source(&err).is_some());
    }

    // ---- InvalidObjectId ----

    #[test]
    fn object_id_error_converts_with_question_mark() {
        // from_hex hits `?` on an ObjectIdError; it must come out as our Error
        let err = ObjectId::from_hex(&"g".repeat(64)).unwrap_err();
        assert!(matches!(
            err,
            Error::InvalidObjectId(ObjectIdError::InvalidHex(0))
        ));
    }

    #[test]
    fn invalid_object_id_message_keeps_the_reason() {
        let err = Error::from(ObjectIdError::InvalidLength(3));
        assert_eq!(
            err.to_string(),
            "object id must be 64 hex characters, got 3"
        );
    }

    // ---- CorruptedObject ----
    #[test]
    fn corrupted_object_message_shows_hex_id_and_reason() {
        let err = Error::CorruptedObject {
            id: ObjectId::from_bytes([0xab; 32]),
            reason: "hash does not match contents".into(),
        };
        assert_eq!(
            err.to_string(),
            format!(
                "Object {} is corrupted: hash does not match contents",
                "ab".repeat(32)
            )
        );
    }

    // ---- RepositoryNotFound ----

    #[test]
    fn repository_not_found_message() {
        let err = Error::RepositoryNotFound;
        assert_eq!(err.to_string(), "no .vallock directory found");
        assert!(std::error::Error::source(&err).is_none());
    }
}

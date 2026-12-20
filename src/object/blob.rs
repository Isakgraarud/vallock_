use crate::object::ObjectId;
use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::io::{ErrorKind, Read};

/// Bytes hashed per read. The buffer is reused, so memory stays the same for any file size.
const CHUNK_SIZE: usize = 64 * 1024;

/// The header Git puts in front of a file's bytes: `blob <size>\0`.
pub fn blob_header(size: u64) -> Vec<u8> {
    format!("blob {size}\0").into_bytes()
}

/// The blob ID Git gives these bytes in a SHA-256 repository.
///
/// `size` must be the exact number of bytes `reader` holds: it goes in the header
/// before any content is read. If the stream turns out shorter or longer
/// (a file changed while it was hashed), this returns `SizeMismatch`.
pub fn hash_blob(reader: impl Read, size: u64) -> Result<ObjectId> {
    let mut hasher = Sha256::new();
    hasher.update(blob_header(size));

    // Read at most one byte past `size`: enough to notice a file that is too long,
    // without hashing a file that keeps growing forever.
    let mut reader = reader.take(size.saturating_add(1));
    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut total: u64 = 0;

    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(Error::ReadStream(e)),
        };
        hasher.update(&buf[..n]);
        total += n as u64;
    }

    if total != size {
        return Err(Error::SizeMismatch {
            expected: size,
            actual: total,
        });
    }

    let digest: [u8; 32] = hasher.finalize().into();
    Ok(ObjectId::from_bytes(digest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const EMPTY_BLOB: &str = "473a0f4c3be8a93681a267e3b1e9a7dcda1185436fe141f7749120a303721813";
    const HELLO_BLOB: &str = "2cf8d83d9ee29543b34a87727421fdecb7e3f3a183d337639025de576db9ebb4";

    /// Hash the whole blob in one go, to check the streamed result against.
    fn reference_id(data: &[u8]) -> ObjectId {
        let mut whole = blob_header(data.len() as u64);
        whole.extend_from_slice(data);
        ObjectId::from_bytes(Sha256::digest(&whole).into())
    }

    /// Deterministic test bytes, so a failure always reproduces.
    fn pattern(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 31 % 251) as u8).collect()
    }

    /// A reader that hands out one byte per `read`, like a slow pipe.
    struct OneByteAtATime<'a>(&'a [u8]);

    impl Read for OneByteAtATime<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match (self.0.split_first(), buf.first_mut()) {
                (Some((&byte, rest)), Some(slot)) => {
                    *slot = byte;
                    self.0 = rest;
                    Ok(1)
                }
                _ => Ok(0),
            }
        }
    }

    /// A reader that is interrupted once before every successful read.
    struct InterruptedFirst<'a> {
        data: &'a [u8],
        interrupt_next: bool,
    }

    impl Read for InterruptedFirst<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.interrupt_next = !self.interrupt_next;
            if !self.interrupt_next {
                return Err(ErrorKind::Interrupted.into());
            }
            self.data.read(buf)
        }
    }

    /// A reader that always fails.
    struct Broken;

    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(ErrorKind::PermissionDenied.into())
        }
    }

    // ---- blob_header ----

    #[test]
    fn header_is_type_space_size_nul() {
        assert_eq!(blob_header(0), b"blob 0\0");
        assert_eq!(blob_header(6), b"blob 6\0");
        assert_eq!(blob_header(1_048_576), b"blob 1048576\0");
    }

    // ---- known IDs from Git ----

    #[test]
    fn empty_file_matches_git() {
        assert_eq!(hash_blob(&b""[..], 0).unwrap().to_hex(), EMPTY_BLOB);
    }

    #[test]
    fn hello_matches_git() {
        assert_eq!(hash_blob(&b"hello\n"[..], 6).unwrap().to_hex(), HELLO_BLOB);
    }

    // ---- streaming ----

    #[test]
    fn sizes_around_the_chunk_boundary() {
        for len in [
            CHUNK_SIZE - 1,
            CHUNK_SIZE,
            CHUNK_SIZE + 1,
            3 * CHUNK_SIZE + 7,
        ] {
            let data = pattern(len);
            let id = hash_blob(&data[..], len as u64).unwrap();
            assert_eq!(id, reference_id(&data), "len {len}");
        }
    }

    #[test]
    fn short_reads_give_the_same_id() {
        let data = b"hello\n";
        let id = hash_blob(OneByteAtATime(data), 6).unwrap();
        assert_eq!(id.to_hex(), HELLO_BLOB);
    }

    #[test]
    fn interrupted_reads_are_retried() {
        let reader = InterruptedFirst {
            data: b"hello\n",
            interrupt_next: false,
        };
        assert_eq!(hash_blob(reader, 6).unwrap().to_hex(), HELLO_BLOB);
    }

    #[test]
    fn works_with_a_boxed_reader_from_storage() {
        let reader: Box<dyn Read> = Box::new(&b"hello\n"[..]);
        assert_eq!(hash_blob(reader, 6).unwrap().to_hex(), HELLO_BLOB);
    }

    // ---- errors ----

    #[test]
    fn stream_longer_than_declared_is_an_error() {
        let err = hash_blob(&b"hello\n"[..], 5).unwrap_err();
        assert!(
            matches!(
                err,
                Error::SizeMismatch {
                    expected: 5,
                    actual: 6
                }
            ),
            "got {err:?}"
        );
    }

    #[test]
    fn stream_shorter_than_declared_is_an_error() {
        let err = hash_blob(&b"hello\n"[..], 7).unwrap_err();
        assert!(
            matches!(
                err,
                Error::SizeMismatch {
                    expected: 7,
                    actual: 6
                }
            ),
            "got {err:?}"
        );
    }

    #[test]
    fn a_much_longer_stream_stops_one_byte_past_the_size() {
        let data = pattern(10 * CHUNK_SIZE);
        let err = hash_blob(&data[..], 3).unwrap_err();
        assert!(
            matches!(
                err,
                Error::SizeMismatch {
                    expected: 3,
                    actual: 4
                }
            ),
            "got {err:?}"
        );
    }

    #[test]
    fn read_errors_are_passed_on() {
        let err = hash_blob(Broken, 6).unwrap_err();
        match err {
            Error::ReadStream(source) => assert_eq!(source.kind(), ErrorKind::PermissionDenied),
            other => panic!("expected ReadStream, got {other:?}"),
        }
    }

    proptest! {
        #[test]
        fn streamed_id_equals_hashing_everything_at_once(
            data in proptest::collection::vec(any::<u8>(), 0..200_000)
        ) {
            let id = hash_blob(&data[..], data.len() as u64).unwrap();
            prop_assert_eq!(id, reference_id(&data));
        }
    }
}

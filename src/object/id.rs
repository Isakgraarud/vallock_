use crate::Result;
use std::fmt;
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId([u8; 32]);

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ObjectIdError {
    #[error("object id must be 64 hex characters, got {0}")]
    InvalidLength(usize),

    #[error("invalid hex character at position {0}")]
    InvalidHex(usize),
}

impl ObjectId {
    pub const HEX_LENGTH: usize = 64;

    pub const fn from_bytes(bytes: [u8; 32]) -> ObjectId {
        ObjectId(bytes)
    }
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
    pub fn to_hex(&self) -> String {
        self.to_string()
    }

    pub fn from_hex(s: &str) -> Result<ObjectId> {
        let bytes = s.as_bytes();
        if bytes.len() != Self::HEX_LENGTH {
            return Err(ObjectIdError::InvalidLength(bytes.len()).into());
        }
        let mut out = [0u8; 32];
        let (pairs, _) = bytes.as_chunks::<2>();
        for (i, [high_nibble, low_nibble]) in pairs.iter().enumerate() {
            let hi = hex_val(*high_nibble).ok_or(ObjectIdError::InvalidHex(2 * i))?;
            let lo = hex_val(*low_nibble).ok_or(ObjectIdError::InvalidHex(2 * i + 1))?;
            out[i] = (hi << 4) | lo;
        }
        Ok(ObjectId(out))
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in &self.0 {
            write!(f, "{:02x}", byte)?;
        }
        Ok(())
    }
}

fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

impl fmt::Debug for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ObjectId({self})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use sha2::{Digest, Sha256};

    const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    const TESTID_SHA256: &str = "a57db461066ba85577d8b7178e353a81cb14fc61d4beb268d1c5df8f9fd1127b"; // SHA256("TestObjID")

    #[test]
    fn hex_round_trip() {
        let mut bytes = [0u8; 32];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = i as u8 * 7;
        }
        let id = ObjectId::from_bytes(bytes);
        let back = ObjectId::from_hex(&id.to_hex()).unwrap();
        assert_eq!(id, back);
        assert_eq!(back.as_bytes(), &bytes);
    }

    #[test]
    fn known_vector_empty_string() {
        let id = ObjectId::from_hex(EMPTY_SHA256).unwrap();
        assert_eq!(id.to_hex(), EMPTY_SHA256);
        assert_eq!(id.to_string(), EMPTY_SHA256);
        let digest: [u8; 32] = Sha256::digest(b"").into();
        assert_eq!(id, ObjectId::from_bytes(digest));
    }

    #[test]
    fn known_vector_test_obj_id() {
        let id = ObjectId::from_hex(TESTID_SHA256).unwrap();
        assert_eq!(id.to_hex(), TESTID_SHA256);
        let digest: [u8; 32] = Sha256::digest(b"TestObjID").into();
        assert_eq!(id, ObjectId::from_bytes(digest));
    }

    #[test]
    fn rejects_wrong_length() {
        assert!(matches!(
            ObjectId::from_hex(""),
            Err(Error::InvalidObjectId(ObjectIdError::InvalidLength(0)))
        ));
        assert!(matches!(
            ObjectId::from_hex(&TESTID_SHA256[..63]),
            Err(Error::InvalidObjectId(ObjectIdError::InvalidLength(63)))
        ));
        let long = format!("{TESTID_SHA256}0");
        assert!(matches!(
            ObjectId::from_hex(&long),
            Err(Error::InvalidObjectId(ObjectIdError::InvalidLength(65)))
        ));
    }

    #[test]
    fn rejects_non_hex() {
        let bad = format!("g{}", &TESTID_SHA256[1..]);
        assert!(matches!(
            ObjectId::from_hex(&bad),
            Err(Error::InvalidObjectId(ObjectIdError::InvalidHex(0)))
        ));

        assert!(ObjectId::from_hex(&TESTID_SHA256.to_uppercase()).is_err());
        // 64 bytes but not hex: must return an error, not panic
        assert!(ObjectId::from_hex(&"é".repeat(32)).is_err());
    }
    #[test]
    fn output_is_lowercase() {
        let id = ObjectId::from_bytes([0xAB; 32]);
        assert_eq!(id.to_hex(), "ab".repeat(32));
        assert!(!id.to_hex().chars().any(|c| c.is_ascii_uppercase()));
    }
    #[test]
    fn debug_prints_hex() {
        let id = ObjectId::from_hex(TESTID_SHA256).unwrap();
        assert_eq!(format!("{id:?}"), format!("ObjectId({TESTID_SHA256})"));
    }
}

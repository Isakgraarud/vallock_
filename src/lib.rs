// tells rust the modules are part of the project
pub mod crypto;
pub mod error;
pub mod object;
pub mod remote;
pub mod repo;
pub mod storage;
pub mod verify;

pub use error::{Error, Result};

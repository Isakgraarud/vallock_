mod disk;

pub use disk::DiskStorage;

use crate::{Error, Result};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub trait Storage {
    /// Open a file to read, as a stream
    fn open(&self, path: &Path) -> Result<Box<dyn Read>>;

    ///Create a file, as a stream.
    fn create(&self, path: &Path) -> Result<Box<dyn Write>>;

    ///Move ´from´ to ´to´.
    fn rename(&self, from: &Path, to: &Path) -> Result<()>;

    ///Path of everything in the folder, sorted.
    fn list(&self, dir: &Path) -> Result<Vec<PathBuf>>;

    ///Makes content of a file, or folder entry, durable
    fn sync(&self, path: &Path) -> Result<()>;

    ///Delete a file.
    fn remove(&self, path: &Path) -> Result<()>;

    ///Create a folder(s)
    fn create_directory(&self, path: &Path) -> Result<()>;

    fn read(&self, path: &Path) -> Result<Vec<u8>> {
        let mut data = Vec::new();
        self.open(path)?
            .read_to_end(&mut data)
            .map_err(|e| Error::io("read", path, e))?;
        Ok(data)
    }

    fn write(&self, path: &Path, data: &[u8]) -> Result<()> {
        self.create(path)?
            .write_all(data)
            .map_err(|e| Error::io("write", path, e))
    }

    ///size of file in bytes
    fn size_of(&self, path: &Path) -> Result<u64>;
}

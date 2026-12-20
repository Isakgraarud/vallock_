use super::Storage;
use crate::{Error, Result};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

/// `Storage` on the real file system, inside one root folder.
#[derive(Debug, Clone)]
pub struct DiskStorage {
    root: PathBuf,
}

impl DiskStorage {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        DiskStorage { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Turn a storage path into a path on the disk.
    fn full_path(&self, path: &Path) -> Result<PathBuf> {
        let valid_path = path
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
        if !valid_path {
            let reason = io::Error::new(
                io::ErrorKind::InvalidInput,
                "path must stay inside storage root",
            );
            return Err(Error::io("use", path, reason));
        }
        Ok(self.root.join(path))
    }
}

impl Storage for DiskStorage {
    fn open(&self, path: &Path) -> Result<Box<dyn Read>> {
        let full = self.full_path(path)?;
        let file = File::open(&full).map_err(|e| Error::io("open", &full, e))?;
        Ok(Box::new(file))
    }

    fn create(&self, path: &Path) -> Result<Box<dyn Write>> {
        let full = self.full_path(path)?;
        let file = File::create(&full).map_err(|e| Error::io("create", &full, e))?;
        Ok(Box::new(file))
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<()> {
        let from_full = self.full_path(from)?;
        let to_full = self.full_path(to)?;
        fs::rename(&from_full, &to_full).map_err(|e| Error::io("rename", &from_full, e))
    }

    fn list(&self, dir: &Path) -> Result<Vec<PathBuf>> {
        let full = self.full_path(dir)?;
        let mut paths = Vec::new();
        for entry in fs::read_dir(&full).map_err(|e| Error::io("list", &full, e))? {
            let entry = entry.map_err(|e| Error::io("list", &full, e))?;
            paths.push(dir.join(entry.file_name()));
        }
        paths.sort();
        Ok(paths)
    }

    fn sync(&self, path: &Path) -> Result<()> {
        let full = self.full_path(path)?;
        let file = File::open(&full).map_err(|e| Error::io("open", &full, e))?;
        file.sync_all().map_err(|e| Error::io("sync", &full, e))
    }

    fn remove(&self, path: &Path) -> Result<()> {
        let full = self.full_path(path)?;
        fs::remove_file(&full).map_err(|e| Error::io("remove", &full, e))
    }

    fn create_directory(&self, path: &Path) -> Result<()> {
        let full = self.full_path(path)?;
        fs::create_dir_all(&full).map_err(|e| Error::io("create", &full, e))
    }

    fn size_of(&self, path: &Path) -> Result<u64> {
        let full = self.full_path(path)?;
        let meta = fs::metadata(&full).map_err(|e| Error::io("stat", &full, e))?;
        if !meta.is_file() {
            let reason = io::Error::new(io::ErrorKind::InvalidInput, "not a file");
            return Err(Error::io("stat", &full, reason));
        }
        Ok(meta.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;
    use tempfile::TempDir;

    // ---- Helpers ----

    /// A DiskStorage in a fresh temporary folder.
    /// Keep the TempDir alive: the folder is deleted when it is dropped.
    fn temp_storage() -> (TempDir, DiskStorage) {
        let dir = tempfile::tempdir().unwrap();
        let storage = DiskStorage::new(dir.path());
        (dir, storage)
    }

    /// Shorter way to write `Path::new("...")`.
    fn p(path: &str) -> &Path {
        Path::new(path)
    }

    /// The error from a call that should fail.
    /// (`unwrap_err` can't be used on open/create: a stream can't be printed with {:?}.)
    fn expect_err<T>(result: Result<T>) -> Error {
        match result {
            Ok(_) => panic!("expected an error, got Ok"),
            Err(err) => err,
        }
    }

    /// Split an IoError into its action, path and kind of failure.
    fn io_parts(err: Error) -> (&'static str, PathBuf, ErrorKind) {
        match err {
            Error::IoError {
                action,
                path,
                source,
            } => (action, path, source.kind()),
            other => panic!("expected an IoError, got {other:?}"),
        }
    }

    // ---- new, root and clone ----

    #[test]
    fn root_is_the_folder_given_to_new() {
        assert_eq!(DiskStorage::new("/some/folder").root(), p("/some/folder"));
        // new accepts anything that turns into a PathBuf
        assert_eq!(DiskStorage::new(String::from("a")).root(), p("a"));
        assert_eq!(DiskStorage::new(PathBuf::from("b")).root(), p("b"));
    }

    #[test]
    fn a_clone_uses_the_same_folder() {
        let (_dir, s) = temp_storage();
        let copy = s.clone();
        s.write(p("HEAD"), b"main").unwrap();
        assert_eq!(copy.read(p("HEAD")).unwrap(), b"main");
    }

    // ---- full_path: staying inside the root ----

    #[test]
    fn normal_paths_are_joined_to_the_root() {
        let s = DiskStorage::new("/root");
        assert_eq!(s.full_path(p("HEAD")).unwrap(), p("/root/HEAD"));
        assert_eq!(
            s.full_path(p("objects/ab/cd")).unwrap(),
            p("/root/objects/ab/cd")
        );
    }

    #[test]
    fn empty_path_and_dot_mean_inside_the_root() {
        let s = DiskStorage::new("/root");
        assert_eq!(s.full_path(p("")).unwrap(), p("/root"));
        assert_eq!(s.full_path(p("./HEAD")).unwrap(), p("/root/HEAD"));
    }

    #[test]
    fn paths_that_could_leave_the_root_are_refused() {
        let s = DiskStorage::new("/root");
        // `a/../b` would stay inside, but `..` is refused everywhere to keep the rule simple
        for bad in [
            "/etc/passwd",
            "..",
            "../outside",
            "objects/../../outside",
            "a/../b",
        ] {
            let (action, path, kind) = io_parts(s.full_path(p(bad)).unwrap_err());
            assert_eq!(action, "use", "{bad}");
            assert_eq!(path, p(bad), "{bad}");
            assert_eq!(kind, ErrorKind::InvalidInput, "{bad}");
        }
    }

    #[test]
    fn every_method_refuses_paths_outside_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let s = DiskStorage::new(dir.path().join("root"));
        s.create_directory(p("")).unwrap();
        s.write(p("ok"), b"x").unwrap();
        let bad = p("../outside");

        let errors = [
            expect_err(s.size_of(bad)),
            expect_err(s.open(bad)),
            expect_err(s.create(bad)),
            expect_err(s.rename(bad, p("ok"))),
            expect_err(s.rename(p("ok"), bad)),
            expect_err(s.list(bad)),
            expect_err(s.sync(bad)),
            expect_err(s.remove(bad)),
            expect_err(s.create_directory(bad)),
            expect_err(s.read(bad)),
            expect_err(s.write(bad, b"x")),
        ];
        for err in errors {
            let (action, _, kind) = io_parts(err);
            assert_eq!((action, kind), ("use", ErrorKind::InvalidInput));
        }
        // Nothing was created next to the root, and "ok" was not moved
        assert!(!dir.path().join("outside").exists());
        assert_eq!(s.read(p("ok")).unwrap(), b"x");
    }

    // ---- open and create ----

    #[test]
    fn create_then_open_streams_in_pieces() {
        let (_dir, s) = temp_storage();
        let chunk = [7u8; 64 * 1024];
        let mut writer = s.create(p("big")).unwrap();
        for _ in 0..48 {
            writer.write_all(&chunk).unwrap(); // 48 × 64 KiB = 3 MiB
        }
        drop(writer);

        let mut reader = s.open(p("big")).unwrap();
        let mut buf = [0u8; 64 * 1024];
        let mut total = 0;
        loop {
            let n = reader.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            assert!(buf[..n].iter().all(|&b| b == 7));
            total += n;
        }
        assert_eq!(total, 48 * 64 * 1024);
    }

    #[test]
    fn create_makes_a_new_empty_file() {
        let (_dir, s) = temp_storage();
        drop(s.create(p("new")).unwrap());
        assert_eq!(s.read(p("new")).unwrap(), b"");
    }

    #[test]
    fn create_empties_an_existing_file() {
        let (_dir, s) = temp_storage();
        s.write(p("HEAD"), b"a long old value").unwrap();
        s.write(p("HEAD"), b"new").unwrap();
        assert_eq!(s.read(p("HEAD")).unwrap(), b"new");
    }

    #[test]
    fn create_needs_the_folder_to_exist() {
        let (dir, s) = temp_storage();
        let (action, path, kind) = io_parts(expect_err(s.create(p("objects/ab/cd"))));
        assert_eq!(action, "create");
        assert_eq!(path, dir.path().join("objects/ab/cd"));
        assert_eq!(kind, ErrorKind::NotFound);

        s.create_directory(p("objects/ab")).unwrap();
        assert!(s.create(p("objects/ab/cd")).is_ok());
    }

    #[test]
    fn open_a_missing_file_is_not_found() {
        let (dir, s) = temp_storage();
        let (action, path, kind) = io_parts(expect_err(s.open(p("missing"))));
        assert_eq!(action, "open");
        assert_eq!(path, dir.path().join("missing"));
        assert_eq!(kind, ErrorKind::NotFound);
    }

    #[test]
    fn error_message_names_the_action_and_full_path() {
        let (dir, s) = temp_storage();
        let message = expect_err(s.open(p("missing"))).to_string();
        let expected = format!("could not open {}: ", dir.path().join("missing").display());
        assert!(message.starts_with(&expected), "got: {message}");
    }

    // ---- read and write (the shortcuts from the trait) ----

    #[test]
    fn write_then_read_gives_the_same_bytes() {
        let (_dir, s) = temp_storage();
        let every_byte: Vec<u8> = (0..=255).collect();
        s.write(p("bytes"), &every_byte).unwrap();
        assert_eq!(s.read(p("bytes")).unwrap(), every_byte);
    }

    #[test]
    fn dot_slash_reaches_the_same_file() {
        let (_dir, s) = temp_storage();
        s.write(p("HEAD"), b"main").unwrap();
        assert_eq!(s.read(p("./HEAD")).unwrap(), b"main");
    }

    // ---- rename ----

    #[test]
    fn rename_moves_the_file() {
        let (_dir, s) = temp_storage();
        s.write(p("a"), b"x").unwrap();
        s.rename(p("a"), p("b")).unwrap();
        assert_eq!(s.read(p("b")).unwrap(), b"x");
        assert_eq!(io_parts(s.read(p("a")).unwrap_err()).2, ErrorKind::NotFound);
    }

    #[test]
    fn rename_replaces_the_target() {
        let (_dir, s) = temp_storage();
        s.write(p("HEAD"), b"old").unwrap();
        s.write(p("HEAD.tmp"), b"new").unwrap();
        s.rename(p("HEAD.tmp"), p("HEAD")).unwrap();
        assert_eq!(s.read(p("HEAD")).unwrap(), b"new");
        assert_eq!(s.list(p("")).unwrap(), vec![PathBuf::from("HEAD")]);
    }

    #[test]
    fn rename_into_another_folder() {
        let (_dir, s) = temp_storage();
        s.create_directory(p("objects/ab")).unwrap();
        s.write(p("tmp"), b"x").unwrap();
        s.rename(p("tmp"), p("objects/ab/cd")).unwrap();
        assert_eq!(s.read(p("objects/ab/cd")).unwrap(), b"x");
    }

    #[test]
    fn rename_a_missing_file_is_not_found() {
        let (dir, s) = temp_storage();
        let (action, path, kind) = io_parts(s.rename(p("missing"), p("b")).unwrap_err());
        assert_eq!(action, "rename");
        assert_eq!(path, dir.path().join("missing"));
        assert_eq!(kind, ErrorKind::NotFound);
    }

    // ---- list ----

    #[test]
    fn list_is_sorted_and_relative_to_the_root() {
        let (_dir, s) = temp_storage();
        s.create_directory(p("objects/ab")).unwrap();
        for name in ["c", "a", "b"] {
            s.write(&p("objects/ab").join(name), b"x").unwrap();
        }
        assert_eq!(
            s.list(p("objects/ab")).unwrap(),
            vec![
                PathBuf::from("objects/ab/a"),
                PathBuf::from("objects/ab/b"),
                PathBuf::from("objects/ab/c"),
            ]
        );
    }

    #[test]
    fn list_shows_folders_too() {
        let (_dir, s) = temp_storage();
        s.create_directory(p("objects")).unwrap();
        s.write(p("HEAD"), b"x").unwrap();
        assert_eq!(
            s.list(p("")).unwrap(),
            vec![PathBuf::from("HEAD"), PathBuf::from("objects")]
        );
    }

    #[test]
    fn list_an_empty_folder_is_empty() {
        let (_dir, s) = temp_storage();
        s.create_directory(p("refs")).unwrap();
        assert!(s.list(p("refs")).unwrap().is_empty());
    }

    #[test]
    fn listed_paths_can_be_read_directly() {
        let (_dir, s) = temp_storage();
        s.create_directory(p("refs/heads")).unwrap();
        s.write(p("refs/heads/main"), b"abc").unwrap();
        let listed = s.list(p("refs/heads")).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(s.read(&listed[0]).unwrap(), b"abc");
    }

    #[test]
    fn list_a_missing_folder_is_not_found() {
        let (_dir, s) = temp_storage();
        let (action, _, kind) = io_parts(s.list(p("missing")).unwrap_err());
        assert_eq!((action, kind), ("list", ErrorKind::NotFound));
    }

    #[test]
    fn list_a_file_is_an_error() {
        let (_dir, s) = temp_storage();
        s.write(p("HEAD"), b"x").unwrap();
        assert!(s.list(p("HEAD")).is_err());
    }

    // ---- sync ----

    #[test]
    fn sync_works_on_files_folders_and_the_root() {
        let (_dir, s) = temp_storage();
        s.create_directory(p("objects/ab")).unwrap();
        s.write(p("objects/ab/cd"), b"x").unwrap();
        s.sync(p("objects/ab/cd")).unwrap();
        s.sync(p("objects/ab")).unwrap();
        s.sync(p("")).unwrap();
    }

    #[test]
    fn sync_a_missing_path_is_not_found() {
        let (_dir, s) = temp_storage();
        let (_, _, kind) = io_parts(s.sync(p("missing")).unwrap_err());
        assert_eq!(kind, ErrorKind::NotFound);
    }

    #[test]
    fn safe_write_steps_leave_only_the_final_file() {
        // The order vallock will use for every object:
        // temp file, sync it, rename it into place, sync the folder.
        let (_dir, s) = temp_storage();
        s.create_directory(p("objects/ab")).unwrap();
        s.write(p("objects/ab/cd.tmp"), b"object").unwrap();
        s.sync(p("objects/ab/cd.tmp")).unwrap();
        s.rename(p("objects/ab/cd.tmp"), p("objects/ab/cd"))
            .unwrap();
        s.sync(p("objects/ab")).unwrap();
        assert_eq!(
            s.list(p("objects/ab")).unwrap(),
            vec![PathBuf::from("objects/ab/cd")]
        );
        assert_eq!(s.read(p("objects/ab/cd")).unwrap(), b"object");
    }

    // ---- remove ----

    #[test]
    fn remove_deletes_the_file() {
        let (_dir, s) = temp_storage();
        s.write(p("f"), b"x").unwrap();
        s.remove(p("f")).unwrap();
        assert!(s.list(p("")).unwrap().is_empty());
    }

    #[test]
    fn remove_a_missing_file_is_not_found() {
        let (_dir, s) = temp_storage();
        let (action, _, kind) = io_parts(s.remove(p("missing")).unwrap_err());
        assert_eq!((action, kind), ("remove", ErrorKind::NotFound));
    }

    #[test]
    fn remove_does_not_delete_folders() {
        let (_dir, s) = temp_storage();
        s.create_directory(p("objects")).unwrap();
        assert!(s.remove(p("objects")).is_err());
        assert_eq!(s.list(p("")).unwrap(), vec![PathBuf::from("objects")]);
    }

    // ---- create_directory ----

    #[test]
    fn create_directory_makes_missing_parents() {
        let (_dir, s) = temp_storage();
        s.create_directory(p("refs/heads")).unwrap();
        assert_eq!(
            s.list(p("refs")).unwrap(),
            vec![PathBuf::from("refs/heads")]
        );
    }

    #[test]
    fn create_directory_twice_is_fine() {
        let (_dir, s) = temp_storage();
        s.create_directory(p("objects")).unwrap();
        s.create_directory(p("objects")).unwrap();
    }

    #[test]
    fn create_directory_over_a_file_is_an_error() {
        let (_dir, s) = temp_storage();
        s.write(p("HEAD"), b"x").unwrap();
        assert!(s.create_directory(p("HEAD")).is_err());
        assert_eq!(s.read(p("HEAD")).unwrap(), b"x");
    }

    // ---- size_of ----

    #[test]
    fn size_of_gives_the_number_of_bytes() {
        let (_dir, s) = temp_storage();
        s.write(p("f"), &[0u8; 1234]).unwrap();
        assert_eq!(s.size_of(p("f")).unwrap(), 1234);
    }

    #[test]
    fn size_of_an_empty_file_is_zero() {
        let (_dir, s) = temp_storage();
        s.write(p("empty"), b"").unwrap();
        assert_eq!(s.size_of(p("empty")).unwrap(), 0);
    }

    #[test]
    fn size_of_a_missing_file_is_not_found() {
        let (dir, s) = temp_storage();
        let (action, path, kind) = io_parts(s.size_of(p("missing")).unwrap_err());
        assert_eq!(action, "stat");
        assert_eq!(path, dir.path().join("missing"));
        assert_eq!(kind, ErrorKind::NotFound);
    }

    #[test]
    fn size_of_a_folder_is_an_error() {
        let (_dir, s) = temp_storage();
        s.create_directory(p("objects")).unwrap();
        let (action, _, kind) = io_parts(s.size_of(p("objects")).unwrap_err());
        assert_eq!((action, kind), ("stat", ErrorKind::InvalidInput));
    }

    // ---- Using it through the trait ----

    #[test]
    fn works_as_a_trait_object() {
        let (_dir, disk) = temp_storage();
        let s: &dyn Storage = &disk; // would not compile if Storage couldn't be used as `dyn`
        s.write(p("x"), b"1").unwrap();
        assert_eq!(s.read(p("x")).unwrap(), b"1");
    }
}

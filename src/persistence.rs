//! Single-writer JSON snapshot transactions for local filesystems supporting atomic rename.
//! The caller defines the snapshot schema, actor and message identities, queue ordering,
//! acknowledgements and deduplication. Put all mutually dependent state in one snapshot.
//! External effects are outside the transaction.
use std::fs::{self, File};
use std::io::{Result, Write};
use std::path::{Path, PathBuf};

use parking_lot::Mutex;
use serde::{Serialize, de::DeserializeOwned};

/// An exclusively opened snapshot in a dedicated directory.
pub struct SnapshotStore<T> {
    file: PathBuf,
    _lock: File,
    state: Mutex<std::marker::PhantomData<T>>,
}

impl<T: Serialize + DeserializeOwned> SnapshotStore<T> {
    /// Open or initialize a JSON file. The containing directory must already exist.
    /// Its writer.lock and sibling .staging file are reserved for the store.
    pub fn open(path: &Path, initial: impl FnOnce() -> T) -> Result<Self> {
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "expected a .json snapshot path",
            ));
        }
        let file = std::path::absolute(path)?;
        let dir = file.parent().unwrap();
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("writer.lock"))?;
        lock.try_lock()?;
        let db = Self {
            file,
            _lock: lock,
            state: Mutex::default(),
        };
        match db.read() {
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => db.commit(&initial())?,
            Err(e) => return Err(e),
        }
        Ok(db)
    }

    /// Read the complete currently published snapshot.
    pub fn read(&self) -> Result<T> {
        Ok(serde_json::from_reader(File::open(&self.file)?)?)
    }

    /// Serialize writers, apply the closure to a private copy, then publish the whole value.
    /// A closure error discards its changes. An I/O failure after replacement can
    /// leave the new snapshot visible. Inspect the persisted receipt before retrying.
    pub fn update<R>(&self, change: impl FnOnce(&mut T) -> Result<R>) -> Result<R> {
        let _guard = self.state.lock();
        let mut state = self.read()?;
        let result = change(&mut state)?;
        self.commit(&state)?;
        Ok(result)
    }

    fn commit(&self, state: &T) -> Result<()> {
        let stage = self.file.with_extension("staging");
        let mut file = File::create(&stage)?;
        file.write_all(&serde_json::to_vec(state)?)?;
        file.sync_all()?;
        log::trace!(target: "bitparty::persistence::staged", "synced {}", stage.display());
        fs::rename(stage, &self.file)?;
        File::open(self.file.parent().unwrap())?.sync_all()
    }
}

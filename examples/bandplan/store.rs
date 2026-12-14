//! Single-writer snapshot transactions for the small local proof.
use std::fs::{self, File};
use std::io::{Result, Write};
use std::path::{Path, PathBuf};

use parking_lot::Mutex;
use serde::{Serialize, de::DeserializeOwned};

pub struct Database<T> {
    dir: PathBuf,
    _lock: File,
    state: Mutex<std::marker::PhantomData<T>>,
}

impl<T: Serialize + DeserializeOwned> Database<T> {
    pub fn open(dir: &Path, initial: impl FnOnce() -> T) -> Result<Self> {
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("writer.lock"))?;
        lock.try_lock()?;
        let db = Self {
            dir: dir.into(),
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

    pub fn read(&self) -> Result<T> {
        Ok(serde_json::from_reader(File::open(
            self.dir.join("plan.json"),
        )?)?)
    }

    pub fn update<R>(&self, change: impl FnOnce(&mut T) -> Result<R>) -> Result<R> {
        let _guard = self.state.lock();
        let mut state = self.read()?;
        let result = change(&mut state)?;
        self.commit(&state)?;
        Ok(result)
    }

    fn commit(&self, state: &T) -> Result<()> {
        let stage = self.dir.join("plan.staging");
        let mut file = File::create(&stage)?;
        file.write_all(&serde_json::to_vec(state)?)?;
        file.sync_all()?;
        #[cfg(all(test, unix))]
        super::tests::checkpoint(&self.dir, "staged")?;
        fs::rename(stage, self.dir.join("plan.json"))?;
        File::open(&self.dir)?.sync_all()
    }
}

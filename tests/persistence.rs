#![cfg(feature = "serde")]
use bitparty::persistence::SnapshotStore;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Error, Result},
};
use uuid::Uuid;

#[derive(Default, Debug, PartialEq, Serialize, Deserialize)]
struct Counter {
    count: u64,
    consumed: Vec<u64>,
    pending: Vec<String>,
}

#[test]
fn independent_consumer_commits_and_recovers_one_snapshot() -> Result<()> {
    let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
    fs::create_dir(&dir)?;
    let file = dir.join("counter.json");
    let db = SnapshotStore::open(&file, Counter::default)?;
    assert!(SnapshotStore::open(&file, Counter::default).is_err());
    db.update(|c| {
        c.count += 1;
        c.consumed.push(17);
        c.pending.push("incremented".into());
        Ok(())
    })?;
    let failed = db.update(|c| {
        c.count += 10;
        c.pending.clear();
        Err::<(), _>(Error::other("reject"))
    });
    assert!(failed.is_err());
    drop(db);
    let recovered = SnapshotStore::<Counter>::open(&file, || panic!("unexpected initialization"))?;
    assert_eq!(
        recovered.read()?,
        Counter {
            count: 1,
            consumed: vec![17],
            pending: vec!["incremented".into()]
        }
    );
    drop(recovered);
    fs::remove_dir_all(dir)?;
    Ok(())
}

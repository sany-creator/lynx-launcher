use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
};

type Counts = BTreeMap<String, u64>;

fn directory() -> io::Result<PathBuf> {
    env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".local/state"))
        })
        .map(|p| p.join("lynx-launcher"))
        .ok_or_else(|| io::Error::other("no state directory"))
}

fn read(dir: &Path) -> io::Result<Counts> {
    match fs::read(dir.join("launches.json")) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Counts::new()),
        Err(err) => Err(err),
    }
}

pub fn load() -> io::Result<Counts> {
    read(&directory()?)
}

pub fn record(id: &str) -> io::Result<()> {
    increment(&directory()?, id)
}

fn increment(dir: &Path, id: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let lock = fs::File::options()
        .create(true)
        .append(true)
        .open(dir.join("launches.lock"))?;
    match lock.try_lock() {
        Ok(()) => {}
        // A missed count is preferable to delaying dismissal after a launch.
        Err(fs::TryLockError::WouldBlock) => return Ok(()),
        Err(fs::TryLockError::Error(err)) => return Err(err),
    }
    let mut counts = read(dir)?;
    let count = counts.entry(id.to_owned()).or_default();
    *count = count.saturating_add(1);
    let file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&file, &counts)?;
    file.persist(dir.join("launches.json"))?;
    Ok(())
}

#[test]
fn busy_history_does_not_delay_dismissal() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let lock = fs::File::create(dir.join("launches.lock")).unwrap();
    lock.lock().unwrap();
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let _ = send.send(increment(dir, "a.desktop"));
        });
        let result = recv.recv_timeout(std::time::Duration::from_secs(1));
        drop(lock);
        result
            .expect("blocked waiting for the history lock")
            .unwrap();
    });
    assert!(read(dir).unwrap().is_empty());
    increment(dir, "a.desktop").unwrap();
    assert_eq!(read(dir).unwrap()["a.desktop"], 1);
}

#[test]
fn counts_persist_by_desktop_id() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("state");
    assert!(read(&dir).unwrap().is_empty());
    for id in ["a.desktop", "终端.desktop", "a.desktop"] {
        increment(&dir, id).unwrap();
    }
    let counts = read(&dir).unwrap();
    assert_eq!(counts["a.desktop"], 2);
    assert_eq!(counts["终端.desktop"], 1);
}

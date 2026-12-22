use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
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
    save_on_close(directory()?, id.to_owned())
}

// Lynx calls on_close after destroying the surface, then exits the process.
// Give the writer time to finish without letting a stuck lock prevent exit.
fn save_on_close(dir: PathBuf, id: String) -> io::Result<()> {
    let (send, recv) = mpsc::channel();
    std::thread::Builder::new()
        .name("launch-history".into())
        .spawn(move || {
            let _ = send.send(increment(&dir, &id));
        })?;
    recv.recv_timeout(Duration::from_millis(250))
        .map_err(|err| match err {
            mpsc::RecvTimeoutError::Timeout => {
                io::Error::new(io::ErrorKind::TimedOut, "history write exceeded 250 ms")
            }
            mpsc::RecvTimeoutError::Disconnected => io::Error::other("history writer stopped"),
        })?
}

fn increment(dir: &Path, id: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let lock = fs::File::options()
        .create(true)
        .append(true)
        .open(dir.join("launches.lock"))?;
    lock.lock()?;
    let mut counts = read(dir)?;
    let count = counts.entry(id.to_owned()).or_default();
    *count = count.saturating_add(1);
    let file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&file, &counts)?;
    file.persist(dir.join("launches.json"))?;
    Ok(())
}

#[test]
fn history_recovers_from_short_lock_contention() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let lock = fs::File::create(dir.join("launches.lock")).unwrap();
    lock.lock().unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        drop(lock);
    });
    save_on_close(dir.to_owned(), "a.desktop".into()).unwrap();
    release.join().unwrap();
    assert_eq!(read(dir).unwrap()["a.desktop"], 1);
}

#[test]
fn shutdown_wait_is_bounded_even_when_the_lock_is_held() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let lock = fs::File::create(dir.join("launches.lock")).unwrap();
    lock.lock().unwrap();
    let err = save_on_close(dir.to_owned(), "a.desktop".into()).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    assert!(read(dir).unwrap().is_empty());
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

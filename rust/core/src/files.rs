//! Reads files that another program can be using at the moment, such as a virus scanner or a backup.

use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

const PAUSE: Duration = Duration::from_millis(50);

/// The whole file, or nothing when there is none. A file in use is tried again for `patience`. An
/// error does not mean that the file is empty: it must not be written over then.
pub fn read(path: &Path, patience: Duration) -> io::Result<Option<Vec<u8>>> {
    match patiently(patience, || std::fs::read(path)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn patiently<T>(patience: Duration, mut open: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let end = Instant::now() + patience;
    loop {
        match open() {
            Err(e) if is_in_use(&e) && Instant::now() < end => std::thread::sleep(PAUSE),
            other => return other,
        }
    }
}

fn is_in_use(e: &io::Error) -> bool {
    const SHARING_VIOLATION: i32 = 32;
    const LOCK_VIOLATION: i32 = 33;
    matches!(e.raw_os_error(), Some(SHARING_VIOLATION | LOCK_VIOLATION))
}

/// Holds a file as another program would, so that nobody else can open it.
#[cfg(all(test, windows))]
pub(crate) fn hold(path: &Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(path).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempFolder;

    #[test]
    fn only_a_file_in_use_is_tried_again() {
        let answers = |codes: &[i32], patience| {
            let mut tries = 0;
            let result = patiently(patience, || {
                tries += 1;
                codes.get(tries - 1).map_or(Ok(()), |code| Err(io::Error::from_raw_os_error(*code)))
            });
            (result.is_ok(), tries)
        };
        let long = Duration::from_secs(60);
        assert_eq!(answers(&[32, 33], long), (true, 3));
        assert_eq!(answers(&[5, 5], long), (false, 1));
        assert_eq!(answers(&[32, 32], Duration::ZERO), (false, 1));
    }

    #[test]
    fn a_missing_file_is_no_error() {
        let folder = TempFolder::new();
        assert!(read(&folder.file("missing"), Duration::ZERO).unwrap().is_none());
        std::fs::write(folder.file("there"), "x").unwrap();
        assert_eq!(read(&folder.file("there"), Duration::ZERO).unwrap().unwrap(), b"x");
        // A folder cannot be read, but it is there.
        assert!(read(&folder.0, Duration::ZERO).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_another_program_uses_is_read_once_it_is_free() {
        let folder = TempFolder::new();
        let path = folder.file("used");
        std::fs::write(&path, "x").unwrap();
        let held = hold(&path);
        assert!(read(&path, Duration::ZERO).is_err());
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        assert_eq!(read(&path, Duration::from_secs(30)).unwrap().unwrap(), b"x");
        release.join().unwrap();
    }
}

//! The atomic write the shim, `trust.yaml` and the user's settings file share (ts-0099-bw): a temp file beside the
//! target, its mode set on the open file, then a rename. Every test writes under its own `TempRoot`.

mod common;

use collide_host::atomic_write::{Step, write_atomically};
use common::TempRoot;
use std::fs::{self, File};
use std::io::{self, Write};

fn mode_of(path: &std::path::Path) -> u32 {
    common::mode_of(path) & 0o777
}

/// The names in `dir`, sorted.
fn names_in(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Whether `path` is a temp file of a write of `name`, beside it: `<name>.<pid>.<n>.tmp`.
fn is_temp_of(path: &std::path::Path, dir: &std::path::Path, name: &str) -> bool {
    let file = path.file_name().unwrap().to_string_lossy();
    path.parent() == Some(dir) && file.starts_with(&format!("{name}.")) && file.ends_with(".tmp")
}

/// A file that takes no bytes: the seam that makes a write fail after the temp file exists.
struct Refuses(#[allow(dead_code)] File);

impl Write for Refuses {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("the disk is full"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_bytes_land_in_the_target_with_the_mode_asked_for() {
    let root = TempRoot::new();
    write_atomically(root.path(), "a.yaml", b"one\n", 0o600, |file| file).unwrap();
    assert_eq!(fs::read(root.join("a.yaml")).unwrap(), b"one\n");
    assert_eq!(mode_of(&root.join("a.yaml")), 0o600);
}

// Windows has no mode for it: the file takes the access list of its folder.
#[cfg(unix)]
#[test]
fn a_wider_mode_is_given_as_asked() {
    let root = TempRoot::new();
    write_atomically(root.path(), "a.yaml", b"x", 0o644, |file| file).unwrap();
    assert_eq!(mode_of(&root.join("a.yaml")), 0o644);
}

#[test]
fn a_second_write_replaces_the_first_whole() {
    let root = TempRoot::new();
    write_atomically(root.path(), "a.yaml", b"a long first text\n", 0o600, |f| f).unwrap();
    write_atomically(root.path(), "a.yaml", b"short\n", 0o600, |f| f).unwrap();
    assert_eq!(fs::read(root.join("a.yaml")).unwrap(), b"short\n");
}

#[test]
fn no_temp_file_is_left_after_a_write() {
    let root = TempRoot::new();
    write_atomically(root.path(), "a.yaml", b"x", 0o600, |file| file).unwrap();
    assert_eq!(names_in(root.path()), ["a.yaml"]);
}

#[test]
fn a_file_a_crash_left_at_the_old_temp_name_is_not_written_through() {
    let root = TempRoot::new();
    fs::write(root.join("a.yaml.tmp"), "stale").unwrap();
    collide_host::os::fs::set_mode(root.join("a.yaml.tmp"), 0o666).unwrap();
    write_atomically(root.path(), "a.yaml", b"fresh", 0o600, |file| file).unwrap();
    assert_eq!(fs::read(root.join("a.yaml")).unwrap(), b"fresh");
    assert_eq!(mode_of(&root.join("a.yaml")), 0o600);
    assert_eq!(fs::read(root.join("a.yaml.tmp")).unwrap(), b"stale");
}

/// Many writes of one target at once, from threads of one process: each has a temp file of its own, so none fails on
/// another's rename, none renames another's half written bytes, and the target is one write's bytes, whole.
#[test]
fn writes_of_one_target_from_many_threads_all_land_whole_and_leave_no_temp_file() {
    const THREADS: usize = 8;
    const WRITES: usize = 50;
    let root = TempRoot::new();
    let start = std::sync::Barrier::new(THREADS);
    let texts: Vec<Vec<u8>> = (0..THREADS)
        .map(|n| vec![b'a' + n as u8; 64 * 1024])
        .collect();
    let failures: Vec<String> = std::thread::scope(|scope| {
        let writers: Vec<_> = texts
            .iter()
            .map(|text| {
                let (start, dir) = (&start, root.path());
                scope.spawn(move || {
                    start.wait();
                    (0..WRITES)
                        .filter_map(|_| write_atomically(dir, "a.yaml", text, 0o600, |f| f).err())
                        .map(|error| error.to_string())
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        writers
            .into_iter()
            .flat_map(|writer| writer.join().unwrap())
            .collect()
    });
    assert!(failures.is_empty(), "{failures:#?}");
    let landed = fs::read(root.join("a.yaml")).unwrap();
    assert!(
        texts.contains(&landed),
        "the target is not one write's bytes, whole"
    );
    assert_eq!(names_in(root.path()), ["a.yaml"]);
}

#[test]
fn a_write_that_fails_leaves_the_old_file_whole_and_no_temp_file() {
    let root = TempRoot::new();
    write_atomically(root.path(), "a.yaml", b"old\n", 0o600, |file| file).unwrap();
    let error = write_atomically(root.path(), "a.yaml", b"new\n", 0o600, Refuses).unwrap_err();
    assert_eq!(error.step, Step::WriteTemp);
    assert!(
        is_temp_of(&error.path, root.path(), "a.yaml"),
        "{}",
        error.path.display()
    );
    assert_eq!(fs::read(root.join("a.yaml")).unwrap(), b"old\n");
    assert_eq!(names_in(root.path()), ["a.yaml"]);
}

#[test]
fn a_folder_that_is_not_there_fails_at_the_temp_file_naming_it() {
    let root = TempRoot::new();
    let missing = root.join("nope");
    let error = write_atomically(&missing, "a.yaml", b"x", 0o600, |file| file).unwrap_err();
    assert_eq!(error.step, Step::CreateTemp);
    assert!(
        is_temp_of(&error.path, &missing, "a.yaml"),
        "{}",
        error.path.display()
    );
}

#[test]
fn a_target_that_cannot_be_replaced_fails_at_the_rename_and_removes_the_temp_file() {
    let root = TempRoot::new();
    fs::create_dir(root.join("a.yaml")).unwrap();
    let error = write_atomically(root.path(), "a.yaml", b"x", 0o600, |file| file).unwrap_err();
    assert_eq!(error.step, Step::Rename);
    assert_eq!(error.path, root.join("a.yaml"));
    assert_eq!(names_in(root.path()), ["a.yaml"]);
}

#[test]
fn the_error_says_what_was_being_done_and_where() {
    let root = TempRoot::new();
    let error =
        write_atomically(&root.join("nope"), "a.yaml", b"x", 0o600, |file| file).unwrap_err();
    let text = error.to_string();
    assert!(text.starts_with("creating "), "{text}");
    assert!(text.contains("a.yaml.") && text.contains(".tmp"), "{text}");
}

use super::*;

#[test]
fn reads_are_limited_whatever_the_size_metadata() {
    assert_eq!(read_limited(&b"abc"[..], 3, "x").unwrap(), b"abc");
    let e = read_limited(std::io::repeat(b'a'), 3, "pipe").unwrap_err();
    assert_eq!(e.to_string(), "pipe exceeds the limit of 3 bytes");
}

#[test]
fn writes_replace_the_file_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.svg");
    std::fs::write(&out, b"old").unwrap();
    write(out.to_str().unwrap(), b"new").unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), b"new");
    // No temporary file is left behind.
    let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, ["out.svg"]);
    // A missing directory fails and creates nothing.
    let missing = dir.path().join("missing/out.svg");
    assert!(write(missing.to_str().unwrap(), b"x").is_err());
}

#[cfg(unix)]
#[test]
fn replacing_a_regular_file_preserves_its_mode() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("diagram.svg");
    std::fs::write(&out, b"old").unwrap();
    for mode in [0o600, 0o640, 0o4750] {
        std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode)).unwrap();
        write(out.to_str().unwrap(), b"new").unwrap();
        assert_eq!(std::fs::metadata(&out).unwrap().permissions().mode() & 0o7777, mode);
    }
}

#[cfg(unix)]
#[test]
fn a_device_output_is_written_in_place() {
    write("/dev/null", b"<svg/>").unwrap();
    // Also behind a link, as `/dev/stdout` is; the link stays.
    let dir = tempfile::tempdir().unwrap();
    let link = dir.path().join("out.svg");
    std::os::unix::fs::symlink("/dev/null", &link).unwrap();
    write(link.to_str().unwrap(), b"<svg/>").unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
}

#[cfg(unix)]
#[test]
fn a_symlinked_output_is_written_through() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("shared.svg");
    std::fs::write(&target, b"old").unwrap();
    let link = dir.path().join("link.svg");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    write(link.to_str().unwrap(), b"new").unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read(&target).unwrap(), b"new");
    // A dangling link fails and creates nothing.
    let dangling = dir.path().join("dangling.svg");
    std::os::unix::fs::symlink(dir.path().join("missing/x.svg"), &dangling).unwrap();
    let e = write(dangling.to_str().unwrap(), b"x").unwrap_err();
    assert!(e.to_string().contains("symbolic link's target"), "{e}");
}

#[cfg(unix)]
#[test]
fn a_fifo_output_is_written_in_place() {
    use std::os::unix::fs::FileTypeExt;
    let dir = tempfile::tempdir().unwrap();
    let fifo = dir.path().join("out.svg");
    // std has no mkfifo; the POSIX tool keeps the test free of new dependencies.
    assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let reader = std::thread::spawn({
        let fifo = fifo.clone();
        move || std::fs::read(fifo).unwrap()
    });
    write(fifo.to_str().unwrap(), b"<svg/>").unwrap();
    assert_eq!(reader.join().unwrap(), b"<svg/>");
    assert!(std::fs::symlink_metadata(&fifo).unwrap().file_type().is_fifo());
}

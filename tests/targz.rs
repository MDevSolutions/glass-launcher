//! The Java runtime for Linux/macOS comes as a `.tar.gz`: stripping the top folder, keeping the executable bit, and
//! refusing paths that escape the target folder.
use glass_launcher::zipx::extract_targz;
use tokio_util::sync::CancellationToken;

fn archive(entries: &[(&str, &[u8], u32)]) -> Vec<u8> {
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut b = tar::Builder::new(gz);
    for (name, data, mode) in entries {
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(*mode);
        h.set_cksum();
        b.append_data(&mut h, name, *data).unwrap();
    }
    b.into_inner().unwrap().finish().unwrap()
}

#[test]
fn extracts_with_strip_and_mode() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("j.tar.gz");
    std::fs::write(&f, archive(&[("jdk-21+1-jre/bin/java", b"#!bin", 0o755), ("jdk-21+1-jre/release", b"JAVA_VERSION=21", 0o644)])).unwrap();
    let out = d.path().join("out");
    extract_targz(&f, &out, 1, &CancellationToken::new()).unwrap();
    assert_eq!(std::fs::read(out.join("bin/java")).unwrap(), b"#!bin");
    assert_eq!(std::fs::read(out.join("release")).unwrap(), b"JAVA_VERSION=21");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_ne!(std::fs::metadata(out.join("bin/java")).unwrap().permissions().mode() & 0o100, 0, "executable bit kept");
        assert_eq!(std::fs::metadata(out.join("release")).unwrap().permissions().mode() & 0o111, 0);
    }
}

#[test]
fn refuses_path_traversal() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("evil.tar.gz");
    // the tar builder refuses ".." itself, so the header is written by hand
    let mut raw = Vec::new();
    {
        let gz = flate2::write::GzEncoder::new(&mut raw, flate2::Compression::fast());
        let mut b = tar::Builder::new(gz);
        let mut h = tar::Header::new_gnu();
        h.set_size(1);
        h.set_mode(0o644);
        let name = b"top/../../escape.txt";
        h.as_old_mut().name[..name.len()].copy_from_slice(name);
        h.set_cksum();
        b.append(&h, &b"x"[..]).unwrap();
        b.into_inner().unwrap().finish().unwrap();
    }
    std::fs::write(&f, raw).unwrap();
    let out = d.path().join("out");
    assert!(extract_targz(&f, &out, 1, &CancellationToken::new()).is_err());
    assert!(!d.path().join("escape.txt").exists());
}

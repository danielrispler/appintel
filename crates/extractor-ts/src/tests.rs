use super::walk_files;
use std::{fs, io::Read, os::unix::fs::symlink, path::PathBuf};

#[test]
fn security_1_walker_skips_symlinks_to_an_outside_canary() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("repo");
    let outside = fixture.path().join("outside");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(root.join("src/inside.ts"), "inside").unwrap();
    fs::write(outside.join("canary.ts"), "outside canary").unwrap();
    symlink(outside.join("canary.ts"), root.join("src/link.ts")).unwrap();
    symlink(&outside, root.join("external")).unwrap();

    let mut seen = vec![];
    walk_files(&root, |path, mut file| {
        let mut text = String::new();
        file.read_to_string(&mut text)?;
        seen.push((path.to_owned(), text));
        Ok(())
    })
    .unwrap();
    assert_eq!(seen, [(PathBuf::from("src/inside.ts"), "inside".into())]);
}

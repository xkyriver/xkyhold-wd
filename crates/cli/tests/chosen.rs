//! The whole path with the real program: a chosen folder is saved even if it
//! was left out before, or is written in another case.

use std::process::Command;

#[test]
fn a_chosen_folder_is_in_the_backup() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let repo = tmp.path().join("repo");
    for file in [
        "Videos/film",
        "Documents/note",
        "Documents/Old/note",
        "Music/song",
    ] {
        let path = home.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, file).unwrap();
    }
    let settings = home.join("AppData/Roaming/xkyhold-wd/config.toml");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_xkyhold-wd-cli"))
            .args(["--repo", repo.to_str().unwrap()])
            .args(args)
            .env("USERPROFILE", &home)
            .env("APPDATA", home.join("AppData").join("Roaming"))
            .env("LOCALAPPDATA", home.join("AppData").join("Local"))
            .env("COMPUTERNAME", "test")
            .env("XKYHOLD_WD_PASSWORD", "only for this test")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    run(&["init"]);
    let backup = ["backup", "--only", "VIDEOS", "--only", "Documents"];
    run(&[
        &backup[..],
        &["--leave-out", "Videos", "--leave-out", "documents/old"],
    ]
    .concat());
    let top = run(&["ls", "latest"]);
    assert!(top.contains("Videos") && top.contains("Documents"), "{top}");
    assert!(!top.contains("Music"), "{top}");
    assert!(run(&["ls", "latest", "Videos"]).contains("film"));
    let documents = run(&["ls", "latest", "Documents"]);
    assert!(documents.contains("note"), "{documents}");
    if cfg!(windows) {
        assert!(!documents.contains("Old"), "{documents}");
    }
}

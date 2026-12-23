//! The whole path with the real program, a temporary user folder and a
//! local backup: a check that fails, then a backup that repairs.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Setup {
    // Removed at the end.
    _tmp: tempfile::TempDir,
    home: PathBuf,
    repo: PathBuf,
}

impl Setup {
    /// A user folder with documents, backed up once.
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        for i in 0..20 {
            std::fs::write(
                home.join(format!("Documents/{i}")),
                format!("document {i} ").repeat(500),
            )
            .unwrap();
        }
        // Does not compress, so its pack is the largest.
        let mut x = 1u32;
        let photo: Vec<u8> = (0..200_000)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 24) as u8
            })
            .collect();
        std::fs::write(home.join("Documents/photo"), photo).unwrap();
        let setup = Self {
            _tmp: tmp,
            home,
            repo,
        };
        setup.run(&["--repo", setup.repo.to_str().unwrap(), "init"], true);
        let config = std::fs::read_to_string(setup.repo.join("config")).unwrap();
        let id = config.split("\"repoId\"").nth(1).unwrap();
        let id = id.split('"').nth(1).unwrap();
        std::fs::create_dir_all(setup.settings().parent().unwrap()).unwrap();
        // Single quotes: a Windows path has backslashes.
        std::fs::write(
            setup.settings(),
            format!(
                "repo_id = \"{id}\"\nkeep_months = 1\n[backup]\nkind = \"local\"\npath = '{}'\n",
                setup.repo.display()
            ),
        )
        .unwrap();
        setup.run(&["backup"], true);
        setup
    }

    fn settings(&self) -> PathBuf {
        self.home.join("AppData/Roaming/xkyhold-wd/config.toml")
    }

    fn check_pending(&self) -> bool {
        let text = std::fs::read_to_string(self.settings()).unwrap();
        text.contains("[last_check]") && text.contains("ok = false")
    }

    fn run(&self, args: &[&str], ok: bool) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_xkyhold-wd-cli"))
            .args(args)
            .env("USERPROFILE", &self.home)
            .env("APPDATA", self.home.join("AppData").join("Roaming"))
            .env("LOCALAPPDATA", self.home.join("AppData").join("Local"))
            .env("COMPUTERNAME", "test")
            .env("XKYHOLD_WD_PASSWORD", "correct horse battery staple")
            .env_remove("XKYHOLD_WD_REPO")
            .env_remove("XKYHOLD_WD_DRIVE")
            .output()
            .unwrap();
        let all = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.status.success(), ok, "{args:?}:\n{all}");
        all
    }

    fn packs(&self) -> Vec<PathBuf> {
        fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                if e.path().is_dir() {
                    walk(&e.path(), found);
                } else {
                    found.push(e.path());
                }
            }
        }
        let mut found = Vec::new();
        walk(&self.repo.join("packs"), &mut found);
        assert!(!found.is_empty());
        found
    }

    fn assert_restores(&self) {
        let to = self.home.parent().unwrap().join("back");
        self.run(
            &[
                "restore",
                "latest",
                "Documents",
                "--to",
                to.to_str().unwrap(),
            ],
            true,
        );
        for name in ["7", "photo"] {
            let name = format!("Documents/{name}");
            let (back, original) = (to.join(&name), self.home.join(&name));
            assert!(
                std::fs::read(back).unwrap() == std::fs::read(original).unwrap(),
                "{name} came back different"
            );
        }
    }
}

#[test]
fn a_backup_after_a_failed_check_sends_lost_data_again() {
    let s = Setup::new();
    // Only the first backup has the old text.
    std::fs::write(s.home.join("Documents/1"), "changed").unwrap();
    for pack in s.packs() {
        std::fs::remove_file(pack).unwrap();
    }
    s.run(&["check"], false);
    assert!(s.check_pending());
    let out = s.run(&["backup"], true);
    assert!(out.contains("repairing"), "{out}");
    // Old backups wait for a backup made with nothing wrong before it.
    assert!(!out.contains("removing old"), "{out}");
    assert!(!s.check_pending());
    s.assert_restores();
    // The first backup lost the old text for good. The newest is whole, so the
    // check says so and there is nothing left to repair.
    let out = s.run(&["check"], false);
    assert!(out.contains("Your latest backup is complete"), "{out}");
    let settings = std::fs::read_to_string(s.settings()).unwrap();
    assert!(settings.contains("newest_ok = true"), "{settings}");
    let out = s.run(&["backup"], true);
    assert!(!out.contains("repairing"), "{out}");
    assert!(out.contains("removing old"), "{out}");
}

/// A local folder keeps no checksums: only a full check sees this damage,
/// and a quick one that passes must not hide it.
#[test]
fn damage_found_by_a_full_check_is_repaired() {
    let s = Setup::new();
    let size = |p: &PathBuf| std::fs::metadata(p).unwrap().len();
    let pack = s.packs().into_iter().max_by_key(size).unwrap();
    let mut data = std::fs::read(&pack).unwrap();
    let middle = data.len() / 2;
    data[middle] ^= 0xff;
    std::fs::write(&pack, data).unwrap();
    s.run(&["check", "--full"], false);
    s.run(&["check"], true);
    assert!(s.check_pending());
    let out = s.run(&["backup"], true);
    assert!(out.contains("repairing"), "{out}");
    s.assert_restores();
}

/// A quick check fails on a damaged folder list without knowing which pack
/// it is in: the repair has to look for it.
#[test]
fn a_damaged_folder_list_is_found_and_repaired() {
    let s = Setup::new();
    let size = |p: &PathBuf| std::fs::metadata(p).unwrap().len();
    let pack = s.packs().into_iter().min_by_key(size).unwrap();
    let mut data = std::fs::read(&pack).unwrap();
    let middle = data.len() / 2;
    data[middle] ^= 0xff;
    std::fs::write(&pack, data).unwrap();
    // Read it from the backup, not from this computer's cache, if there is one.
    let _ = std::fs::remove_dir_all(s.home.join("AppData/Local/xkyhold-wd/cache"));
    let out = s.run(&["check"], false);
    assert!(!out.contains("Your latest backup is complete"), "{out}");
    let out = s.run(&["backup"], true);
    assert!(out.contains("repairing"), "{out}");
    assert!(!pack.exists(), "the damaged pack is out of the way");
    s.assert_restores();
}

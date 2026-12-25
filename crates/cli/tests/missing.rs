//! The whole path with the real program: a chosen folder that is gone is
//! said, never passed over; the backups that may still have it stay.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use xkyhold_core::backup::{BackupOptions, backup};
use xkyhold_core::crypto::Credential;
use xkyhold_core::repo::{Options, Repository};
use xkyhold_wd_app::{Settings, Target};

const PASSWORD: &str = "correct horse battery staple";

struct Setup {
    // Removed at the end.
    _tmp: tempfile::TempDir,
    home: PathBuf,
    repo: PathBuf,
}

impl Setup {
    fn new(files: &[&str]) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let (home, repo) = (tmp.path().join("home"), tmp.path().join("repo"));
        for file in files {
            std::fs::create_dir_all(home.join(file).parent().unwrap()).unwrap();
            std::fs::write(home.join(file), file).unwrap();
        }
        let setup = Self {
            _tmp: tmp,
            home,
            repo,
        };
        setup.ok(&["init"]);
        setup
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_xkyhold-wd-cli"));
        command
            .env("USERPROFILE", &self.home)
            .env("APPDATA", self.home.join("AppData").join("Roaming"))
            .env("LOCALAPPDATA", self.home.join("AppData").join("Local"))
            .env("COMPUTERNAME", "test")
            .env("XKYHOLD_WD_PASSWORD", PASSWORD)
            .env_remove("XKYHOLD_WD_REPO")
            .env_remove("XKYHOLD_WD_DRIVE");
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        let repo = self.repo.to_str().unwrap();
        self.command()
            .args(["--repo", repo])
            .args(args)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        text(self.run(args), true)
    }
}

fn text(out: Output, ok: bool) -> String {
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.success(), ok, "{all}");
    all
}

/// A link to a folder: a junction on Windows, which needs no privilege.
fn link(target: &Path, at: &Path) {
    #[cfg(windows)]
    {
        let made = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(at)
            .arg(target)
            .output()
            .unwrap();
        assert!(made.status.success());
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, at).unwrap();
}

#[test]
fn a_chosen_folder_that_is_gone_is_said() {
    let s = Setup::new(&["Documents/a", "Photos/b", "Real/in/c"]);
    link(&s.home.join("Real"), &s.home.join("Link"));
    // Another case is the same folder on Windows; a link chosen itself is
    // stored as a link.
    let all = [
        "backup",
        "--only",
        "DOCUMENTS",
        "--only",
        "Photos",
        "--only",
        "Link",
    ];
    assert!(!s.ok(&all).contains("not there"));
    assert!(s.ok(&["ls", "latest"]).contains("Link"));

    std::fs::rename(s.home.join("Photos"), s.home.join("Pictures")).unwrap();
    // Links are never followed, so nothing chosen through one is saved.
    let said = s.ok(&[
        "backup",
        "--only",
        "DOCUMENTS",
        "--only",
        "Photos",
        "--only",
        "Link/in",
    ]);
    assert!(said.contains("not there, so not saved: Photos"), "{said}");
    assert!(said.contains("not there, so not saved: Link/in"), "{said}");
    assert!(!said.contains("not saved: DOCUMENTS"), "{said}");
    assert!(s.ok(&["ls", "latest"]).contains("Documents"));
    assert!(s.run(&["ls", "latest", "Link/in"]).stdout.is_empty());

    let before = s.ok(&["snapshots"]);
    let none = ["backup", "--only", "Photos", "--only", "Documents/a/x"];
    let error = text(s.run(&none), false);
    assert!(error.contains("none of the chosen folders"), "{error}");
    assert_eq!(s.ok(&["snapshots"]), before, "no empty backup");

    // There, but a pattern leaves it out.
    let out = [
        "backup",
        "--only",
        "Documents",
        "--only",
        "Pictures",
        "--pattern",
        "Pictures\\",
    ];
    let said = s.ok(&out);
    assert!(
        said.contains("left out by another choice, so not saved: Pictures"),
        "{said}"
    );
}

/// The backup's folder goes away while a backup is asked for: nothing new is
/// made in its place, and it is said.
#[test]
fn a_backup_folder_that_is_gone_is_an_error() {
    let s = Setup::new(&["Documents/a"]);
    s.ok(&["backup"]);
    let away = s.repo.with_extension("away");
    std::fs::rename(&s.repo, &away).unwrap();
    text(s.run(&["backup"]), false);
    assert!(!s.repo.exists());
    std::fs::rename(&away, &s.repo).unwrap();
    assert_eq!(s.ok(&["snapshots"]).lines().count(), 1);
}

#[test]
fn damaged_settings_are_said() {
    let s = Setup::new(&["Documents/a"]);
    let settings = s.home.join("AppData/Roaming/xkyhold-wd/config.toml");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    for broken in [&b"[what\nx"[..], &[0u8, 0xff, 0xfe][..]] {
        std::fs::write(&settings, broken).unwrap();
        let error = text(s.run(&["backup"]), false);
        assert!(error.contains("the settings file"), "{error}");
        assert_eq!(std::fs::read(&settings).unwrap(), broken, "left as it was");
    }
}

#[test]
fn old_backups_stay_while_a_chosen_folder_is_missing() {
    let s = Setup::new(&["Documents/a", "Photos/b"]);
    let target = Target::Local {
        path: s.repo.clone(),
    };
    // A backup from long ago, older than the months to keep.
    let (dest, _) = xkyhold_wd_app::destination(&target, &Settings::default(), None).unwrap();
    let password = Credential::Password(PASSWORD.to_owned().into());
    let mut repo = Repository::open(dest, &password, Options::default()).unwrap();
    let old = BackupOptions::new("test".into(), "2020-01-01T00:00:00.000Z".into());
    backup(&mut repo, &s.home, old, &mut |_| {}).unwrap();
    let id = repo.config.repo_id.clone();
    drop(repo);

    let settings = s.home.join("AppData/Roaming/xkyhold-wd/config.toml");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(
        &settings,
        format!(
            "repo_id = \"{id}\"\nkeep_months = 1\n[backup]\nkind = \"local\"\npath = '{}'\n[what]\nonly = [\"Documents\", \"Photos\"]\n",
            s.repo.display()
        ),
    )
    .unwrap();
    let back_up = || text(s.command().arg("backup").output().unwrap(), true);
    let has_old = || s.ok(&["snapshots"]).contains("2020-01-01");

    std::fs::rename(s.home.join("Photos"), s.home.join("Away")).unwrap();
    let said = back_up();
    assert!(said.contains("not saved: Photos"), "{said}");
    assert!(has_old(), "it may be the only one that has the folder");
    let saved = std::fs::read_to_string(&settings).unwrap();
    assert!(saved.contains("missing = [\"Photos\"]"), "{saved}");

    // Back again: nothing to say, and old backups are removed as usual.
    std::fs::rename(s.home.join("Away"), s.home.join("Photos")).unwrap();
    assert!(!back_up().contains("not saved"));
    assert!(!has_old());
    let saved = std::fs::read_to_string(&settings).unwrap();
    assert!(!saved.contains("missing"), "{saved}");
}

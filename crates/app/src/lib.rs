//! What the window and the CLI share: where things live on this computer,
//! the settings file, opening a backup (Google Drive or a local folder)
//! with the Credential Manager or a password, and running a backup end to
//! end. The Windows counterpart of XkyHold-lx's `xkyhold-app`.

pub mod report;
pub mod scan;
pub mod schedule;
pub mod settings;
pub mod update;

use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use xkyhold_core::backup::{BackupOptions, Issue, IssueKind, Progress, backup};
use xkyhold_core::check::{CheckReport, check, repair};
use xkyhold_core::crypto::Credential;
use xkyhold_core::destination::{Destination, Dir};
use xkyhold_core::lock::{Lock, LockKind};
use xkyhold_core::prune::{forget_older, prune, reachable};
use xkyhold_core::repo::{Options, Repository};
use xkyhold_core::restore::find;
use xkyhold_core::rules::{Exclusions, Matcher, PRESETS, Verdict};
use xkyhold_core::snapshot::Snapshot;
use xkyhold_core::time::{now_iso, now_ms};
use xkyhold_core::tree::{Entry, EntryKind};
use xkyhold_core::{Error, Result};
use xkyhold_dest_drive::{Client, Drive, DriveFolder, Http, RefreshingTokens, Ureq};
use xkyhold_dest_local::LocalFolder;
use xkyhold_secrets::{MemorySecrets, SecretStore, SystemKeyring, repo_key};
use zeroize::Zeroizing;

pub use xkyhold_dest_drive::Account as GoogleAccount;

pub use settings::{LastBackup, LastCheck, Settings, Target, What};

pub type Repo = Repository<Arc<dyn Destination>>;

/// Average month, for "keep backups for N months".
pub const MONTH_MS: i64 = 2_629_746_000;

/// The user folder, `%USERPROFILE%`. Only it is ever backed up.
pub fn home() -> Result<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .ok_or(Error::OutsideHome("%USERPROFILE% is not set".into()))?;
    if !home.is_absolute() || home.parent().is_none() {
        return Err(Error::OutsideHome(home.display().to_string()));
    }
    Ok(home)
}

/// The computer's name, recorded in each backup.
pub fn device() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "windows".into())
}

/// `%<var>%\xkyhold-wd`: `APPDATA` for settings, `LOCALAPPDATA` for the
/// cache, the log and the lock.
pub fn app_dir(var: &str) -> Result<PathBuf> {
    match std::env::var_os(var) {
        Some(dir) if Path::new(&dir).is_absolute() => Ok(PathBuf::from(dir).join("xkyhold-wd")),
        _ => Err(Error::Usage(format!("%{var}% is not set"))),
    }
}

/// Appends a line to `%LOCALAPPDATA%\xkyhold-wd\xkyhold-wd.log` (and
/// stderr). Raw errors go here; people see actionable sentences.
pub fn log(line: &str) {
    let stamped = format!("[{}] {line}", now_iso());
    eprintln!("{stamped}");
    if let Ok(dir) = app_dir("LOCALAPPDATA") {
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("xkyhold-wd.log"))
        {
            let _ = writeln!(f, "{stamped}");
        }
    }
}

/// Where the items one backup could not store are listed (decision D2:
/// the snapshot keeps only the counts).
pub fn issues_path() -> Result<PathBuf> {
    Ok(app_dir("LOCALAPPDATA")?.join("last-backup-not-stored.txt"))
}

/// Writes the list of items the last backup could not store, with why.
pub fn save_issues(snapshot: &Snapshot, issues: &[Issue]) -> Result<PathBuf> {
    let path = issues_path()?;
    std::fs::create_dir_all(path.parent().expect("has a parent"))?;
    std::fs::write(&path, issues_text(snapshot, issues))?;
    Ok(path)
}

fn issues_text(snapshot: &Snapshot, issues: &[Issue]) -> String {
    let mut text = format!("Backup of {}: items not stored\r\n", snapshot.time);
    for issue in issues {
        let why = match issue.kind {
            IssueKind::Locked => "in use by another program",
            IssueKind::CloudOnly => "online-only (not downloaded)",
            IssueKind::BadName => "name Windows reports as invalid",
            IssueKind::Unreadable => "could not be read (no permission, or it changed meanwhile)",
        };
        text.push_str(&format!("{}\t{why}\r\n", issue.path));
    }
    // The engine names only the first unreadable items.
    let named = issues
        .iter()
        .filter(|i| i.kind == IssueKind::Unreadable)
        .count() as u64;
    let more = snapshot.stats.skipped.saturating_sub(named);
    if more > 0 {
        text.push_str(&format!("and {more} more that could not be read\r\n"));
    }
    text
}

pub fn cache_options() -> Options {
    Options {
        cache: app_dir("LOCALAPPDATA").ok().map(|d| d.join("cache")),
        ..Options::default()
    }
}

pub fn secrets() -> Result<SystemKeyring> {
    SystemKeyring::connect().map_err(credential_manager)
}

/// Errors from the Credential Manager, worded so the window can tell them
/// apart from other usage errors.
fn credential_manager(e: impl std::fmt::Display) -> Error {
    Error::Usage(format!("Credential Manager: {e}"))
}

/// The Google client "XkyHold-wd", built in at compile time from the
/// environment (never in git), or read from it at run time.
pub fn client() -> Result<Client> {
    let id = std::env::var("XKYHOLD_WD_CLIENT_ID")
        .ok()
        .or(option_env!("XKYHOLD_WD_CLIENT_ID").map(String::from));
    let secret = std::env::var("XKYHOLD_WD_CLIENT_SECRET")
        .ok()
        .or(option_env!("XKYHOLD_WD_CLIENT_SECRET").map(String::from));
    match (id, secret) {
        (Some(id), Some(secret)) => Ok(Client { id, secret }),
        _ => Err(Error::Usage(
            "this build has no Google client; set XKYHOLD_WD_CLIENT_ID and XKYHOLD_WD_CLIENT_SECRET".into(),
        )),
    }
}

/// A Drive client for the account connected on this computer.
pub fn drive_client(settings: &Settings, limit_kb: Option<u64>) -> Result<Drive> {
    let account = settings
        .account
        .as_deref()
        .ok_or_else(|| Error::Session("not connected to Google Drive".into()))?;
    let key = google_refresh(account);
    // A sign-in of this run is newer than what the Credential Manager holds.
    let refresh = match (session_secrets().get(&key).ok().flatten(), secrets()) {
        (Some(refresh), _) => Some(refresh),
        (None, Ok(store)) => store.get(&key).map_err(credential_manager)?,
        (None, Err(_)) => None,
    };
    let refresh = refresh.ok_or_else(|| Error::Session("not connected to Google Drive".into()))?;
    let refresh =
        String::from_utf8(refresh).map_err(|_| Error::Session("sign in to Google again".into()))?;
    let http: Arc<dyn Http> = Arc::new(Ureq::default());
    let mut drive = Drive::new(
        http.clone(),
        Arc::new(RefreshingTokens::new(http, client()?, refresh)),
    );
    if let Some(kb) = limit_kb {
        drive.limit_uploads(kb * 1000);
    }
    Ok(drive)
}

/// Opens an address in the default browser.
pub fn open_in_browser(url: &str) -> bool {
    std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .status()
        .is_ok_and(|s| s.success())
}

/// Signs in to Google in the browser, keeps the refresh token in the
/// Credential Manager (in memory for this run when that fails) and returns
/// the account's email address. `show` gets the sign-in address.
pub fn google_sign_in(show: &mut dyn FnMut(&str)) -> Result<String> {
    let account = google_sign_in_as(GoogleAccount::Any, show, &AtomicBool::new(false))?;
    keep_sign_in(&account);
    Ok(account)
}

/// Signs in for `who` and returns the account. It stops waiting for the
/// browser once `cancel` is set. The sign-in lasts while this program runs,
/// until [`keep_sign_in`] or [`drop_sign_in`].
pub fn google_sign_in_as(
    who: GoogleAccount,
    show: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> Result<String> {
    let client = client()?;
    let http = Ureq::default();
    let signed = xkyhold_dest_drive::sign_in_as(&http, &client, who, show, cancel)?;
    let http: Arc<dyn Http> = Arc::new(http);
    let tokens = Arc::new(RefreshingTokens::new(
        http.clone(),
        client,
        signed.refresh.clone(),
    ));
    let account = Drive::new(http, tokens).about_email()?;
    let _ = session_secrets().set(&google_refresh(&account), signed.refresh.as_bytes());
    Ok(account)
}

/// Moves a sign-in of this run to the Credential Manager.
pub fn keep_sign_in(account: &str) {
    let key = google_refresh(account);
    let Some(refresh) = session_secrets().get(&key).ok().flatten() else {
        return;
    };
    match secrets().and_then(|s| s.set(&key, &refresh).map_err(credential_manager)) {
        Ok(()) => drop_sign_in(account),
        // It lasts while this program runs.
        Err(e) => log(&format!("Google session kept in memory only: {e}")),
    }
}

/// Forgets a sign-in of this run that was not kept.
pub fn drop_sign_in(account: &str) {
    let _ = session_secrets().delete(&google_refresh(account));
}

pub fn google_sign_out(account: &str) -> Result<()> {
    let key = google_refresh(account);
    let _ = session_secrets().delete(&key);
    match secrets() {
        Ok(store) => store.delete(&key).map_err(credential_manager),
        Err(_) => Ok(()),
    }
}

/// The name a Google sign-in is kept under.
fn google_refresh(account: &str) -> String {
    let key = xkyhold_secrets::google_refresh(account);
    // Development: a test window leaves the installed app's sign-in alone.
    #[cfg(debug_assertions)]
    if let Ok(apart) = std::env::var("XKYHOLD_WD_SIGN_INS_APART") {
        return format!("{key}:{apart}");
    }
    key
}

/// Secrets for this run only, when the Credential Manager cannot be used.
fn session_secrets() -> &'static MemorySecrets {
    static SESSION: std::sync::OnceLock<MemorySecrets> = std::sync::OnceLock::new();
    SESSION.get_or_init(MemorySecrets::default)
}

/// The destination of an existing backup, and its local path when it is a
/// folder (left out of the backup when it lies inside the user folder).
/// A Drive backup that is gone (or in the trash) is not recreated.
pub fn destination(
    target: &Target,
    settings: &Settings,
    limit_kb: Option<u64>,
) -> Result<(Arc<dyn Destination>, Option<PathBuf>)> {
    open_destination(target, settings, limit_kb, false)
}

/// The destination for a new backup: its Drive folder is created.
pub fn new_destination(
    target: &Target,
    settings: &Settings,
    limit_kb: Option<u64>,
) -> Result<(Arc<dyn Destination>, Option<PathBuf>)> {
    open_destination(target, settings, limit_kb, true)
}

fn open_destination(
    target: &Target,
    settings: &Settings,
    limit_kb: Option<u64>,
    create: bool,
) -> Result<(Arc<dyn Destination>, Option<PathBuf>)> {
    match target {
        Target::Drive { name } => {
            let drive = drive_client(settings, limit_kb)?;
            let folder = if create {
                DriveFolder::open(drive, name)?
            } else {
                DriveFolder::open_existing(drive, name)?
            };
            let folder: Arc<dyn Destination> = Arc::new(folder);
            if !create {
                // Thousands of files, seconds to list, and only a backup or a
                // restore needs them: ready by then, without holding the rest.
                let ahead = folder.clone();
                std::thread::spawn(move || ahead.list(Dir::Packs, false).map(|_| ()));
            }
            Ok((folder, None))
        }
        Target::Local { path } => {
            let path = std::path::absolute(path)?;
            Ok((Arc::new(LocalFolder::new(&path)), Some(path)))
        }
    }
}

/// What a local folder holds, before using it for a backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderState {
    Missing,
    Empty,
    Repository,
    /// Holds other files: not used, to keep backups apart from other data.
    Other,
}

pub fn inspect_folder(path: &Path) -> FolderState {
    match std::fs::read_dir(path) {
        Err(_) => FolderState::Missing,
        Ok(mut entries) => {
            if path.join("config").is_file() {
                FolderState::Repository
            } else if entries.next().is_none() {
                FolderState::Empty
            } else {
                FolderState::Other
            }
        }
    }
}

/// Opens with the key kept in the Credential Manager, if one fits.
pub fn open_with_keyring(dest: Arc<dyn Destination>) -> Result<Option<Repo>> {
    let config = Repository::read_config(&dest)?;
    let Ok(store) = SystemKeyring::connect() else {
        return Ok(None);
    };
    let Ok(Some(master)) = store.get(&repo_key(&config.repo_id)) else {
        return Ok(None);
    };
    match Repository::open_known(
        dest,
        config,
        &Credential::MasterKey(Zeroizing::new(master)),
        cache_options(),
    ) {
        Err(Error::WrongKey) => Ok(None),
        other => other.map(Some),
    }
}

pub fn open_with(dest: Arc<dyn Destination>, credential: &Credential) -> Result<Repo> {
    Repository::open(dest, credential, cache_options())
}

/// Keeps (or removes) this backup's key in the Credential Manager.
pub fn remember_key(repo: &Repo, remember: bool) -> Result<()> {
    let store = secrets()?;
    let key = repo_key(&repo.config.repo_id);
    let done = if remember {
        store.set(&key, repo.keys.master_key())
    } else {
        store.delete(&key)
    };
    done.map_err(credential_manager)
}

pub fn key_remembered(repo_id: &str) -> bool {
    SystemKeyring::connect()
        .ok()
        .and_then(|s| s.get(&repo_key(repo_id)).ok().flatten())
        .is_some()
}

pub fn forget_key(repo_id: &str) -> Result<()> {
    secrets()?
        .delete(&repo_key(repo_id))
        .map_err(credential_manager)
}

/// A path inside the user folder, relative to it, `/` between names.
/// Refuses anything outside. Windows compares paths without regard to case.
pub fn inside_home(home: &Path, path: &Path) -> Result<Vec<u8>> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        home.join(path)
    };
    let outside = || Error::OutsideHome(path.display().to_string());
    let (abs, base) = (
        absolute.to_string_lossy().to_lowercase(),
        home.to_string_lossy().to_lowercase(),
    );
    let rest = abs.strip_prefix(&base).ok_or_else(outside)?;
    if !(rest.is_empty() || rest.starts_with('\\') || rest.starts_with('/')) {
        return Err(outside());
    }
    // Keep the case as written, after the prefix.
    let tail = &absolute.to_string_lossy()[base.len()..].to_owned();
    let mut parts: Vec<&str> = Vec::new();
    for c in Path::new(tail.trim_start_matches(['\\', '/'])).components() {
        match c {
            std::path::Component::Normal(name) => parts.push(name.to_str().ok_or_else(outside)?),
            std::path::Component::CurDir => {}
            _ => return Err(outside()),
        }
    }
    Ok(parts.join("/").into_bytes())
}

/// `path` (relative to the user folder) with its names as the disk has them:
/// Windows ignores case, the engine does not when it looks for a chosen item.
/// What is not there stays as written.
fn as_on_disk(home: &Path, path: Vec<u8>) -> Vec<u8> {
    let Ok(text) = String::from_utf8(path.clone()) else {
        return path;
    };
    let mut names: Vec<String> = Vec::new();
    for name in text.split('/') {
        let dir = home.join(names.join("/"));
        let there: Vec<String> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .collect();
        let same = |n: &&String| n.to_lowercase() == name.to_lowercase();
        let found = there.iter().find(|n| *n == name);
        let found = found.or_else(|| there.iter().find(same));
        names.push(found.map_or(name, |n| n.as_str()).to_owned());
    }
    names.join("/").into_bytes()
}

/// Said instead of making a backup with nothing in it.
pub const NO_CHOSEN: &str = "none of the chosen folders can be saved: they are not there, or another choice leaves them out";

/// The chosen items (`What::only`) that a backup would not save.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Unsaved {
    /// Not there: deleted, moved or renamed. The case of the names does not
    /// matter. One reached through a link or junction counts too, as the
    /// engine never follows them; a chosen link is itself saved, as a link.
    /// OneDrive folders are there even when online-only: only their
    /// attributes are read, which downloads nothing. One that is there and
    /// cannot be read fails the backup instead.
    pub missing: Vec<String>,
    /// Left out by a suggestion, a pattern, or what is always left out.
    pub left_out: Vec<String>,
}

pub fn unsaved_chosen(home: &Path, what: &What, repo_path: Option<&Path>) -> Result<Unsaved> {
    use std::io::ErrorKind::{InvalidFilename, NotADirectory, NotFound};
    let matcher = Matcher::new(&exclusions(home, what, repo_path)?);
    let mut unsaved = Unsaved::default();
    for item in &what.only {
        let rel = as_on_disk(home, inside_home(home, Path::new(item))?);
        let rel = String::from_utf8_lossy(&rel).into_owned();
        // "a/b/c", then "a/b", then "a".
        let steps: Vec<&str> =
            std::iter::successors(Some(rel.as_str()), |p| p.rsplit_once('/').map(|(up, _)| up))
                .filter(|p| !p.is_empty())
                .collect();
        let there = steps
            .iter()
            .all(|p| match std::fs::symlink_metadata(home.join(p)) {
                // `is_dir` is false for links and junctions.
                Ok(meta) => *p == rel || meta.is_dir(),
                Err(e) => !matches!(e.kind(), NotFound | NotADirectory | InvalidFilename),
            });
        let ruled_out = |p: &&str| {
            let dir = home.join(p.rsplit_once('/').map_or("", |(up, _)| up));
            let beside = |name: &[u8]| {
                dir.join(String::from_utf8_lossy(name).as_ref())
                    .symlink_metadata()
                    .is_ok_and(|m| m.is_file())
            };
            matcher.check_beside(p.as_bytes(), beside) == Verdict::LeaveOut
                || scan::marked_as_cache(&home.join(p))
        };
        if !there {
            unsaved.missing.push(item.clone());
        } else if steps.iter().any(ruled_out) {
            unsaved.left_out.push(item.clone());
        }
    }
    Ok(unsaved)
}

/// A pattern as the engine wants it: from the user folder, with `/` between
/// names and none around it. People also write `Videos\`, `~\Videos`,
/// `%USERPROFILE%\Videos` or the whole path.
fn pattern(home: &Path, text: &str) -> String {
    let text = text.trim().replace('\\', "/");
    let home = home.to_string_lossy().replace('\\', "/");
    let after = |start: &str| {
        let rest = text
            .get(start.len()..)
            .filter(|r| r.is_empty() || r.starts_with('/'))?;
        let same = text[..start.len()].to_lowercase() == start.to_lowercase();
        same.then_some(rest)
    };
    let mut rest = after(&home)
        .or_else(|| after("%USERPROFILE%"))
        .or_else(|| after("~"))
        .unwrap_or(&text);
    while let Some(r) = rest.strip_prefix('/').or_else(|| rest.strip_prefix("./")) {
        rest = r;
    }
    rest.trim_end_matches('/').to_owned()
}

/// Where the repository is inside the user folder, whatever links lead to
/// either.
fn repository_inside(home: &Path, repo: &Path) -> Option<Vec<u8>> {
    let real = || inside_home(&home.canonicalize().ok()?, &repo.canonicalize().ok()?).ok();
    real().or_else(|| inside_home(home, repo).ok())
}

/// The exclusion rules for `what`, with the repository itself left out
/// when it is a folder inside the user folder. With only some folders
/// chosen, one that was left out before is saved: the choice made later wins.
pub fn exclusions(home: &Path, what: &What, repo_path: Option<&Path>) -> Result<Exclusions> {
    let rel = |paths: &[String]| {
        paths
            .iter()
            .map(|p| inside_home(home, Path::new(p)))
            .collect::<Result<Vec<_>>>()
    };
    for id in &what.presets {
        if !PRESETS.iter().any(|p| p.id == id) {
            return Err(Error::Usage(format!("unknown preset \"{id}\"")));
        }
    }
    // Windows names ignore case.
    let fold = |path: &[u8]| String::from_utf8_lossy(path).to_lowercase();
    let only: Vec<String> = rel(&what.only)?.iter().map(|p| fold(p)).collect();
    let mut paths = rel(&what.leave_out)?;
    paths.retain(|out| {
        let out = fold(out);
        let holds_chosen = only.iter().any(|o| {
            o.strip_prefix(&out)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        });
        !holds_chosen
    });
    Ok(Exclusions {
        presets: what.presets.clone(),
        paths,
        patterns: what
            .patterns
            .iter()
            .map(|p| pattern(home, p))
            .filter(|p| !p.is_empty())
            .collect(),
        cross_mounts: Vec::new(),
        repository: repo_path.and_then(|p| repository_inside(home, p)),
    })
}

/// One backup at a time on this computer (the window, the scheduled task,
/// the CLI): a file in `%LOCALAPPDATA%\xkyhold-wd` locked while it runs.
pub struct LocalLock(#[allow(dead_code)] File);

impl LocalLock {
    pub fn take() -> Result<Self> {
        let dir = app_dir("LOCALAPPDATA")?;
        std::fs::create_dir_all(&dir)?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("backup.lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(Self(file)),
            Err(std::fs::TryLockError::WouldBlock) => Err(Error::RunningHere),
            Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
        }
    }
}

/// Items a backup could not store (decision D2): in use by another
/// program, online-only, or with a name Windows reports as invalid.
/// Unreadable items are counted apart, in `skipped`.
pub fn not_stored(stats: &xkyhold_core::snapshot::Stats) -> u64 {
    stats.locked.unwrap_or(0) + stats.cloud_only.unwrap_or(0) + stats.bad_names.unwrap_or(0)
}

/// A backup runs on this computer in another process (the scheduled task,
/// the CLI, another window).
pub fn running_here() -> bool {
    matches!(LocalLock::take(), Err(Error::RunningHere))
}

/// Opens a folder in File Explorer, or a file with its default app.
pub fn open_path(path: &Path) -> Result<()> {
    if !path.is_absolute() || !path.exists() {
        return Err(Error::NotFound(path.display().to_string()));
    }
    // explorer.exe returns 1 even when it opened the path: do not wait.
    std::process::Command::new("explorer.exe")
        .arg(path)
        .spawn()?;
    Ok(())
}

/// The outcome of [`run_backup`].
pub struct BackupDone {
    pub snapshot: Snapshot,
    /// Bytes sent by this backup.
    pub uploaded: u64,
    /// Old backups removed afterwards, by the retention setting.
    pub forgotten: usize,
    /// A failure while removing old backups; the new backup is safe.
    pub cleanup_error: Option<Error>,
    /// Items not stored (locked, online-only, bad names, and the first
    /// unreadable ones), with why.
    pub issues: Vec<Issue>,
    /// Chosen items that are not in this backup.
    pub unsaved: Unsaved,
}

impl BackupDone {
    /// What the settings keep of this backup.
    pub fn last_backup(&self) -> LastBackup {
        LastBackup {
            missing: self.unsaved.missing.clone(),
            ..last_backup(&self.snapshot)
        }
    }
}

/// What the settings keep of a backup that was already there. Which chosen
/// items it missed is not written in it.
pub fn last_backup(snap: &Snapshot) -> LastBackup {
    let st = &snap.stats;
    LastBackup {
        time: snap.time.clone(),
        files: st.files,
        bytes: st.bytes,
        skipped: st.skipped,
        not_stored: not_stored(st),
        missing: Vec::new(),
    }
}

/// Data the next backup can still bring back is missing.
fn needs_repair(last: &LastCheck) -> bool {
    !last.ok && !last.newest_ok
}

/// Keeps the result of a check of this computer's backup, and returns
/// whether its newest backup is complete, even if an older one is not. A
/// quick check that went well does not clear damage only a full one can see
/// (a local folder keeps no checksums): that stays until the next backup
/// repairs it.
pub fn record_check(repo: &Repo, report: &CheckReport, full: bool) -> Result<bool> {
    let ok = report.ok();
    let newest_ok = ok || newest_whole(repo, report)?;
    Settings::update(|s| {
        if s.repo_id.as_deref() != Some(&repo.config.repo_id) {
            return Ok(());
        }
        let unseen = |c: &LastCheck| c.full && !full && needs_repair(c);
        if !s.last_check.as_ref().is_some_and(unseen) {
            s.last_check = Some(LastCheck {
                time: now_iso(),
                ok,
                full,
                newest_ok,
            });
        }
        Ok(())
    })?;
    Ok(newest_ok)
}

/// After a check that failed: is the newest backup of this computer complete
/// all the same, because only older ones need what is gone?
fn newest_whole(repo: &Repo, report: &CheckReport) -> Result<bool> {
    let lost = report.missing_packs.len() + report.damaged_packs.len() + report.damaged_blobs;
    let records = report.damaged_index.len() + report.damaged_snapshots.len();
    if lost + records > 0 {
        return Ok(false);
    }
    let Some(newest) = latest_of_this_computer(repo)? else {
        return Ok(false);
    };
    Ok(reachable(repo, &[newest]).is_ok_and(|ids| ids.iter().all(|id| repo.locate(id).is_some())))
}

/// After a check that failed: takes out of the index what is really lost,
/// so that the backup about to run uploads it again. Where the destination
/// keeps no checksums (a local folder), damage is found by reading it all.
fn repair_lost(
    repo: &mut Repo,
    dest: Arc<dyn Destination>,
    full: bool,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    let mut lock = Lock::acquire(dest.clone(), LockKind::Prune, &device())?;
    let done = (|| {
        repo.load_index()?;
        let mut report = check(repo, false, cancel, &mut |_| {})?;
        // Something cannot be read, but no pack is known to be at fault.
        let records = !report.damaged_index.is_empty() || !report.damaged_snapshots.is_empty();
        let unexplained = !report.ok()
            && !records
            && report.missing_packs.is_empty()
            && report.damaged_packs.is_empty();
        if (full || unexplained)
            && dest
                .list(Dir::Packs, false)?
                .iter()
                .any(|p| p.sha256.is_none())
        {
            report = check(repo, true, cancel, &mut |_| {})?;
        }
        repair(repo, &report)
    })();
    lock.release();
    log(&format!(
        "repaired the backup: {} lost packs or damaged records",
        done?
    ));
    Ok(())
}

/// Backs up the user folder by `what`, under the repository lock. Before
/// it, repairs what a failed check found; after it, removes backups older
/// than `keep_months` (0 keeps everything), but not in a backup that
/// followed a failed check, nor while a chosen folder is missing: the old
/// ones may be the only ones that have it. `on_phase` hears "repair", "backup" (only after
/// a repair) and "cleanup".
#[allow(clippy::too_many_arguments)]
pub fn run_backup(
    repo: &mut Repo,
    dest: Arc<dyn Destination>,
    repo_path: Option<&Path>,
    what: &What,
    keep_months: u32,
    cancel: Option<&AtomicBool>,
    on_progress: &mut dyn FnMut(&Progress),
    on_phase: &mut dyn FnMut(&'static str),
) -> Result<BackupDone> {
    let home = home()?;
    let exclusions = exclusions(&home, what, repo_path)?;
    let selection = if what.only.is_empty() {
        None
    } else {
        Some(
            what.only
                .iter()
                .map(|p| inside_home(&home, Path::new(p)).map(|p| as_on_disk(&home, p)))
                .collect::<Result<Vec<_>>>()?,
        )
    };
    let unsaved = unsaved_chosen(&home, what, repo_path)?;
    for (why, items) in [
        ("not there", &unsaved.missing),
        ("left out", &unsaved.left_out),
    ] {
        if !items.is_empty() {
            log(&format!("chosen but {why}: {}", items.join(" | ")));
        }
    }
    if !what.only.is_empty() && unsaved.missing.len() + unsaved.left_out.len() == what.only.len() {
        return Err(Error::Usage(NO_CHOSEN.into()));
    }
    let _here = LocalLock::take()?;
    repo.confirm()?;
    let device = device();
    // Checks are kept for this computer's own backup only.
    let settings = Settings::load()?;
    let ours = settings.repo_id.as_deref() == Some(&repo.config.repo_id);
    let failed = settings.last_check.filter(|c| ours && needs_repair(c));
    let mut repaired = false;
    let sent_before = repo.uploaded_bytes;
    // A damaged index is seen on opening: no need to wait for a check.
    if failed.is_some() || !repo.damaged_index().is_empty() {
        on_phase("repair");
        let full = failed.as_ref().is_some_and(|c| c.full);
        match repair_lost(repo, dest.clone(), full, cancel) {
            Ok(()) => repaired = true,
            Err(Error::Aborted) => return Err(Error::Aborted),
            // A backup now is still worth having; the next one tries again.
            Err(e) => log(&format!("could not repair before the backup: {e}")),
        }
        on_phase("backup");
    }
    let mut issues = Vec::new();
    let mut lock = Lock::acquire(dest.clone(), LockKind::Backup, &device)?;
    let result = (|| {
        repo.refresh_index()?;
        let parent = latest_of(repo, &device, &home)?;
        let mut options = BackupOptions::new(device.clone(), now_iso());
        options.parent = parent.as_ref();
        options.exclusions = exclusions;
        options.selection = selection;
        options.cancel = cancel;
        backup(repo, &home, options, &mut |p| {
            if p.issues.len() != issues.len() {
                issues.clone_from(&p.issues);
            }
            on_progress(p)
        })
    })();
    lock.release();
    let snapshot = result?;
    // Thrown away or unplugged meanwhile: then this backup is not one.
    if let Err(e @ Error::NotFound(_)) = repo.confirm() {
        return Err(e);
    }
    let uploaded = repo.uploaded_bytes - sent_before;
    if repaired {
        // Only a new check can say that all is well: until then, unknown.
        let cleared = Settings::update(|s| {
            if s.last_check == failed {
                s.last_check = None;
            }
            Ok(())
        });
        if let Err(e) = cleared {
            log(&format!("the repair could not be recorded: {e}"));
        }
    }
    let hold = failed.is_some() || !unsaved.missing.is_empty();
    let (forgotten, cleanup_error) = if keep_months == 0 || hold {
        (0, None)
    } else {
        on_phase("cleanup");
        match forget(repo, dest, repo_path, keep_months, false) {
            Ok(n) => (n, None),
            Err(e) => (0, Some(e)),
        }
    };
    Ok(BackupDone {
        snapshot,
        uploaded,
        forgotten,
        cleanup_error,
        issues,
        unsaved,
    })
}

/// Removes backups older than `keep_months` (always keeps the latest) and
/// frees their space. With `leftovers`, data of backups that never finished
/// goes even when no backup is old enough. Returns how many were removed.
pub fn forget(
    repo: &mut Repo,
    dest: Arc<dyn Destination>,
    repo_path: Option<&Path>,
    keep_months: u32,
    leftovers: bool,
) -> Result<usize> {
    let since = now_ms() - i64::from(keep_months) * MONTH_MS;
    let mut lock = Lock::acquire(dest, LockKind::Prune, &device())?;
    let result = forget_older(repo, since).and_then(|n| {
        if n > 0 || leftovers {
            prune(repo, 0.5).map(|_| n)
        } else {
            Ok(0)
        }
    });
    lock.release();
    let n = result?;
    if let Some(path) = repo_path {
        LocalFolder::new(path).empty_old_trash()?;
    }
    Ok(n)
}

/// The listing of a folder inside a backup, given as a path of names.
/// Version 1 backups hold several folders: the first name picks one.
pub fn entries(repo: &Repo, snap: &Snapshot, path: &[&[u8]]) -> Result<Vec<Entry>> {
    let root = snap
        .roots
        .first()
        .ok_or_else(|| Error::Format("backup without folders".into()))?;
    let mut names = path.to_vec();
    let tree = if snap.roots.len() > 1 || root.source.is_none() {
        let first = names.first().copied().unwrap_or_default();
        match snap.roots.iter().find(|r| r.name.as_bytes() == first) {
            Some(r) => {
                names.remove(0);
                r.tree.clone()
            }
            None if names.is_empty() => {
                return Ok(snap
                    .roots
                    .iter()
                    .map(|r| Entry {
                        name: r.name.as_bytes().to_vec(),
                        kind: EntryKind::Dir {
                            subtree: r.tree.clone(),
                            mount: false,
                        },
                        meta: Default::default(),
                    })
                    .collect());
            }
            None => return Err(Error::NotFound(String::from_utf8_lossy(first).into_owned())),
        }
    } else {
        root.tree.clone()
    };
    if names.is_empty() {
        return repo.load_tree(&tree);
    }
    match find(repo, &tree, &names)? {
        Some(Entry {
            kind: EntryKind::Dir { subtree, .. },
            ..
        }) => repo.load_tree(&subtree),
        Some(entry) => Ok(vec![entry]),
        None => Err(Error::NotFound(
            String::from_utf8_lossy(&names.join(&b'/')).into_owned(),
        )),
    }
}

/// The latest backup this computer made of this user folder, if any.
pub fn latest_of_this_computer(repo: &Repo) -> Result<Option<Snapshot>> {
    latest_of(repo, &device(), &home()?)
}

/// By device and user folder (FORMAT-v2-windows.md 3.2): a repository may
/// hold backups of several computers and users.
fn latest_of(repo: &Repo, device: &str, home: &Path) -> Result<Option<Snapshot>> {
    let home = home.to_string_lossy().to_lowercase();
    Ok(repo.list_snapshots()?.into_iter().rev().find(|s| {
        // `home` is what the engine writes on Linux, where the tests also run.
        let path = s.origin.as_ref().map(|o| &o.path);
        let path = path.or(s.home.as_ref().map(|h| &h.path));
        s.device == device && path.is_some_and(|p| p.to_lowercase() == home)
    }))
}

/// The choices of what to save, as a backup recorded them, to carry them
/// over when this computer connects to it again.
pub fn what_from_snapshot(snap: &Snapshot) -> What {
    let mut what = What::default();
    // "Only some items" (FORMAT-v2-chosen.md); paths that are not text
    // cannot be chosen in the settings and are left to the user.
    if let Some(chosen) = snap.roots.first().and_then(|r| r.chosen.as_ref()) {
        what.only = chosen.iter().filter_map(|c| c.path.clone()).collect();
    }
    let Some(rules) = snap.roots.first().and_then(|r| r.left_out.as_ref()) else {
        return what;
    };
    for rule in rules {
        match (rule.kind.as_str(), &rule.id, &rule.path) {
            ("preset", Some(id), _) => what.presets.push(id.clone()),
            ("path", _, Some(path)) => what.leave_out.push(path.clone()),
            ("pattern", _, _) => what
                .patterns
                .extend(rule.patterns.clone().unwrap_or_default()),
            _ => {}
        }
    }
    what
}

/// Picks a backup by id, the start of an id, or `latest`.
pub fn pick(repo: &Repo, wanted: &str) -> Result<Snapshot> {
    let snapshots = repo.known_snapshots()?;
    let found = if wanted == "latest" {
        snapshots.last().cloned()
    } else {
        let matching: Vec<_> = snapshots
            .iter()
            .filter(|s| s.id.starts_with(wanted))
            .collect();
        if matching.len() > 1 {
            return Err(Error::Usage(format!(
                "\"{wanted}\" matches more than one backup"
            )));
        }
        matching.first().map(|s| (*s).clone())
    };
    found.ok_or_else(|| Error::NotFound(format!("backup \"{wanted}\"")))
}

/// "1.5 GB", in decimal units like Explorer's details.
pub fn human(bytes: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < units.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", units[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn inside_home_refuses_escapes() {
        let home = Path::new(r"C:\Users\ana");
        assert_eq!(
            inside_home(home, Path::new(r"Documents\a")).unwrap(),
            b"Documents/a"
        );
        assert_eq!(
            inside_home(home, Path::new(r"C:\Users\ana\x")).unwrap(),
            b"x"
        );
        assert_eq!(
            inside_home(home, Path::new(r"c:\users\ANA\Desktop")).unwrap(),
            b"Desktop"
        );
        assert!(inside_home(home, Path::new(r"..\bob")).is_err());
        assert!(inside_home(home, Path::new(r"C:\Windows")).is_err());
        assert!(inside_home(home, Path::new(r"C:\Users\anabel")).is_err());
        assert!(inside_home(home, Path::new(r"a\..\..\bob")).is_err());
    }

    #[test]
    fn a_chosen_folder_is_saved_even_if_it_was_left_out_before() {
        let home = tempfile::tempdir().unwrap();
        let list = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let left_out = list(&["Videos", "Dropbox", "Documents/Old", "Docs"]);
        let mut what = What {
            leave_out: left_out.clone(),
            ..Default::default()
        };
        let paths = |what: &What| {
            let ex = exclusions(home.path(), what, None).unwrap();
            list(
                &ex.paths
                    .iter()
                    .map(|p| std::str::from_utf8(p).unwrap())
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(paths(&what), left_out);
        // Chosen itself, or something inside it: the choice wins. A part of
        // a chosen folder stays out, and a similar name is another folder.
        what.only = list(&["Videos", "Dropbox/Shared", "Documents"]);
        assert_eq!(paths(&what), ["Documents/Old", "Docs"]);
        // Windows names ignore case.
        what.only = list(&["VIDEOS", "dropbox/Shared", "DOCUMENTS"]);
        assert_eq!(paths(&what), ["Documents/Old", "Docs"]);
        what.leave_out = list(&["Vídeos", "FOTOS/Férias"]);
        what.only = list(&["VÍDEOS", "Fotos"]);
        assert_eq!(paths(&what), ["FOTOS/Férias"]);
    }

    #[test]
    fn chosen_items_are_found_whatever_their_case() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join("Vídeos/Férias")).unwrap();
        let found =
            |p: &str| String::from_utf8(as_on_disk(home.path(), p.as_bytes().to_vec())).unwrap();
        assert_eq!(found("Vídeos/Férias"), "Vídeos/Férias");
        assert_eq!(found("VÍDEOS/férias"), "Vídeos/Férias");
        assert_eq!(found("vídeos/Not there/x"), "Vídeos/Not there/x");
        assert_eq!(found(""), "");
        // Nor are they missing.
        let only = ["VÍDEOS/férias", "Vídeos", "vídeos/Not there"].map(String::from);
        let what = What {
            only: only.into(),
            ..Default::default()
        };
        let unsaved = unsaved_chosen(home.path(), &what, None).unwrap();
        assert_eq!(unsaved.missing, ["vídeos/Not there"]);
        assert!(unsaved.left_out.is_empty());
    }

    #[test]
    fn patterns_may_be_written_as_paths() {
        let home = Path::new(r"C:\Users\ana");
        for text in [
            "Videos",
            r"Videos\",
            "Videos/",
            r"\Videos",
            r"~\Videos",
            r".\Videos",
            r" c:\users\ANA\Videos\ ",
            r"%UserProfile%\Videos",
        ] {
            assert_eq!(pattern(home, text), "Videos", "{text}");
        }
        assert_eq!(pattern(home, r"Videos\Old\*.iso"), "Videos/Old/*.iso");
        for text in ["**/*.iso", "~backup", "C:/Users/anabel/x", "é", ""] {
            assert_eq!(pattern(home, text), text);
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_repository_reached_through_a_junction_is_still_inside_home() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(home.join("Disk/backup")).unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(tmp.path().join("other"))
            .arg(&home)
            .output()
            .unwrap();
        assert!(made.status.success());
        for (h, repo) in [
            (tmp.path().join("other"), home.join("Disk/backup")),
            (home.clone(), tmp.path().join("other/Disk/backup")),
            (home.clone(), home.join("disk/BACKUP")),
        ] {
            assert_eq!(repository_inside(&h, &repo).unwrap(), b"Disk/backup");
        }
        assert_eq!(repository_inside(&home, tmp.path()), None);
    }

    #[test]
    fn chosen_items_that_are_not_saved_are_named() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        for d in ["Downloads/x", "app/target", "Old", "tagged/in", "Documents"] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        std::fs::write(home.join("app/Cargo.toml"), "").unwrap();
        let mark = xkyhold_core::rules::CACHEDIR_SIGNATURE;
        std::fs::write(home.join("tagged/CACHEDIR.TAG"), mark).unwrap();
        let list = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let out = [r"Downloads/x", "app/target", "OLD", "tagged/in"];
        let mut what = What {
            only: list(&["Documents", "Gone"]),
            presets: list(&["downloads", "rust-target"]),
            patterns: list(&[r"Old\"]),
            ..Default::default()
        };
        what.only.extend(list(&out));
        let unsaved = unsaved_chosen(home, &what, None).unwrap();
        assert_eq!(unsaved.missing, ["Gone"]);
        assert_eq!(unsaved.left_out, out);
    }

    #[test]
    fn old_backups_go_and_the_rest_still_restores() {
        use xkyhold_core::crypto::Argon2Params;
        use xkyhold_core::destination::MemoryDestination;
        let fast = Argon2Params {
            memory_kib: 1024,
            iterations: 1,
            parallelism: 1,
        };
        let dest: Arc<dyn Destination> = Arc::new(MemoryDestination::default());
        let (mut repo, _) =
            Repository::create(dest.clone(), "pw", fast, "t".into(), Options::default()).unwrap();
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join("always"), "here").unwrap();
        for days in [400, 200, 80, 40, 1] {
            std::fs::write(home.path().join("changes"), format!("{days} days ago")).unwrap();
            let time = xkyhold_core::time::iso(now_ms() - days * 86_400_000);
            let mut o = BackupOptions::new("pc".into(), time);
            o.mount_points = Some(Default::default());
            backup(&mut repo, home.path(), o, &mut |_| {}).unwrap();
        }
        let mut forget =
            |months, leftovers| forget(&mut repo, dest.clone(), None, months, leftovers).unwrap();
        assert_eq!(
            [forget(12, false), forget(12, false), forget(3, false)],
            [1, 0, 1]
        );
        // Nothing old, but a pack no backup finished with.
        let half = "a".repeat(64);
        dest.put(Dir::Packs, &half, b"half").unwrap();
        forget(3, false);
        assert!(dest.get(Dir::Packs, &half, None).is_ok());
        assert_eq!(forget(3, true), 0);
        assert!(dest.get(Dir::Packs, &half, None).is_err());
        assert_eq!(repo.list_snapshots().unwrap().len(), 3);
        assert!(check(&repo, true, None, &mut |_| {}).unwrap().ok());
    }

    #[test]
    fn the_choice_comes_back_from_a_backup() {
        use xkyhold_core::snapshot::{Chosen, Root, Rule, Source};
        let rule = |kind: &str, path: Option<&str>| Rule {
            kind: kind.into(),
            id: None,
            patterns: None,
            path: path.map(String::from),
            path_bytes: None,
        };
        let snap = Snapshot {
            format: Some(2),
            id: "a".into(),
            time: "t".into(),
            device: "d".into(),
            home: None,
            origin: None,
            roots: vec![Root {
                name: "home".into(),
                tree: "x".into(),
                source: Some(Source {
                    kind: "home".into(),
                    path: String::new(),
                }),
                meta: None,
                left_out: Some(vec![rule("path", Some("Documents/Old"))]),
                chosen: Some(vec![
                    Chosen::new(b"Documents"),
                    Chosen::new(b"Desktop"),
                    Chosen::new(b"bad\xff"),
                ]),
            }],
            stats: Default::default(),
            parent: None,
        };
        let what = what_from_snapshot(&snap);
        assert_eq!(what.only, ["Documents", "Desktop"]);
        assert_eq!(what.leave_out, ["Documents/Old"]);
    }

    #[test]
    fn unreadable_items_are_listed_and_counted_once() {
        let snap = Snapshot {
            format: Some(2),
            id: "a".into(),
            time: "t".into(),
            device: "d".into(),
            home: None,
            origin: None,
            roots: vec![],
            stats: xkyhold_core::snapshot::Stats {
                skipped: 3,
                locked: Some(1),
                ..Default::default()
            },
            parent: None,
        };
        let issue = |path: &str, kind| Issue {
            path: path.into(),
            kind,
        };
        let issues = [
            issue("mail.pst", IssueKind::Locked),
            issue("secret", IssueKind::Unreadable),
        ];
        let text = issues_text(&snap, &issues);
        assert_eq!(text.matches("mail.pst").count(), 1);
        assert_eq!(text.matches("secret").count(), 1);
        assert!(text.contains("and 2 more that could not be read"), "{text}");
        // `skipped` holds the unreadable ones; the two are added together.
        assert_eq!(not_stored(&snap.stats), 1);
    }

    #[test]
    fn human_sizes() {
        assert_eq!(human(999), "999 B");
        assert_eq!(human(1_500_000), "1.5 MB");
    }
}

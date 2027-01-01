# XkyHold-wd

Encrypted backup of your Windows user folder to your own Google Drive or to
a local folder. The Windows member of the
[XkyHold](https://xkyhold.xkyriver.com) family: same encryption, same
repository format and same look, without the limits of a browser.

**Download:** the installer for 64-bit Windows 10 and 11 is in
[Releases](https://github.com/xkyriver/xkyhold-wd/releases/latest). What
changed in each version: [CHANGELOG.md](CHANGELOG.md).

## Scope

- Only `%USERPROFILE%` and what is inside it, including `AppData`, hidden
  files and `.ssh`. It never runs as administrator and is not a system
  backup.
- Files locked by another program are skipped and listed.
- Repositories written by XkyHold-wd can be restored by XkyHold web and
  XkyHold-lx, and the other way round.

## Versions

One version, `major.minor.patch`: minor for something new, patch for fixes.
Each has an entry in `CHANGELOG.md` (what waits for the next one is under
"Unreleased") and notes in Portuguese in `packaging/notes/`. What people
notice also goes in `ui/src/lib/news.ts`, in both languages: the app lists it
in Settings and says once that there is something new. `npm run check` checks
that they agree.

What differs from the conventions of the XKYRIVER apps, and why, is in
[docs/DECISIONS.md](docs/DECISIONS.md).

## License

AGPL-3.0-only. See `LICENSE`.

The picture of xkyriver (`ui/public/xkyriver.webp`) is not covered by this
license: all rights reserved.

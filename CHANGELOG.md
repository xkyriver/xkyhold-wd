# Changelog

## Unreleased

- With "Only some folders", a chosen folder that was deleted, moved or renamed
  was passed over without a word. The app now says which ones are missing,
  and keeps the old backups that may still have them.
- When none of the chosen folders is there, no backup is made and the app
  says why. Before, it made an empty one.

## 1.0.2 — 2026-12-24

- With "Only some folders", a chosen folder that had been left out of the
  whole user folder before was not saved, without a word. It is saved now.
  So is one whose name changed only between capital and small letters.
- "What to save" no longer says "In the backup" for suggestions that the
  folders leave out, and shows what is left out inside a chosen folder.

## 1.0.1 — 2026-12-24

- When a check finds damaged or missing data, the next backup now really
  sends it again. Before, it could say all went well and still miss it.
  When only an older backup lost data, the app says so.
- "What to save" now has one rule: ticked goes into the backup, unticked
  stays out. The suggestions used to work the other way round. Your choices
  are the same.
- A summary shows everything that is left out, with its size, and the list
  of folders shows the ones a suggestion leaves out. Suggestions this
  computer has nothing for are folded away.
- Docker data, WSL disks, virtual machine disks, Downloads and app caches
  are now in a group of their own: they may hold things you cannot get
  again.
- When some files could not be read, the list says which ones.
- "Keep backups" never removes the latest backup of a computer, even when
  several computers share one backup.

## 1.0.0 — 2026-11-21

- First release.

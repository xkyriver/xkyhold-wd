# Changelog

## Unreleased

- "What's new", in Settings, lists what each version brought, in English and
  Portuguese. After an update, XkyHold-wd says that there is
  something new, and shows only what you have not seen yet.
- "Sign out of Google" is at the bottom of Settings, in sight, when the backup
  is in Google Drive. It is still in the account menu.
- "About", in Settings, takes the place of "Version and updates". It also says
  who makes the app, and has the links that were at the bottom of the window.
  While setting up, the words at the bottom open it.
- Dates are DD/MM/YYYY with a 24-hour clock in both languages.
- With no internet connection, the words shown while something loads stop, and
  the window says why.
- "Open in Gmail", when reporting a problem, opens in the Google account of the
  backup. With a backup on a disk, or signed out, Google asks which account to
  use.
- The technical details of a problem report say whether there is a connection.
- At the bottom of the window, only the name xkyriver has the color of the app.

## 1.0.8 (2026-12-26)

- The top of the window shows the first letter of your Google account instead
  of the whole address, or a disk for a folder. The address is one click away,
  and on Home, next to the backup. When you are signed out, "Sign in" shows
  next to the letter.

## 1.0.7 (2026-12-26)

- XkyHold-wd tells you when a new version is available, with what it brings,
  and opens its page. It looks at most once a day, sends nothing about you, and
  can be turned off in Settings, under "Version and updates".
- The bottom of the window has the same links in XkyHold, XkyHold-lx and
  XkyHold-wd: report a problem, privacy, terms and source code.

## 1.0.6 (2026-12-26)

- The top of the window always shows the Google account your backup is in, or
  its folder. Clicking the account lets you sign out or move to another one.
- "Change account…" signs in to another Google account and opens a backup
  there, or starts a new one. Until that is done nothing changes, so you can
  stop halfway and stay with the account and the backup you have.
- Signing in again with an account other than the one your backup is in says
  so, instead of the backup seeming to be gone.
- "Report a problem", in Settings and at the bottom of the window, prepares an
  email that you send yourself, in Gmail or another email app. Its technical
  details can be read first and left out, and never have names of files, your
  account or your password.

## 1.0.5 (2026-12-26)

- Home answers first: how your files are, when the last backup was and the
  button for a new one. Where the backup is, automatic backups and the check
  are lines below that open their page in Settings.
- Restore lists the backups by month, with the latest first. The number
  selected, where they go and the Restore button stay in sight, however long
  the folder is; hidden files are one click away.
- With a backup in Google Drive, the app is ready much sooner and Restore
  shows the list much sooner. Home shows how your files are at once, while
  the backup is still opening.
- When something takes a while to load, a spinner and turning words show that
  the app is working.

## 1.0.4 (2026-12-26)

- Settings is now one short list, with what each thing is set to. What to
  save, checking the backup, where it is and the password have a page of
  their own, and problems show in the list itself.
- "What to save" starts with the suggestions that take the most space; the
  others are one click away, and patterns are under "Advanced".
- Going from "Only some folders" to the whole user folder and back brings the
  chosen folders back, while the page is open.
- A choice made while the window was reading its state could show the old
  value for some seconds, and the next choice could then undo it.

## 1.0.3 (2026-12-25)

- With "Only some folders", a chosen folder that was deleted, moved or renamed
  was passed over without a word. The app now says which ones are missing,
  and keeps the old backups that may still have them.
- When none of the chosen folders is there, no backup is made and the app
  says why. Before, it made an empty one.
- "What to save" stays on "Only some folders" when the last one is taken off,
  and asks for another.
- A chosen folder that another choice leaves out (a suggestion, a pattern or a
  cache mark) was not saved, without a word. The app now says so.
- Patterns such as `Videos\`, `~\Videos` and `Videos\*.iso` work; they did
  nothing.
- The folder list shows cache folders as left out, and marks a folder when
  only part of it is saved.
- If the disk with the backup is unplugged while the app is open, or the
  backup's folder in Google Drive is moved to the trash, the backup stops and
  says so. Before, it could say it was done.
- Restoring goes on past a file it cannot restore, such as one another program
  is using, and names it. Before, the first one stopped everything.
- "Keep both" could restore two files under the same new name, so that one of
  them was lost. Each now gets its own.
- Damage to one stored file no longer costs the files next to it, and a
  damaged index or backup record no longer keeps the whole backup from
  opening. The next backup repairs what it can.
- The check notices stored files that were cut short, as an unplugged disk
  can leave them.
- Automatic backups no longer wait when the clock was ahead at the last one,
  and say when the settings cannot be read.
- A cache mark (`CACHEDIR.TAG`) that OneDrive keeps online only is no longer
  downloaded.
- A full disk, a read-only place and damaged settings have their own messages.

## 1.0.2 (2026-12-24)

- With "Only some folders", a chosen folder that had been left out of the
  whole user folder before was not saved, without a word. It is saved now.
  So is one whose name changed only between capital and small letters.
- "What to save" no longer says "In the backup" for suggestions that the
  folders leave out, and shows what is left out inside a chosen folder.

## 1.0.1 (2026-12-24)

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

## 1.0.0 (2026-11-21)

- First release.

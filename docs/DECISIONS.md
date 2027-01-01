# Decisions

XkyHold-wd follows the XKYRIVER conventions (`docs/CONVENTIONS.md` in the
`xkyriver.com` project). This file has what differs, and why. How the app was
built and decided is in `docs/PLAN.md` (Portuguese).

| Date | Decision | Why |
| --- | --- | --- |
| 31/12/2026 | No `/version.json`, landing page, privacy or terms here | They are on the site of XkyHold, which has a part for this app |
| 31/12/2026 | The notice of a new version names it ("XkyHold-wd 1.2.3 is available.") and lists what it brings | Updating an installed app takes more than reloading a page, so people decide with the notes in sight |
| 31/12/2026 | `xkyhold-wd.newsSeen` is kept by the window, not in the settings file | It is only about this window; losing it shows the notice once more |
| 26/12/2026 | `latest.json` is not signed, and there is no "Update" button: the notice opens the page of the version | XkyHold-wd never downloads or installs a version by itself, so there is nothing to check a signature for |
| 01/01/2027 | The bottom of the window also says how much a running backup has done, on the other screens | It is not a link, and nobody has to go back to Home to know |

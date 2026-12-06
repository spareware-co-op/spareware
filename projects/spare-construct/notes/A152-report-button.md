# A152: The Report button, and every report opened in the co-op's private tracker

**Status, 2026-12-06:** Built by piece A152 (job 13.9b of the Construct plan; part: support), on A100's reports store (note A100-report-a-problem.md). Part built: the screenshot taken by itself when the button is clicked waits on a library the page does not hold yet (below); until it lands, the person adds a picture of their own, as A100 has it.

## The question

The owner, 6 Dec 2026: a report button at the top right that takes a snapshot, lets people describe what happened, and sends it to the co-op's issue tracker, "super important while we start". Main's four parts: (1) a Report button always at the top right of every screen, one click: the screenshot taken and ticked, the person writes what happened, sees every part, sends; (2) each report received opened at once as an issue in a private repository of the co-op, its screenshot and parts attached, its number linked both ways, with the server's own token from the operator's settings and never in the page; (3) closing or labelling the issue changes the state the person sees; (4) a reproduced fault still becomes a public issue with no project data, as A100 does (`spare-server report issue`).

## The button

A new registry kind, `topbar` (`app/core/registry.js`): a button of the bar at the top of every screen, with its words, the ACT it calls, its icon and what it does. `app/core/top-bar.js` draws the registered buttons into the page's header, right of the search and left of the person's account, once they are signed in; the header is the one part of the page no screen replaces, so a button there is on every screen. The Help tool registers Report (`app/tools/help/report.js`), which opens A100's Report a problem: the failure just shown, else what is selected, with every part ticked and shown before it is sent.

## The tracker

`server/src/report/tracker.rs`. The server keeps every report first, always: in the transaction that keeps it, it also writes a waiting row, `rpt/waiting/<number>` (`crates/construct-report/FORMAT.md`). The tracker's task runs beside the server when the operator names a tracker, and is woken by each report as it arrives. For each waiting row whose time has come it:

1. attaches the report as sent, `reports/<number>/report.json`, and its screenshot, `reports/<number>/screenshot.png` or `.jpg`, in the tracker's repository (a file there already, from an earlier try, is read for its address);
2. opens the issue: `Report <number>: <summary>`, labelled `report` and `problem` or `feedback` (and `reproduced` when the replay reproduced it), its body the kind, the sender's account, where it stands, the failure's code, the replay's finding, the failure's words, the one line and the sender's words each as text in a fence (so nothing typed can mention anyone or link anywhere), and the two addresses;
3. records the issue on the report (`tracked`) and the report under the issue (`rpt/issue/<issue>`), and drops the waiting row, in one transaction.

A tracker that is down or refuses leaves the row with its words, tried again after a minute, then two, four, up to an hour between tries: nothing a person sent is lost, and a tracker named later opens every report kept before. When the issue was asked for and its answer never came, the next try looks among the newest report issues for the one its title names before it asks again, so a lost answer never opens two.

Every five minutes (`STACK_TRACKER_EVERY_S`) the task reads back the report issues changed since ten minutes before its last pass (at its first, all of them; `rpt/tracker` holds when that was), and each issue's labels and closing become its report's state (`Stored::follow`): `fixed in <version>` (any case) marks it fixed in that version; otherwise closed marks it closed, and open marks it reproduced when it has the `reproduced` label or the replay reproduced it, else received. A report marked fixed stays fixed unless a label names another version. The sender sees the state in Your reports, as A100 shows it, with Closed beside A100's three.

The token is the server's own, read from a file the operator names; it is sent only to the tracker's address, over https (plain http only to the same computer), never through a redirect, and never in a log line. What the sender's page is answered never holds the tracker's issue: `GET /api/reports/{number}` leaves it out.

## What the operator sets up

1. A private repository in the co-op's account on its issue tracker, with one first commit (a README), so files can be put in it.
2. A token for the server alone, allowed to write that repository's issues and contents and nothing else, saved in a file only the server's account can read.
3. The server's settings: `STACK_TRACKER_API` (the tracker's web API address), `STACK_TRACKER_REPOSITORY` (`owner/name`) and `STACK_TRACKER_TOKEN_FILE` (the file's path). All three, or none: a server named one or two of them refuses to start, in words. `STACK_TRACKER_EVERY_S` (1 to 86400, 300 unless named) is how often it reads the tracker back.

## Left for the next piece

- The screenshot taken by itself on the click: a library that draws the page into a picture (a well-known MIT one, version 1.11.13), held in `design/vendor/` with its licence and checksums as the page's other libraries are, once the owner says yes to its download. Only the report's screenshot row changes.

## Packages

| Package | Version | Licence | For |
| --- | --- | --- | --- |
| reqwest (`rustls`, `json`) | 0.13.1 (already the tests' client) | MIT OR Apache-2.0 | the server's requests to the tracker |
| url | 2.5.8 (already the server's) | MIT OR Apache-2.0 | the tracker's addresses, built a segment at a time |
| time | 0.3.55 (already the server's) | MIT OR Apache-2.0 | a pass's time in the tracker's form |

No package is new to the server's lock.

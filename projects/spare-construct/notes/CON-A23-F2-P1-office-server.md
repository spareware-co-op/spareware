# CON-A23-F2-P1: The office's own server

**Status, 2026-12-05:** In build (plan job 22.2). The first piece, the accounts the server keeps itself (piece A130), is built; the pieces after it are below. The cloud (note K08) stays the default: this is the same server and page, on the local store ([CON-A23-F2-P1-local-store](CON-A23-F2-P1-local-store.md)), run on one of an office's machines for the browsers on its network, with no internet.

## The question

An office with no internet can't reach the outside sign-in the cloud uses, so its server must sign people in itself and know who may manage accounts. It must also back itself up, be found on the network by name, and install in one step. All of it in the one server, chosen by settings: no second server, and nothing that reaches out (no outside sign-in, no time or licence server, no page loading anything from another site).

## The pieces, in order, each whole before the next

1. **Accounts the server keeps** (piece A130): its own sign-in page, passwords, the administrator role, the operator's `account` command.
2. **The administrator's screens in the page**: accounts, and the hubs, projects and teams the directory's commands already keep.
3. **Backups to a chosen folder**: the running server backs itself up on a timer, keeping the last few (the `backup` command can't open a local store a server holds).
4. **Found by name**: the server answers to a name on the office's network (multicast name lookup, through a well-used permissive crate).
5. **One install**: the program, a service that starts it with the computer, its settings, the first administrator and the backup folder.

## The decisions (piece 1)

- **One setting chooses how people sign in.** `STACK_SIGN_IN=password` gives the server its own sign-in page at `/auth/login`; unset, it is OpenID Connect, as before. Sessions, their cookie and every other route are the same either way.
- **The sign-in name is the email address.** The server finds the person by the same `dir/email/<hash>` row the cloud signs people in by, so a person keeps one ID when a project moves between the office and the cloud (plan job 22.5).
- **Only a slow salted hash of a password is kept, outside every log.** Argon2id, through the `argon2` crate (MIT OR Apache-2.0, pinned), at OWASP's recommended minimum (19 MiB, 2 passes, 1 lane), as a standard PHC string in `auth/password/<person>` ([FORMAT.md](../../kit/crates/kit-store/FORMAT.md)). Outside the logs, as sessions are (K08): a log is kept forever and travels in packages, and a hash in it could never be taken back. The row joined version 1 of the key layout: a reader that doesn't know the key reads everything else as before, and a backup carries it.
- **A wrong password and an unknown address get one answer, after the same work:** an unknown address is checked against a stand-in hash with the same settings, so neither the words nor the time say whether an address has an account.
- **Tries are rationed:** five at one address, then one a minute, and the same at one person's own current password. The `governor` crate (MIT, pinned) keeps the count, on the accounts' clock, so a test holds the time. Two hashes are worked at once, off the server's async threads, so a flood of tries slows sign-in only. The count is the server's own and is forgotten when it restarts.
- **A password is 8 to 256 characters,** with no rules about which (NIST SP 800-63B), counted in characters, not bytes.
- **A new password signs the person out everywhere else;** the session that set it stays. Turning an account off deletes its password and ends its sessions; the person stays in the directory, so their work keeps their name, and a new password brings them back.
- **Administrator is a role kept in the directory's log.** The people command `person.admin` gives or takes the `acl/admin/<person>` row the policy already reads (`directory.edit` when `principal.admin`), so who made whom an administrator is kept forever. Nobody takes their own role away (an office can't lock itself out by a slip), the server's own account keeps its role, and only someone in the directory gets it. Everyone else is a member.
- **The operator's `account` command makes the first administrator:** `spare-server account add <address> --name <name> --role administrator`, with the password on the first line of standard input, never on the command line, which others on the computer can list. It acts as the server's own account and, on a local store, needs the server stopped, as the other commands do. `account password`, `role`, `off` and `list` do the rest.
- **The sign-in page is the server's own,** with the design's tokens held in it. It loads nothing (its policy header is `default-src 'none'`), writes back nothing anyone typed, and posts only to its own server.
- **Administrators manage accounts through `/api/accounts`:** list, add, give a new password, set a role, turn off. Anyone the policy doesn't let edit the directory is refused. A server signing people in through its provider keeps no passwords: there those routes are refused, and setting a role still works.

## What is not done yet

- The page's own screens for the account routes and for changing one's own password: piece 2. Until then, the `account` command and the routes.
- https on the office's network, which needs the office's own certificate: until then a password crosses the office's network as the pages do.
- Two administrators adding the same address at the same moment both pass the check that it is free; the later one then holds the address, and the earlier person can't sign in until given another. The directory's `person.add` keeps its present meaning, since changing it would change how existing logs replay.
- A password is compared as typed: one typed in another Unicode form of the same letters doesn't match.
- No list of sign-ins and failed tries for an administrator to read.

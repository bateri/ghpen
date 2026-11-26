# ghpen

Your GitHub pull requests in a terminal pane: the ones you opened, grouped by what each needs from
you (a failing check, requested changes, a conflict), the reviews asked of you, your notifications and
the issues assigned to you.

<img src="docs/prs-list.png" width="720" alt="ghpen: your pull requests, grouped by what each needs">

## Install

ghpen is one file for each system, with nothing to install beside it, for macOS on Apple silicon and
Linux on arm64 and x86_64. It talks to GitHub through [`gh`](https://cli.github.com), which it finds
on the `PATH`; it asks for no key of its own, and shows what the account `gh` is signed in to can see:

```sh
curl -fsSL https://raw.githubusercontent.com/bateri/ghpen/main/install.sh | sh
```

To see the interface you need a terminal that hosts pencere views
([bateri](https://github.com/bateri/bateri)) or one that speaks Kitty's graphics protocol (Ghostty,
kitty), where ghpen draws it itself, on a keyboard where Ctrl is what Cmd is on a Mac. Any other terminal
is given the lists as text, as `ghpen --text` prints them.

The installer takes the newest [release](https://github.com/bateri/ghpen/releases) (or
`GHPEN_VERSION=0.1.0`), checks it against the release's `SHA256SUMS`, and puts it in `~/.local/bin`
(`GHPEN_INSTALL=<dir>` puts it elsewhere).

## Use

Open it in a pane. There is nothing to set: it uses the login `gh` has (`gh auth login` once, or the
pane offers to do it beside itself in bateri). Over `ssh`, run it on the server: `gh` is the server's.

<img src="docs/no-gh.png" width="360" alt="without gh the pane says how to get it"> <img src="docs/signed-out.png" width="360" alt="signed out of gh: it signs in in a pane beside itself">

### Your pull requests

`1` to `4` (or `g`) go between My pull requests, Reviews, Inbox and My issues. My pull requests come in
groups by what each needs from you: Needs you (a failing check, requested changes, a conflict), Ready to
merge, In review and Draft, with Merged and Closed (the last 14 days) folded. Each row says its checks and,
in a word, why it is where it is. Up and Down (or `j` and `k`) move, Left and Right fold and open a group,
`/` filters the list (Esc clears it), Cmd+R asks GitHub again, Cmd+K finds a command and `?` shows every key.

<img src="docs/prs-list.png" width="720" alt="ghpen: your pull requests, grouped by what each needs">

### A pull request beside the list

Enter (or a click) opens it. The merge line says in one sentence why it cannot merge yet; then the checks that
fail or still run (a failed check unfolds to the lines around its error), who reviewed and who is waited for,
the files with their diffstat, the description and the conversation. The panel follows the cursor and is sized
by its edge; where the pane is too narrow for both, it has the pane. An issue shows its labels, assignees,
milestone, sub-issues and the pull request that closes it; a click on one (or `⌘⇧↓`) opens it in the panel.
Each conversation on the code that is not resolved
is a block of its own (where it is, who began it, how many answered); `Shift+C` goes to the first. What the pointer
does has a key: `D` opens the diff from the first file, `E` unfolds the lines of a failed check, and `?` writes
every key once.

<img src="docs/pull-panel.png" width="720" alt="a pull request beside the list: why it cannot merge, its checks, review and files">

<img src="docs/conversation.png" width="720" alt="Shift+C goes to the conversations on the code that are not resolved, each by its first comment">

<img src="docs/keys.png" width="720" alt="the card of keys: each key once, in groups">

### Reviews, issues and the Inbox

Reviews are the pull requests asked of you, by name or by a team of yours. The Inbox says why each
notification is there: `U` marks it read, `Y` is Done (it leaves the Inbox, and stays in GitHub's own list of
the done), and the button at the end of the Unread group (`Shift+U`) marks every notification read, the ones the
list does not draw too. The other mouse button on a notification offers the same two. The card of lists (`g`)
finds the pull requests and issues of the folder's repository, and typing words offers to search GitHub for them.

<img src="docs/reviews-panel.png" width="360" alt="the reviews asked of you"> <img src="docs/inbox.png" width="360" alt="the Inbox, each notification with its reason">

### The diff of a file

A file of the pull request opens its diff over the pane: the code as it is in the file, coloured by its
language, the numbers before and after and a mark for each line added or taken away. Selecting and copying
give the code, not the marks or the numbers. `P` and `N` go to the file before and after.

<img src="docs/diff.png" width="720" alt="the diff of a file">

### Review and comment

`V` opens the review: Comment, Approve or Request changes, your words, and Cmd+Enter to send. `Shift+M`
writes a comment at the end of a pull request or an issue.

Everything ghpen writes to GitHub goes through one door, with a closed list of what may be written
(`src/program/github/write.rs`); each write is sent once, and if the answer is lost it says so, keeps your
words and does not send again.

<img src="docs/review-form.png" width="720" alt="the review form: Comment, Approve or Request changes, with the gh command that does the same">

### Close, merge and assign

The end of a pull request or an issue has one place for closing it, left of Comment: `X`. On an issue it
opens a menu (Close as completed, Close as not planned), and with words in the field it says Close with
comment, which sends the comment first and closes after it. A pull request closes at once, and a closed one
says Reopen. A closed issue goes to the folded Closed group of My issues and the cursor goes on to the next
open one, so a list of issues can be closed one `X` after another.

`M` on a pull request that GitHub would merge asks how (Create a merge commit, Squash and merge or Rebase and
merge: the ways the repository allows, the one it prefers first) and merges onto the commit you looked at; where
GitHub would not (a conflict, a check it waits for, no right to merge) the button is dim and says why. `R` makes
a draft ready for review. `A` puts you on an issue or takes you off it (Assign yourself, Unassign me).

<img src="docs/merge-dialog.png" width="720" alt="Merge pull request: the ways the repository allows, Squash and merge first"> <img src="docs/draft-panel.png" width="720" alt="a draft: Ready for review at the end of the merge line">

### New issue and sub-issues

`C`, or New issue at the end of the head (where the head has room for it; the line of keys says the key where
not), opens a form beside the list: the repository (the folder's, the ones you made issues in last and the
ones the list shows; or type `owner/name`), the repository's issue template if it has any (it fills the title and
the words, and GitHub gives the labels and assignees it has), the title and the description. Assign yourself
(on to begin with, since My issues lists the issues assigned to you, and remembered) puts the issue on your
list at once. `⌘Enter` creates it, and the issue opens beside the list. `Esc` puts the form away and keeps
what you wrote; `C` brings it back, and it is gone only once the issue is made. Where GitHub says no (the
repository is archived, has issues turned off, or you may not open one) the form says why and keeps your words;
Create sends the same draft again. Where the answer is lost, ghpen does not send it again: it looks for the
issue among yours and says whether it was made.

An issue's panel has Create sub-issue (`Shift+N`) under what it is tied to, on every issue, a closed one too:
the same form, with the parent at the head and the repository the parent's.

<img src="docs/new-issue.png" width="720" alt="New issue: the repository, its Bug report template, the title and the words, Assign yourself and Create"> <img src="docs/new-sub-issue.png" width="720" alt="Create sub-issue: the form with its parent and the parent's repository">

### Work on it

`W` on an open pull request or issue hands it to Claude, Codex or Cursor in a new pane of bateri. Pick the
agent, whether it works in this folder or in a new worktree, a split or a new tab, and (for a pull request)
the task: fix the failing checks, resolve the conflicts, address the review comments, review it or continue
the work. The one that fits is chosen, the ones that do not say why, and your own words end the prompt. The
agent is given a file with the pull request, the lines of the checks that failed and the conversations that
are not resolved, marked as written by other people; no agent is let past its questions.

<img src="docs/work-form.png" width="720" alt="Work on: the agent, the folder, the pane, the task and a prompt">

The row of a pull request with an agent on it says so (`Claude, at work`, or stopped), and `Shift+W` takes you
to its pane. A pull request of another repository leaves "This folder" dim and tells the agent where to find
the repository; one by someone outside the project says so under Start.

<img src="docs/work-task.png" width="360" alt="the tasks, and why one does not apply"> <img src="docs/started.png" width="360" alt="the pull request handed to an agent: its mark on the line">

`make demo` is the way to try it without touching anything: it runs the pane over a stand-in `gh` with made-up
pull requests and a stand-in `bateri` that only makes a pane. Open #231 (Enter), press `W`, then Cmd+Enter: the
stand-in makes the pane, and the row of #231 shows its agent.

### Checks that end

While some of your pull requests have checks running, ghpen asks GitHub for them every half minute with one
search. When the checks of one end it says so with a toast, the row changes, and you hear a sound
for passed and another if one failed (and a third when an agent stops). Nothing sounds for
what ended before you looked, and the trackpad ticks as the pointer goes from one line to another. In
`make demo` the checks of #88 and #233 end within a dozen seconds of the start. The notifications are asked
every minute for the dot of their tab, and nothing is asked while GitHub says to wait.

### The command line

`ghpen --text` prints the lists as text in any terminal. `ghpen list [--reviews|--issues] [--json]` prints a
list with the agent on each line it works on, and `ghpen agent owner/repo#n` goes to that agent's pane. They
only read; see [docs/cli.md](docs/cli.md). The calls between the page and the program are in
[docs/calls.md](docs/calls.md).

## Build

With Rust and `gh`:

```sh
make install                     # builds it and puts it in ~/.local/bin
make install INSTALL_DIR=~/bin   # or in another folder
make check                       # the gate: formatting, lints, tests
make demo                        # a pane over a stand-in gh and bateri with made-up pull requests
make shots                       # draws the pictures of docs/ from the page, over the same fixtures
```

ghpen is licensed under GPL-3.0-or-later.

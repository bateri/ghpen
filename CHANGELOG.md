# Changelog

## [Unreleased]

### Added

- **Your pull requests in a pane.** My pull requests in groups by what each needs: Needs you (a failing
  check, requested changes or a conflict), Ready to merge, In review and Draft, with Merged and Closed
  (the last 14 days) folded. Each row says its checks and, in a word, why it is where it is. The
  Reviews, Inbox and My issues lists are one key away (`2`, `3`, `4`), and `/` filters the list.
- **A pull request or an issue beside the list.** Enter (or a click) opens it: the merge line says in one
  sentence why it cannot merge yet, the checks that fail or still run, who reviewed and who is waited
  for, the files with their diffstat, the description and the conversation. A failed check unfolds to the
  lines around its error, not the whole log. The panel follows the cursor, is sized by its edge, and where
  the pane is too narrow for both it has the pane (`j` and `k` go to the next pull request). An issue
  shows its labels, assignees, milestone, sub-issues and the pull request that closes it.
- **The diff of a file.** A file of the pull request opens its diff over the pane: the code as it is in the
  file, coloured by its language, with the numbers before and after and a mark for what was added or
  taken away beside each line, and the added and taken away lines on a ground of their own. Selecting and
  copying give the code, not the marks or the numbers. `P` and `N` go to the file before and after,
  `Esc` back to the pull request, `Shift+O` opens the files on GitHub. A file GitHub does not diff, or one
  of more than 3000 lines, says so.
- **The Inbox.** Each notification says why it is there; `U` marks it read and the cursor goes to the next
  unread one. A pull request or an issue of the Inbox opens in the panel, a discussion opens to read, and a
  release says what it is and opens on GitHub.
- **Review a pull request.** `V` opens the review: Comment, Approve or Request changes (the arrows
  choose), your words, and `⌘Enter` to send. Beside the button is the `gh pr review` command that does the
  same. Your words stay for the pull request until GitHub has them.
- **Comment.** `Shift+M` writes a comment at the end of a pull request or an issue; `⌘Enter` sends it.
- **Nothing is sent twice.** ghpen writes three things to GitHub: a notification read, a comment and a
  review. Each goes once; if the answer is lost it says so, keeps your words and does not send again.
- **More, and search.** The card of lists (`g`, or More) finds the pull requests and issues of the folder's
  repository, and typing words offers to search GitHub for them; `⌘Enter` in the filter does the same.
  Esc goes back to the list you came from.
- **Copy keys.** `⌘⇧B` copies the branch, `⌘⇧L` the link, `⌘⇧I` the reference, and the palette copies the
  `gh pr checkout` command.
- **It asks GitHub through `gh`.** Whatever `gh` is signed in to is what ghpen shows; ghpen holds no
  key. Without `gh`, or without an account, the pane says what to do, and where this is a bateri pane
  it signs in beside itself.
- **Work on it.** `W` on an open pull request or issue hands it to Claude, Codex or Cursor in a new pane of
  bateri: pick the agent, work in this folder or in a new worktree, a split or a new tab, and (for a pull
  request) the task: fix the failing checks, resolve the conflicts, address the review comments, review it
  or continue the work. The one that fits is chosen, the ones that do not say why, and your own words end
  the prompt. The agent is given a file with the pull request, the lines of the checks that failed and the
  conversations that are not resolved, marked as written by other people. A pull request of another
  repository leaves "This folder" dim and tells the agent where to find the repository. No agent is let
  past its questions.
- **Agents at work.** A row whose pull request has an agent on it says so (Claude, at work, or stopped);
  `Shift+W` takes the keyboard to its pane.
- **`ghpen list` and `ghpen agent`.** `ghpen list [--reviews|--issues] [--json]` prints a list with the agent
  on each line it works on, for a script; `ghpen agent owner/repo#n` goes to that agent's pane. Neither writes
  to GitHub.
- **Checks that end.** While checks of your pull requests run, ghpen asks for them every half minute with one
  search; when they end a toast says which pull request and how it went, its row changes, and a sound plays
  (one for passed, another if a check failed). Nothing sounds for what ended before you looked. The
  notifications are asked every minute for the dot of their tab, and nothing is asked while GitHub says to
  wait.
- **Sound and touch only where they tell you something new.** The trackpad ticks as the pointer goes from one
  line to another and knocks when the edge beside the list is dragged to an end; a sound plays when GitHub did
  not take a write and when an agent stops. Each is asked of the terminal first and left out where it has none.
- **A line of light along the top** while the lists are asked for again, and the agent's dot breathes while it
  waits for you.
- **`ghpen --text`** prints the lists in a terminal that shows no views.

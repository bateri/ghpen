# Changelog

## [Unreleased]

### Added

- **ghpen stays as you left it when the terminal restarts.** After an update, the filter, the groups you
  folded, the pull request and file you had open, the line you were on and a comment you had not sent
  are where you left them.

## [0.1.0] - 2026-11-29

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
  shows its labels, assignees, milestone, sub-issues and the pull request that closes it, and a click on
  one (or `⌘⇧↓`) opens it in the panel.
- **The diff of a file.** A file of the pull request opens its diff over the pane: the code as it is in the
  file, coloured by its language, with the numbers before and after and a mark for what was added or
  taken away beside each line, and the added and taken away lines on a ground of their own. Selecting and
  copying give the code, not the marks or the numbers. `P` and `N` go to the file before and after,
  `Esc` back to the pull request, `Shift+O` opens the files on GitHub. A file GitHub does not diff, or one
  of more than 3000 lines, says so.
- **The Inbox.** Each notification says why it is there; `U` marks it read and the cursor goes to the next
  unread one, `Y` takes it out of the Inbox (Done), and Mark all as read (`Shift+U`, or the button at the end
  of Unread) marks every notification read. The other mouse button on a row offers Mark as read and Done. A pull request or an issue of the Inbox opens in the panel, a discussion opens to read, and a
  release says what it is and opens on GitHub.
- **Review a pull request.** `V` opens the review: Comment, Approve or Request changes (the arrows
  choose), your words, and `⌘Enter` to send. Beside the button is the `gh pr review` command that does the
  same. Your words stay for the pull request until GitHub has them.
- **Comment.** `Shift+M` writes a comment at the end of a pull request or an issue; `⌘Enter` sends it.
- **Nothing is sent twice.** Each write to GitHub goes once; if the answer is lost it says so, keeps your
  words and does not send again.
- **Close, merge and assign.** `X` closes the issue or the pull request open (an issue asks as completed or as
  not planned; with a comment written it is Close with comment) and opens a closed one again; `M` merges
  a pull request by the way you choose, onto the commit you looked at; `R` makes a draft ready for review;
  `A` puts you on an issue or takes you off it. What GitHub would not do is dim and says why.
- **New issue and Create sub-issue.** `C` (or New issue in the head) opens a form beside the list: the
  repository (the folder's, the last used, the ones in the list, or typed), its issue template, the title
  and the words, and Assign yourself, which puts the issue in My issues. `⌘Enter` creates it, `Esc` keeps the
  draft. An issue's panel has Create sub-issue (`Shift+N`), which opens the same form under it. Where the
  answer to Create is lost the issue is looked for, not sent again.
- **Closed issues.** My issues keeps the issues closed in the last 14 days that were assigned to you in a
  folded Closed group, as My pull requests does for Merged and Closed.
- **More, and search.** The card of lists (`g`, or More) finds the pull requests and issues of the folder's
  repository, and typing words offers to search GitHub for them; `⌘Enter` in the filter does the same.
  Esc goes back to the list you came from.
- **Conversations on the code.** Each unresolved conversation is a block in the conversation of a pull
  request (where it is, who began it, how many answered); the resolved ones are one line, and `Shift+C` goes
  to the first block.
- **What the pointer does has a key.** `D` opens the diff from the first file, `E` unfolds the lines of a
  failed check, and the palette (`⌘K`) is there on the sign-in screens. The card of keys writes each key once.
- **Copy keys.** `⌘⇧B` copies the branch, `⌘⇧L` the link, `⌘⇧I` the reference, and the palette copies the
  `gh pr checkout` command.
- **It asks GitHub through `gh`.** Whatever `gh` is signed in to is what ghpen shows; ghpen holds no
  key. Without `gh`, or without an account, the pane says what to do, and where this is a bateri pane
  it signs in beside itself.
- **Work on it.** `W` on an open pull request or issue hands it to Claude, Codex or Cursor in a new pane of
  bateri, with the task you pick (fix the failing checks, resolve the conflicts, address the review comments,
  review it, continue) and your own words; the agent reads a file with the pull request, the failed checks and
  the open conversations.
- **Agents at work.** A row with an agent on it says so (at work, or stopped), and `Shift+W` goes to its pane.
- **`ghpen list` and `ghpen agent`.** `ghpen list [--reviews|--issues] [--json]` prints a list with the agent on
  each line it works on, and `ghpen agent owner/repo#n` goes to that agent's pane. Neither writes to GitHub.
- **Checks that end.** While checks of your pull requests run, ghpen asks for them every half minute; when they
  end a toast says which and how it went, the row changes, and a sound plays.
- **Sound and touch only for news.** The trackpad ticks from one line to the next and knocks at the ends of the
  edge beside the list; a sound plays when GitHub did not take a write and when an agent stops.
- **A line of light along the top** while the lists are asked for again.
- **`ghpen --text`** prints the lists in a terminal that shows no views.
- **A review that waits.** A review you began and did not send, here or on github.com, is counted at the top of
  the pull request ("2 pending comments") and in the review form, which has Discard review (`⌘⌫`, it asks first)
  and sends it with Submit review. Review is pressed on your own pull request too, where GitHub takes a comment
  alone: Approve and Request changes are dim and say why.
- **Comments on the diff.** `Enter` on a line (or on the lines selected with `Shift+Up` and `Shift+Down`, or the
  plus in the gutter) opens a field under it; `⌘Enter` adds the comment to your review, `Esc` puts it away and
  keeps the words. A conversation stands under its line: answer it (`Enter`, `⌘Enter`), resolve it (`Shift+R`),
  take out a comment of yours that waits (`Backspace`, it asks first). A resolved one is a line until it is shown.
  `Shift+C` goes from conversation to conversation, and a click on one in the pull request opens the diff at its
  line.
- **Two sides.** Unified | Split above the diff (`S`) shows what was before the change at the left and what is
  after it at the right, a line that was changed beside its new one and the gaps hatched; a conversation has an empty
  box as tall at the other side, and the two sides scroll together. It is kept for every pull request. A file that is
  new or gone, and a pane with less than 400 points for a side, stay in one column. `H` and `L` go from side to side,
  and a comment on the left is on the line that was.
- **Viewed and the files.** `Shift+V` marks the file viewed on GitHub, and a column of the files (in a pane
  wide enough) shows which are, with a mark on the ones that have conversations.

### Fixed

- **Submit review with a review already begun on GitHub.** It was refused ("User can only have one pending review
  per pull request"); it now sends the review that waits.

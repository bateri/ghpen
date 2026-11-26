# The page and the program

The page (`src/view/`) and the program (`src/program/`) talk only through what is written here:
calls the page makes, and a topic it listens to. A change to one starts in this file. The code that
answers is `src/program/api/`; the page's own side is `src/view/parts/`.

**Units.** Time is seconds since the epoch where it is a moment. Members are `camelCase`.

**Errors.** A call that cannot be done answers with an error: `bad-params` (the params are not what
the call takes: a member it does not know, a value out of range; the words say which), `may-have-been-sent`
(a write was made and its answer never came: GitHub may or may not have it; the page says so and the
person looks, nothing is sent again), `not-found`
(no such call), `internal` (the program failed) and `unavailable` (a pane cannot be made from here:
ghpen is not in a pane of bateri, or `bateri` is not in the `PATH`; the words say which). The words of
an error are for the person and never hold a login: ghpen holds none.

**GitHub.** Only `gh`, GitHub's own command, talks to GitHub, as the person is signed in to it. ghpen
holds no key and never asks `gh` for one. The program runs `gh` with no shell, its arguments a list, and a
GraphQL body on its stdin. Every question is a read, but for three writes (`mark_read`, `comment` and
`review`, below): they are the only things ghpen ever writes to GitHub, each is sent once and never
again by itself, and a write whose answer was lost (`may-have-been-sent`) is not sent again either.

## Calls

### `boot`

What the page needs before it draws, once; and the program starts looking for `gh` and for the person
if it has not begun (listening to the topic `lists` begins it too). Params: none.

Result: `version` (ghpen's), `gh` (`present` or `missing`: whether `gh` is in the `PATH`), `inBateri`
(ghpen runs in a pane of bateri, where a pane can be made), `noPane` (why a pane cannot be made here,
or `null`), `panel` (how wide the person last left what stands beside the list, points, or `null`) and
`list` (the list the person last looked at, or `null`).

### `view`

The list the page looks at, with what the program holds of it. Asking for it also asks `gh` for it,
where it is not held yet.

Params: `list` (`mine`, `reviews`, `inbox`, `issues`, or `search`: what GitHub found for words, see
`search` below), `filter` (the words that narrow it, at most 200
characters; a row is kept if its title, its repository, its number, its branch or its author has every word of them, and a notification's reason too), `folds`
(the groups the person folded, `true`, or opened, `false`, by key, at most 64; the rest are as they
begin) and `seq` (the number of this call among the page's: calls run at the same time and may end out
of their order, and the page takes the newest), and `search` where `list` is `search`: `kind` (`pulls` or
`issues`) and `query` (the words, 1 to 256 characters, GitHub's search language: they are a variable of
the question, never a part of it; `is:pr` or `is:issue` and `archived:false` are put before them). The
results are one group, `search:results`, named Results, in the order GitHub gave. The page's own day,
`today`, is read and not used yet.

Result: `list`, `seq`, `phase` (`loading`, `ready`, `error` or `paused`), `error` (the words, or
`null`), `until` (where GitHub asked to wait: when, or `null`), `groups`, `total` (the rows the list
holds), `matched` (how many the filter keeps), `count` (the number the list's button says: the open
pull requests, what waits for a review, the unread notifications, the issues), `updated` (when the
list last came) and `generation`.

A group is `key` (`mine:needs`, `mine:ready`, `mine:review`, `mine:draft`, `mine:merged`,
`mine:closed`, `reviews:you`, `reviews:teams`, `reviews:done`, `inbox:unread`, `inbox:read`, and an
issue's status as `issues:<name>`), `name`, `count`, `folded` and `rows` (none where it is folded).

A row is `id` (`owner/repo#number`, a notification's `thread:<id>`), `kind` (`pr`, `issue`,
`discussion`, `release` or `other`), `repo`, `short` (the repository by the shortest name that is
unique in the list; `owner/repo` where two owners have the same), `number`, `title`, `url`, `state`
(`open`, `draft`, `merged` or `closed`), `checks` (`pass`, `fail`, `run` or `none`), `failed` (how many
checks failed), `word` (`Conflicts`, `Changes`, `Approved`, `Waiting` or none, in that order of
priority), `author`, `date` (as the list writes it, `Nov 9`), `labels` (`name`, `color`), `reason` (what a
notification says), `unread` and `thread`. A member that does not apply to a kind is left out.

### `pull`

One pull request in full, for the panel beside the list. Params: `repo` (`owner/name`, what GitHub
allows of each) and `number` (1 or more). Result: `nodeId`, `id` (`owner/name#number`), `repo`, `number`,
`title`, `url`, `state` (`open`, `draft`, `merged` or `closed`), `author`, `head`, `base`, `mine` (the person
opened it), `merge` (one sentence: why it cannot be merged yet, or that it can; `Merged`, `Closed without
merging`, `This is a draft`, `Conflicts with main must be resolved`, `Blocked: 1 check failing, changes
requested` (what stops it: a check that failed, a change asked for; a check still running is not said
beside them), `Waiting: review required, 1 check running` (what is waited for), `Checking whether it can
merge`, `Behind main: update the branch`, `Ready to merge`) and `tone` (`ok`, `warn` (a conflict), `wait`,
`bad` or `dim`), `checks`, `review`, `files`, `filesTotal`, `additions`, `deletions`, `body`
(Markdown, written by someone else: shown as text; at most 20000 characters, `bodyCut` says it was cut) and
`conversation`.

`checks` is `failed`, `running`, `passed`, `skipped` (counts) and `rows`: the failed ones, then those still
running, each `name`, `state` (`fail` or `run`), `job` (the id of the job of GitHub Actions, where it is
one), `url` and `says` (what an older status says of itself; it has no log). `review` is `decision`
(`approved`, `changes`, `required`, or left out), `people` (each one's last review: `login`, `state`:
`approved`, `changes`, `commented`, `dismissed`), `waiting` (whom a review is asked of and has not come
from; the person is `you`) and `unresolved` (the conversations on the code that are not resolved). `files` are `path`, `status`,
`additions`, `deletions` (at most 100). `conversation` is the comments and the reviews that say something,
oldest first, at most 30: `kind` (`comment` or `review`), `author`, `at`, `state` (a review's verdict),
`body` (at most 4000 characters) and `cut`.

### `issue`

One issue in full. Params and the first members as `pull`; then `state` (`open` or `closed`), `author`,
`labels` (`name`, `color`), `assignees`, `status` and `milestone` (left out where there are none), `body`,
`bodyCut`, `conversation`, `subIssues` and `pulls` (the pull requests that close it): each `repo`, `number`,
`title`, `state`. The last two are asked after the rest, and are empty where GitHub does not tell them.

### `discussion`

One discussion in full, read only. Params as `pull`. Result: `nodeId`, `id`, `repo`, `number`, `title`,
`url`, `author`, `created`, `category`, `answered` (an answer was chosen), `body` and `bodyCut`,
`conversation` (the comments under it, oldest first, at most 30: `author`, `at`, `body`, `cut`).

### `mark_read`

Marks one notification as read on GitHub (`PATCH notifications/threads/{id}`). Params: `thread` (the digits
of the row's `thread`). Result: `{ ok: true }`. The program takes the notification as read at once, in
the Inbox it holds, and tells the new list through the topic (the dot of the tab goes out with the last
unread one). A thread that is not digits is `bad-params`; GitHub not taking it is `unavailable`.

### `comment`

Writes a comment on a pull request or an issue (`addComment`). Params: `id` (the `nodeId` that `pull` or
`issue` told) and `body` (the person's words, at most 65536 characters, not empty). Result:
`{ ok: true }`. The words go as a GraphQL variable and never as an argument of a command.

### `review`

Writes a review of a pull request (`addPullRequestReview`). Params: `id` (the `nodeId` that `pull` told),
`verdict` (`comment`, `approve` or `changes`: no other, and never a dismissal) and `body` (an approval may
have none; a comment or a request for changes needs words; at most 65536 characters). Result:
`{ ok: true }`.

### `failure_log`

The part of the log of a failed job that says what went wrong. Params: `repo`, `job` (the id of the
job). Result: `lines` (at most 40, from eight before the first line that says something went wrong; the
runner's time stamps, colours and group marks taken off, a line cut at 240 characters) and `more` (there
is more of the log before or after them). At most 8 MiB of the log is read.

### `diff`

The change of one file of a pull request. Params: `repo`, `number`, `path` (the file's path in the pull
request: it is looked for in GitHub's list of the files, three pages of a hundred at the most, and is never
an argument of a command). Result: `path`, `status` (`added`, `modified`, `removed`, `renamed`...),
`additions`, `deletions`, `previous` (the path it had, where it was renamed), `tooLarge` and `lines`. A
line is `kind` (`hunk`, the `@@` line; `add`; `del`; `ctx`; `note`, the words of `\ No newline at end of
file`), `old` and `new` (the numbers the line had before and has after, where it has them) and `text`
(without the `+` or `-`, cut at 600 characters). GitHub gives no patch for a file it does not diff (too
large, binary), and a patch of more than 3000 lines or 256 KiB is not told: `tooLarge` is `true` and
`lines` is empty. A path that is not in the pull request is a failure (`unavailable`).

### `folder_repo`

The repository of the folder the pen was opened in, where it is one of GitHub's: `gh repo view` there.
Params: none. Result: `repo` (`owner/name`, or `null`).

### `refresh`

Asks `gh` for the lists again, and for `gh` and the person where they were not found. The lists are also
asked for again every five minutes while the page is open. Params: none. Result: `{}`.

### `sign_in`

Opens a pane beside this one that runs `gh auth login`, waits for it to end and looks again. Only in a
pane of bateri: elsewhere `unavailable`, with the words that say why. The arguments are fixed. Params:
none. Result: `{}`.

### `remember_list`

Keeps the list the person looks at, for the next `boot`. Params: `list`, one of the four. Result: `{}`.

### `panel_width`

Keeps how wide the person left what stands beside the list, for the next `boot`. Params: `width`
(1 to 4000, points). Result: `{}`. What is kept is in `$XDG_STATE_HOME/ghpen/prefs.json`
(`~/.local/state/ghpen`), which holds these two and nothing of GitHub's.

## Topic

### `lists`

Told whenever the program holds something new, and at once when the page begins to listen. Listening
begins the program's asking `gh`. The message is `generation` (it goes up with every change: the page
asks `view` again when it does), `link` (`unknown`, `missing`, `signed-out` or `ready`), `signedOut`
(what `gh` said where the person is not signed in, or `null`), `login` (who the person is, or `null`),
`signingIn` (a pane of `sign_in` is open), `paused` (where GitHub asked to wait: `{ until }`, or `null`;
nothing is asked until then, or until `refresh`) and `dots` (`reviews`: a review is asked of the person
directly; `inbox`: a notification is unread).

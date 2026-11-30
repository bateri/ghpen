# The page and the program

The page (`src/view/`) and the program (`src/program/`) talk only through what is written here:
calls the page makes, and a topic it listens to. A change to one starts in this file. The code that
answers is `src/program/api/`; the page's own side is `src/view/parts/`.

**Units.** Time is seconds since the epoch where it is a moment. Members are `camelCase`.

**Errors.** A call that cannot be done answers with an error: `bad-params` (the params are not what
the call takes: a member it does not know, a value out of range; the words say which), `may-have-been-sent`
(a write was made and its answer never came: GitHub may or may not have it; the page says so and the
person looks, nothing is sent again), `gone` (`pull`, `issue` and `discussion` only: GitHub showed the
repository and says the pull request, issue or discussion is not in it; any other reason it cannot be read, a
repository that is not shown, a failed or slow `gh`, no sign-in, is `unavailable`, and the page tells the two
apart: one is not there, the other may be there), `not-found`
(no such call), `internal` (the program failed) and `unavailable` (a pane cannot be made from here:
ghpen is not in a pane of bateri, or `bateri` is not in the `PATH`; or what asked GitHub could not be read: the
words say which). The words of an error are for the person and never hold a login: ghpen holds none.

**GitHub.** Only `gh`, GitHub's own command, talks to GitHub, as the person is signed in to it. ghpen
holds no key and never asks `gh` for one. The program runs `gh` with no shell, its arguments a list, and a
GraphQL body on its stdin. Every question is a read, but for the writes below (`mark_read`, `done`,
`mark_all_read`, `comment`, `review`, `close_issue`, `reopen_issue`, `close_pull`, `reopen_pull`,
`ready_pull`, `merge_pull`, `assign_me`, `unassign_me`, `create_issue`, `thread_add`, `thread_reply`,
`pending_delete`, `thread_resolve`, `file_viewed`, `review_discard`): they are all that ghpen ever writes to
GitHub, they go out through one door (`github/write.rs`), each is sent once and never again by itself,
and a write whose answer was lost (`may-have-been-sent`) is not sent again either. A write that was made
is kept as what the lists are to show of it, and put on every list that comes until GitHub's own says
the same or two minutes have gone (a search of GitHub's is read from an index that is a little behind).

## Calls

### `boot`

What the page needs before it draws, once; and the program starts looking for `gh` and for the person
if it has not begun (listening to the topic `lists` begins it too). Params: none.

Result: `version` (ghpen's), `gh` (`present` or `missing`: whether `gh` is in the `PATH`), `inBateri`
(ghpen runs in a pane of bateri, where a pane can be made), `noPane` (why a pane cannot be made here,
or `null`), `panel` (how wide the person last left what stands beside the list, points, or `null`) and
`list` (the list the person last looked at, or `null`) and `diff` (how the diff of a file was last shown, `unified` or
`split`, or `null`) and `work` (what the last start chose, for the form
of Work on: `agent`, `folder`, `place`, each `null` until one was started) and `new` (what the last issue made
chose, for the form of a new one: `repos`, the repositories it was made in, `owner/name`, the latest first, at
most eight, and `assign`, whether it was assigned to the person, `null` until one was made).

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
`null`), `until` (where GitHub asked to wait: when it is over, a moment; a wait GitHub gave no end for is a minute from when it came, and `null` where none), `groups`, `total` (the rows the list
holds), `matched` (how many the filter keeps), `count` (the number the list's button says: the open
pull requests, what waits for a review, the unread notifications, the issues), `updated` (when the
list last came) and `generation`.

A group is `key` (`mine:needs`, `mine:ready`, `mine:review`, `mine:draft`, `mine:merged`,
`mine:closed`, `reviews:you`, `reviews:teams`, `reviews:reviewed`, `inbox:unread`, `inbox:read`, an
issue's status as `issues:<name>`, and `issues:Closed`: the issues closed in the last 14 days that were
assigned to the person, folded, last), `name`, `count`, `folded` and `rows` (none where it is folded).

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
opened it), `outside` (left out unless the person who wrote it has not written to the project before: a
first-time contributor), `conflicting` (left out unless it cannot be merged as it is, its branch and the
base having changes that meet), `merge` (one sentence: why it cannot be merged yet, or that it can; `Merged`, `Closed without
merging`, `This is a draft`, `This branch has conflicts that must be resolved`, `Blocked: 1 check failing, changes
requested` (what stops it: a check that failed, a change asked for; a check still running is not said
beside them), `Waiting: review required, 1 check running` (what is waited for), `Checking whether it can
merge`, `Behind main: update the branch`, `Ready to merge`) and `tone` (`ok`, `warn` (a conflict), `wait`,
`bad` or `dim`), `checks`, `review`, `files`, `filesTotal`, `additions`, `deletions`, `body`
(Markdown, written by someone else: shown as text; at most 20000 characters, `bodyCut` says it was cut),
`conversation`, `threads` and `resolved`, `codeThreads`, `pending`, `canClose` (the person may close it) and `canReopen` (it is closed, not
merged, and they may open it), `headOid` (the commit its branch is at: `merge_pull` takes it back) and `action`
(left out where the pull request is over): `kind` (`merge` on an open one, `ready` on a draft), `enabled`,
`why` (the words of a hint where it is not enabled: `Merging is blocked`, `This branch has conflicts that must
be resolved`, `This branch is out of date with the base branch`, `GitHub is still checking`, `You may not merge
into this repository`, `This repository merges through a queue: open it on GitHub`, `This repository allows no
way of merging`, `You cannot mark this pull request ready for review`), `methods` (what the repository
merges by, in the order of GitHub's button: `id` (`merge`, `squash`, `rebase`) and `name` (`Create a merge
commit`, `Squash and merge`, `Rebase and merge`)) and `default` (the id GitHub offers first).

`checks` is `failed`, `running`, `passed`, `skipped` (counts) and `rows`: the failed ones, then those still
running, each `name`, `state` (`fail` or `run`), `job` (the id of the job of GitHub Actions, where it is
one), `url` and `says` (what an older status says of itself; it has no log). `review` is `decision`
(`approved`, `changes`, `required`, or left out), `people` (each one's last review: `login`, `state`:
`approved`, `changes`, `commented`, `dismissed`), `waiting` (whom a review is asked of and has not come
from; the person is `you`) and `unresolved` (the conversations on the code that are not resolved). `files` are `path`, `status`,
`additions`, `deletions` and `viewed` (the person marked it viewed on GitHub, and it has not changed since;
at most 100). `conversation` is the comments and the reviews that say something,
oldest first, the last 30 of them: `kind` (`comment` or `review`), `author`, `at`, `state` (a review's verdict),
`body` (at most 4000 characters) and `cut`. `threads` are the conversations on the code that are not resolved
(at most 100 are asked for), each by its first comment: `path`, `line` (left out where it has none), `outdated`
(left out unless the code has changed since), `author`, `at`, `body` and `cut` (as above) and `replies` (how
many answered it; the first comments of all of them together are held to 100000 bytes, and past that a
conversation is told with no words and `cut`) and `id` (the conversation's, what `thread_reply` takes); `resolved` is how many conversations on
the code are resolved. A conversation that has only the person's own comments waiting in their review is in none of
these three, nor in `unresolved`.

`codeThreads` are all the conversations on the lines of the files, resolved or not, for the diff, at most 100 asked
for, and not the ones on a whole file: each `id`, `path`, `side` (`left`, the old file's line, or `right`), `line`
(the last line of it; left out where the code it was on is gone), `startLine` and `startSide` (where it is on a
span of lines), `outdated`, `resolved`, `canReply`, `canResolve`, `canUnresolve` (what the person may do), `total`
(how many comments it has) and `comments` (at most 20, oldest first): `id`, `author`, `at`, `body` (at most 2000
characters, `cut` says it was cut; the words of all the conversations together are held to 200000 bytes as a
message carries them, and a comment that does not fit is left out, so `total` may be more than `comments`), `pending` (it waits in a review not
yet submitted: only the person's own are seen) and `mine`. `pending` is the person's review that is not submitted
yet (started here or on GitHub), left out where there is none: `id` (what `review` and `review_discard` take) and
`count` (how many comments are in it: a review with none is there too).

### `issue`

One issue in full. Params and the first members as `pull`; then `state` (`open` or `closed`), `author`, `created`,
`outside` (as in `pull`), `labels` (`name`, `color`), `assignees`, `status` and `milestone` (left out where there are none), `body`,
`bodyCut`, `conversation`, `subIssues` and `pulls` (the pull requests that close it): each `repo`, `number`,
`title`, `state`. The last two are asked after the rest, and are empty where GitHub does not tell them. Also
`canClose` and `canReopen` (as in `pull`), `reason` (a closed issue's: `completed`, `not-planned` or
`duplicate`) and `assigned` (the person is one of the assignees; the program says it, from the ids).

### `discussion`

One discussion in full, read only. Params as `pull`. Result: `nodeId`, `id`, `repo`, `number`, `title`,
`url`, `author`, `created`, `category`, `answered` (an answer was chosen), `body` and `bodyCut`,
`conversation` (the comments under it, oldest first, at most 30: `author`, `at`, `body`, `cut`).

### `mark_read`

Marks one notification as read on GitHub (`PATCH notifications/threads/{id}`). Params: `thread` (the digits
of the row's `thread`). Result: `{ ok: true }`. The program takes the notification as read at once, in
the Inbox it holds, and tells the new list through the topic (the dot of the tab goes out with the last
unread one). A thread that is not digits is `bad-params`; GitHub not taking it is `unavailable`.

### `done`

Marks one notification done (`DELETE notifications/threads/{id}`): it leaves the Inbox, and GitHub keeps it
in its Done list (ghpen does not bring it back). Params and result as `mark_read`; the row is gone from the
Inbox at once.

### `mark_all_read`

Marks every notification read, up to a moment (`PUT notifications` with `last_read_at`): the ones that came
after it stay unread. Params: `at` (the moment of the Inbox the person sees, seconds since the epoch: the
list's `updated`; not after now). Result: `{ ok: true }`. GitHub does it for all of them, not the 50 the
list draws.

### `comment`

Writes a comment on a pull request or an issue (`addComment`). Params: `id` (the `nodeId` that `pull` or
`issue` told) and `body` (the person's words, at most 65536 characters, not empty). Result:
`{ ok: true }`. The words go as a GraphQL variable and never as an argument of a command.

### `review`

Writes a review of a pull request (`addPullRequestReview`). Params: `id` (the `nodeId` that `pull` told),
`verdict` (`comment`, `approve` or `changes`: no other, and never a dismissal), `body` (an approval may
have none; a comment or a request for changes needs words; at most 65536 characters) and `pending` (the `id` of
the person's pending review, as `pull` told it, where there is one: then that review is sent
(`submitPullRequestReview`) with the verdict and the words, and the words may be none for any verdict, because
the comments in it say something; GitHub refuses a pending review that has nothing in it and no words, and its
words are told). Where `pending` is left out, a review is made and sent at once, and GitHub refuses it where
the person has a pending review it was not told of: the page reads the pull request again. Result:
`{ ok: true }`.

### `thread_add`

Writes a comment on a line, or on a span of lines, of a file of a pull request, in the person's pending review
(`addPullRequestReviewThread`: GitHub starts the review where there is none). Params: `id` (the `nodeId` that
`pull` told), `path` (a file of the pull request), `line` (1 or more, the last line of the span), `side`
(`left`, a line of the old file, or `right`), `startLine` and `startSide` (where the comment is on a span of lines;
both or neither) and `body` (not empty, at most 65536 characters). The path and the words go as GraphQL variables.
Result: `{ ok: true }`. GitHub not taking it (the lines are not in the change) is `unavailable` with its words.

### `thread_reply`

Writes an answer to a conversation on the code, in the person's pending review (`addPullRequestReviewThreadReply`:
GitHub sends an answer at once where the person has no pending review, so one is made first where `review` is left
out: `addPullRequestReview` with no verdict, which holds nothing). Params: `id` (the `nodeId` that `pull` told),
`thread` (a conversation's `id`), `review` (the `pending.id` that `pull` told, where it did) and `body` (as above).
Result: `{ ok: true }`. Where the review was made and the answer was not, the empty pending review stays (`pull`
tells it) and the words are not lost; nothing is sent again by the program.

### `pending_delete`

Takes one comment out of the person's pending review (`deletePullRequestReviewComment`). Params: `id` (the node
id of the pull request, as `pull` told it) and `comment` (a comment's `id`, one that `pull` told as `pending` and
`mine` in that pull request: the program holds those it told, and a comment it did not tell is `bad-params`: this
call never deletes what was sent). What the program holds of a pull request is let go when its review is sent
(`review`) or thrown away (`review_discard`) and a comment is let go when it was taken out, until `pull` tells
again. Result: `{ ok: true }`.

### `review_discard`

Throws away the person's pending review and every comment in it (`deletePullRequestReview`). Params: `review` (the
`pending.id` that `pull` told). Result: `{ ok: true }`. GitHub does not delete a review that was sent.

### `thread_resolve`

Resolves a conversation on the code (`resolveReviewThread`), or opens it again (`unresolveReviewThread`). Params:
`thread` (a conversation's `id`) and `resolved` (`true` resolves, `false` opens it again). Result: `{ ok: true }`.
It is made at once: GitHub has no pending resolving.

### `file_viewed`

Marks a file of a pull request viewed (`markFileAsViewed`), or not (`unmarkFileAsViewed`). Params: `id` (the
`nodeId` that `pull` told), `path` and `viewed` (`true` marks it). Result: `{ ok: true }`.

### `close_issue`, `reopen_issue`, `close_pull`, `reopen_pull`, `ready_pull`

Close an issue (`closeIssue`), open it again (`reopenIssue`), close a pull request (`closePullRequest`), open
it again (`reopenPullRequest`), make a draft ready for review (`markPullRequestReadyForReview`). Params:
`id` (the `nodeId` of the issue or the pull request), `repo` and `number` (where the lists know it by), and
for `close_issue` `reason` (`completed` or `not-planned`: no other; a duplicate names another issue, which
this pen has no place to choose). Result: `{ ok: true }`. The row is where the answer puts it at once: a
closed issue in the group Closed of My issues, a closed pull request in Closed, a draft made ready in In
review; a reopened one back among the open. GitHub not taking it (the person may not) is `unavailable`
with its words.

### `merge_pull`

Merges a pull request (`mergePullRequest`). Params: `id`, `repo`, `number` (as above), `method` (`merge`,
`squash` or `rebase`: one of the `methods` of `pull`'s `action`) and `head` (`headOid` of what the person
looked at: GitHub does not merge where the branch has a commit that came after it, and says so).
Result: `{ ok: true }`. The row moves to Merged at once. The branch is deleted or not by the repository's
own setting.

### `assign_me`, `unassign_me`

Put the person themselves on an issue (`addAssigneesToAssignable`) and take them off it
(`removeAssigneesFromAssignable`). The page names no one else: the person's id is the program's. Params:
`id`, `repo`, `number`, and for `assign_me` `title`, `url` and `closed` (default `false`; to show the issue in My issues
at once, in its Closed group where it is closed).
Result: `{ ok: true }`. An issue the person is taken off leaves My issues.

### `new_options`, `create_issue`

A new issue. `new_options` tells the form what a repository says of itself (two questions of GitHub: the
repository and whether the person may open an issue there; the second is optional, and a repository that
does not say it leaves the choice to GitHub's answer to the write). Params: `repo` (`owner/name`). Result:
`repo`, `id` (GitHub's id of the repository, which `create_issue` is told), `whyNot` (why no issue can be made
there: the repository is archived, has issues turned off, or the person may not; or `null`) and `templates`
(the repository's Markdown issue templates: `name`, `title` (what the title begins with), `about`, `body`).
A repository that is not there, or that the person cannot see, is `unavailable` with GitHub's words.

`create_issue` makes the issue (`createIssue`), once. Params: `repo`, `repoId` (`id` of `new_options`), `title`
(one line, up to 256 characters), `body` (what the person wrote; may be empty), `assign` (whether the person
themselves is put on it: the program names them, the page does not), `template` (the name of one of the
templates: GitHub gives the labels and assignees it has; the page fills the title and the body) and `parent`
(the `nodeId` of the issue it is to be under: the repository is the parent's). Result: `id`, `repo`, `number`,
`title`, `url` of the issue made. Where it was assigned, it is in My issues at once (as every write is shown, see
above). GitHub not taking it is `unavailable` with its words; the title, the words and the choices stay in the
form, and Create sends the same draft again. Where the answer was lost the program does not send it again but
looks: GitHub is asked for the issues the person opened in the repository since a little before it was sent.
Where one has the title it was made (the result is as above); where none has it, it was not, and the call is
`unavailable` (Create can be pressed again); where the look fails too the call is `may-have-been-sent` and the
words stay (a title that another issue of the same person and the same minute shares is taken for it: the
person looks).

### `work_options`

What can be chosen to start an agent, asked once for each form of Work on. Params: none. Result: `agents`
(the ones installed, in the order the form lists them: `id` (`claude`, `codex`, `cursor`) and `name`),
`unavailable` (why nothing can be started here, or `null`: ghpen is not in a pane of bateri, `bateri` is
not in the `PATH`, or no agent is installed) and `folder`: `name` (the folder ghpen began in) and `repo`
(the repository of GitHub's that folder is, `owner/name`, or `null`).

### `work_start`

Hands a pull request or an issue to an agent in a new pane of bateri. Params: `repo`, `number`, `kind`
(`pull` or `issue`), `agent` (`claude`, `codex` or `cursor`), `folder` (`here`: the folder ghpen is in, which
has to be the repository of the work; or `worktree`: the agent makes a worktree, as the project's own rules
say), `place` (`split`: a pane to the right of this one; or `tab`), `task` (a pull request only: `fix-checks`,
`conflicts`, `comments`, `review` or `continue`) and `prompt` (what the person wrote for the agent, at most
4000 characters, no control character but the end of a line and the tab). Result: `pane` (the id bateri
gave) and `context` (the file the agent was told to read).

The program asks GitHub, as reads, for the pull request or the issue, the conversations that are not
resolved and the lines of up to three failed checks; writes them to a file in
`$XDG_STATE_HOME/ghpen/work/<time>-<repo>-<number>/context.md` (the folder `0700`, the file `0600`, put away
after 14 days), framed as written by other people; and makes the pane running the agent with a prompt that
is ghpen's own sentences: the place of the file, the task, `gh pr checkout n -R repo`, the worktree rule and,
last, after a line that says whose they are, the person's own words. Nothing of what others wrote on
GitHub is in a command line (not even the title): Claude's session is named by the reference,
`--name=acme/api#231`; no flag lets the agent past its questions. A pull request of another repository than the folder's is worked on in a new
worktree: the prompt says to look for the repository beside the folder, or to take it with `gh repo clone`.
Errors: `unavailable` where nothing can be started (the words of `work_options`, or bateri's own where it
said no, or where GitHub did not answer). What was chosen is kept in `prefs.json`; the same call twice
starts two agents (the page does not press it twice).

### `go_to_agent`

Takes the keyboard to the pane of the agent at work on a pull request or an issue. Params: `id`
(`owner/name#number`). Result: `{}`. Errors: `unavailable` where no agent is at work on it, or bateri said
why not (it moves the keyboard only from the pane the person types in).

### `failure_log`

The part of the log of a failed job that says what went wrong. Params: `repo`, `job` (the id of the
job). Result: `lines` (at most 40, from eight before the first line that says something went wrong; the
runner's time stamps, colours and group marks taken off, a line cut at 240 characters) and `more` (there
is more of the log before or after them). At most 8 MiB of the log is read.

### `diff`

The change of one file of a pull request. Params: `repo`, `number`, `path` (the file's path in the pull
request: it is looked for in GitHub's list of the files, three pages of a hundred at the most, and is never
an argument of a command). Result: `path`, `status` (`added`, `modified`, `removed`, `renamed`, and the like),
`additions`, `deletions`, `previous` (the path it had, where it was renamed), `tooLarge` and `lines`. A
line is `kind` (`hunk`, the `@@` line; `add`; `del`; `ctx`; `note`, the words of `\ No newline at end of
file`), `old` and `new` (the numbers the line had before and has after, where it has them) and `text`
(without the `+` or `-`, cut at 600 characters). GitHub gives no patch for a file it does not diff (too
large, binary), and a patch of more than 3000 lines or 256 KiB is not told: `tooLarge` is `true` and
`lines` is empty. A path that is not in the pull request is a failure (`unavailable`).

`pairs` is the lines in two columns, for the view of two sides: a row each, `[left, right]`, each the place of a
line in `lines` counted from 1 (the left is a line that was before the change, the right one that is after it) or
`0` where that side has no line in the row. A line that did not change and a hunk's head stand on both sides of
one row; a run of lines taken away and added after them is in rows of its own, the lines that are alike side by
side (a line that was changed is one row) and the others one to one from the top of what lies between, the side
with fewer lines left with `0`. Each side keeps the order of its lines, and every line is in one row. A run
whose lines taken away times lines added is more than 4096 is paired one to one from its top. `pairs` is empty
where `lines` is.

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

### `remember_diff`

Keeps how the diff of a file is shown, for every pull request and the next `boot`. Params: `diff`, `unified` or
`split`. Result: `{}`.

### `panel_width`

Keeps how wide the person left what stands beside the list, for the next `boot`. Params: `width`
(1 to 4000, points). Result: `{}`. What is kept is in `$XDG_STATE_HOME/ghpen/prefs.json`
(`~/.local/state/ghpen`), which holds these and nothing of GitHub's.

## What the page leaves for itself

A page that starts again (the terminal was updated, or the pane moved to another computer) begins with
nothing, and the program is the same one. The page leaves one value with the program's library
(`pencere.keep`, which the library answers itself and never asks of the program; `pencere.kept` is the
page asking for it back, once, when it opens), and puts back what it needs from it. The program does not see
either call and does not read the value: it holds the last that was left, for as long as it runs, and a value
over a megabyte is refused (`message-too-long`) and the one before stays. `src/view/parts/memory.lua` makes it
and puts it back; the helper that makes the calls is `src/view/lib/kept.lua`.

The value is one table, each member left out where there is nothing to say: `filter` (the words of the filter),
`folds` (`[key, folded]` pairs, the groups the person opened or folded), `search` (`kind`, `query`, `title`,
`back`: the search on GitHub that is shown, and the list it came from), `cursor` (the key of the line the cursor
is on), `open` (`kind`, `id`, `repo`, `number`, `title`, `state`: the pull request, issue or discussion that is
open, as it can be asked for again), `diff` (`path`, `side`, `line`: the file of its diff and the line the caret
is on), `field` (`path`, `line`, `side`, `start`, `start_side`: the comment begun under a line), `drafts`
(`[slot, words]` pairs: the comment, review and form editors) and `words` (`[slot, words]` pairs: the fields of
the diff). Which list is shown, what the lists hold and what a pull request holds are not in it: the program
answers those (`boot`, `lists`, `pull`) as it does for a page that opens the first time.

What is put back is read, not done: nothing is sent again, and what asks a person (the palette, a question, a
dialog, the review, Work on and new issue forms) is not put back, though the words of the forms are, with
their editors. Each member is checked before it is used, and one that is not what it should be is left out
alone. A pull request that is `gone` is not shown as a failure and the list stays as it is; a failure of
another kind is shown as it is for anything opened, and the place stays. Words that are on their way to GitHub
(`comment`, `review`, `thread_add`, `thread_reply`, `create_issue`, `work_start`) are not left: GitHub may have
them by the time the page is back. After a page failed and the program showed it again (`pencere.kept` says
`failed`), the words are put back and the places are not (what failed may be what was kept), and the next value
left has none.

## Topic

### `lists`

Told whenever the program holds something new, and at once when the page begins to listen. Listening
begins the program's asking `gh`. The message is `generation` (it goes up with every change: the page
asks `view` again when it does), `link` (`unknown`, `missing`, `signed-out` or `ready`), `signedOut`
(what `gh` said where the person is not signed in, or `null`), `login` (who the person is, or `null`),
`signingIn` (a pane of `sign_in` is open), `paused` (where GitHub asked to wait: `{ until }`, a moment, or `null`;
nothing is asked until then, when the lists are asked for again, or until `refresh`) and `dots` (`reviews`: a review is asked of the person
directly; `inbox`: a notification is unread) and `working` (the agents at work, by the reference of what they
work on, `owner/name#number`: `agent` (`Claude`, `Codex`, `Cursor`) and `idle` (it has written nothing for
10 seconds: it is done, or it waits for the person: which of them cannot be told)).

`finished` is the checks of the person's pull requests that ended while they were seen running: `seq` (how
many ended since the program began; it only goes up) and `items` (the last five, oldest first): `repo`, `number`,
`title`, `result` (`pass`, or `fail` where at least one check failed) and `failed` (how many). The page says
what is new by `seq`: the first topic it is told only sets where it is, so what ended before it looked is not
news. `refreshing` is true while the lists the person has (My pull requests, Reviews, My issues) are asked for
again; the notifications, asked every minute for the dot of their tab, are not of it.

While some of the person's open pull requests have checks running, the program asks GitHub for those pull
requests alone every 30 seconds (one search, `MyOpen`; `GHPEN_CHECKS_EVERY`, in seconds, from 1 to 300, says
another time: `make demo` sets it to 4): where it finds the same pull requests it changes their checks in
what it holds, and where one came or went it asks for the whole list. The notifications are asked every 60
seconds, GitHub's least wait between two askings (`X-Poll-Interval`; `gh api` shows the header only with a
flag the pen does not use). None of this is asked while GitHub has asked to wait (`paused`).

The agents are found in the panes of bateri, when ghpen is in one: a pane that runs an agent and is named for
a pull request or an issue is an agent at work on it, whoever started it; of two on one, the one started
last. The panes are looked at every 3 seconds, and the page is told only where something changed.

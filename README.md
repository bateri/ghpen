# ghpen

Your GitHub pull requests, reviews, notifications and issues in a terminal pane.

<img src="docs/prs-list.png" width="720" alt="ghpen: your pull requests, grouped by what each needs">

- **Grouped by what each needs from you:** a failing check, requested changes, a conflict.
- **Review in the diff:** comment on lines, answer and resolve conversations, and send it all as one review. One column or two sides.
- **Finish the work:** close, merge, mark ready for review, assign yourself, open issues and sub-issues.
- **Hand it to an agent:** `W` starts Claude, Codex or Cursor on a pull request or an issue in a new pane.

<img src="docs/diff-thread.png" width="720" alt="a conversation under its line in the diff">

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/bateri/ghpen/main/install.sh | sh
```

ghpen talks to GitHub through [`gh`](https://cli.github.com) and uses the account it is signed in to.
It draws its interface in [bateri](https://github.com/bateri/bateri), Ghostty or kitty; elsewhere
`ghpen --text` prints the lists.

## Keys

| Key | |
|---|---|
| `1` to `4` | My pull requests, Reviews, Inbox, My issues |
| `Enter` | Open beside the list |
| `D` | The diff, `S` for two sides |
| `V` | Review |
| `X`, `M` | Close, merge |
| `W` | Work on it with an agent |
| `?` | Every key |

## Build

```sh
make install   # into ~/.local/bin
make check     # formatting, lints, tests
make demo      # over a stand-in gh with made-up pull requests
```

GPL-3.0-or-later

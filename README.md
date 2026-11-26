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
pane offers to do it beside itself in bateri).

- `1` to `4` (or `g`): My pull requests, Reviews, Inbox, My issues.
- Up and Down (or `j` and `k`) move; Left and Right fold and open a group; Enter opens the row on GitHub.
- `/` filters the list; Esc clears it.
- Cmd+R asks GitHub again (it also asks every five minutes); Cmd+K finds a command; `?` shows every key.

Over `ssh`, run it on the server: `gh` is the server's.

## Build

With Rust and `gh`:

```sh
make install                     # builds it and puts it in ~/.local/bin
make install INSTALL_DIR=~/bin   # or in another folder
make check                       # the gate: formatting, lints, tests
make demo                        # a pane over a stand-in gh with made-up pull requests
```

ghpen is licensed under GPL-3.0-or-later.

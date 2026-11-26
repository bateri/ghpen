# The command line

`ghpen` with no arguments opens the client in the pane. The rest answer in the terminal and end. They read:
ghpen's command line writes nothing to GitHub (GitHub's own command line is `gh`, and an agent started from
ghpen writes with `gh`). They need `gh` signed in (`gh auth login`); where it is not, they say so on stderr
and end with status 2.

```
ghpen                        open it in this pane
ghpen --text                 print the lists as text and end, in any terminal
ghpen list [--reviews|--issues] [--json]
                             print a list, each line with the agent at work on it
ghpen agent owner/repo#n     go to the pane of the agent at work on it
ghpen --version              say the version
ghpen help                   say these
```

## `ghpen list`

My pull requests in their groups, as the pane shows them (Needs you, Ready to merge, In review, Draft,
Merged, Closed); `--reviews` the pull requests that wait for the person's review (Waiting for you, Your
teams, Reviewed); `--issues` the issues assigned to the person. Each line is the reference, the title, how
its checks stand (`ok`, `x 2` for two failed, `..` while they run), the word the pane shows (`Conflicts`,
`Changes`, `Approved`, `Waiting`), the day it changed and, where an agent is at work on it, which:

```
My pull requests
  Needs you (3)
    acme/api#231       Add per-key rate limits to the public API  x 1 Changes Nov 9  [Claude, at work]
    acme/web#96        Move the settings page to the new router  ok Conflicts Nov 8
```

`--json` prints one object, for a script: `list` (`mine`, `reviews` or `issues`), `login` and `rows`. Each
row is `group`, `kind` (`pull` or `issue`), `repo`, `number`, `title`, `url`, `state` (`open`, `draft`,
`merged`, `closed`), `updated` (GitHub's time) and `agent` (`{ "name": "Claude", "idle": false }`, or
`null`); a pull request also has `author`, and, where it has them, `checks` (`pass`, `fail`, `running`),
`failed` (how many) and `word`.

The agents are looked for in the panes of bateri, and only where ghpen is run in one (`bateri ls` is asked
then). Elsewhere every `agent` is `null`.

## `ghpen agent`

Takes the keyboard to the pane of the agent at work on a pull request or an issue, named as
`owner/repo#number`. Status 0 where it went; 1 where no agent is at work on it, or bateri did not go (it
moves the keyboard only from the pane the person types in); 2 where the argument is not a reference.

## Status

0 it did what was asked; 1 GitHub did not answer, or there is no agent; 2 the command is not one, `gh` is
missing or not signed in.

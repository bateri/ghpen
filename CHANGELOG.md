# Changelog

## [Unreleased]

### Added

- **Your pull requests in a pane.** My pull requests in groups by what each needs: Needs you (a failing
  check, requested changes or a conflict), Ready to merge, In review and Draft, with Merged and Closed
  (the last 14 days) folded. Each row says its checks and, in a word, why it is where it is. The
  Reviews, Inbox and My issues lists are one key away (`2`, `3`, `4`), and `/` filters the list.
- **It asks GitHub through `gh`.** Whatever `gh` is signed in to is what ghpen shows; ghpen holds no
  key. Without `gh`, or without an account, the pane says what to do, and where this is a bateri pane
  it signs in beside itself.
- **`ghpen --text`** prints the lists in a terminal that shows no views.

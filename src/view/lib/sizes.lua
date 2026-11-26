-- Sizes in points, from the design (mockup/variants/ghpen.js, which takes linearpen's sizes.lua): a row
-- of the list, the head of a group, the head of the page and the line of keys under it.

local SIZE = {
	-- A row of the list, and the head of a group (with the four points above it).
	row = 34,
	group = 34,
	group_gap = 4,
	-- The room around the rows and the head's own padding.
	pad = 16,
	head_top = 13,
	-- The room Work on has at the start of the top row of a pull request, where it is not: Review stands
	-- where it will stand when it comes.
	work_slot = 104,
	-- The room of "99 pending comments" in the head of a pull request (the number is the only thing that
	-- changes in it).
	pending = 140,
	-- The files of a pull request in a column at the left of its diff.
	files = 248,
	-- The width of New issue's button at the end of the head (its words, a space and its key).
	new_button = 128,
	-- The labels of the form of a new issue.
	new_label = 96,
	-- The dialog of Merge pull request: its actions (the methods, and Cancel) are on one line.
	merge_dialog = 636,
	head_bottom = 9,
	-- The height of a field and of a button, and of a smaller one.
	control = 28,
	small_control = 24,
	bar_control = 18,
	-- The sizes of words.
	body = 14,
	small = 13,
	tiny = 12,
	-- The fixed slots of a row (a column of a table: nothing moves as the rows change): the shape of
	-- the pull request, the repository by its shortest name, the number, the agent's mark (the whole of
	-- it where the list is wide, a dot's room where it is narrow), the checks, the word that says why it
	-- is in its group (the author's name, in Reviews), the date.
	shape = 14,
	repo = 64,
	number = 44,
	agent = 120,
	narrow_agent = 16,
	checks = 34,
	word = 74,
	author = 72,
	reason = 132,
	labels = 128,
	date = 52,
	narrow_repo = 48,
	-- The list's room from which a row has its date: the orange band and 80 by 24 drop it.
	dated = 700,
	-- The list's room from which an issue has its labels.
	labelled = 860,
	-- The filter's width, and its width where the head has the tabs and little room besides.
	filter = 200,
	tab_filter = 160,
	-- What stands beside the list: at least as wide as its four buttons over a pull request (Work on,
	-- Review, Open on GitHub, Close) are whole, and, until the person sizes it, a part of the page up
	-- to the most. The person sizes it by its edge or with the keys.
	side_least = 460,
	side_most = 520,
	side_share = 0.44,
	side_step = 40,
	stacked = 440,
	-- The edge between the list and what stands beside it, the kit's split's (its `GRIP`), and how far
	-- its arrow keys move it while it has the keyboard (the kit's `STEP`).
	edge = 7,
	edge_step = 16,
	-- The tabs of a wide head: the four lists and More. The room they need beside the filter, at the
	-- narrowest (the filter at 160).
	tabbed_least = 743,
	-- Of the 80 columns of a pane: a page this short drops what it can.
	short = 440,
}

-- The page's width from which a pull request (or a form) stands beside the list: the least of it, the
-- edge and the list at its least. Below it, it has the pane.
SIZE.beside = SIZE.side_least + SIZE.edge + SIZE.stacked

-- The page's width from which the head has the tabs: what stands beside the list at its least, and a
-- list whose head holds the four tabs, More and the filter at its narrowest.
SIZE.tabs_from = SIZE.side_least + SIZE.edge + SIZE.tabbed_least

return SIZE

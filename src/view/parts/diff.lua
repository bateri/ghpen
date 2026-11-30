-- The change of one file of a pull request. It has the whole pane (the list and its head are not on the
-- page, Esc goes back to the pull request): the row of the pull request, the files of it in a column
-- where the page is wide, the row of the file, and under it a read-only editor whose document is the lines
-- of the diff as they are in the file (no `+` or `-`, no numbers: what is selected and copied is code). The
-- numbers of the lines before and after and the mark of what was added or taken away are text the editor
-- draws before each line and does not know (a widget); the ground of the lines added and taken away is the
-- editor's own (`line =` decorations); the colours of the language come from the kit's `@pencere/syntax`.
-- What is said on the lines (the conversations, the field of a comment) stands under them, in the editor's
-- zones (`talk.lua`); a plus in the gutter, or Enter, begins a comment.

local kit = require("../lib/kit")
local commands = require("./commands")
local languages = require("@pencere/languages")
local Syntax = require("@pencere/syntax")
local terminal = require("@pencere/terminal")
local icons = require("./icons")
local talk = require("./talk")
local feel = require("./feel")

local b, u, S, SIZE, act = kit.b, kit.u, kit.S, kit.SIZE, kit.act

local diff = {}

-- The editor of the one column, and the two of the two sides: what was before the change at the left, what
-- is after it at the right.
local EDITOR = "diff"
local LEFT, RIGHT = "diff-left", "diff-right"
diff.EDITOR = EDITOR

-- Whether `name` is an editor of the diff.
function diff.owns(name)
	return name == EDITOR or name == LEFT or name == RIGHT
end

-- What of the editor's room goes to a line's numbers and mark, in characters: five for each number and the
-- space after it (a file that is all new or all gone has one), the mark and the spaces between (a no-break
-- space is as wide as the others and is not cut off the end of a text).
local SPACE = "\u{00A0}"
local NUMBER = 5
-- The gutter's two columns: the bar of a change, and the plus a comment begins at.
local CHANGE = "change"
local PLUS = "plus"
local PLUS_WIDTH = 18
local BAR_WIDTH = 5
-- How wide a character of the editor's text is, points, as nearly as it is said: what a box under a line
-- keeps at its start (the gutter and the numbers), so that it stands under the code.
local CHAR = 8.4
-- Each side of the two is at least this wide, points; the space between the lines of a hatched gap, and the most
-- rows one gap is made of (a taller one is cut in more).
local SIDE_LEAST = 400
local HATCH_STEP = 9
local GAP_ROWS = 150
-- The name of the place of the first character of the text: its box is as tall as a row.
local ROW = "row"

-- The state: the file that is open, what was read of each (`kept`, by pull request and path: a file the
-- person has been to is not asked for again), and the editor's language.
local D = {
	open = nil,
	kept = {},
	-- The editors that were in the last frame drawn; the languages' colours of each; what each told of its
	-- viewport.
	mounted = {},
	syntaxes = {},
	viewports = {},
	-- The text of the file is in the editor (it said so), by editor; what the editor that has the person's
	-- selection holds of it, and which editor that is.
	ready = {},
	selection = nil,
	active = nil,
	-- How the diff is shown, as the person chose (`unified` or `split`; nil until the program says).
	mode = nil,
	-- How tall a row of the editor is, as its first character's box says.
	row = nil,
	row_sent = nil,
	-- Of the two sides: where each was last scrolled to, and the places each was sent to (what it tells of
	-- going there is its echo, and is not the person's).
	at = {},
	asked = { [LEFT] = {}, [RIGHT] = {} },
	-- What stands in the zones of each side, in the frame drawn last.
	items = { left = {}, right = {} },
	-- Files marked viewed or not that GitHub has not said so of yet, by path.
	viewing = {},
	-- The file and the line the diff was left from to write the review (Cancel comes back to them).
	parked = nil,
	-- Where to put the caret once the file is in the editor.
	place = nil,
	-- The zones of the frame drawn last.
	zones = {},
}
diff.state = D

local function key_of(open, file)
	return open.repo .. "#" .. open.number .. ":" .. file.path
end

-- --- What is read of a file ----------------------------------------------------------------------

-- The text of the document, and the decorations of it: a ground for the lines added and taken away
-- (a run of them is one range), the numbers and the mark before each line, the dim words of a hunk's head.
-- Also where each line starts and what it is (`starts`, `rows`), and which line of the document each number
-- is (`by_new` of the lines that are there after the change, `by_old` of those that were before): a
-- conversation stands under the line its number says. `file.status` says whether the file is new or gone,
-- and then it has one column of numbers.
local function build(file, opts)
	opts = opts or {}
	local list = opts.lines or file.lines
	local texts = {}
	local grounds, looks, widgets = {}, {}, {}
	local starts, rows, by_new, by_old = {}, {}, {}, {}
	local at = 1
	local run = nil
	local one = file.status == "added" or file.status == "removed"
	local show_old, show_new
	if opts.numbers == "old" then
		show_old, show_new = true, false
	elseif opts.numbers == "new" then
		show_old, show_new = false, true
	else
		show_old, show_new = not one or file.status == "removed", not one or file.status == "added"
	end
	local function end_run()
		if run ~= nil then
			grounds[#grounds + 1] = run
			run = nil
		end
	end
	for _, line in list do
		local text = line.text
		local from, to = at, at + #text
		texts[#texts + 1] = text
		starts[#texts] = from
		rows[#texts] = { kind = line.kind, old = line.old, new = line.new }
		if line.new ~= nil then
			by_new[line.new] = #texts
		end
		if line.old ~= nil then
			by_old[line.old] = #texts
		end
		local kind = line.kind
		if kind == "add" or kind == "del" then
			local ground = kind == "add" and kit.change_ground("added", 0.1) or kit.change_ground("removed", 0.1)
			if run ~= nil and run.kind == kind then
				run.to = to
			else
				end_run()
				run = { kind = kind, from = from, to = to, line = ground }
			end
		else
			end_run()
			if kind == "hunk" then
				grounds[#grounds + 1] = { from = from, to = to, line = b.alpha("foreground", 0.04) }
				looks[#looks + 1] = { from = from, to = to, color = "dim" }
			elseif kind == "note" then
				looks[#looks + 1] = { from = from, to = to, color = "dim", italic = true }
			end
		end
		local before = line.old ~= nil and tostring(line.old) or ""
		local after = line.new ~= nil and tostring(line.new) or ""
		local mark = kind == "add" and "+" or kind == "del" and "\u{2212}" or SPACE
		local ink = kind == "add" and "success" or kind == "del" and "error" or "dim"
		local pieces = {}
		if show_old then
			pieces[#pieces + 1] = { string.rep(SPACE, NUMBER - #before) .. before .. SPACE, color = "dim" }
		end
		if show_new then
			pieces[#pieces + 1] = { string.rep(SPACE, NUMBER - #after) .. after .. SPACE, color = "dim" }
		end
		pieces[#pieces + 1] = { mark .. SPACE, color = ink }
		widgets[#widgets + 1] = {
			from = from,
			to = from,
			side = "before",
			-- (No ground of its own: the line's, added or taken away, is what the numbers stand on.)
			background = b.alpha("background", 0),
			widget = pieces,
		}
		at = to + 1
	end
	local last = list[#list]
	if run ~= nil and last ~= nil and last.text == "" then
		-- An empty line added or taken away at the very end: a range that ends where a line starts stops at
		-- the line before, so the document ends with one more line (empty, unmarked) for the range to end at.
		texts[#texts + 1] = ""
		run.to = at
	end
	end_run()
	-- A bar in `success` or `error` at the start of each run added or taken away, beside the pale ground
	-- (textpen's gutter: the text and the marks of a change are the theme's, its ground alone is pulled).
	local bars = {}
	for _, ground in grounds do
		if ground.kind == "add" or ground.kind == "del" then
			local ink = ground.kind == "add" and "success" or "error"
			bars[#bars + 1] = { from = ground.from, to = ground.to, gutter = ink, column = CHANGE, shape = "bar" }
		end
		ground.kind = nil
	end
	return {
		text = table.concat(texts, "\n"),
		grounds = grounds,
		looks = looks,
		widgets = widgets,
		bars = bars,
		starts = starts,
		rows = rows,
		by_new = by_new,
		by_old = by_old,
		-- What stands before the code, in characters, for the boxes under the lines.
		chars = ((show_old and 1 or 0) + (show_new and 1 or 0)) * (NUMBER + 1) + 2,
	}
end

-- The decorations of the layer `diff`, against the text as the editor has it (`version`).
local function decorations(built, version)
	local all = {}
	for _, item in built.grounds do
		all[#all + 1] = item
	end
	for _, item in built.looks do
		all[#all + 1] = item
	end
	for _, item in built.widgets do
		all[#all + 1] = item
	end
	for _, item in built.bars do
		all[#all + 1] = item
	end
	if #built.text > 0 then
		all[#all + 1] = { from = 1, to = 2, anchor = ROW }
	end
	return { decorate = "diff", version = version, from = 1, to = #built.text + 1, decorations = all }
end

-- The files of the pull request as GitHub last told them (whether each is viewed changes), else as the diff
-- was opened with.
local function files_now(open)
	local detail = act.panel_detail ~= nil and act.panel_detail() or nil
	if detail ~= nil and detail.files ~= nil and #detail.files >= #open.files then
		return detail.files
	end
	return open.files
end

local function current()
	local open = D.open
	if open == nil then
		return nil, nil, nil
	end
	local file = open.files[open.index]
	return open, file, D.kept[key_of(open, file)]
end

-- What GitHub told of `path`: whether the person marked it viewed.
local function told_viewed(open, path)
	for _, file in files_now(open) do
		if file.path == path then
			return file.viewed == true
		end
	end
	return false
end

-- Whether the person has marked `path` viewed: what is being written (until GitHub tells another thing than
-- it did when the mark was made), else what GitHub told.
local function viewed_of(open, path)
	local told = told_viewed(open, path)
	local saying = D.viewing[path]
	if saying ~= nil and saying.was ~= told then
		D.viewing[path] = nil
		saying = nil
	end
	if saying ~= nil then
		return saying.want
	end
	return told
end

local function detail_now()
	return act.panel_detail ~= nil and act.panel_detail() or nil
end

-- How the diff is shown as the person chose it: kept by the program for every pull request.
local function mode()
	if D.mode == nil then
		D.mode = S.boot ~= nil and S.boot.diff == "split" and "split" or "unified"
	end
	return D.mode
end

-- Whether a side is wide enough for the code: the page, less the column of the files (which is counted
-- where the page has none, so that the choice does not come and go with it), in two.
local function fits()
	return S.width - SIZE.files >= 2 * SIDE_LEAST
end

-- Why the file cannot be shown in two sides, in the words of the tip of the choice; nil where it can (or the
-- lines are not read yet).
local function one_side_why(file, entry)
	if not fits() then
		return "The pane is too narrow for two sides"
	end
	if entry == nil or entry.state ~= "ready" or file == nil then
		return nil
	end
	local name = string.match(file.path, "([^/]+)$") or file.path
	local status = entry.file ~= nil and entry.file.status or file.status
	if status == "added" then
		return name .. " is new: it has one side"
	elseif status == "removed" then
		return name .. " is gone: it has one side"
	elseif entry.file == nil or entry.file.tooLarge == true or entry.file.pairs == nil or #entry.file.pairs == 0 then
		return "There are no lines to put side by side"
	end
	return nil
end

-- The two sides of the file, made of what the program said of how the lines stand in rows (`pairs`): the lines
-- of each side as a document of its own, which row each is in, and where the conversations are by row.
local function split_of(entry)
	if entry.split ~= nil then
		return entry.split
	end
	local lines = entry.file.lines
	local left, right = {}, {}
	for _, pair in entry.file.pairs do
		if pair[1] ~= 0 then
			left[#left + 1] = lines[pair[1]]
		end
		if pair[2] ~= 0 then
			right[#right + 1] = lines[pair[2]]
		end
	end
	local split = {
		left = build(entry.file, { lines = left, numbers = "old" }),
		right = build(entry.file, { lines = right, numbers = "new" }),
		doc_of_row = { left = {}, right = {} },
		row_of_doc = { left = {}, right = {} },
		map = { by_new = {}, by_old = {} },
		rows = #entry.file.pairs,
	}
	local at = { left = 0, right = 0 }
	for row, pair in entry.file.pairs do
		for place, which in { "left", "right" } do
			local index = pair[place]
			if index ~= 0 then
				at[which] += 1
				split.doc_of_row[which][row] = at[which]
				split.row_of_doc[which][at[which]] = row
				local number = which == "left" and lines[index].old or lines[index].new
				if number ~= nil then
					split.map[which == "left" and "by_old" or "by_new"][number] = row
				end
			end
		end
	end
	entry.split = split
	return split
end

-- The editors the file is shown in, in the order they stand in, each `{ name, built, which }` (`which` is the
-- side its lines are of: `both` in the one column).
local function layout_of(file, entry)
	if entry == nil or entry.state ~= "ready" or entry.built == nil then
		return {}
	end
	if mode() == "split" and one_side_why(file, entry) == nil then
		local split = split_of(entry)
		return {
			{ name = LEFT, built = split.left, which = "left" },
			{ name = RIGHT, built = split.right, which = "right" },
		}
	end
	return { { name = EDITOR, built = entry.built, which = "both" } }
end

local function item_named(file, entry, name)
	for _, one in layout_of(file, entry) do
		if one.name == name then
			return one
		end
	end
	return nil
end

-- What the boxes under the lines are given: what the program told, the file's path and how its lines stand
-- (where the numbers of the lines are, by line of the document, or by row in two sides).
local function context()
	local open, file, entry = current()
	if open == nil or entry == nil or entry.built == nil then
		return nil
	end
	local items = layout_of(file, entry)
	local built = #items == 2 and split_of(entry).map or entry.built
	return { detail = detail_now(), path = file.path, built = built, file = file, entry = entry, items = items }
end

-- The editor the keyboard goes back to: the one the person last had a caret in, else the one at the right.
local function code_name()
	if D.active ~= nil and D.mounted[D.active] then
		return D.active
	elseif D.mounted[RIGHT] then
		return RIGHT
	end
	return EDITOR
end

-- The keyboard is the code's: an editor has it.
local function to_code()
	return u:focus(u:field(code_name()))
end
diff.to_code = to_code

-- --- The language ----------------------------------------------------------------------------------

local function end_syntax(name)
	local syntax = D.syntaxes[name]
	if syntax ~= nil then
		kit.syntaxes[name] = nil
		D.syntaxes[name] = nil
		local ends = syntax:close()
		if #ends > 0 then
			kit.gather({ editor = { [name] = ends } })
		end
	end
end

local function end_syntaxes()
	for _, name in { EDITOR, LEFT, RIGHT } do
		end_syntax(name)
	end
end

-- The editor `name`'s language for the file at `path`, as its name says one.
local function begin_syntax(name, path)
	end_syntax(name)
	local description = languages.detect(path)
	local language = description ~= nil and languages.load(description) or nil
	if language == nil or language.syntax == nil then
		return
	end
	local syntax = Syntax.new(language.syntax, name, { step = 4096, margin = 60, tab_width = 4 })
	D.syntaxes[name] = syntax
	kit.syntaxes[name] = syntax
	if D.viewports[name] ~= nil then
		syntax:handle(D.viewports[name])
	end
end

-- --- Reading a file --------------------------------------------------------------------------------

-- Puts the lines of the file that is open in the editor `name`, which is on the page. The reply.
local function load_editor(name)
	local open, file, entry = current()
	local one = item_named(file, entry, name)
	if one == nil then
		return nil
	end
	D.ready[name] = false
	D.selection = nil
	talk.forget()
	-- (What the editor showed of the file before is not what the language is to be told of: its viewport
	-- comes again with the lines.)
	D.viewports[name] = nil
	begin_syntax(name, file.path)
	local reply = { redraw = true, editor = { [name] = { load = one.built.text } } }
	-- (The keyboard stays in the conversation the diff was opened to, where it was; it is the code's at the
	-- right, where the lines are that are after the change.)
	if one.which ~= "left" and talk.focused() == nil then
		return b.merge(reply, to_code())
	end
	return reply
end

-- The lines of the file are given to the editors that are on the page (the others take them when they are).
local function load_current()
	local _, file, entry = current()
	local reply = nil
	for _, one in layout_of(file, entry) do
		if D.mounted[one.name] then
			reply = b.merge(reply, load_editor(one.name))
		end
	end
	return reply
end

-- Whether the editors the file is shown in are on the page.
local function mounted_now()
	local _, file, entry = current()
	local items = layout_of(file, entry)
	for _, one in items do
		if not D.mounted[one.name] then
			return false
		end
	end
	return #items > 0
end

-- Asks the program for the lines of the file that is open, unless they were asked for.
local function ask()
	local open, file, entry = current()
	if open == nil or (entry ~= nil and entry.state ~= "error") then
		return
	end
	local mine = key_of(open, file)
	entry = { state = "loading" }
	D.kept[mine] = entry
	kit.call("diff", { repo = open.repo, number = open.number, path = file.path }, function(result, err)
		if result ~= nil then
			entry.state = "ready"
			entry.file = result
			entry.built = result.tooLarge ~= true and #result.lines > 0 and build(result) or nil
		else
			entry.state = "error"
			entry.message = err ~= nil and (err.message or err.code) or "It could not be read"
		end
		-- The file the person is on, with the editor already on the page (the one before it was ready
		-- too): it is given the lines now; otherwise the editor, when it is made, asks for them.
		local _, _, now = current()
		if now == entry and entry.built ~= nil and mounted_now() then
			return load_current()
		end
		return true
	end)
end

-- Opens the diff of `files[index]` of the pull request `info` (`id`, `repo`, `number`, `url`, `title`). `place` is
-- the line (of the new file, or `{ side =, line = }`) to put the caret on, and `thread` the conversation to
-- take the keyboard to.
function diff.show(info, files, index, place, thread)
	if files == nil or files[index] == nil then
		return true
	end
	D.open = {
		id = info.id,
		repo = info.repo,
		number = info.number,
		url = info.url,
		title = info.title,
		files = files,
		index = index,
	}
	D.ready = {}
	D.place = place
	talk.close()
	if thread ~= nil then
		talk.reveal(thread)
	end
	ask()
	local _, _, entry = current()
	if entry ~= nil and entry.state == "ready" and entry.built ~= nil and mounted_now() then
		return b.merge(load_current(), thread ~= nil and u:focus(nil) or nil)
	end
	return thread ~= nil and u:focus(nil) or true
end

function diff.is_open()
	return D.open ~= nil
end

-- What was read of the file that is open (`build`'s tables): nil while it is asked for, false where it cannot be
-- shown (it could not be read, it is too large, it has no lines).
function diff.read()
	local _, _, entry = current()
	if entry == nil or entry.state == "loading" then
		return nil
	end
	return entry.built or false
end

-- Opens the diff of the file `path` of the pull request `info` again, where it was left: `place` is the line the
-- caret was on (`{ side =, line = }`) and `field` the comment that was begun under a line (`{ line, side, start,
-- start_side }`), whose words are the page's. The reply, and whether the pull request has the file.
function diff.restore(info, files, path, place, field)
	local index = nil
	for at, file in files do
		if file.path == path then
			index = at
			break
		end
	end
	if index == nil then
		return nil, false
	end
	local reply = diff.show(info, files, index, place)
	if reply == true then
		reply = nil
	end
	if field ~= nil then
		reply = b.merge(reply, talk.comment(D.open, path, field.line, field.side, field.start, field.start_side, nil))
	end
	return reply, true
end

-- Goes back to the pull request.
function diff.close()
	if D.open == nil then
		return nil
	end
	D.open = nil
	D.mounted = {}
	D.ready = {}
	D.place = nil
	D.selection = nil
	D.active = nil
	talk.close()
	end_syntaxes()
	return b.merge({ redraw = true }, u:focus(nil))
end

-- Another file of the pull request: `way` is 1 for the next, -1 for the one before.
function diff.step(way)
	local open = D.open
	if open == nil then
		return nil
	end
	return diff.go(open.index + way)
end

-- The file at `to` of the pull request.
function diff.go(to)
	local open = D.open
	if open == nil or open.files[to] == nil then
		return true
	end
	if open.index == to then
		return true
	end
	open.index = to
	D.ready = {}
	D.place = nil
	talk.close()
	-- (An editor the new file is not shown in keeps no language of the one before.)
	end_syntaxes()
	ask()
	local _, _, entry = current()
	if entry ~= nil and entry.state == "ready" and entry.built ~= nil and mounted_now() then
		return load_current()
	end
	return true
end

-- The diff is read again.
function diff.refresh()
	local open, file = current()
	if open == nil then
		return nil
	end
	D.kept[key_of(open, file)] = nil
	ask()
	act.panel_refresh()
	return true
end

-- The url of the files of the pull request, in the browser.
function diff.url()
	local open = D.open
	return open ~= nil and open.url ~= nil and open.url ~= "" and open.url .. "/files" or nil
end

-- --- Where the caret is, and what a comment is on ------------------------------------------------------

-- What a comment on the lines `from` to `to` of the document is on, as GitHub says it: the side of the
-- line the caret (`head`) is on (the one asked for, where the lines are of one side), the lines of that side in
-- reach (a range stays in its hunk), and where the last of them is. Nil where the lines have no number (a
-- hunk's head).
local function aim_of(built, head, from, to, side)
	local row = built.rows[head]
	if row == nil or (row.old == nil and row.new == nil) then
		return nil
	end
	side = side or (row.kind == "del" and "left" or "right")
	local lo, hi = head, head
	while lo > 1 and built.rows[lo - 1].kind ~= "hunk" do
		lo -= 1
	end
	while hi < #built.rows and built.rows[hi + 1].kind ~= "hunk" do
		hi += 1
	end
	from, to = math.max(from, lo), math.min(to, hi)
	local first, last, index = nil, nil, nil
	for at = from, to do
		local one = built.rows[at]
		local number = side == "left" and one.old or one.new
		if number ~= nil then
			if first == nil then
				first = number
			end
			last, index = number, at
		end
	end
	if last == nil then
		return nil
	end
	return { line = last, side = side, start = first < last and first or nil, index = index }
end

-- The line of the document of the editor `name` a place of its text is on.
local function line_at(name, at)
	return b.layout.line_of(name, at) or 1
end

-- The side the lines of an editor are of, for a comment: the left of the two sides is the lines before the
-- change, whatever they are (the code that was not changed too).
local function side_of(one)
	return one.which == "left" and "left" or nil
end

-- The lines a selection of the editor `one` takes, first and last, as lines of its document: a selection that
-- ends where a line starts does not take that line.
local function lines_of(one, selection)
	local name = one.name
	local low, high = math.min(selection.anchor, selection.head), math.max(selection.anchor, selection.head)
	local from, to = line_at(name, low), line_at(name, high)
	if low == high then
		local head = line_at(name, selection.head)
		return head, head
	elseif to > from and b.layout.line_start(name, to) == high then
		to -= 1
	end
	return from, to
end

-- The editor that has what the person selected, where it is on the page.
local function selected_item()
	local _, file, entry = current()
	local selection = D.selection
	if selection == nil then
		return nil
	end
	return item_named(file, entry, selection.editor)
end

-- What a comment is on where the caret is: the lines selected, or the one line.
local function aim_at_caret()
	local one = selected_item()
	if one == nil then
		return nil
	end
	local from, to = lines_of(one, D.selection)
	return aim_of(one.built, line_at(one.name, D.selection.head), from, to, side_of(one))
end

-- What the caret is on, by the number of the line of the file that is new (nil where it is on none).
local function caret_line()
	local one = selected_item()
	if one == nil then
		return nil
	end
	local row = one.built.rows[line_at(one.name, D.selection.head)]
	return row ~= nil and row.new or nil
end

-- Where the diff is, to be opened there again: the file, and the line the caret is on (`line` of the side `side`;
-- none where the caret is on no line or has not been put yet and no place is waiting). Nil where no diff is open.
function diff.where()
	local _, file = current()
	if D.open == nil or file == nil then
		return nil
	end
	local at = { path = file.path }
	local place = D.place
	if place ~= nil then
		-- (The caret is not in the editor yet: where it is to be put is where it is.)
		at.side, at.line = place.side == "left" and "left" or "right", place.line
		return at
	end
	local one = selected_item()
	local row = one ~= nil and one.built.rows[line_at(one.name, D.selection.head)] or nil
	if row ~= nil and row.new ~= nil then
		at.side, at.line = "right", row.new
	elseif row ~= nil and row.old ~= nil then
		at.side, at.line = "left", row.old
	end
	return at
end

-- --- What the editor tells ------------------------------------------------------------------------

-- Opens the field of a comment where `aim` says, the pull request `open`.
local function comment_at(open, file, aim)
	return talk.comment(open, file.path, aim.line, aim.side, aim.start, aim.start and aim.side or nil, aim.index)
end

-- Puts the caret of the editor `name` on the line the document has at `index`, and shows it. The asks of the editor.
local function caret_to(name, built, index)
	local at = built.starts[index]
	local version = b.layout.editor_version(name)
	if at == nil or version == nil then
		return nil
	end
	return {
		editor = {
			[name] = {
				{ select = { { anchor = at, head = at } }, version = version, main = 1 },
				{ reveal = at, version = version, align = "center" },
			},
		},
	}
end

-- The caret to where the diff was asked to be opened at: a line of the new file, or of the old. It is put in the
-- editor of the side the line is of (the one column has it all).
local function place_caret(one)
	local place = D.place
	if place == nil then
		return nil
	end
	local want = place.side == "left" and "left" or "right"
	if one.which ~= "both" and one.which ~= want then
		return nil
	end
	D.place = nil
	local index = (place.side == "left" and one.built.by_old or one.built.by_new)[place.line]
	return index ~= nil and caret_to(one.name, one.built, index) or nil
end

-- An event of an editor: the language's colours are made against it first.
function diff.event(event)
	local name = event.editor
	if not diff.owns(name) then
		return nil
	end
	if event.type == "viewport" then
		D.viewports[name] = event
	end
	local syntax = D.syntaxes[name]
	if syntax ~= nil then
		syntax:handle(event)
	end
	local kind = event.type
	if kind == "editor_ready" then
		if D.open ~= nil then
			return load_editor(name)
		end
	elseif kind == "edit" and event.origin == "load" then
		local _, file, entry = current()
		local one = item_named(file, entry, name)
		if one ~= nil then
			D.ready[name] = true
			talk.forget()
			return b.merge(
				{ redraw = true, editor = { [name] = { decorations(one.built, event.version) } } },
				place_caret(one)
			)
		end
	elseif kind == "selection" then
		local range = event.ranges ~= nil and event.ranges[event.main or 1] or nil
		if range ~= nil then
			D.selection = { anchor = range.anchor, head = range.head, editor = name }
			D.active = name
		end
	elseif kind == "gutter" and event.column == PLUS and event.kind == "press" then
		local open, file, entry = current()
		local one = item_named(file, entry, name)
		if open == nil or one == nil then
			return nil
		end
		local line = event.line
		local aim = nil
		local selection = D.selection
		if selection ~= nil and selection.editor == name and selection.anchor ~= selection.head then
			-- (A press on a line of the lines selected is a comment on all of them.)
			local from, to = lines_of(one, selection)
			if line >= from and line <= to then
				aim = aim_of(one.built, line, from, to, side_of(one))
			end
		end
		aim = aim or aim_of(one.built, line, line, line, side_of(one))
		if aim == nil then
			return true
		end
		return comment_at(open, file, aim)
	end
	return nil
end

-- The two sides were scrolled (`scrolled`): the one that was not is sent to the place of the other, down and up
-- only (what is across is each side's own). A place a side was sent to is its echo and tells nothing; any
-- other is the person's, and leads.
function diff.scrolled(event)
	if not (D.mounted[LEFT] and D.mounted[RIGHT]) or kit.has("element.scroll_link") then
		-- (Where the kit scrolls the two together, there is nothing to follow.)
		return nil
	end
	for _, box in event.boxes or {} do
		if box.id == LEFT or box.id == RIGHT then
			local other = box.id == LEFT and RIGHT or LEFT
			D.at[box.id] = { x = box.x, y = box.y }
			local mine, echo = D.asked[box.id], false
			for index, place in mine do
				if math.abs(place - box.y) < 0.5 then
					for _ = 1, index do
						table.remove(mine, 1)
					end
					echo = true
					break
				end
			end
			local there = D.at[other]
			if not echo and (there == nil or math.abs(there.y - box.y) >= 0.5) then
				local theirs = D.asked[other]
				theirs[#theirs + 1] = box.y
				if #theirs > 32 then
					table.remove(theirs, 1)
				end
				b.layout.scroll_to(other, { y = box.y })
			end
		end
	end
	return nil
end

-- A text event of a field under a line.
function diff.text(event)
	return talk.text(event)
end

-- --- What the keys do ----------------------------------------------------------------------------------

-- Enter: a comment on the line the caret is on, or on the lines selected.
function diff.comment()
	local open, file = current()
	local aim = open ~= nil and aim_at_caret() or nil
	if aim == nil then
		return true
	end
	return comment_at(open, file, aim)
end

-- ⇧C: the keyboard goes to the next conversation (the one after the one it is in, round to the first), which is
-- framed, and the code is scrolled to it (in the side its line is of, where there are two).
function diff.next_talk()
	local ctx = context()
	if ctx == nil then
		return true
	end
	local thread, index = talk.next(ctx)
	if thread == nil then
		return true
	end
	if #ctx.items == 2 then
		local left = thread.side == "left"
		local one = left and ctx.items[1] or ctx.items[2]
		local doc = split_of(ctx.entry).doc_of_row[left and "left" or "right"][index]
		D.active = one.name
		return b.merge(u:focus(nil), doc ~= nil and caret_to(one.name, one.built, doc) or true)
	end
	return b.merge(u:focus(nil), caret_to(EDITOR, ctx.built, index) or true)
end

-- Esc in a framed conversation: the keyboard is the code's again.
function diff.leave()
	return talk.leave(to_code)
end

function diff.reply()
	local ctx = context()
	return ctx ~= nil and talk.reply(ctx) or true
end

function diff.resolving()
	local ctx = context()
	return ctx ~= nil and talk.resolving(ctx) or true
end

function diff.deleting()
	local ctx = context()
	return ctx ~= nil and talk.deleting(ctx) or true
end

-- ⌘Enter: what is written in the field that has the keyboard is sent.
function diff.send()
	local open = D.open
	if open == nil then
		return true
	end
	return talk.send(open, detail_now(), to_code)
end

-- Esc in a field of a comment: the words are put away (they are kept), the keyboard is the code's.
function diff.cancel()
	return talk.cancel(to_code)
end

-- ⇧V: the file is marked viewed, or not.
function diff.viewed()
	local open, file = current()
	local detail = detail_now()
	if open == nil or detail == nil or detail.nodeId == nil then
		return true
	end
	local want = not viewed_of(open, file.path)
	D.viewing[file.path] = { want = want, was = told_viewed(open, file.path) }
	kit.call("file_viewed", { id = detail.nodeId, path = file.path, viewed = want }, function(_, err)
		if err then
			D.viewing[file.path] = nil
			kit.toast(err.message or err.code, "warn")
			kit.gather(feel.refused())
		else
			act.panel_refresh()
		end
		return true
	end)
	return true
end

-- V: to the form of the review, which is the panel's. The file and the line are kept: its Cancel comes back.
function diff.review()
	local open = current()
	if open == nil or act.review_form == nil then
		return true
	end
	local line = caret_line()
	D.parked = { id = open.id, index = open.index, line = line }
	local reply = diff.close()
	return b.merge(reply, act.review_form())
end

-- The diff the review was begun from, opened again at the same file and line (where there is one). The
-- reply, or nil.
function diff.unpark()
	local parked = D.parked
	D.parked = nil
	local info = act.panel_info ~= nil and act.panel_info() or nil
	local detail = detail_now()
	if parked == nil or info == nil or info.id ~= parked.id or detail == nil or detail.files == nil or detail.files[parked.index] == nil then
		return nil
	end
	return diff.show(info, detail.files, parked.index, parked.line ~= nil and { side = "right", line = parked.line } or nil)
end

-- The review was sent, or the diff cannot be gone back to: it is let go.
function diff.forget_parked()
	D.parked = nil
end

function diff.parked()
	return D.parked ~= nil
end

act.diff_unpark = diff.unpark
act.diff_forget_parked = diff.forget_parked

-- Whether the keyboard is the code's (the editor has it).
function diff.coding()
	return D.open ~= nil and D.mounted[u:keyboard()] == true
end

function diff.typing()
	return talk.typing()
end

-- Whether the file is shown in two sides.
function diff.two()
	local _, file, entry = current()
	return D.open ~= nil and #layout_of(file, entry) == 2
end

-- Whether the choice between one column and two sides can be made for the file that is open.
function diff.switchable()
	local open, file, entry = current()
	return open ~= nil and entry ~= nil and entry.state == "ready" and one_side_why(file, entry) == nil
end

-- Whether the file is shown in two sides: what the key says it does (one column), or the other.
function diff.two_words()
	return diff.two() and "one column" or "two sides"
end

-- H and L: the keyboard goes to the side before the change, or after it, to the line the caret is on
-- there (or the last one before it, where that side has a gap).
function diff.to_side(which)
	local ctx = context()
	if ctx == nil or #ctx.items ~= 2 then
		return true
	end
	local split = split_of(ctx.entry)
	local from = D.active == LEFT and "left" or "right"
	local target = which == "left" and ctx.items[1] or ctx.items[2]
	if from == which and D.active == target.name then
		return true
	end
	local one = selected_item()
	local row = one ~= nil and split.row_of_doc[from][line_at(one.name, D.selection.head)] or nil
	local doc = nil
	if row ~= nil then
		for k = row, 1, -1 do
			doc = split.doc_of_row[which][k]
			if doc ~= nil then
				break
			end
		end
	end
	D.active = target.name
	return b.merge(u:focus(u:field(target.name)), doc ~= nil and caret_to(target.name, target.built, doc) or true)
end

-- The diff is shown in `which` (`unified` or `split`) from now on, in every pull request: it is kept. The line
-- the caret is on is kept.
local function set_mode(which)
	if D.open == nil or mode() == which then
		return true
	end
	local line = caret_line()
	D.mode = which
	D.place = line ~= nil and { side = "right", line = line } or nil
	D.selection, D.active = nil, nil
	D.ready = {}
	end_syntaxes()
	talk.forget()
	kit.call("remember_diff", { diff = which }, function()
		return true
	end)
	return b.merge({ redraw = true }, u:focus(nil))
end

-- S: the other of the two.
function diff.toggle()
	if not diff.switchable() then
		return true
	end
	return set_mode(mode() == "split" and "unified" or "split")
end

function diff.talking()
	return talk.is_talking()
end

function diff.deletable()
	local ctx = context()
	return ctx ~= nil and talk.deletable(ctx)
end

function diff.resolvable()
	local ctx = context()
	return ctx ~= nil and talk.resolvable(ctx)
end

function diff.sendable()
	return talk.sendable()
end

-- --- What it looks like ---------------------------------------------------------------------------

function diff.begin()
	D.mounted = {}
end

local function centered(child)
	return b.div():grow(1):col():items_center():justify_center():gap(12):child(child)
end

local function words(text)
	return b.text(text):color("dim")
end

local function rule()
	return b.div():h(1):no_shrink():bg(b.alpha("foreground", 0.1))
end

-- How many comments wait in the person's review, as GitHub says them ("pending"): the words have a place
-- as wide as the longest of them, so that the number comes and goes inside it and nothing beside it moves.
local function waiting()
	local detail = detail_now()
	local count = detail ~= nil and detail.pending ~= nil and detail.pending.count or 0
	local slot = b.div():row():items_center():justify_end():gap(4):w(SIZE.pending):h(16):no_shrink():id("diff-pending")
	if count > 0 then
		slot:child(b.text(tostring(count)):text_size(SIZE.small):weight(700):color("accent"):no_shrink())
		slot:child(
			b.text(count == 1 and "pending comment" or "pending comments"):text_size(SIZE.small):color("dim"):no_shrink()
		)
		slot:tip("They wait in your review until you submit it: Review, " .. (commands.label("review") or "V"))
	end
	return slot
end

-- The row at the top, the pull request's: back, which pull request, the comments that wait, GitHub.
-- Unified | Split: how the diff is shown. The part that cannot be is dim and says why; both stand where they
-- stand whatever the file.
local function view_switch(file, entry)
	local t = u.theme
	local why = one_side_why(file, entry)
	local two = mode() == "split" and why == nil
	local tips = {
		unified = "One column: what was taken away over what was added",
		split = "Two sides: the file before at the left, after at the right",
	}
	local row = b.div()
		:row()
		:items_center()
		:gap(2)
		:p(3)
		:no_shrink()
		:rounded(t.radius.control + 2)
		:border(1, t.line)
		:role("radiogroup")
		:label("How the diff is shown")
		:id("diff-view")
	for _, each in { { "unified", "Unified" }, { "split", "Split" } } do
		local id = "diff-view:" .. each[1]
		local may = each[1] == "unified" or why == nil
		local on = (each[1] == "split") == two
		if may then
			kit.buttons[id] = true
		end
		local over = may and u:hovered(id)
		local part = b.div()
			:row()
			:items_center()
			:justify_center()
			:h(t.size.control - 8)
			:px(10)
			:rounded(t.radius.control)
			:no_shrink()
			:role("radio")
			:label(each[2])
			:bg(on and t.control_press or over and t.control_hover or nil)
			:child(b.text(each[2]):weight(on and 700 or 500):color(on and t.ink or "dim"))
		if may then
			part:press(id):tip(tips[each[1]])
		else
			part:opacity(0.45):tip(why)
		end
		row:child(part)
	end
	return row
end

local function top(open, file, entry)
	local box = b.div():col():no_shrink():pt(SIZE.head_top):px(SIZE.pad):pb(12)
	local row = b.div():row():items_center():gap(12):no_shrink()
	row:child(kit.button("diff-back", "Back", { suffix = commands.label("diff_close"), tip = "Back to the pull request" }))
	local what = b.div():row():items_center():gap(8):min_w(0):grow(1)
	what:child(b.text(open.repo .. " #" .. open.number):text_size(SIZE.small):color("dim"):no_shrink())
	what:child(b.text(open.title or ""):text_size(SIZE.small):truncate():min_w(0))
	row:child(what)
	row:child(waiting())
	row:child(view_switch(file, entry))
	row:child(kit.button("diff-github", "Open on GitHub", {
		suffix = commands.label("link"),
		tip = "Open the files of the pull request in your browser",
	}))
	box:child(row)
	return box
end

-- A small box that is ticked where the file is viewed.
local function checkbox(on)
	local box = b.div():size(14, 14):no_shrink():rounded(3):items_center():justify_center()
	if on then
		return box:bg("accent"):child(icons.tick("background"))
	end
	return box:border(1, b.alpha("foreground", 0.4))
end

local TAGS = { added = { "New file", "success" }, removed = { "Deleted", "error" }, renamed = { "Renamed", "dim" } }

-- A word in a small pill: whether the file is new or gone.
local function tag(words_of, color)
	return b.div()
		:row()
		:items_center()
		:no_shrink()
		:h(20)
		:px(7)
		:rounded(10)
		:bg(b.alpha(color, 0.13))
		:border(1, b.alpha(color, 0.45))
		:child(b.text(words_of):text_size(SIZE.tiny):color(color):no_shrink())
end

-- The row of the file: where it is and what it is, then Viewed and the steps between the files.
local function file_head(open, file, entry)
	local total = #open.files
	local row = b.div():row():items_center():gap(8):no_shrink():h(46):px(SIZE.pad)
	local name = string.match(file.path, "([^/]+)$") or file.path
	local folder = string.sub(file.path, 1, #file.path - #name)
	local path = b.div():row():items_center():min_w(0):label(file.path)
	if folder ~= "" then
		path:child(b.text(folder):color("dim"):truncate():min_w(0))
	end
	path:child(b.text(name):weight(700):no_shrink())
	row:child(path)
	local shown = entry ~= nil and entry.file or nil
	local plus = shown ~= nil and shown.additions or file.additions
	local minus = shown ~= nil and shown.deletions or file.deletions
	row:child(b.text("+" .. plus):text_size(SIZE.small):color("success"):no_shrink():ml(4))
	row:child(b.text("\u{2212}" .. minus):text_size(SIZE.small):color("error"):no_shrink())
	local status = file.status or (shown ~= nil and shown.status) or nil
	local kind = TAGS[status]
	if kind ~= nil then
		row:child(tag(kind[1], kind[2]))
	end
	if shown ~= nil and shown.previous ~= nil then
		row:child(b.text("renamed from " .. shown.previous):text_size(SIZE.tiny):color("dim"):truncate():min_w(0))
	end
	row:child(b.spacer())
	local seen = viewed_of(open, file.path)
	row:child(kit.button("diff-viewed", "Viewed", {
		suffix = commands.label("diff_viewed"),
		lead = checkbox(seen),
		tip = seen and "Mark it not viewed" or "Mark it viewed: it is ticked in the column, on GitHub too",
	}))
	local first, last = open.index == 1, open.index == total
	row:child(kit.button("diff-previous", "Previous file", {
		suffix = commands.label("diff_previous"),
		disabled = first,
		tip = first and "This is the first file" or "The file before this one",
	}))
	row:child(kit.button("diff-next", "Next file", {
		suffix = commands.label("diff_next"),
		disabled = last,
		tip = last and "This is the last file" or "The next file",
	}))
	return row
end

-- The files of the pull request, the open one lit: a press opens one. A tick says the person marked it
-- viewed (Viewed in the file's row marks it: one button, one place).
local function file_column(open)
	local detail = detail_now()
	local files = files_now(open)
	local seen = 0
	for _, file in files do
		if viewed_of(open, file.path) then
			seen += 1
		end
	end
	local column = b.div():col():no_shrink():w(SIZE.files):pt(12):pl(12):pr(10):id("diff-files")
	column:child(
		b.div()
			:row()
			:items_center()
			:gap(8)
			:h(22)
			:px(6)
			:no_shrink()
			:child(b.text("FILES"):text_size(SIZE.tiny):color("dim"):weight(700):no_shrink())
			:child(b.text(tostring(#files)):text_size(SIZE.tiny):color("dim"):no_shrink())
			:child(b.spacer())
			:child(
				b.text(string.format("%d / %d viewed", seen, #files)):text_size(SIZE.tiny):color("dim"):no_shrink():id("diff-viewed-count")
			)
	)
	local list = b.div():col():gap(2):grow(1):min_h(0):scroll()
	for index, file in files do
		local id = "column:" .. index
		local on = index == open.index
		local viewed = viewed_of(open, file.path)
		local name = string.match(file.path, "([^/]+)$") or file.path
		local folder = string.sub(file.path, 1, #file.path - #name)
		local talking = talk.count(detail, file.path)
		kit.buttons[id] = true
		local row = b.div()
			:row()
			:items_center()
			:gap(8)
			:h(30)
			:px(6)
			:no_shrink()
			:rounded(6)
			:press(id)
			:focusable()
			:role("button")
			:label(file.path .. (viewed and ", viewed" or ""))
			:bg(on and b.alpha("foreground", 0.11) or u:hovered(id) and b.alpha("foreground", 0.06) or nil)
			:tip(viewed and "You marked it viewed" or file.path)
		row:child(b.div():w(14):no_shrink():items_center():justify_center():child(viewed and icons.tick("success") or b.spacer()))
		local words_of = b.div():row():items_center():grow(1):min_w(0)
		words_of:child(b.text(name):weight(on and 700 or 400):color((viewed and not on) and "dim" or "foreground"):no_shrink())
		if folder ~= "" then
			words_of:child(b.text(folder):text_size(SIZE.tiny):color("dim"):truncate():min_w(0):ml(6))
		end
		row:child(words_of)
		if talking > 0 then
			row:child(
				b.div():row():items_center():gap(3):no_shrink():child(icons.talk("dim")):child(
					b.text(tostring(talking)):text_size(SIZE.tiny):color("dim")
				)
			)
		end
		row:child(b.text("+" .. file.additions):text_size(SIZE.tiny):color("success"):no_shrink())
		if file.deletions > 0 then
			row:child(b.text("\u{2212}" .. file.deletions):text_size(SIZE.tiny):color("error"):no_shrink())
		end
		list:child(row)
	end
	column:child(list)
	return b.div():row():no_shrink():child(column):child(b.div():w(1):no_shrink():bg(b.alpha("foreground", 0.16)))
end

-- The editor's options: read only; two columns in the gutter, the bar of the lines added and taken away
-- and the plus a comment begins at (the numbers are before each line); the line the caret is on lit, and
-- no caret drawn (nothing is typed here, and a caret stood in the text like a mark of the diff); the
-- selection as the person's terminal draws it. The keys that are the page's are not the editor's.
local function editor_options()
	return terminal.editor({
		read_only = true,
		gutter = true,
		gutters = {
			{ name = CHANGE, width = BAR_WIDTH, pad = 0 },
			{
				name = PLUS,
				width = PLUS_WIDTH,
				pad = 0,
				events = { "press", "hover" },
				hover = { shape = "image", image = "assets/icons/square-plus.svg", color = "accent" },
			},
		},
		marks = { bar = 3 },
		caret = { color = false },
		wrap = false,
		tab_width = 4,
		-- textpen's height of a row. No guides of the indent: the numbers stand in the text before each line,
		-- and the editor would draw the guides through them.
		line_height = 1.6,
		padding = 6,
		scroll_margin = 3,
		keymap = { ["space"] = { command = "move", movement = "page_down" } },
	})
end

-- --- The two sides: gaps, and what stands under a line -------------------------------------------------

-- The ground of a gap, and of the empty box that stands where the other side has a box under a line.
local function gap_ground()
	return b.alpha("foreground", 0.025)
end

-- Lines across a box: what says that a gap is no lines at all.
local function hatch(width, height)
	local path = b.path()
	local at = -height
	while at < width do
		path:move_to(at, height)
		path:line_to(at + height, 0)
		at += HATCH_STEP
	end
	path:stroke(1, b.alpha("foreground", 0.09))
	return b.canvas({ path }):size(width, height)
end

-- How tall an item of the zones of a side is: the rows of a gap, as tall as a row of the editor is, or the
-- box that is under a line (its own, or the other side's: an empty one as tall).
local function item_height(item)
	if item.kind == "gap" then
		return item.rows * (D.row or 21)
	end
	return item.zone.height
end

-- What stands in the zones of the side `which`, in the order of the rows: a gap where it has no line (cut in
-- pieces where it is long), and under a line the boxes of the conversations and the field of a comment, the
-- other side's as an empty box that is as tall, so that the lines go on at the same height.
local function side_items(split, which, zones)
	local items = {}
	local by_row = {}
	for _, zone in zones do
		local list = by_row[zone.index]
		if list == nil then
			list = {}
			by_row[zone.index] = list
		end
		list[#list + 1] = zone
	end
	local docs = split.doc_of_row[which]
	local anchor, gap = nil, 0
	local function flush()
		while gap > 0 do
			local take = math.min(gap, GAP_ROWS)
			gap -= take
			items[#items + 1] = { kind = "gap", name = string.format("gap:%s:%d", which, #items + 1), anchor = anchor, rows = take }
		end
	end
	for row = 1, split.rows do
		if docs[row] ~= nil then
			flush()
			anchor = docs[row]
		else
			gap += 1
		end
		for _, zone in by_row[row] or {} do
			flush()
			local own = (zone.side or "right") == which
			items[#items + 1] = { kind = own and "zone" or "mirror", name = own and zone.name or "mirror:" .. zone.name, anchor = anchor, zone = zone }
		end
	end
	flush()
	return items
end

-- Whether the editor makes a gap as tall as its own rows (`rows = n`), so that a gap is told in rows and not in
-- points measured from the page.
local function zone_rows()
	return kit.has("editor.zone_rows")
end

-- The element of an item, `width` points wide for what is hatched.
local function item_element(item, indent, width)
	if item.kind == "zone" then
		return talk.element(item.zone, indent)
	end
	if item.kind == "gap" and zone_rows() then
		-- (The editor makes it as tall as its rows: the hatch is drawn for rows a half taller than they are now,
		-- and cut at the gap's edge.)
		local extent = b.layout.scroll_extent ~= nil and b.layout.scroll_extent(RIGHT) or nil
		local row = (extent ~= nil and extent.row) or D.row or 21
		return b.div()
			:id(item.name .. "/e")
			:zone(item.name)
			:size_full()
			:clip()
			:bg(gap_ground())
			:child(hatch(width, math.ceil(item.rows * row * 1.5)):absolute():inset(0, nil, nil, 0))
	end
	local zone = b.div():id(item.name .. "/e"):zone(item.name):h(item_height(item)):bg(gap_ground())
	if item.kind == "gap" then
		zone:child(hatch(width, item_height(item)):absolute():inset(0, nil, nil, 0))
	end
	return zone
end

-- What the editor of the two sides is told of its zones: where each is, and how tall.
local function zone_decorations(one)
	local out = {}
	for _, item in D.items[one.which] do
		local at = item.anchor ~= nil and one.built.starts[item.anchor] or nil
		if at ~= nil then
			if item.kind == "gap" and zone_rows() then
				out[#out + 1] = { from = at, to = at, zone = item.name, rows = item.rows }
			else
				out[#out + 1] = { from = at, to = at, zone = item.name, height = item_height(item) }
			end
		end
	end
	return out
end

-- How tall a row of the editor `name` is, as the box of its first character says (nil where that is not in
-- view).
local function measured_row(name)
	local ok, box = pcall(function()
		return b.layout.bounds(b.range_of(name, ROW))
	end)
	if ok and box ~= nil and box.h ~= nil and box.h > 0 then
		return box.h
	end
	return nil
end

local function body(open, file, entry)
	if entry == nil or entry.state == "loading" then
		local spin = b.div():row():items_center():gap(10):child(kit.spinner(16, "dim")):child(words("Reading the diff"))
		return centered(spin)
	elseif entry.state == "error" then
		local box = b.div():col():items_center():gap(12)
		box:child(b.text("The diff could not be read"):weight(700))
		box:child(words(entry.message or "GitHub did not say why"):text_size(SIZE.small))
		box:child(kit.button("diff-retry", "Try again", { suffix = commands.label("refresh") }))
		return centered(box)
	elseif entry.file.tooLarge == true then
		return centered(words("This diff is too large to show here"))
	elseif entry.built == nil then
		return centered(words("There are no lines to show: the file only moved or has no changes"))
	end
	local items = layout_of(file, entry)
	local split = #items == 2 and split_of(entry) or nil
	-- What stands under the lines: the conversations and the field of a comment, each in the zone the editor keeps
	-- open after its line (by row where there are two sides).
	talk.begin()
	local zones = talk.zones({ detail = detail_now(), path = file.path, built = split ~= nil and split.map or entry.built })
	D.zones = zones
	talk.drawn(zones)
	local indent = BAR_WIDTH + PLUS_WIDTH + items[1].built.chars * CHAR
	local out
	if split == nil then
		D.mounted[EDITOR] = true
		local editor = b.editor(EDITOR, editor_options()):grow(1):min_h(0):family("terminal"):bg("background"):focused(true)
		for _, zone in zones do
			editor:child(talk.element(zone, indent))
		end
		out = editor
	else
		out = b.div():row():grow(1):min_h(0):min_w(0)
		local wide = math.floor((S.width - (S.width >= SIZE.beside and SIZE.files or 0) - 1) / 2)
		for place, one in items do
			D.mounted[one.name] = true
			local editor = b.editor(one.name, editor_options()):w(0):grow(1):min_w(0):min_h(0):family("terminal"):bg("background")
			if kit.has("element.scroll_link") then
				-- (Down and up together, at the same frame; across, each its own.)
				editor:scroll_link("diff", "y")
			end
			if one.which == "right" then
				editor:focused(true)
			end
			local list = side_items(split, one.which, zones)
			D.items[one.which] = list
			for _, item in list do
				if item.anchor ~= nil then
					editor:child(item_element(item, indent, math.max(wide - 24, 100)))
				end
			end
			out:child(editor)
			if place == 1 then
				out:child(b.div():w(1):no_shrink():bg(b.alpha("foreground", 0.16)))
			end
		end
	end
	talk.finish()
	return out
end

function diff.view()
	local open, file, entry = current()
	local root = b.div():grow(1):col():min_h(0):min_w(0)
	root:child(top(open, file, entry))
	root:child(rule())
	local row = b.div():row():grow(1):min_h(0):min_w(0)
	if S.width >= SIZE.beside then
		row:child(file_column(open))
	end
	local right = b.div():grow(1):col():min_h(0):min_w(0)
	right:child(file_head(open, file, entry))
	right:child(rule())
	right:child(body(open, file, entry))
	row:child(right)
	root:child(row)
	return root
end

-- The page was laid out: what each box under a line measures is the height of its zone, and the editors are told
-- where the zones are and how tall. Whether anything changed.
function diff.settle()
	local open, file, entry = current()
	if open == nil or entry == nil or entry.built == nil then
		return false
	end
	local items = layout_of(file, entry)
	if #items == 0 then
		return false
	end
	for _, one in items do
		if not D.mounted[one.name] or not D.ready[one.name] then
			return false
		end
	end
	local two = #items == 2
	local moved = false
	if two and not zone_rows() then
		-- (The gaps are as many rows as they are, and a row is as tall as the editor says: they are told again
		-- when that is another. An editor that makes a gap of rows itself needs none of it.)
		local row = measured_row(RIGHT)
		if row ~= nil and (D.row == nil or math.abs(D.row - row) >= 0.01) then
			D.row = row
			moved = true
		end
		if D.row ~= D.row_sent then
			D.row_sent = D.row
			talk.forget()
			moved = true
		end
	end
	local told = talk.settle(function()
		b.time.after(0, function()
			local _, now_file, now = current()
			if now ~= entry then
				return nil
			end
			local asks = {}
			local now_items = layout_of(now_file, now)
			for _, one in now_items do
				local version = b.layout.editor_version(one.name)
				if version == nil or not D.ready[one.name] then
					return nil
				end
				local list = #now_items == 2 and zone_decorations(one) or talk.decorations(D.zones, one.built.starts)
				asks[one.name] = { { decorate = "zones", version = version, from = 1, to = #one.built.text + 1, decorations = list } }
			end
			return kit.take({ redraw = true, editor = asks })
		end)
	end)
	return told or moved
end

-- What a press of the page's own buttons does here. Nil where it is not one of these.
function diff.press(id)
	if id == "diff-back" then
		return diff.close()
	elseif id == "diff-previous" then
		return diff.step(-1)
	elseif id == "diff-next" then
		return diff.step(1)
	elseif id == "diff-github" then
		local url = diff.url()
		return url ~= nil and { link = url } or true
	elseif id == "diff-retry" then
		return diff.refresh()
	elseif id == "diff-viewed" then
		return diff.viewed()
	elseif id == "diff-view:unified" then
		return set_mode("unified")
	elseif id == "diff-view:split" then
		return set_mode("split")
	end
	local file = string.match(id, "^column:(%d+)$")
	if file ~= nil then
		return b.merge(diff.go(tonumber(file)), to_code())
	end
	local ctx = context()
	if ctx ~= nil and D.open ~= nil then
		local reply = talk.press(id, ctx, D.open, to_code)
		if reply ~= nil then
			return reply
		end
	end
	return nil
end

return diff

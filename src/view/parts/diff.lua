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

local EDITOR = "diff"
diff.EDITOR = EDITOR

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

-- The state: the file that is open, what was read of each (`kept`, by pull request and path: a file the
-- person has been to is not asked for again), and the editor's language.
local D = {
	open = nil,
	kept = {},
	-- Whether the editor was in the last frame drawn, and which file's lines it has.
	mounted = false,
	loaded = nil,
	syntax = nil,
	viewport = nil,
	-- The text of the file is in the editor (it said so), and what the editor holds of the selection.
	ready = false,
	selection = nil,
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
local function build(file)
	local texts = {}
	local grounds, looks, widgets = {}, {}, {}
	local starts, rows, by_new, by_old = {}, {}, {}, {}
	local at = 1
	local run = nil
	local one = file.status == "added" or file.status == "removed"
	local function end_run()
		if run ~= nil then
			grounds[#grounds + 1] = run
			run = nil
		end
	end
	for _, line in file.lines do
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
		if not one or file.status == "removed" then
			pieces[#pieces + 1] = { string.rep(SPACE, NUMBER - #before) .. before .. SPACE, color = "dim" }
		end
		if not one or file.status == "added" then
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
	local last = file.lines[#file.lines]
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
		chars = (one and 1 or 2) * (NUMBER + 1) + 2,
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

-- What the boxes under the lines are given: what the program told, the file's path and its lines.
local function context()
	local open, file, entry = current()
	if open == nil or entry == nil or entry.built == nil then
		return nil
	end
	return { detail = detail_now(), path = file.path, built = entry.built }
end

-- The keyboard is the code's: the editor has it.
local function to_code()
	return u:focus(u:field(EDITOR))
end
diff.to_code = to_code

-- --- The language ----------------------------------------------------------------------------------

local function end_syntax()
	local syntax = D.syntax
	if syntax ~= nil then
		kit.syntaxes[EDITOR] = nil
		D.syntax = nil
		local ends = syntax:close()
		if #ends > 0 then
			kit.gather({ editor = { [EDITOR] = ends } })
		end
	end
end

-- The editor's language for the file at `path`, as its name says one.
local function begin_syntax(path)
	end_syntax()
	local description = languages.detect(path)
	local language = description ~= nil and languages.load(description) or nil
	if language == nil or language.syntax == nil then
		return
	end
	D.syntax = Syntax.new(language.syntax, EDITOR, { step = 4096, margin = 60, tab_width = 4 })
	kit.syntaxes[EDITOR] = D.syntax
	if D.viewport ~= nil then
		D.syntax:handle(D.viewport)
	end
end

-- --- Reading a file --------------------------------------------------------------------------------

-- Puts the lines of the file that is open in the editor, which is on the page. The reply.
local function load_current()
	local open, file, entry = current()
	if entry == nil or entry.state ~= "ready" or entry.built == nil then
		return nil
	end
	D.loaded = key_of(open, file)
	D.ready = false
	D.selection = nil
	talk.forget()
	begin_syntax(file.path)
	-- (The keyboard stays in the conversation the diff was opened to, where it was.)
	return b.merge({ redraw = true, editor = { [EDITOR] = { load = entry.built.text } } }, talk.focused() == nil and to_code() or nil)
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
		if now == entry and D.mounted and entry.built ~= nil then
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
	D.loaded = nil
	D.ready = false
	D.place = place
	talk.close()
	if thread ~= nil then
		talk.reveal(thread)
	end
	ask()
	local _, _, entry = current()
	if entry ~= nil and entry.state == "ready" and entry.built ~= nil and D.mounted then
		return b.merge(load_current(), thread ~= nil and u:focus(nil) or nil)
	end
	return thread ~= nil and u:focus(nil) or true
end

function diff.is_open()
	return D.open ~= nil
end

-- Goes back to the pull request.
function diff.close()
	if D.open == nil then
		return nil
	end
	D.open = nil
	D.loaded = nil
	D.mounted = false
	D.ready = false
	D.place = nil
	D.selection = nil
	talk.close()
	end_syntax()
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
	D.loaded = nil
	D.ready = false
	D.place = nil
	talk.close()
	ask()
	local _, _, entry = current()
	if entry ~= nil and entry.state == "ready" and entry.built ~= nil and D.mounted then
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
	D.loaded = nil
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
-- line the caret (`head`) is on, the lines of that side in reach (a range stays in its hunk), and where
-- the last of them is. Nil where the lines have no number (a hunk's head).
local function aim_of(built, head, from, to)
	local row = built.rows[head]
	if row == nil or (row.old == nil and row.new == nil) then
		return nil
	end
	local side = row.kind == "del" and "left" or "right"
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

-- The line of the document a place of its text is on.
local function line_at(at)
	return b.layout.line_of(EDITOR, at) or 1
end

-- What a comment is on where the caret is: the lines selected, or the one line.
local function aim_at_caret(built)
	local selection = D.selection
	if selection == nil then
		return nil
	end
	local head = line_at(selection.head)
	local low, high = math.min(selection.anchor, selection.head), math.max(selection.anchor, selection.head)
	local from, to = line_at(low), line_at(high)
	if low == high then
		from, to = head, head
	elseif to > from and b.layout.line_start(EDITOR, to) == high then
		-- (A selection that ends where a line starts does not take that line.)
		to -= 1
	end
	return aim_of(built, head, from, to)
end

-- What the caret is on, by the number of the line of the file that is new (nil where it is on none).
local function caret_line(built)
	local selection = D.selection
	if selection == nil then
		return nil
	end
	local row = built.rows[line_at(selection.head)]
	return row ~= nil and row.new or nil
end

-- --- What the editor tells ------------------------------------------------------------------------

-- Opens the field of a comment where `aim` says, the pull request `open`.
local function comment_at(open, file, aim)
	return talk.comment(open, file.path, aim.line, aim.side, aim.start, aim.start and aim.side or nil, aim.index)
end

-- Puts the caret on the line the document has at `index`, and shows it. The asks of the editor.
local function caret_to(built, index)
	local at = built.starts[index]
	local version = b.layout.editor_version(EDITOR)
	if at == nil or version == nil then
		return nil
	end
	return {
		editor = {
			[EDITOR] = {
				{ select = { { anchor = at, head = at } }, version = version, main = 1 },
				{ reveal = at, version = version, align = "center" },
			},
		},
	}
end

-- The caret to where the diff was asked to be opened at: a line of the new file, or of the old.
local function place_caret(built)
	local place = D.place
	D.place = nil
	if place == nil then
		return nil
	end
	local index = (place.side == "left" and built.by_old or built.by_new)[place.line]
	return index ~= nil and caret_to(built, index) or nil
end

-- An event of the editor: the language's colours are made against it first.
function diff.event(event)
	if event.editor ~= EDITOR then
		return nil
	end
	if event.type == "viewport" then
		D.viewport = event
	end
	if D.syntax ~= nil then
		D.syntax:handle(event)
	end
	local kind = event.type
	if kind == "editor_ready" then
		if D.open ~= nil then
			return load_current()
		end
	elseif kind == "edit" and event.origin == "load" then
		local _, _, entry = current()
		if entry ~= nil and entry.built ~= nil then
			D.ready = true
			talk.forget()
			return b.merge(
				{ redraw = true, editor = { [EDITOR] = { decorations(entry.built, event.version) } } },
				place_caret(entry.built)
			)
		end
	elseif kind == "selection" then
		local range = event.ranges ~= nil and event.ranges[event.main or 1] or nil
		if range ~= nil then
			D.selection = { anchor = range.anchor, head = range.head }
		end
	elseif kind == "gutter" and event.column == PLUS and event.kind == "press" then
		local open, file, entry = current()
		if open == nil or entry == nil or entry.built == nil then
			return nil
		end
		local line = event.line
		local aim = nil
		local selection = D.selection
		if selection ~= nil and selection.anchor ~= selection.head then
			-- (A press on a line of the lines selected is a comment on all of them.)
			local low, high = math.min(selection.anchor, selection.head), math.max(selection.anchor, selection.head)
			local from, to = line_at(low), line_at(high)
			if to > from and b.layout.line_start(EDITOR, to) == high then
				to -= 1
			end
			if line >= from and line <= to then
				aim = aim_of(entry.built, line, from, to)
			end
		end
		aim = aim or aim_of(entry.built, line, line, line)
		if aim == nil then
			return true
		end
		return comment_at(open, file, aim)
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
	local open, file, entry = current()
	if open == nil or entry == nil or entry.built == nil then
		return true
	end
	local aim = aim_at_caret(entry.built)
	if aim == nil then
		return true
	end
	return comment_at(open, file, aim)
end

-- ⇧C: the keyboard goes to the next conversation (the one after the one it is in, round to the first), which is
-- framed, and the code is scrolled to it.
function diff.next_talk()
	local ctx = context()
	if ctx == nil then
		return true
	end
	local thread, index = talk.next(ctx)
	if thread == nil then
		return true
	end
	return b.merge(u:focus(nil), caret_to(ctx.built, index) or true)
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
	local open, file, entry = current()
	if open == nil or act.review_form == nil then
		return true
	end
	local line = entry ~= nil and entry.built ~= nil and caret_line(entry.built) or nil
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
	return D.open ~= nil and u:keyboard() == EDITOR
end

function diff.typing()
	return talk.typing()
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
	D.mounted = false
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
local function top(open)
	local box = b.div():col():no_shrink():pt(SIZE.head_top):px(SIZE.pad):pb(12)
	local row = b.div():row():items_center():gap(12):no_shrink()
	row:child(kit.button("diff-back", "Back", { suffix = commands.label("diff_close"), tip = "Back to the pull request" }))
	local what = b.div():row():items_center():gap(8):min_w(0):grow(1)
	what:child(b.text(open.repo .. " #" .. open.number):text_size(SIZE.small):color("dim"):no_shrink())
	what:child(b.text(open.title or ""):text_size(SIZE.small):truncate():min_w(0))
	row:child(what)
	row:child(waiting())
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
	D.mounted = true
	local editor = b.editor(EDITOR, editor_options()):grow(1):min_h(0):family("terminal"):bg("background"):focused(true)
	-- What stands under the lines: the conversations and the field of a comment, each in the zone the editor keeps
	-- open after its line.
	talk.begin()
	local zones = talk.zones({ detail = detail_now(), path = file.path, built = entry.built })
	D.zones = zones
	talk.drawn(zones)
	local indent = BAR_WIDTH + PLUS_WIDTH + entry.built.chars * CHAR
	for _, zone in zones do
		editor:child(talk.element(zone, indent))
	end
	talk.finish()
	return editor
end

function diff.view()
	local open, file, entry = current()
	local root = b.div():grow(1):col():min_h(0):min_w(0)
	root:child(top(open))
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

-- The page was laid out: what each box under a line measures is the height of its zone, and the editor is told
-- where they are and how tall. Whether anything changed.
function diff.settle()
	local open, _, entry = current()
	if open == nil or not D.mounted or not D.ready or entry == nil or entry.built == nil then
		return false
	end
	return talk.settle(function()
		b.time.after(0, function()
			local _, _, now = current()
			local version = b.layout.editor_version(EDITOR)
			if now ~= entry or not D.ready or version == nil then
				return nil
			end
			local layer = {
				decorate = "zones",
				version = version,
				from = 1,
				to = #entry.built.text + 1,
				decorations = talk.decorations(D.zones, entry.built.starts),
			}
			return kit.take({ redraw = true, editor = { [EDITOR] = { layer } } })
		end)
	end)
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

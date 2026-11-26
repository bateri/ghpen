-- The change of one file of a pull request. It has the whole pane (the list and its head are not on the
-- page, Esc goes back to the pull request): a row of what the person can do, and under it a read-only
-- editor whose document is the lines of the diff as they are in the file (no `+` or `-`, no numbers: what
-- is selected and copied is code). The numbers of the lines before and after and the mark of what was
-- added or taken away are text the editor draws before each line and does not know (a widget); the ground
-- of the lines added and taken away is the editor's own (`line =` decorations); the colours of the
-- language come from the kit's `@pencere/syntax`.

local kit = require("../lib/kit")
local commands = require("./commands")
local languages = require("@pencere/languages")
local Syntax = require("@pencere/syntax")
local terminal = require("@pencere/terminal")

local b, u, S, SIZE, act = kit.b, kit.u, kit.S, kit.SIZE, kit.act

local diff = {}

local EDITOR = "diff"
diff.EDITOR = EDITOR

-- What of the editor's room goes to a line's numbers and mark, in characters: five for the number
-- before, five for the number after, the mark and the spaces between (a no-break space is as wide as
-- the others and is not cut off the end of a text).
local SPACE = "\u{00A0}"
local NUMBER = 5
-- The gutter's one column: the bar of a change.
local CHANGE = "change"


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
}
diff.state = D

local function key_of(open, file)
	return open.repo .. "#" .. open.number .. ":" .. file.path
end

-- --- What is read of a file ----------------------------------------------------------------------

-- The text of the document, and the decorations of it: a ground for the lines added and taken away
-- (a run of them is one range), the numbers and the mark before each line, the dim words of a hunk's head.
local function build(file)
	local texts = {}
	local grounds, looks, widgets = {}, {}, {}
	local at = 1
	local run = nil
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
		widgets[#widgets + 1] = {
			from = from,
			to = from,
			side = "before",
			-- (No ground of its own: the line's, added or taken away, is what the numbers stand on.)
			background = b.alpha("background", 0),
			widget = {
				{ string.rep(SPACE, NUMBER - #before) .. before .. SPACE, color = "dim" },
				{ string.rep(SPACE, NUMBER - #after) .. after .. SPACE, color = "dim" },
				{ mark .. SPACE, color = ink },
			},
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
	return { text = table.concat(texts, "\n"), grounds = grounds, looks = looks, widgets = widgets, bars = bars }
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

local function current()
	local open = D.open
	if open == nil then
		return nil, nil, nil
	end
	local file = open.files[open.index]
	return open, file, D.kept[key_of(open, file)]
end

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
	begin_syntax(file.path)
	return { redraw = true, editor = { [EDITOR] = { load = entry.built.text } }, keyboard = { field = EDITOR } }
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

-- Opens the diff of `files[index]` of the pull request `info` (`repo`, `number`, `url`, `title`).
function diff.show(info, files, index)
	if files == nil or files[index] == nil then
		return true
	end
	D.open = {
		repo = info.repo,
		number = info.number,
		url = info.url,
		title = info.title,
		files = files,
		index = index,
	}
	D.loaded = nil
	ask()
	local _, _, entry = current()
	if entry ~= nil and entry.state == "ready" and entry.built ~= nil and D.mounted then
		return load_current()
	end
	return true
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
	end_syntax()
	return b.merge({ redraw = true }, u:focus(nil))
end

-- Another file of the pull request: `way` is 1 for the next, -1 for the one before.
function diff.step(way)
	local open = D.open
	if open == nil then
		return nil
	end
	local to = open.index + way
	if open.files[to] == nil then
		return true
	end
	open.index = to
	D.loaded = nil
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
	return true
end

-- The url of the files of the pull request, in the browser.
function diff.url()
	local open = D.open
	return open ~= nil and open.url ~= nil and open.url ~= "" and open.url .. "/files" or nil
end

-- --- What the editor tells ------------------------------------------------------------------------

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
			return { editor = { [EDITOR] = { decorations(entry.built, event.version) } } }
		end
	end
	return nil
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

-- The row at the top: back, which file, what it changes, the other files, GitHub.
local function top(open, file, entry)
	local total = #open.files
	local box = b.div():col():no_shrink():pt(SIZE.head_top):px(SIZE.pad):pb(12):gap(10)
	local row = b.div():row():items_center():gap(12):no_shrink()
	row:child(kit.button("diff-back", "Back", { suffix = "Esc" }))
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
	row:child(
		b.div():row():gap(8):no_shrink():child(b.text("+" .. plus):color("success")):child(
			b.text("\u{2212}" .. minus):color("error")
		)
	)
	row:child(b.spacer())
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
	row:child(kit.button("diff-github", "Open on GitHub", {
		suffix = commands.label("link"),
		tip = "Open the files of the pull request in your browser",
	}))
	box:child(row)
	local what = open.repo .. " #" .. open.number .. " " .. (open.title or "")
	if shown ~= nil and shown.previous ~= nil then
		what = what .. "  (renamed from " .. shown.previous .. ")"
	end
	box:child(b.text(what):text_size(SIZE.small):color("dim"):truncate():min_w(0))
	return box
end

-- The editor's options: read only; a gutter of one column, the bar of the lines added and taken away (the
-- numbers are before each line, two columns of them); no caret and no ground for the caret's line (nothing
-- is typed here, and a caret stood in the text like a mark of the diff); the selection as the person's
-- terminal draws it. The keys that are the page's are not the editor's.
local function editor_options()
	return terminal.editor({
		read_only = true,
		gutter = true,
		gutters = { { name = CHANGE, width = 5, pad = 0 } },
		marks = { bar = 3 },
		caret = { color = false },
		colors = { current_line = false },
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
	return b.editor(EDITOR, editor_options()):grow(1):min_h(0):family("terminal"):bg("background"):focused(true)
end

function diff.view()
	local open, file, entry = current()
	local root = b.div():grow(1):col():min_h(0):min_w(0)
	root:child(top(open, file, entry))
	root:child(b.div():h(1):no_shrink():bg(b.alpha("foreground", 0.1)))
	root:child(body(open, file, entry))
	return root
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
	end
	return nil
end

return diff

-- A new issue: a form beside the list (or over it, in a narrow pane): the repository, the template the
-- repository has (where it has), the title, the words and whether the issue is the person's. Opened from
-- an issue's Create sub-issue it begins with its parent, and the repository is the parent's. The program
-- does the work (`new_options`, `create_issue`); the page asks it what the repository says of itself and
-- tells it what the person chose.
--
-- The draft stays when the form is put away (the words, the title, what was chosen) and goes when the
-- issue is made. Creating is sent once: what GitHub does not take is said in the form, with everything
-- kept, and Create sends the same draft again; where the answer was lost the program looks for the issue
-- itself and says what it found.

local kit = require("../lib/kit")
local commands = require("./commands")
local compose = require("./compose")
local feel = require("./feel")
local icons = require("./icons")
local list = require("./list")
local panel = require("./panel")

local b, u, S, SIZE, act = kit.b, kit.u, kit.S, kit.SIZE, kit.act

local new = {}

local TITLE = "new-title"
local TITLE_FIELD = u:name(TITLE, "field")
local SLOT = "new"
local REPO, TEMPLATE, ASSIGN = "new-repo", "new-template", "new-assign"
local MENU = "new-menu"
local BLANK = "blank"
local SCROLL = "new-scroll"

-- The most characters of a title: the program says no to more.
local TITLE_MOST = 256

-- The gap after the labels of the form.
local GAP = 10

-- The draft and what the form holds: whether it is shown; whether there is a draft; the title (the
-- field's state); the repository chosen (`owner/name`), where the pen's folder is (asked once), what
-- the program said of each repository (`options`, by repository: `{ status, data, error }`); the
-- template chosen (its name; nil is a blank issue) and the one whose words were put in the form last;
-- whether the issue is the person's; the issue it is to be under (`{ info, node }`); whether Create is
-- on its way and why the last did not make it; the menu that is open (`repo` or `template`), its
-- number and its state; the repositories the last issues were made in.
local N = {
	open = false,
	live = false,
	title = { value = "" },
	repo = nil,
	folder = nil,
	folder_asked = false,
	options = {},
	template = nil,
	filled = nil,
	assign = nil,
	parent = nil,
	creating = false,
	error = nil,
	menu = nil,
	serial = 0,
	state = nil,
	recent = nil,
	redraw = false,
}
new.state = N

local function trimmed(words)
	return string.match(words, "^%s*(.-)%s*$") or ""
end

function new.is_open()
	return N.open
end

function new.menu_open()
	return N.open and N.menu ~= nil
end

-- --- What the person's last issues chose -------------------------------------------------------------------

-- The repositories of the last issues, the latest first, and whether the last was the person's: what
-- `boot` said, until an issue is made here.
local function kept()
	if N.recent == nil then
		local told = S.boot ~= nil and S.boot.new or nil
		N.recent = {}
		if told ~= nil and told.repos ~= nil then
			for _, repo in told.repos do
				N.recent[#N.recent + 1] = repo
			end
		end
		if N.assign == nil and told ~= nil and told.assign ~= nil then
			N.assign = told.assign
		end
		if N.assign == nil then
			-- (My issues shows the issues assigned to the person: an issue begins as theirs.)
			N.assign = true
		end
	end
end

-- --- What a repository says of itself ----------------------------------------------------------------------

local function options_of(repo)
	return repo ~= nil and N.options[repo] or nil
end

-- The data the program told of the repository chosen, once it has.
local function chosen()
	local held = options_of(N.repo)
	return held ~= nil and held.status == "ready" and held.data or nil
end

local function template_of(name)
	local data = chosen()
	if data == nil or name == nil then
		return nil
	end
	for _, template in data.templates do
		if template.name == name then
			return template
		end
	end
	return nil
end

-- Asks the program what the repository says of itself.
local function ask(repo)
	if repo == nil then
		return
	end
	N.options[repo] = { status = "loading" }
	kit.call("new_options", { repo = repo }, function(result, err)
		if err then
			N.options[repo] = { status = "failed", error = err.message or err.code }
			return true
		end
		N.options[repo] = { status = "ready", data = result }
		if N.repo == repo and N.template ~= nil and template_of(N.template) == nil then
			N.template, N.filled = nil, nil
		end
		return true
	end)
end

-- The repository a draft begins with: the folder's, else the one of the last issue, else the first one
-- the list shows. Where the person chose none, and the program has said where the folder is.
local function begin_repo()
	if N.repo ~= nil or N.parent ~= nil then
		return
	end
	kept()
	local repo = N.folder or N.recent[1] or list.repos()[1]
	if repo ~= nil then
		N.repo = repo
		ask(repo)
	end
end

-- Asks where the pen's folder is, once.
local function ask_folder()
	if N.folder_asked then
		return
	end
	N.folder_asked = true
	kit.call("folder_repo", {}, function(result)
		if result ~= nil and type(result.repo) == "string" then
			N.folder = result.repo
		end
		if N.open then
			begin_repo()
		end
		return true
	end)
end

-- --- The draft -----------------------------------------------------------------------------------------------

-- Opens the form, on the draft there is or a new one. With `parent` (`{ info, node }`) it is of a
-- sub-issue. The reply that gives the keyboard to the title.
function new.show(parent)
	if N.open then
		return true
	end
	kept()
	N.parent = nil
	if parent ~= nil then
		N.parent = parent
		if N.repo ~= parent.info.repo then
			N.repo, N.template, N.filled = parent.info.repo, nil, nil
		end
	end
	-- (An issue open was put away: it is back where the form goes.)
	panel.close()
	N.live = true
	N.open = true
	-- (What GitHub said to the last Create stays with the draft, put away and back.)
	N.menu = nil
	N.redraw = true
	if N.repo == nil then
		ask_folder()
		begin_repo()
	else
		-- What the repository says is asked again for each form: its templates may have changed.
		ask(N.repo)
	end
	u:field(TITLE_FIELD)
	return u:focus(TITLE_FIELD)
end

-- Puts the form away and keeps the draft. The issue it was opened from (where it was of a sub-issue) is
-- back beside the list, unless `back` is false.
function new.close(back)
	if not N.open then
		return
	end
	N.open = false
	N.menu = nil
	local parent = N.parent
	N.parent = nil
	if parent ~= nil and back ~= false then
		panel.reopen(parent.info)
	end
end

act.new_away = function()
	new.close(false)
end

-- --- Making the issue ----------------------------------------------------------------------------------------

-- Why Create cannot be pressed, where it cannot; nil where it can (or is on its way).
local function why_not()
	if N.creating then
		return nil
	end
	if N.repo == nil then
		return "Choose a repository first"
	end
	local held = options_of(N.repo)
	if held == nil or held.status == "loading" then
		return "Wait for the repository"
	elseif held.status == "failed" then
		return held.error
	elseif held.data.whyNot ~= nil then
		return held.data.whyNot
	end
	local title = trimmed(N.title.value)
	if title == "" then
		return "Give it a title first"
	end
	local length = utf8.len(title)
	if length == nil or length > TITLE_MOST then
		return "A title is up to " .. TITLE_MOST .. " characters"
	end
	if not compose.fits(SLOT) then
		return "The words are up to " .. compose.MOST .. " characters"
	end
	return nil
end

-- Whether Create can be pressed now.
function new.creatable()
	return N.open and not N.creating and why_not() == nil
end

-- The draft is made: what it held goes, and what the next begins with (the repository, whether it is the
-- person's) stays.
local function finish(repo)
	N.live = false
	N.title.value = ""
	N.template, N.filled = nil, nil
	N.parent = nil
	N.error = nil
	N.redraw = true
	compose.reset(SLOT)
	kept()
	for index, each in N.recent do
		if each == repo then
			table.remove(N.recent, index)
			break
		end
	end
	table.insert(N.recent, 1, repo)
end

-- Sends the draft to the program: the issue made is shown beside the list, or why not is said in the
-- form, with what was written kept. The reply.
function new.create()
	if not new.creatable() then
		return true
	end
	local data = chosen()
	local params = {
		repo = N.repo,
		repoId = data.id,
		title = trimmed(N.title.value),
		body = compose.words(SLOT),
		assign = N.assign == true,
	}
	if N.template ~= nil then
		params.template = N.template
	end
	local parent = N.parent
	if parent ~= nil then
		params.parent = parent.node
	end
	N.creating, N.error = true, nil
	kit.call("create_issue", params, function(result, err)
		N.creating = false
		if err then
			N.error = err.message or err.code
			-- (What was typed while it was on its way is not what was sent: the field is made to hold what
			-- the draft does.)
			N.redraw = true
			kit.gather(feel.refused())
			if not N.open then
				-- (The form was put away while it was on its way: why not, and that it may have been made, are
				-- said where the person is.)
				kit.toast(N.error, "warn")
			end
			return true
		end
		local shown = N.open
		finish(result.repo or params.repo)
		N.open = false
		N.menu = nil
		if not shown then
			-- (The form was put away while it was on its way: the issue is in the lists when they come.)
			kit.toast("Issue #" .. tostring(result.number) .. " created", "ok")
			act.view({})
			return true
		end
		local id = result.repo .. "#" .. tostring(result.number)
		panel.show({
			kind = "issue",
			id = id,
			repo = result.repo,
			number = result.number,
			url = result.url,
			title = result.title,
			state = "open",
		})
		-- The list as the program holds it now (the issue is in it where it is the person's), the cursor on it.
		act.view({}, function()
			local line = list.find(id)
			if line ~= nil then
				list.go_to(line.key)
			end
		end)
		kit.toast("Issue #" .. tostring(result.number) .. " created", "ok")
		return u:focus(nil)
	end)
	return true
end

-- --- The values ------------------------------------------------------------------------------------------------

-- The repositories the form can offer, in the order it offers them: the folder's, the last issues', the
-- ones the list shows. `{ key, title, hint, on }`.
local function candidates()
	kept()
	local out, seen = {}, {}
	local function add(repo, why)
		if type(repo) == "string" and repo ~= "" and not seen[repo] then
			seen[repo] = true
			out[#out + 1] = { key = repo, title = repo, hint = why, on = repo == N.repo }
		end
	end
	add(N.folder, "this folder")
	for _, repo in N.recent do
		add(repo, "last used")
	end
	for _, repo in list.repos() do
		add(repo, nil)
	end
	add(N.repo, nil)
	return out
end

-- Whether `words` are the name of a repository as GitHub writes it.
local function repo_name(words)
	local owner, name = string.match(words, "^([%w%.%-_]+)/([%w%.%-_]+)$")
	return owner ~= nil and name ~= nil
end

-- Opens the menu of `which` (`repo` or `template`), or closes it. The reply.
local function open_menu(which)
	if N.menu == which then
		N.menu = nil
		return true
	end
	N.menu = which
	N.serial += 1
	N.state = { query = "", cursor = which == "repo" and N.repo or (N.template or BLANK) }
	return true
end

-- Whether the button of `which` (`repo` or `template`) can be pressed now: the form is open and not on its
-- way, a sub-issue's repository is its parent's, and a repository with no template has none to choose.
function new.choosable(which)
	if not N.open or N.creating then
		return false
	end
	if which == "repo" then
		return N.parent == nil
	end
	local data = chosen()
	return data ~= nil and #data.templates > 0
end

-- Gives the keyboard to the button of `which` (Enter opens its menu, as it does on any button of the form):
-- the palette's way to it. The reply.
function new.choose(which)
	if not new.choosable(which) then
		return true
	end
	return u:focus(which == "repo" and REPO or TEMPLATE)
end

-- Chooses the repository `repo`: what it says of itself is asked, and the template of another is gone.
local function choose_repo(repo)
	if repo == N.repo then
		return
	end
	N.repo = repo
	N.template, N.filled = nil, nil
	N.error = nil
	ask(repo)
end

-- Chooses the template `key` (`blank`, or its name): the title and the words are what it says where the
-- person had written none (or left what the one before it said).
local function choose_template(key)
	local before = template_of(N.filled)
	N.template = key ~= BLANK and key or nil
	local template = template_of(N.template)
	local words = compose.words(SLOT)
	local untouched = function(have, said)
		return trimmed(have) == "" or (said ~= nil and trimmed(have) == trimmed(said))
	end
	if template ~= nil then
		if untouched(N.title.value, before ~= nil and before.title or nil) then
			N.title.value = template.title
			N.redraw = true
		end
		if untouched(words, before ~= nil and before.body or nil) then
			compose.fill(SLOT, template.body)
		end
	elseif before ~= nil then
		-- (A blank issue again: what the template said, and the person left, goes.)
		if trimmed(N.title.value) == trimmed(before.title) then
			N.title.value = ""
			N.redraw = true
		end
		if trimmed(words) == trimmed(before.body) then
			compose.fill(SLOT, "")
		end
	end
	N.filled = N.template
end

-- --- Drawing -----------------------------------------------------------------------------------------------------

-- A row of the form: the name of what is chosen and the control that chooses it.
local function field(label, control, top)
	local row = b.div():row():gap(GAP):no_shrink()
	if top then
		row:items_start()
	else
		row:items_center()
	end
	local name = b.div():w(SIZE.new_label):no_shrink()
	if top then
		name:mt(6)
	end
	name:child(b.text(label):color("dim"):text_size(SIZE.small))
	return row:child(name):child(control)
end

-- The title: a line, the host's field in the form's look.
local function title_box()
	if N.redraw then
		-- The field is drawn again after the form was put away, and what the host kept of it then is not
		-- known (it may hold what it did, or nothing): the kit is told it does not know either, so that
		-- the title the draft has is put in it, whatever it was.
		N.redraw = false
		u:field_text(TITLE_FIELD, false)
	end
	return b.div():grow(1):min_w(0):child(u:input(TITLE, {
		state = N.title,
		label = "Title",
		hint = "Title",
	}))
end

-- The box that says whether the issue is the person's, and presses.
local function assign_box()
	local on = N.assign == true
	local over = u:hovered(ASSIGN) and not N.creating
	local box = b.div()
		:size(16, 16)
		:no_shrink()
		:rounded(4)
		:items_center()
		:justify_center()
		:border(1, on and "accent" or b.alpha("foreground", 0.4))
		:bg(on and "accent" or nil)
		:motion({ seconds = u.theme.motion, color = true })
	if on then
		box:child(icons.tick("background"))
	end
	local row = b.div()
		:row()
		:items_center()
		:gap(9)
		:no_shrink()
		:rounded(6)
		:px(4)
		:py(3)
		:role("checkbox")
		:checked(on)
		:label("Assign yourself")
		:border(1, u:focus_visible(ASSIGN) and u.theme.ring or u.theme.clear)
		:bg(over and b.alpha("foreground", 0.07) or nil)
		:tip("My issues shows the issues assigned to you; the pen remembers this choice")
		:child(box)
		:child(b.text("Assign yourself"))
	if not N.creating then
		kit.buttons[ASSIGN] = true
		row:press(ASSIGN):focusable()
	end
	return row
end

-- What stands where the issue's repository is: the button that opens the menu of them, or, for a
-- sub-issue, the parent's.
local function repo_control()
	if N.parent ~= nil then
		return b.text(N.repo or ""):truncate():min_w(0):tip("A sub-issue is in its parent's repository")
	end
	-- (A button that says what is chosen and opens the menu of the others.)
	return kit.button("new-repo", N.repo or "Choose a repository", {
		chevron = true,
		tip = "The repository of the folder the pen runs in; any you have seen in the lists, or type owner/name",
	})
end

function new.view(width)
	local compact = S.height < SIZE.short
	local head = b.div():col():no_shrink():pt(SIZE.head_top):px(SIZE.pad):pb(14)
	head:child(
		b.div()
			:row()
			:items_center()
			:gap(8)
			:no_shrink()
			:child(b.text("New issue"):text_size(15):weight(700):truncate():min_w(0))
			:child(b.spacer())
			:child(kit.button("new-cancel", "Cancel", { suffix = "Esc", tip = "Close the form; what you wrote is kept" }))
	)
	local form = b.div():col():gap(compact and 8 or 12):pt(14):px(SIZE.pad):pb(SIZE.pad):no_shrink()
	local parent = N.parent
	if parent ~= nil then
		form:child(field(
			"Parent",
			b.div()
				:row()
				:items_center()
				:gap(8)
				:grow(1)
				:min_w(0)
				:child(icons.issue(parent.info.state == "closed"))
				:child(b.text("#" .. tostring(parent.info.number)):color("dim"):no_shrink())
				:child(b.text(parent.title or parent.info.title or ""):truncate():min_w(0))
		))
	end
	form:child(field("Repository", repo_control()))
	local held = options_of(N.repo)
	local data = chosen()
	if held ~= nil and held.status == "loading" then
		form:child(field(
			"",
			b.div():row():items_center():gap(8):no_shrink():child(kit.spinner(14, "quiet")):child(
				b.text("Looking at the repository"):color("dim"):text_size(SIZE.small)
			)
		))
	elseif held ~= nil and held.status == "failed" then
		form:child(field("", b.text(held.error or "GitHub did not say"):color("warning"):wrap():text_size(SIZE.small):min_w(0):grow(1)))
	elseif data ~= nil and data.whyNot ~= nil then
		form:child(field("", b.text(data.whyNot):color("warning"):wrap():text_size(SIZE.small):min_w(0):grow(1)))
	elseif data ~= nil and #data.templates > 0 then
		local template = template_of(N.template)
		form:child(field(
			"Template",
			kit.button("new-template", template ~= nil and template.name or "Blank issue", {
				chevron = true,
				tip = "The repository's issue templates: one fills the title and the words",
			})
		))
	end
	form:child(field("Title", title_box()))
	form:child(field(
		"Description",
		compose.view(SLOT, {
			hint = "Description",
			label = "Description",
			sending = N.creating,
			height = compact and 96 or (parent ~= nil and 120 or 200),
		}):grow(1):min_w(0),
		true
	))
	form:child(b.div():pl(SIZE.new_label + GAP - 4):no_shrink():child(assign_box()))
	local reason = why_not()
	local ready = new.creatable()
	local where = N.repo or "the repository"
	local create = kit.button("new-create", "Create", {
		primary = true,
		disabled = not ready and not N.creating,
		busy = N.creating,
		suffix = commands.label("create_issue"),
		tip = reason or ("Create the issue in " .. where),
	}):h(32)
	local actions = b.div():row():items_start():gap(12):no_shrink():mt(6):pl(SIZE.new_label + GAP):child(create)
	if N.error ~= nil then
		actions:child(
			b.div():row():items_start():gap(8):grow(1):min_w(0):child(
				b.div():size(7, 7):rounded(4):bg("warning"):no_shrink():mt(11)
			):child(b.text(N.error):text_size(SIZE.small):color("warning"):wrap():min_w(0):grow(1):mt(7))
		)
	end
	form:child(actions)
	local box = b.div():id("new-form"):col():grow(1):min_w(0):min_h(0)
	box:child(head)
	box:child(b.div():h(1):bg(b.alpha("foreground", 0.18)):no_shrink())
	box:child(b.div():id(SCROLL):grow(1):min_h(0):scroll():col():child(form))
	return b.div():row():w(width):no_shrink():min_h(0):child(box)
end

-- The menu of the repositories or of the templates, standing by the control that opened it. Drawn last
-- on the page, so that it is the layer in front.
function new.overlay(root)
	if not new.menu_open() then
		return
	end
	local anchor = N.menu == "repo" and REPO or TEMPLATE
	if b.layout.bounds(anchor) == nil then
		N.menu = nil
		return
	end
	if N.menu == "repo" then
		local items = candidates()
		-- What is typed in the field, where it is the name of a repository that is not among them.
		local typed = trimmed(N.state.query or "")
		if repo_name(typed) then
			local known = false
			for _, item in items do
				known = known or item.key == typed
			end
			if not known then
				items[#items + 1] = { key = typed, title = typed, hint = "use this one" }
			end
		end
		root:child(u:picker(MENU .. N.serial, {
			anchor = anchor,
			items = items,
			state = N.state,
			label = "Repository",
			hint = "Find one, or type owner/name",
			width = 340,
			rows = 8,
			empty = "Type owner/name",
		}))
		return
	end
	local data = chosen()
	local items = { { key = BLANK, title = "Blank issue", on = N.template == nil } }
	for _, template in data ~= nil and data.templates or {} do
		items[#items + 1] = { key = template.name, title = template.name, hint = template.about, on = template.name == N.template }
	end
	root:child(u:picker(MENU .. N.serial, {
		anchor = anchor,
		items = items,
		state = N.state,
		label = "Template",
		search = false,
		width = 380,
		rows = #items,
		empty = "No template",
	}))
end

-- --- What the person does ---------------------------------------------------------------------------------------

-- Asks the program again what the repository says (Try again, ⌘R). The reply.
function new.again()
	if N.repo ~= nil then
		ask(N.repo)
	end
	return true
end

-- A press on one of the form's own controls. The reply, or nil where it was not the form's.
function new.press(id)
	if not N.open then
		return nil
	end
	if id == "new-cancel" then
		new.close()
		return u:focus(nil)
	elseif id == "new-create" then
		return new.create()
	elseif id == REPO then
		return open_menu("repo")
	elseif id == TEMPLATE then
		return open_menu("template")
	elseif id == ASSIGN then
		N.assign = not (N.assign == true)
		return u:focus(id)
	end
	return nil
end

-- What the title or a menu did. The reply, or nil where it was not the form's.
function new.action(action)
	local from, kind = action.from, action.kind
	if from == TITLE then
		if kind == "change" then
			if not N.creating then
				N.title.value = action.text
			end
		elseif kind == "submit" then
			-- Enter in the title goes on to the description; it does not make the issue.
			local mods = action.mods or {}
			if not mods.command then
				return compose.focus(SLOT)
			end
		end
		return true
	end
	if type(from) ~= "string" or string.match(from, "^new%-menu%d+$") == nil then
		return nil
	end
	if not N.open or N.menu == nil then
		return true
	end
	local which = N.menu
	if kind == "pick" and action.item ~= nil and action.item.enabled ~= false then
		N.menu = nil
		if which == "repo" then
			choose_repo(action.item.key)
			return u:focus(REPO)
		end
		choose_template(action.item.key)
		return u:focus(TEMPLATE)
	elseif kind == "dismiss" then
		N.menu = nil
		return u:focus(which == "repo" and REPO or TEMPLATE)
	end
	return true
end

-- What Tab goes through, in order, as it stands now: the repository, the template, the title, the
-- description, whether the issue is the person's, Create where it can be pressed, and Cancel.
local function order()
	local names = {}
	for _, name in { REPO, TEMPLATE } do
		if b.layout.bounds(name) ~= nil and kit.buttons[name] then
			names[#names + 1] = name
		end
	end
	names[#names + 1] = TITLE_FIELD
	names[#names + 1] = compose.field(SLOT)
	if b.layout.bounds(ASSIGN) ~= nil and kit.buttons[ASSIGN] then
		names[#names + 1] = ASSIGN
	end
	if new.creatable() and b.layout.bounds("new-create") ~= nil then
		names[#names + 1] = "new-create"
	end
	names[#names + 1] = "new-cancel"
	return names
end

-- Tab (and Shift Tab) goes on to the next field of the form, and round: the library goes through the whole
-- page, and the form is a place of its own. The reply, or nil where the key is not Tab.
function new.tab(event)
	local mods = event.mods or {}
	if not N.open or event.key ~= "tab" or mods.command or mods.control or mods.alt or new.menu_open() then
		return nil
	end
	local names = order()
	local now = compose.typing(SLOT) and compose.field(SLOT) or u:target()
	local at = 0
	for index, name in names do
		if name == now then
			at = index
		end
	end
	local step = mods.shift and -1 or 1
	return u:focus(names[((at - 1 + step) % #names) + 1])
end

-- Esc, which the form takes whoever holds the keyboard. The reply, or nil.
function new.key(event)
	local mods = event.mods or {}
	if event.key == "escape" and not (mods.command or mods.control or mods.alt or mods.shift) then
		new.close()
		return u:focus(nil)
	end
	return nil
end

return new

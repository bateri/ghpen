-- Handing a pull request or an issue to an agent: the form that has the panel (which agent, where it
-- works, where its pane goes, what it is asked to do, and, where the person writes some, words of theirs
-- that end the agent's prompt), and the agents at work. The program does the work (`work_options`,
-- `work_start`: the file of the pull request or the issue, the prompt, the pane of bateri); the page asks
-- it what can be chosen and tells it what the person chose.

local kit = require("../lib/kit")
local commands = require("./commands")
local compose = require("./compose")

local b, u, S, SIZE, act = kit.b, kit.u, kit.S, kit.SIZE, kit.act

local work = {}

-- The most characters of what the person writes for the agent: the program says no to more.
local MOST = 4000

-- The width of the labels, and the gap after them: what the controls and the note under Start are
-- aligned to.
local LABEL, GAP = 64, 10

local AGENT, FOLDER, PLACE, TASK, MENU = "work-agent", "work-folder", "work-place", "work-task", "work-task-menu"

-- What the form holds: the pull request or the issue it is of (`open`, `repo#number`), what the program
-- said can be chosen, what was chosen (a new pull request begins with what the last start chose), the
-- task chosen for each, the start that is on its way (`starting`, the reference), the words of why one
-- did not go, and the menu of the tasks.
local W = {
	open = nil,
	asked = false,
	options = nil,
	agent = nil,
	-- A pull request is worked on in a worktree of its own, and the pane is a tab: what the first form says
	-- until a start has chosen otherwise.
	folder = "worktree",
	place = "tab",
	remembered = false,
	tasks = {},
	starting = nil,
	errors = {},
	menu = false,
	serial = 0,
	state = nil,
}
work.state = W

-- The key the form, the words kept for it and the agent at work are of: the pull request or the issue
-- that is open in the panel.
function work.of(info)
	return info.repo .. "#" .. info.number
end

local function slot_of(ref)
	return "work:" .. ref
end

function work.is_open()
	return W.open ~= nil
end

function work.id()
	return W.open
end

local function trimmed(words)
	return string.match(words, "^%s*(.-)%s*$") or ""
end

-- Whether the words for the agent are few enough to be sent.
local function prompt_fits()
	if W.open == nil then
		return true
	end
	local length = utf8.len(trimmed(compose.words(slot_of(W.open))))
	return length ~= nil and length <= MOST
end

-- What the program said can be chosen, once it has.
local function chosen()
	return W.options ~= nil and W.options.status == "ready" and W.options.data or nil
end

-- The name of the agent chosen, or nil.
local function agent_name()
	local data = chosen()
	if data ~= nil then
		for _, each in data.agents do
			if each.id == W.agent then
				return each.name
			end
		end
	end
	return nil
end

-- Whether the folder the pen began in is the repository of `info`: where it is not (or where that is not
-- known) the agent finds the repository or takes it, and "This folder" is not a place to work.
local function holds(info)
	local data = chosen()
	local repo = data ~= nil and data.folder.repo or nil
	return type(repo) == "string" and string.lower(repo) == string.lower(info.repo)
end

-- The folder the start will use: "This folder" only where it holds the repository.
local function folder_of(info)
	if W.folder == "here" and not holds(info) then
		return "worktree"
	end
	return W.folder
end

-- --- The tasks of a pull request ----------------------------------------------------------------------

-- Every task is in the menu in every state; one that does not apply is dim and says why.
local function tasks(detail)
	local failing = detail.checks ~= nil and detail.checks.failed > 0
	local changes = detail.review ~= nil and (detail.review.decision == "changes" or (detail.review.unresolved or 0) > 0)
	-- (`why` is nil where the task applies: not written as `x and nil or y`, which is always `y`.)
	local function unless(applies, why)
		if applies then
			return nil
		end
		return why
	end
	return {
		{ id = "fix-checks", name = "Fix the failing checks", why = unless(failing, "No check failed") },
		{ id = "conflicts", name = "Resolve the conflicts", why = unless(detail.conflicting == true, "No conflicts") },
		{ id = "comments", name = "Address the review comments", why = unless(changes, "No changes requested") },
		{ id = "review", name = "Review it", why = unless(detail.mine ~= true, "You opened this pull request") },
		{ id = "continue", name = "Continue the work", why = nil },
	}
end

-- The task the form begins with, by the state of the pull request: the checks, the conflicts, the
-- changes asked for, a review where it is another's, else the work goes on.
local function default_task(list)
	for _, each in { "fix-checks", "conflicts", "comments", "review" } do
		for _, task in list do
			if task.id == each and task.why == nil then
				return task
			end
		end
	end
	return list[#list]
end

-- The task chosen for `ref` (kept while it still applies), else the one the state says.
local function task_of(ref, detail)
	local list = tasks(detail)
	local kept = W.tasks[ref]
	for _, task in list do
		if task.id == kept and task.why == nil then
			return task, list
		end
	end
	return default_task(list), list
end

-- --- Opening -----------------------------------------------------------------------------------------

-- Puts what the last start chose into the form, once for a run of the page (what is chosen after is not
-- undone). What the program says is not there (an agent that is not installed) is let go when it says
-- what can be chosen.
local function remember()
	if W.remembered then
		return
	end
	W.remembered = true
	local kept = S.boot ~= nil and S.boot.work or nil
	if kept == nil then
		return
	end
	if kept.agent ~= nil then
		W.agent = kept.agent
	end
	if kept.folder == "here" or kept.folder == "worktree" then
		W.folder = kept.folder
	end
	if kept.place == "split" or kept.place == "tab" then
		W.place = kept.place
	end
end

-- Asks the program what can be chosen, once for a form. The keyboard goes to the choice of the agent
-- when it comes, so that the arrows choose.
local function ask(ref)
	if W.asked then
		return
	end
	W.asked = true
	W.options = { status = "loading" }
	kit.call("work_options", {}, function(result, err)
		if not W.asked then
			return true
		end
		if err then
			W.options = { status = "failed", error = err.message or err.code }
			return true
		end
		W.options = { status = "ready", data = result }
		local known = false
		for _, each in result.agents do
			known = known or each.id == W.agent
		end
		if not known then
			W.agent = result.agents[1] ~= nil and result.agents[1].id or nil
		end
		if W.open == ref and W.agent ~= nil and u.holder == "page" then
			return u:focus(AGENT .. ":" .. W.agent)
		end
		return true
	end)
end

-- Opens the form for the pull request or the issue `info` (what the panel has open). The reply.
function work.open(info, detail)
	if info == nil or (info.kind ~= "pull" and info.kind ~= "issue") or detail == nil then
		return true
	end
	remember()
	W.open = work.of(info)
	W.menu = false
	-- What can be chosen is asked again for each form: where the pen's folder is may have changed.
	W.asked, W.options = false, nil
	W.errors[W.open] = nil
	ask(W.open)
	return u:focus(nil)
end

-- Puts the form away. The words for the agent are kept for the pull request or the issue.
function work.close()
	W.open = nil
	W.menu = false
	return u:focus(nil)
end

function work.menu_open()
	return W.open ~= nil and W.menu
end

-- Whether the agent can be started now.
function work.startable()
	local data = chosen()
	return W.open ~= nil
		and W.starting == nil
		and data ~= nil
		and data.unavailable == nil
		and W.agent ~= nil
		and prompt_fits()
end

-- Hands the pull request or the issue over to the program. The reply.
function work.start(info, detail)
	if info == nil or detail == nil or not work.startable() or W.open ~= work.of(info) then
		return true
	end
	local ref = W.open
	local slot = slot_of(ref)
	W.starting, W.errors[ref] = ref, nil
	local words = trimmed(compose.words(slot))
	local params = {
		repo = info.repo,
		number = info.number,
		kind = info.kind,
		agent = W.agent,
		folder = folder_of(info),
		place = W.place,
	}
	if info.kind == "pull" then
		params.task = (task_of(ref, detail)).id
	end
	if words ~= "" then
		params.prompt = words
	end
	kit.call("work_start", params, function(_, err)
		W.starting = nil
		if err then
			W.errors[ref] = err.message or err.code
			return true
		end
		-- Done: the words went with it, the form is put away and the pull request with it. The list shows
		-- the agent on its line.
		compose.reset(slot)
		W.errors[ref] = nil
		if W.open == ref then
			W.open, W.menu = nil, false
		end
		if act.panel_close ~= nil then
			act.panel_close()
		end
		return u:focus(nil)
	end)
	return true
end

-- --- Drawing -----------------------------------------------------------------------------------------

-- A choice among a few words, side by side: the one chosen is lit, one that cannot be chosen is dim and
-- says why in its tip. Each is a control named `<id>:<key>`; only the chosen one is in the order of the
-- keyboard (as a group of radio buttons is), and the arrows move the choice.
local function choice(id, items, value, label)
	local t = u.theme
	local row = b.div()
		:row()
		:items_center()
		:gap(0)
		:p(2)
		:no_shrink()
		:rounded(t.radius.control + 2)
		:bg(b.alpha("foreground", 0.05))
		:border(1, b.alpha("foreground", 0.17))
		:role("radiogroup")
		:label(label)
	for _, each in items do
		local name = id .. ":" .. each.key
		local on = each.key == value
		local over = u:hovered(name) and each.off == nil
		local words = b.text(each.title):text_size(SIZE.small):weight(on and 700 or 400):color(on and "foreground" or "dim")
		local part = b.div()
			:row()
			:items_center()
			:justify_center()
			:h(26)
			:px(10)
			:no_shrink()
			:rounded(t.radius.control)
			:role("radio")
			:checked(on)
			:label(each.title)
			:bg(on and b.alpha("foreground", 0.14) or over and b.alpha("foreground", 0.07) or nil)
			:border(1, u:focus_visible(name) and t.ring or on and b.alpha("foreground", 0.22) or t.clear)
			:motion({ seconds = t.motion, color = true })
		if each.off == nil then
			kit.buttons[name] = true
			part:press(name)
			if on then
				part:focusable()
			end
			words:color(on and "foreground" or over and "foreground" or "dim")
		else
			-- (A control that cannot be chosen is not pressed; its words are dim and its tip says why.)
			words:opacity(0.42)
		end
		part:child(words)
		if each.tip ~= nil then
			part:tip(each.tip)
		end
		row:child(part)
	end
	return row
end

-- A row of the form: what is chosen and the control that chooses it.
local function field(label, control, top)
	local row = b.div():row():gap(GAP):no_shrink()
	if top then
		row:items_start()
	else
		row:items_center()
	end
	local name = b.div():w(LABEL):no_shrink()
	if top then
		name:mt(6)
	end
	name:child(b.text(label):color("dim"):text_size(SIZE.small))
	return row:child(name):child(control)
end

local function agents_control(data)
	local items = {}
	for _, each in data.agents do
		items[#items + 1] = { key = each.id, title = each.name }
	end
	if #items == 0 then
		return b.text("None installed"):color("dim"):text_size(SIZE.small)
	end
	return b.div():row():no_shrink():child(choice(AGENT, items, W.agent, "Agent"))
end

local function folder_control(data, info)
	local who = agent_name() or "The agent"
	local here = holds(info)
	local items = {
		{
			key = "here",
			title = "This folder",
			off = not here and true or nil,
			tip = here and ("Work in " .. (data.folder.name or "the folder this was opened in"))
				or (type(data.folder.repo) == "string" and ("This folder holds " .. data.folder.repo) or "This folder is not a GitHub repository"),
		},
		{
			key = "worktree",
			title = "New worktree",
			tip = here and (who .. " makes a worktree of this folder")
				or (who .. " finds " .. info.repo .. " beside this folder, or clones it there, and makes the worktree"),
		},
	}
	return b.div():row():no_shrink():child(choice(FOLDER, items, folder_of(info), "Folder"))
end

local function place_control()
	return b.div():row():no_shrink():child(choice(PLACE, {
		{ key = "split", title = "Split right", tip = "Open the agent in a pane to the right of this one" },
		{ key = "tab", title = "New tab", tip = "Open the agent in a tab of its own" },
	}, W.place, "Pane"))
end

-- The task, as a value that opens its menu. As wide as its longest choice, so that choosing another
-- changes the words and not the button.
local function task_control(task, list)
	local t = u.theme
	local open = work.menu_open()
	kit.buttons[TASK] = true
	local over = u:hovered(TASK)
	local longest = 0
	for _, each in list do
		longest = math.max(longest, utf8.len(each.name))
	end
	local row = b.div()
		:row()
		:items_center()
		:gap(9)
		:h(t.size.control)
		:w(longest * 8 + 56)
		:no_shrink()
		:px(10)
		:rounded(t.radius.control)
		:press(TASK)
		:focusable()
		:role("button")
		:label("Task: " .. task.name)
		:bg(over and b.alpha("foreground", 0.12) or b.alpha("foreground", 0.08))
		:border(1, (open or u:focus_visible(TASK)) and t.ring or b.alpha("foreground", 0.14))
		:motion({ seconds = t.motion, color = true })
		:tip("What the agent is asked to do")
	row:child(b.text(task.name):color("foreground"):truncate():min_w(0):grow(1))
	row:child(kit.icon("chevron-down", 13, "dim"))
	return b.div():row():no_shrink():min_w(0):child(row)
end

-- The note under Start where the pull request or the issue was written by someone who has not written
-- to the project before: what the agent reads is theirs.
local function outside_note(info)
	local owner = string.match(info.repo, "^([^/]+)") or info.repo
	local t = u.theme
	local person = b.canvas({
		b.path():circle(6, 4.2, 2):stroke(1.2, "dim"),
		b.path():move_to(2.4, 10.4):cubic_to(2.4, 8.4, 4, 6.8, 6, 6.8):cubic_to(8, 6.8, 9.6, 8.4, 9.6, 10.4):stroke(1.2, "dim"),
	}):size(12, 12):no_shrink():mt(2)
	return b.div()
		:row()
		:items_start()
		:gap(8)
		:no_shrink()
		:pl(LABEL + GAP)
		:child(person)
		:child(
			b.text("Written by someone outside " .. owner .. " (first-time contributor)")
				:text_size(SIZE.tiny + 0.5)
				:color("dim")
				:wrap()
				:min_w(0)
				:grow(1)
		)
end

local function why_not()
	local data = chosen()
	if data ~= nil and data.unavailable ~= nil then
		return data.unavailable
	end
	if not prompt_fits() then
		return "A prompt is up to " .. MOST .. " characters"
	end
	return nil
end

-- What the form shows, as the whole of the panel's content: its head and the form under it.
function work.view(info, detail)
	local ref = work.of(info)
	local slot = slot_of(ref)
	local data = chosen()
	local starting = W.starting == ref
	local head = b.div():col():no_shrink():pt(SIZE.head_top):px(SIZE.pad):pb(14)
	head:child(
		b.div()
			:row()
			:items_center()
			:gap(8)
			:no_shrink()
			:child(b.text("Work on " .. info.repo .. " #" .. info.number):text_size(15):weight(700):truncate():min_w(0))
			:child(b.spacer())
			:child(kit.button("work-cancel", "Cancel", { suffix = "Esc", tip = "Back to the " .. (info.kind == "pull" and "pull request" or "issue") }))
	)
	head:child(
		b.text(detail ~= nil and detail.title or info.title):color(b.alpha("foreground", 0.85)):truncate():min_w(0):mt(6)
	)
	local form = b.div():col():gap(12):pt(14):px(SIZE.pad):pb(SIZE.pad):no_shrink()
	if W.options == nil or W.options.status == "loading" then
		form:child(
			b.div():row():items_center():gap(8):no_shrink():child(kit.spinner(14, "quiet")):child(
				b.text("Looking at what can be chosen"):color("dim"):text_size(SIZE.small)
			)
		)
	elseif data == nil then
		form:child(
			b.text(W.options.error or "The program did not say what can be chosen"):color("warning"):wrap():text_size(SIZE.small)
		)
	else
		form:child(field("Agent", agents_control(data)))
		form:child(field("Folder", folder_control(data, info)))
		form:child(field("Pane", place_control()))
		local task, list = nil, nil
		if info.kind == "pull" then
			task, list = task_of(ref, detail)
			form:child(field("Task", task_control(task, list)))
		end
		local words = compose.view(slot, {
			hint = "More, such as: push when the checks pass",
			label = "Prompt",
			sending = starting,
			height = 64,
		})
		words:grow(1):min_w(0)
		form:child(field("Prompt", words, true))
		local ready = work.startable()
		local who = agent_name()
		local why = why_not()
		local start = kit.button("work-start", who ~= nil and ("Start " .. who) or "Start", {
			primary = true,
			disabled = not ready,
			busy = starting,
			suffix = commands.label("work_start"),
			tip = ready
					and (string.format(
						"Start %s in %s, on %s #%d",
						who or "the agent",
						W.place == "tab" and "a new tab" or "a pane to the right",
						info.repo,
						info.number
					))
				or why
				or "Choose an agent first",
		}):h(32)
		local actions = b.div():row():items_start():gap(12):no_shrink():mt(6):pl(LABEL + GAP):child(start)
		local problem = W.errors[ref] or why
		if problem ~= nil then
			actions:child(
				b.div():row():items_start():gap(8):grow(1):min_w(0):child(
					b.div():size(7, 7):rounded(4):bg("warning"):no_shrink():mt(11)
				):child(b.text(problem):text_size(SIZE.small):color("warning"):wrap():min_w(0):grow(1):mt(7))
			)
		end
		form:child(actions)
		if detail ~= nil and detail.outside == true then
			form:child(outside_note(info))
		end
	end
	local box = b.div():col():grow(1):min_w(0):min_h(0)
	box:child(head)
	box:child(b.div():h(1):bg(b.alpha("foreground", 0.18)):no_shrink())
	box:child(b.div():grow(1):min_h(0):scroll():col():child(form))
	return box
end

-- The menu of the tasks, standing by the Task value: every task, the one chosen lit, one that does not
-- apply dim with why at its end. Drawn last on the page, so that it is the layer in front.
function work.overlay(root, info, detail)
	if not work.menu_open() or info == nil or detail == nil or info.kind ~= "pull" then
		return
	end
	if b.layout.bounds(TASK) == nil then
		W.menu = false
		return
	end
	local ref = work.of(info)
	local task, list = task_of(ref, detail)
	local items = {}
	for _, each in list do
		items[#items + 1] = { key = each.id, title = each.name, hint = each.why, enabled = each.why == nil }
	end
	if W.state == nil then
		W.state = { query = "", cursor = task.id }
	end
	root:child(u:picker(MENU .. W.serial, {
		anchor = TASK,
		items = items,
		state = W.state,
		label = "Task",
		search = false,
		width = 410,
		rows = #items,
		empty = "No task",
	}))
end

-- --- What the person does ------------------------------------------------------------------------

-- Opens the menu of the tasks, or closes it. The reply.
local function menu()
	if work.menu_open() then
		W.menu = false
		return true
	end
	W.menu, W.state = true, nil
	W.serial += 1
	return true
end

-- A press on a control of the form, by its name. The reply, or nil where it is not the form's.
function work.press(id, info, detail)
	if W.open == nil then
		return nil
	end
	if id == "work-cancel" then
		return work.close()
	elseif id == "work-start" then
		return work.start(info, detail)
	elseif id == TASK then
		return menu()
	end
	local row, key = string.match(id, "^(work%-%a+):(.+)$")
	if row == AGENT then
		W.agent = key
	elseif row == FOLDER then
		W.folder = key
	elseif row == PLACE then
		W.place = key
	else
		return nil
	end
	return u:focus(id)
end

-- What the menu of the tasks said. The reply, or nil where it was not the menu's.
function work.action(action)
	if type(action.from) ~= "string" or string.match(action.from, "^work%-task%-menu%d+$") == nil then
		return nil
	end
	if W.open == nil or not W.menu then
		return true
	end
	if action.kind == "pick" and action.item ~= nil and action.item.enabled ~= false then
		W.tasks[W.open] = action.item.key
		W.menu = false
		return u:focus(TASK)
	elseif action.kind == "dismiss" then
		W.menu = false
		return u:focus(TASK)
	end
	return true
end

-- What Tab goes through, in order: the choice made in each control, the task, the words for the agent,
-- Start where it can be pressed, and Cancel.
local function order(info)
	local names = {}
	for _, control in { { AGENT, W.agent }, { FOLDER, info ~= nil and folder_of(info) or W.folder }, { PLACE, W.place } } do
		local name = control[2] ~= nil and (control[1] .. ":" .. control[2]) or nil
		if name ~= nil and b.layout.bounds(name) ~= nil then
			names[#names + 1] = name
		end
	end
	if b.layout.bounds(TASK) ~= nil then
		names[#names + 1] = TASK
	end
	if W.open ~= nil and chosen() ~= nil then
		names[#names + 1] = compose.field(slot_of(W.open))
	end
	if work.startable() and b.layout.bounds("work-start") ~= nil then
		names[#names + 1] = "work-start"
	end
	names[#names + 1] = "work-cancel"
	return names
end

-- Tab (and Shift Tab) goes on to the next field of the form, and round: the library goes through the
-- whole page, and the form is a place of its own. The reply, or nil where the key is not Tab.
function work.tab(event, info)
	local mods = event.mods or {}
	if W.open == nil or event.key ~= "tab" or mods.command or mods.control or mods.alt or work.menu_open() then
		return nil
	end
	local names = order(info)
	local slot = slot_of(W.open)
	local now = compose.typing(slot) and compose.field(slot) or u:target()
	local at = 0
	for index, name in names do
		if name == now then
			at = index
		end
	end
	local step = mods.shift and -1 or 1
	return u:focus(names[((at - 1 + step) % #names) + 1])
end

-- The keys of the form while it is open: Esc takes the keyboard from the words, or closes the form;
-- the arrows choose in the control that has the keyboard. A reply, or nil.
function work.key(event, info)
	if W.open == nil then
		return nil
	end
	local mods = event.mods or {}
	local plain = not (mods.command or mods.control or mods.alt or mods.shift)
	local slot = slot_of(W.open)
	if compose.typing(slot) then
		return compose.key(event, work.startable() and "work-start" or nil)
	end
	if event.key == "escape" and plain then
		return work.close()
	elseif plain and (event.key == "left" or event.key == "right") then
		local row, key = string.match(u:target() or "", "^(work%-%a+):(.+)$")
		local items = nil
		local data = chosen()
		if row == AGENT and data ~= nil then
			items = {}
			for _, each in data.agents do
				items[#items + 1] = { key = each.id }
			end
		elseif row == FOLDER then
			items = { { key = "here", off = info ~= nil and not holds(info) }, { key = "worktree" } }
		elseif row == PLACE then
			items = { { key = "split" }, { key = "tab" } }
		end
		if items == nil then
			return true
		end
		local at = 1
		for index, each in items do
			if each.key == key then
				at = index
			end
		end
		local to = at + (event.key == "right" and 1 or -1)
		while items[to] ~= nil and items[to].off do
			to += (event.key == "right" and 1 or -1)
		end
		if items[to] == nil then
			return true
		end
		if row == AGENT then
			W.agent = items[to].key
		elseif row == FOLDER then
			W.folder = items[to].key
		else
			W.place = items[to].key
		end
		return u:focus(row .. ":" .. items[to].key)
	elseif plain and (event.key == "up" or event.key == "down" or event.key == "j" or event.key == "k") then
		-- (The pull request stays: the list does not move under the form.)
		return true
	end
	return nil
end

-- --- The agent at work ---------------------------------------------------------------------------

-- The agent that works on `ref` (`{ agent, idle }`, as the topic's `working` says), or nil.
function work.agent_of(ref)
	local working = S.topic ~= nil and S.topic.working or nil
	if ref == nil or working == nil then
		return nil
	end
	return working[ref]
end

-- Takes the keyboard to the pane of the agent that works on `ref`: the program knows the pane and asks
-- bateri. Nothing is said where it went (the keyboard is there); where it did not, why. The reply.
function work.go_to(ref)
	if work.agent_of(ref) == nil then
		return true
	end
	kit.call("go_to_agent", { id = ref }, function(_, err)
		if err then
			kit.toast(err.message or err.code or "bateri did not go to the agent's pane", "warn")
		end
		return true
	end)
	return true
end

act.agent_of = work.agent_of
act.go_to_agent = work.go_to

return work

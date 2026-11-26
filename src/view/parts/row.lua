-- The kinds of line in the list: the head of a group, a pull request, an issue and a notification.
-- They are only drawn here; what a press on one does is in list.lua. The columns are fixed (a table:
-- nothing moves as the rows change): the shape, the repository by its shortest name, the number, the
-- title that gives way, the checks, the word that says why the row is where it is, and the date.

local kit = require("../lib/kit")
local commands = require("./commands")
local icons = require("./icons")

local b, u, S, SIZE = kit.b, kit.u, kit.S, kit.SIZE

local row = {}

-- The name a line answers the pointer by.
function row.name(key)
	return "row:" .. key
end

-- What stands on the line's ground while the pointer is over it, and what the chosen line is.
local function ground(look)
	if look.selected then
		return b.alpha("accent", 0.37), b.alpha("accent", 0.7)
	elseif look.hovered then
		return b.alpha("foreground", 0.07), b.alpha("foreground", 0)
	end
	return nil, b.alpha("foreground", 0)
end

-- A line of the list, inset from both sides, with a thin frame that is only seen when chosen.
local function line(name, look)
	local fill, frame = ground(look)
	return b.div()
		:press(name)
		:role("menu_item")
		:row()
		:items_center()
		:h(SIZE.row)
		:w_full()
		:px(9)
		:rounded(7)
		:bg(fill)
		:border(1, frame)
		:motion({ seconds = u.theme.motion, color = true })
end

-- The arrow of a group's head, which points at its lines where they are open and turns to them as the
-- group opens (and back as it folds), where the terminal's kit turns what it draws.
local function arrow(key, closed)
	local drawn = icons.arrow(true)
	if not kit.has("element.transform") or drawn.transform == nil then
		return icons.arrow(closed)
	end
	return drawn
		:id("arrow:" .. key)
		:transform({ rotate = closed and 0 or 90 })
		:motion({ transform = true, seconds = 0.24 })
end

-- The head of a group: its arrow, its name and how many it holds. It is as tall as a row, with four
-- points above it that set it apart from the group before.
function row.group(item, look)
	local group = item.group
	local inner = line(row.name(item.key), look)
		:gap(10)
		:label(string.format("%s, %d", group.name, group.count))
		:selected(look.selected)
		:expanded(not group.folded)
	inner:child(arrow(item.key, group.folded))
	if group.key == "inbox:unread" or group.key == "inbox:read" then
		inner:child(icons.inbox(group.key == "inbox:unread"))
	end
	inner:child(b.text(group.name):weight(700):color(group.folded and "dim" or "foreground"):no_shrink())
	inner:child(b.text(tostring(group.count)):text_size(SIZE.small):color("dim"):no_shrink())
	if group.key == "inbox:unread" then
		-- At its end, the whole of what U does for one: every notification, not only the ones drawn.
		inner:child(b.spacer())
		inner:child(kit.button("mark-all", "Mark all as read", {
			small = true,
			suffix = commands.label("mark_all"),
			busy = S.marking_all,
			tip = "Mark all your notifications read on GitHub, not only the ones listed here",
		}))
	end
	return b.div():h(SIZE.row + SIZE.group_gap):pt(SIZE.group_gap):px(9):no_shrink():child(inner)
end

-- The colour a word of state is in.
local WORDS = { Conflicts = "warning", Changes = "error", Approved = "success", Waiting = "dim" }

-- The checks of a pull request: a tick, a cross and how many failed, a ring while they run, nothing
-- where it has none. The slot keeps its width.
local function checks(pull)
	local slot = b.div():w(SIZE.checks):no_shrink():row():items_center():gap(4)
	if pull.checks == "pass" then
		slot:child(icons.tick()):label("Checks passed")
	elseif pull.checks == "fail" then
		slot:child(icons.cross())
		if (pull.failed or 0) > 0 then
			slot:child(b.text(tostring(pull.failed)):text_size(SIZE.small):color("error"):no_shrink())
		end
		slot:label(string.format("%d checks failed", pull.failed or 0))
	elseif pull.checks == "run" then
		slot:child(kit.spinner(12, "warning")):label("Checks running")
	end
	return slot
end

-- The name the agent's mark on the line of `ref` answers the pointer by, and the dot that says it stopped.
function row.agent_name(ref)
	return "agent:" .. ref
end
function row.idle_name(ref)
	return "agent-idle:" .. ref
end

-- The agent that works on a pull request or an issue, after its title: a button that says where it goes,
-- `Go to Claude`, with a ring turning while the agent's pane writes and a dot of warning where it has
-- written nothing for a while (the agent is done, or it waits for the person: which of them cannot be
-- told, so the tip says both). Where the list is narrow it is the ring or the dot alone. A press on it
-- takes the keyboard to the agent's pane.
local function agent(ref, working, whole)
	local t = u.theme
	local name = row.agent_name(ref)
	kit.buttons[name] = true
	local over = u:hovered(name)
	local held = over and u:pressed(name)
	local go = "Go to " .. working.agent
	local mark = b.div()
		:press(name)
		:role("button")
		:row()
		:items_center()
		:gap(6)
		:h(SIZE.bar_control + 4)
		:px(whole and 7 or 2)
		:no_shrink()
		:rounded(t.radius.control)
		:bg(held and t.control_press or over and t.control_hover or whole and t.control or nil)
		:border(1, whole and b.alpha("foreground", over and 0.22 or 0.1) or t.clear)
		:motion({ seconds = t.motion, color = true })
	if working.idle then
		local stopped = working.agent .. " has stopped: it is done, or it waits for you"
		local dot = b.div():size(7, 7):rounded(4):bg("warning")
		if kit.has("motion.loop") then
			dot:motion({ loop = { seconds = 1.6, opacity = 0.35 } })
		end
		mark:label(go .. ", " .. stopped):tip(stopped .. ". Go to its pane"):child(
			b.div():id(row.idle_name(ref)):size(12, 12):items_center():justify_center():no_shrink():child(dot)
		)
		if whole then
			mark:child(b.text(go):text_size(SIZE.small):color("warning"):no_shrink())
		end
		return mark
	end
	mark:label(go .. ", at work"):tip(working.agent .. " works on it. Go to its pane"):child(kit.spinner(12, "accent"))
	if whole then
		mark:child(b.text(go):text_size(SIZE.small):color("accent"):no_shrink())
	end
	return mark
end

local function column(width, element, right)
	local box = b.div():w(width):no_shrink():row()
	if right then
		box:justify_end()
	end
	return box:child(element)
end

-- What a row says aloud.
local function spoken(item)
	local pull = item.row
	local words = pull.repo
	if pull.number ~= nil then
		words = words .. " #" .. tostring(pull.number)
	end
	words = words .. ", " .. pull.title
	if pull.checks == "pass" then
		words = words .. ", checks passed"
	elseif pull.checks == "fail" then
		words = words .. string.format(", %d %s failing", pull.failed or 0, (pull.failed or 0) == 1 and "check" or "checks")
	elseif pull.checks == "run" then
		words = words .. ", checks running"
	end
	if pull.word ~= nil and pull.word ~= "" then
		words = words .. ", " .. pull.word
	elseif pull.reason ~= nil and pull.reason ~= "" then
		words = words .. ", " .. pull.reason
	end
	if pull.unread == true then
		words = words .. ", unread"
	end
	return words
end

local function labels(info)
	return b.div():row():items_center():gap(6):no_shrink():child(icons.dot("#" .. info.color)):child(
		b.text(info.name):text_size(SIZE.tiny):color("dim"):no_shrink()
	)
end

-- A row of any of the lists. `o`: `dated` and `labelled` say whether there is room for the date and
-- the labels, `list` the list shown.
function row.item(item, look, o)
	local pull = item.row
	local el = line(row.name(item.key), look):gap(10):label(spoken(item)):selected(look.selected)
	local state = pull.state
	if pull.kind == "pr" or pull.kind == "issue" or pull.kind == "discussion" or pull.kind == "release" then
		el:child(icons.subject(pull.kind, state))
	else
		el:child(icons.other())
	end
	el:child(column(o.dated and SIZE.repo or SIZE.narrow_repo, b.text(pull.short):text_size(SIZE.small):color("dim"):truncate()))
	el:child(column(
		SIZE.number,
		b.text(pull.number ~= nil and ("#" .. tostring(pull.number)) or ""):text_size(SIZE.small):color("dim"):truncate()
	))
	local unread = pull.unread == true
	el:child(b.text(pull.title):weight(unread and 700 or 400):grow(1):min_w(0):truncate())
	-- The agent that is on it (a pull request or an issue; its pane is named for its reference).
	if o.working ~= nil and pull.number ~= nil and (pull.kind == "pr" or pull.kind == "issue") then
		local ref = pull.repo .. "#" .. tostring(pull.number)
		if o.working[ref] ~= nil then
			el:child(agent(ref, o.working[ref], o.dated))
		end
	end
	if o.labelled and pull.kind == "issue" and o.list ~= "inbox" then
		for index, info in pull.labels or {} do
			if index > 3 then
				break
			end
			el:child(labels(info))
		end
	end
	if o.list == "inbox" then
		-- (The Inbox says why each is there, whatever it is: its checks are for the pull request's panel.)
		el:child(column(
			SIZE.reason,
			b.text(pull.reason or ""):text_size(SIZE.small):color(b.alpha("foreground", 0.8)):truncate()
		))
	elseif pull.kind == "pr" then
		el:child(checks(pull))
		if o.list == "reviews" then
			el:child(column(SIZE.author, b.text(pull.author or ""):text_size(SIZE.small):color("dim"):truncate()))
		else
			local word = pull.word or ""
			el:child(column(
				SIZE.word,
				b.text(word):text_size(SIZE.small):color(WORDS[word] or "dim"):truncate()
			))
		end
	elseif pull.kind ~= "issue" then
		el:child(column(
			SIZE.reason,
			b.text(pull.reason or ""):text_size(SIZE.small):color(unread and "foreground" or "dim"):truncate(),
			true
		))
	end
	if o.dated then
		el:child(column(SIZE.date, b.text(pull.date or ""):text_size(SIZE.small):color("dim"):no_shrink(), true))
	end
	return b.div():h(SIZE.row):px(9):no_shrink():child(el)
end

return row

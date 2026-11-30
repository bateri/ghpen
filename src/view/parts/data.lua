-- What the program tells and what the page asks of it (docs/calls.md): `boot`, the topic `lists`, `view`.

local kit = require("../lib/kit")
local kept = require("../lib/kept")
local feel = require("./feel")
local list = require("./list")
local panel = require("./panel")

local b, S, act = kit.b, kit.S, kit.act

local data = {}

local LISTS = { mine = true, reviews = true, inbox = true, issues = true }

-- Takes a list of the program's (the answer of `view`).
local function apply(snap)
	-- (A list the person has gone from since is not the one shown.)
	if snap.list ~= S.list then
		return
	end
	S.snap = snap
	list.load(snap)
end

-- The folds as the program takes them: nothing where none were made (an empty table is no map).
local function folds()
	for _ in S.folds do
		return S.folds
	end
	return nil
end

-- Tells the program what the page looks at (the list, the words of the filter, the groups folded) and
-- takes the list it answers with. `after`, where there is one, is called when the program has answered.
function act.view(params, after)
	local topic = S.topic
	if topic == nil or topic.link ~= "ready" then
		return
	end
	if params.filter ~= nil then
		S.filter = params.filter
	end
	-- The calls run at the same time in the program: each is numbered, so that one told late does not
	-- undo a later one.
	S.view_seq = (S.view_seq or 0) + 1
	local seq = S.view_seq
	local search = S.list == "search" and S.search ~= nil and { kind = S.search.kind, query = S.search.query } or nil
	local asked = { list = S.list, filter = S.filter ~= "" and S.filter or nil, folds = folds(), seq = seq, search = search }
	kit.call("view", asked, function(result, err)
		if result and seq == S.view_seq then
			apply(result)
		elseif err then
			S.view_error = err.message or err.code
		end
		if after ~= nil then
			after()
		end
		return true
	end)
end

-- Goes to the list `key`: the words of the filter were the other list's, and go with it.
function act.go(key)
	if LISTS[key] ~= true or key == S.list then
		return
	end
	S.list = key
	S.search = nil
	S.filter = ""
	if act.field_clear ~= nil then
		act.field_clear()
	end
	-- (What is open beside the list was a line of the list gone from.)
	panel.close()
	kit.call("remember_list", { list = key })
	act.view({})
end

-- Goes to what GitHub finds for `query` (`kind`: `pulls` or `issues`): a list of its own, which Esc leaves
-- for the list the person was on. `title` is what the head's button calls it.
function act.search(kind, query, title)
	if S.list ~= "search" then
		S.back_list = S.list
	end
	S.search = { kind = kind, query = query, title = title or ("Search: " .. query) }
	S.list = "search"
	S.filter = ""
	if act.field_clear ~= nil then
		act.field_clear()
	end
	panel.close()
	act.view({})
end

-- Leaves the search for the list the person came from.
function act.leave_search()
	if S.list == "search" then
		act.go(S.back_list or "mine")
	end
end

-- Asks GitHub for the lists again; the same for `Check again` and `Try again`.
function act.refresh()
	if S.refreshing then
		return
	end
	S.refreshing = true
	panel.refresh()
	kit.call("refresh", {}, function(_, err)
		if err then
			S.refreshing = false
		end
		return true
	end)
end

-- Marks the notification of `row` as read on GitHub (the program tells GitHub once and does not send it
-- again). The row goes to the read ones as the program says so, and the cursor goes to the next unread
-- one (else the one before it).
function act.mark_read(row)
	if row == nil or row.thread == nil or row.unread ~= true then
		return true
	end
	local onward = list.next_unread(row.id)
	kit.call("mark_read", { thread = row.thread }, function(_, err)
		if err then
			kit.toast("It could not be marked as read: " .. (err.message or err.code), "warn")
			kit.gather(feel.refused())
			return true
		end
		list.want(onward)
		act.view({})
		return true
	end)
	return true
end

-- Takes the notification of `row` out of the Inbox (Done): GitHub keeps it in its list of the done, and ghpen
-- does not bring it back. The cursor goes to the row after it (else before it), and the panel, where it was
-- on this notification, to that row.
function act.done(row)
	if row == nil or row.thread == nil then
		return true
	end
	local onward = list.neighbour_row(row.id)
	local was_open = panel.id() == row.id
	kit.call("done", { thread = row.thread }, function(_, err)
		if err then
			if err.code == "may-have-been-sent" then
				kit.toast("It may be done. Look at it on GitHub before trying again.", "warn")
			else
				kit.toast("It could not be done: " .. (err.message or err.code), "warn")
			end
			kit.gather(feel.refused())
			return true
		end
		act.view({})
		if was_open then
			if onward ~= nil then
				list.want(onward.id)
				panel.show(onward)
			else
				panel.close()
			end
		end
		return true
	end)
	return true
end

-- Marks every notification read, up to the moment of the Inbox that is in view: the ones that came after it
-- stay unread. GitHub does it for all of them, not the ones the list draws.
function act.mark_all_read()
	local at = S.snap ~= nil and S.snap.updated or nil
	if S.marking_all or S.list ~= "inbox" or at == nil then
		return true
	end
	S.marking_all = true
	kit.call("mark_all_read", { at = at }, function(_, err)
		S.marking_all = false
		if err then
			if err.code == "may-have-been-sent" then
				kit.toast("It may have gone through. Look at it on GitHub before trying again.", "warn")
			else
				kit.toast("They could not be marked as read: " .. (err.message or err.code), "warn")
			end
			kit.gather(feel.refused())
			return true
		end
		kit.toast("Marked every notification as read", "ok")
		act.view({})
		return true
	end)
	return true
end

-- The menu of what is done with the notification the other button pressed: Mark as read and Done. The menu's
-- number says which menu a pick is of (one that is gone does nothing). The reply, or nil where the press was not
-- on a notification.
local MENU = "row-menu"
local menu = { serial = 0, id = nil }

function act.row_menu(event)
	local row = list.context(event)
	if row == nil or S.list ~= "inbox" or row.thread == nil then
		return nil
	end
	menu.serial += 1
	menu.id = row.id
	local entries = {
		{ key = menu.serial .. "|read", title = "Mark as read", keys = "u", enabled = row.unread == true },
		{ key = menu.serial .. "|done", title = "Done", keys = "y" },
	}
	return kit.u:menu(MENU, entries, { at = { x = event.x, y = event.y } })
end

-- What a pick of that menu chose. The reply, or nil where it was not the menu's.
function act.row_menu_pick(action)
	if action.from ~= MENU or action.kind ~= "menu" then
		return nil
	end
	local serial, what = string.match(action.entry, "^(%d+)|(%a+)$")
	local item = menu.id ~= nil and list.find(menu.id) or nil
	if serial == nil or tonumber(serial) ~= menu.serial or item == nil then
		return true
	end
	if what == "read" then
		return act.mark_read(item.row)
	elseif what == "done" then
		return act.done(item.row)
	end
	return true
end

-- Keeps how wide what stands beside the list was left; nothing is waited for.
function act.panel_width(width)
	kit.call("panel_width", { width = width })
end

-- Signs in to `gh` in a pane of bateri.
function act.sign_in()
	kit.call("sign_in", {}, function(_, err)
		if err then
			kit.toast(err.message or "The pane could not be opened", "warn")
		end
		return true
	end)
end

-- What the checks that finished say, for a toast: how it went, and where.
local function finished_words(item)
	local where = item.repo .. " #" .. item.number
	if item.result == "pass" then
		return "Checks passed \u{B7} " .. where, "ok"
	end
	local failed = item.failed or 1
	return string.format("%d %s failed \u{B7} %s", failed, failed == 1 and "check" or "checks", where), "warn"
end

-- The topic of the lists: told as the program has something new (whether `gh` is there and signed in,
-- who the person is, the dots of the tabs, the agents at work, the checks that finished).
local function listen()
	b.subscribe("lists", {}, function(told)
		local before = S.topic ~= nil and S.topic.generation or nil
		local was_working = S.topic ~= nil and S.topic.working or nil
		S.topic = told
		S.refreshing = false
		-- An agent that stopped is heard, and so are checks that ended: the line says it and the toast
		-- says which (`feel.lua`).
		kit.gather(feel.agents(was_working, told.working, S.now or 0))
		local news, ding = feel.checks(told.finished)
		if news ~= nil then
			for _, item in news do
				local words, tone = finished_words(item)
				kit.toast(words, tone)
			end
			kit.gather(ding)
		end
		if told.link == "ready" and told.generation ~= before then
			act.view({})
		end
		return kit.take(true)
	end, function(err)
		S.topic_error = err.message or err.code
		return kit.take(true)
	end)
end

-- Boots: what the program knows of `gh` and of where it runs, and what the page left for itself, are asked
-- at once, and the lists are asked for when both have come: what was left is put back before the first list
-- is asked for, and nothing a person could do before the answers comes to be written over by them (the page
-- is a boot screen until then). `restore(was, failed)` puts what was left back and says what to draw.
function data.start(restore)
	local left, failed, answered = nil, false, false
	-- (Each answer asks: the one that comes second finds both here.)
	local function begin()
		if S.boot == nil or not answered or S.remembered then
			return nil
		end
		S.remembered = true
		local reply = restore(left, failed)
		listen()
		return reply
	end
	kit.call("boot", {}, function(boot, err)
		if err then
			S.boot_error = err.message or err.code
			return true
		end
		S.boot = boot
		if boot.panel ~= nil and act.keep_width ~= nil then
			act.keep_width(boot.panel)
		end
		if boot.list ~= nil and LISTS[boot.list] == true then
			S.list = boot.list
		end
		return begin() or true
	end)
	kept.read(function(was, after_failure)
		left, failed, answered = was, after_failure, true
		return kit.take(begin() or true)
	end)
end

return data

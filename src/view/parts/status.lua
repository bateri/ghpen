-- The line under the page: the line of keys (the library's `u:status`): what the keyboard does here,
-- each key said once. Refresh has no button anywhere, so its key is always here. The two at the end
-- of the line open the palette and the card of keys, which hold the rest.

local kit = require("../lib/kit")
local commands = require("./commands")
local diff = require("./diff")
local head = require("./head")
local list = require("./list")
local new = require("./new")
local panel = require("./panel")
local help = require("./help")
local review = require("./review")
local work = require("./work")

local b, u, S, act = kit.b, kit.u, kit.S, kit.act

local status = {}

-- How wide each hint is laid out, points, by the element that is its words: the library guesses the
-- width of an element, drops what does not fit by its guesses, and a guess that is short lets the line
-- run off a narrow pane.
local WIDTHS = setmetatable({}, { __mode = "k" })

-- The keys whose caps hold a word, by how many letters it has (the others are one sign: an arrow, the
-- command key or a letter).
local NAMED = { enter = 5, space = 5, escape = 3, home = 4, ["end"] = 3, tab = 3 }

-- How wide the caps of `specs` and the words `words` are laid out, as measured on the line drawn: a
-- cap of one sign is 16 points and a cap of a word 10 and 6 for each letter, 5 between the parts and
-- 8 on each side; a letter of the words is the library's own 6.6 (it adds 24 for the whole line). In
-- the cells of a terminal nothing was measured, and the library's own guess stands (nil).
local function measure(specs, words)
	if b.draws == nil or b.draws().cells == true then
		return nil
	end
	local width = 16
	for _, spec in specs do
		for part in string.gmatch(spec, "[^+]+") do
			local count = NAMED[part] or 1
			width += (count == 1 and 16 or 10 + 6 * count) + 5
		end
	end
	return width + utf8.len(words) * 6.6
end

-- The caps of the keys `specs`, as the library draws them, and the words `words` of what they do.
local function keyed(specs, words)
	local row = b.div():row():items_center():gap(5):no_shrink()
	for _, spec in specs do
		row:child(u:kbd(spec))
	end
	row:child(b.text(words))
	WIDTHS[row] = measure(specs, words)
	return row
end

-- The keys of a hint, as the library draws them, and its words. `ids` are commands.
local function hint(ids, words)
	local specs = {}
	for _, id in ids do
		local first = commands.first(id)
		if first ~= nil then
			specs[#specs + 1] = first
		end
	end
	return keyed(specs, words)
end

-- The items of a group of the line, but those whose key a button on the page carries already (a key is
-- written once on a screen: "Try again" has the key of refresh in it, and the line does not say it too).
local function unshown(group)
	local kept = {}
	for _, item in group do
		local label = commands.label(item.key)
		if label == nil or not kit.shown_keys[label] then
			kept[#kept + 1] = item
		end
	end
	return kept
end

-- The line of keys, of the items `parts` (`start`, `finish`), each as wide as it is laid out.
local function line(parts)
	parts = { start = unshown(parts.start or {}), finish = unshown(parts.finish or {}) }
	for _, group in { parts.start or {}, parts.finish or {} } do
		for _, item in group do
			if item.width == nil and type(item.words) ~= "string" then
				item.width = WIDTHS[item.words]
			end
		end
	end
	return u:status("status", parts)
end

-- The two keys at the end of the line: the palette and the card of keys.
function status.finish()
	local finish = {}
	if S.width >= 620 then
		finish[#finish + 1] = {
			key = "palette",
			words = hint({ "palette" }, "commands"),
			press = true,
			tip = "Find a command",
			priority = 2,
		}
	end
	finish[#finish + 1] = {
		key = "help",
		words = hint({ "help" }, "keys"),
		press = true,
		tip = "Show the keys",
		priority = 9,
	}
	return finish
end

-- Where the card of keys is open the line says nothing: the card says every key once.
local function under_the_card()
	return help.is_open()
end

function status.view()
	if under_the_card() then
		return line({ start = {}, finish = {} })
	end
	local start = {}
	local typing = head.typing()
	if head.typing() and head.words() ~= "" then
		start[#start + 1] = { key = "move", words = hint({ "up", "down" }, "move"), priority = 8 }
		start[#start + 1] = { key = "open", words = hint({ "open" }, "open"), priority = 7 }
		start[#start + 1] = { key = "clear", words = hint({ "back" }, "clear"), priority = 6 }
		start[#start + 1] = { key = "refresh", words = hint({ "refresh" }, "refresh"), priority = 3 }
		return line({ start = start, finish = status.finish() })
	end
	if new.menu_open() then
		-- A menu of the form of a new issue is open: it has the keyboard.
		start[#start + 1] = { key = "move", words = hint({ "up", "down" }, "move"), priority = 8 }
		start[#start + 1] = { key = "choose", words = keyed({ "enter" }, "choose"), priority = 7 }
		start[#start + 1] = { key = "close", words = keyed({ "escape" }, "close the menu"), priority = 6 }
		return line({ start = start, finish = status.finish() })
	end
	if new.is_open() then
		-- The form of a new issue: Tab goes through its fields (Create has its key in it).
		start[#start + 1] = { key = "field", words = keyed({ "tab" }, "next field"), priority = 8 }
		start[#start + 1] = { key = "refresh", words = hint({ "refresh" }, "refresh"), priority = 3 }
		return line({ start = start, finish = status.finish() })
	end
	if panel.is_open() and work.menu_open() then
		-- The menu of the tasks is open: it has the keyboard.
		start[#start + 1] = { key = "move", words = hint({ "up", "down" }, "move"), priority = 8 }
		start[#start + 1] = { key = "choose", words = keyed({ "enter" }, "choose"), priority = 7 }
		start[#start + 1] = { key = "close", words = keyed({ "escape" }, "close the menu"), priority = 6 }
		return line({ start = start, finish = status.finish() })
	end
	if panel.is_open() and (review.is_open() or work.is_open()) then
		-- The review of the pull request, or the form of Work on, is being written: Tab goes through its
		-- fields, and the arrows choose what it says.
		start[#start + 1] = { key = "field", words = keyed({ "tab" }, "next field"), priority = 8 }
		start[#start + 1] = { key = "choose", words = keyed({ "left", "right" }, "choose"), priority = 7 }
		start[#start + 1] = { key = "refresh", words = hint({ "refresh" }, "refresh"), priority = 3 }
		return line({ start = start, finish = status.finish() })
	end
	if panel.is_open() then
		-- A pull request or an issue is open: where it has the pane the arrows read it and j and k go on
		-- to the next; beside the list the arrows move the list, and Tab goes into the panel.
		local kind = panel.info().kind
		local what = kind == "pull" and "pull request" or kind == "issue" and "issue" or kind == "discussion" and "discussion" or "notification"
		if S.covered then
			start[#start + 1] = { key = "move", words = hint({ "up", "down" }, "scroll"), priority = 8 }
			start[#start + 1] = { key = "next", words = keyed({ "j", "k" }, "next " .. what), priority = 7 }
		else
			start[#start + 1] = { key = "move", words = hint({ "up", "down" }, "move"), priority = 8 }
			if u:target() == nil then
				start[#start + 1] = { key = "open", words = hint({ "open" }, "open"), priority = 7 }
			end
			start[#start + 1] = { key = "into", words = keyed({ "tab" }, u:target() == nil and "into the " .. what or "next"), priority = 7 }
			start[#start + 1] = { key = "read", words = keyed({ "space" }, "scroll"), priority = 6 }
			if u:target() == nil and commands.enabled(commands.get("go_to_agent")) then
				start[#start + 1] = { key = "go_to_agent", words = hint({ "go_to_agent" }, "go to the agent"), priority = 6 }
			end
			if u:target() == nil and commands.enabled(commands.get("mark_read")) then
				start[#start + 1] = { key = "mark_read", words = hint({ "mark_read" }, "mark read"), priority = 4 }
			end
			if u:target() == nil and commands.enabled(commands.get("done")) then
				start[#start + 1] = { key = "done", words = hint({ "done" }, "done"), priority = 4 }
			end
			if u:target() == nil and commands.enabled(commands.get("new_issue")) then
				-- (Left out where the button of the head has its key: a key is written once on a screen.)
				start[#start + 1] = { key = "new_issue", words = hint({ "new_issue" }, "new issue"), priority = 5 }
			end
			if u:target() == nil and commands.enabled(commands.get("lists")) then
				start[#start + 1] = { key = "lists", words = hint({ "lists" }, "more lists"), priority = 5 }
			end
		end
		start[#start + 1] = { key = "refresh", words = hint({ "refresh" }, "refresh"), priority = 3 }
		return line({ start = start, finish = status.finish() })
	end
	if list.count() > 0 then
		start[#start + 1] = { key = "move", words = hint({ "up", "down" }, "move"), priority = 8 }
		start[#start + 1] = { key = "open", words = hint({ "open" }, "open"), priority = 7 }
	end
	if commands.enabled(commands.get("go_to_agent")) then
		local working = work.agent_of(panel.agent_ref())
		start[#start + 1] = {
			key = "go_to_agent",
			words = hint({ "go_to_agent" }, "go to " .. (working ~= nil and working.agent or "the agent")),
			priority = 6,
		}
	end
	if commands.enabled(commands.get("mark_read")) then
		start[#start + 1] = { key = "mark_read", words = hint({ "mark_read" }, "mark read"), priority = 4 }
	end
	if commands.enabled(commands.get("done")) then
		start[#start + 1] = { key = "done", words = hint({ "done" }, "done"), priority = 4 }
	end
	if not typing and commands.enabled(commands.get("new_issue")) then
		start[#start + 1] = { key = "new_issue", words = hint({ "new_issue" }, "new issue"), priority = 5 }
	end
	if not typing and commands.enabled(commands.get("lists")) then
		start[#start + 1] = { key = "lists", words = hint({ "lists" }, S.width < kit.SIZE.beside and "lists" or "more lists"), priority = 5 }
	end
	if head.field.value ~= "" then
		start[#start + 1] = { key = "clear", words = hint({ "back" }, "clear the filter"), priority = 5 }
	end
	start[#start + 1] = { key = "refresh", words = hint({ "refresh" }, "refresh"), priority = 3 }
	return line({ start = start, finish = status.finish() })
end

-- The line of the diff of a file: the keys of where the keyboard is (a key a button on the page carries is
-- not said twice).
function status.diff()
	if under_the_card() then
		return line({ start = {}, finish = {} })
	end
	local start = {}
	local refresh = { key = "refresh", words = hint({ "refresh" }, "refresh"), priority = 3 }
	if diff.typing() then
		-- (Esc and ⌘Enter are on the buttons of the field.)
		start[#start + 1] = { key = "next", words = keyed({ "tab" }, "to the buttons"), priority = 5 }
		start[#start + 1] = refresh
	elseif diff.talking() then
		start[#start + 1] = { key = "talk_reply", words = hint({ "talk_reply" }, "reply"), priority = 8 }
		start[#start + 1] = { key = "talk_next", words = hint({ "talk_next" }, "next conversation"), priority = 7 }
		start[#start + 1] = { key = "talk_back", words = hint({ "talk_back" }, "back to the code"), priority = 6 }
		start[#start + 1] = { key = "diff_review", words = hint({ "diff_review" }, "review"), priority = 4 }
		start[#start + 1] = refresh
	else
		start[#start + 1] = { key = "move", words = keyed({ "up", "down" }, "line"), priority = 8 }
		start[#start + 1] = { key = "lines", words = keyed({ "shift+up", "shift+down" }, "lines"), priority = 7 }
		start[#start + 1] = { key = "diff_comment", words = hint({ "diff_comment" }, "comment"), priority = 9 }
		start[#start + 1] = { key = "talk_next", words = hint({ "talk_next" }, "next conversation"), priority = 6 }
		if diff.two() then
			start[#start + 1] = { key = "diff_sides", words = keyed({ "h", "l" }, "sides"), priority = 5 }
		end
		if diff.switchable() then
			start[#start + 1] = { key = "diff_view", words = hint({ "diff_view" }, diff.two_words()), priority = 5 }
		end
		start[#start + 1] = { key = "page", words = keyed({ "space" }, "page down"), priority = 5 }
		start[#start + 1] = { key = "diff_review", words = hint({ "diff_review" }, "review"), priority = 4 }
		start[#start + 1] = refresh
	end
	return line({ start = start, finish = status.finish() })
end

-- The line where there is no list: Tab goes on, Check again is `⌘R`.
function status.empty()
	return line({ start = { { key = "refresh", words = hint({ "refresh" }, "refresh"), priority = 3 } } })
end

function status.connect()
	return line({
		start = { { key = "next", words = keyed({ "tab" }, "next"), priority = 5 } },
		-- (The palette holds what the screen's buttons do.)
		finish = { { key = "palette", words = hint({ "palette" }, "commands"), press = true, tip = "Find a command", priority = 2 } },
	})
end

function status.action(action)
	if action.from ~= "status" or action.kind ~= "press" then
		return false
	end
	if action.key == "palette" or action.key == "help" then
		act.run(action.key)
	end
	return true
end

return status

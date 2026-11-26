-- The card of lists, which the button of the head and `g` open: the lists a person can go to, one a
-- line with what it is and its key, which goes to it from the card too where it is typed first. It is
-- the kit's palette (a field that finds, the arrows, Enter, Esc).

local kit = require("../lib/kit")

local u, S, act = kit.u, kit.S, kit.act

local lists = {}

local L = { open = false, state = nil, query = "", serial = 0 }
lists.state = L

-- The lists: what each is called on the button of the head and on the tab, what it says of itself in
-- the card, and its key.
lists.ALL = {
	{ key = "mine", title = "My pull requests", hint = "Opened by you", keys = "1", command = "list_mine" },
	{ key = "reviews", title = "Reviews", hint = "Asked of you", keys = "2", command = "list_reviews" },
	{ key = "inbox", title = "Inbox", hint = "Your notifications", keys = "3", command = "list_inbox" },
	{ key = "issues", title = "My issues", hint = "Assigned to you", keys = "4", command = "list_issues" },
}

-- What the head's button calls the list that is shown.
function lists.name(key)
	key = key or S.list
	for _, each in lists.ALL do
		if each.key == key then
			return each.title
		end
	end
	return "A list"
end

function lists.is_open()
	return L.open
end

-- Opens the card, the cursor on the list that is shown. A card of its own each time: the host keeps
-- the text of a field of the same name, and one opened again would begin with the words of the last.
function lists.show()
	L.serial += 1
	L.state = { query = "", cursor = S.list, field = { value = "" } }
	L.query = ""
	L.open = true
end

function lists.hide()
	L.open = false
end

local function items()
	local out = {}
	for _, each in lists.ALL do
		local hint = each.hint
		if each.key == "inbox" and S.topic ~= nil and S.topic.dots ~= nil and S.topic.dots.inbox then
			hint = "Unread notifications"
		elseif each.key == "reviews" and S.topic ~= nil and S.topic.dots ~= nil and S.topic.dots.reviews then
			hint = "Waiting for you"
		end
		out[#out + 1] = { key = each.key, title = each.title, hint = hint, keys = each.keys, list = each.key }
	end
	return out
end

function lists.view(root)
	if not L.open then
		return
	end
	root:child(u:palette("lists" .. L.serial, {
		items = items(),
		state = L.state,
		label = "Lists",
		hint = "Go to a list",
		rows = kit.card_rows(),
		footer = {
			{ keys = "enter", title = "Open" },
			{ keys = "escape", title = "Close" },
		},
	}))
end

-- What the person did to the card. Whether it was the card's, and the reply.
function lists.action(action)
	if type(action.from) ~= "string" or string.match(action.from, "^lists%d+$") == nil then
		return nil
	end
	if action.kind == "dismiss" then
		L.open = false
	elseif action.kind == "query" then
		local text = action.text or ""
		local first = (L.query or "") == ""
		L.query = text
		L.state.cursor = nil
		-- A key the card writes by a list, typed first into the empty field, goes to that list as it does
		-- with the card away (`g` then `3` is the inbox).
		if first and string.match(text, "^[1-4]$") ~= nil then
			for _, each in lists.ALL do
				if each.keys == text then
					L.open = false
					act.go(each.key)
					return true
				end
			end
		end
	elseif action.kind == "pick" then
		L.open = false
		act.go(action.item.list)
	end
	return true
end

return lists

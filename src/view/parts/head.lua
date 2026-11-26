-- The head of the list, over it and as wide as it is: the list that is shown (its name, its count, and
-- the card of lists it opens) with the filter at the right, or, where the page is wide, the tabs of the
-- lists in the button's place. Each is where it is and as wide as it is whatever the list is doing: what
-- is under the cursor and what is typed change nothing in it. The head is one row; where it has no room
-- for both the filter has a row of its own. Refresh is never here: its key is on the line of keys.

local kit = require("../lib/kit")
local commands = require("./commands")
local lists = require("./lists")

local b, u, S, SIZE, act = kit.b, kit.u, kit.S, kit.SIZE, kit.act

local head = {}

-- The field's state: what it holds.
local F = { value = "" }
head.field = F

local FIELD = u:name("filter", "field")

-- Puts the keyboard in the field, for `/`.
function head.focus()
	return u:focus(FIELD)
end

-- Puts the keyboard back on the page, where the list has the arrows. The library is told too
-- (`u:focus(nil)`): a reply alone moves the host's keyboard and leaves the library sending Enter
-- and Esc to the field.
function head.leave()
	return u:focus(nil)
end

-- The most characters of a filter or a search the program takes (a longer one is refused); the field
-- holds no more than that.
local WORDS_MOST = 200

local function clamped(text)
	local length = utf8.len(text)
	if length ~= nil and length > WORDS_MOST then
		return string.sub(text, 1, utf8.offset(text, WORDS_MOST + 1) - 1)
	end
	return text
end

-- Puts `text` in the field and tells the program.
function head.set(text)
	text = clamped(text)
	F.value = text
	S.filter = text
	act.view({})
end

-- Whether the keyboard is in the field.
function head.typing()
	return u.holder == FIELD
end

-- The words of the field, with no space around them.
function head.words()
	return (string.match(F.value, "^%s*(.-)%s*$"))
end

-- Another list was gone to: the words were the other's, and go with it.
act.field_clear = function()
	F.value = ""
end

-- What the filter did. Whether it was the head's, and its reply.
function head.action(action)
	local from, kind = action.from, action.kind
	if from == "filter" then
		if kind == "change" then
			head.set(action.text)
		elseif kind == "submit" then
			-- Enter in the field is Enter on the list: the row the cursor is on opens, and the keyboard
			-- goes back to the page.
			local reply = act.enter ~= nil and act.enter() or nil
			return b.merge(reply, head.leave())
		elseif kind == "escape" then
			-- The first escape clears the field, the next leaves it.
			if F.value ~= "" then
				head.set("")
			else
				return head.leave()
			end
		end
		return true
	elseif from == "filter-clear" and kind == "press" then
		head.set("")
		return head.focus()
	end
	return nil
end

-- The number the list's button says: what the program counted, nothing while the list has not come.
local function count_words()
	local snap = S.snap
	if snap == nil or snap.phase ~= "ready" or snap.list ~= S.list then
		return nil
	end
	return tostring(snap.count)
end

-- The most of a list's name the button shows; a longer one is cut with the kit's mark. Where the list
-- has less room, less of it, so that the head stays one row.
local NAME_MOST = 26

-- The list that is shown: its name and its count, and the mark of the card it opens.
local function lists_button()
	return kit.button("lists", lists.name(), {
		bold = true,
		count = count_words(),
		chevron = true,
		tip = "Go to another list, key " .. (commands.label("lists") or "g"),
	})
end

-- Whether the head has the tabs: the page is wide enough (its width alone says it).
function head.tabbed()
	return S.width >= SIZE.tabs_from
end

-- The dot of a tab: lit where the list has something waiting, its place kept where not.
local function dot(lit, id)
	local el = b.div():size(6, 6):rounded(3):no_shrink():bg(lit and "accent" or b.alpha("accent", 0)):motion({
		seconds = u.theme.motion,
		color = true,
	})
	if lit then
		el:id(id):label("Waiting")
	end
	return el
end

-- Whether the list `key` has something waiting for the person, as the program last told it.
local function waiting(key)
	local dots = S.topic ~= nil and S.topic.dots or nil
	if dots == nil then
		return false
	end
	return (key == "reviews" and dots.reviews == true) or (key == "inbox" and dots.inbox == true)
end

-- A tab: its key and its name, the one of the list shown lit as the list's button is; the tabs of the
-- reviews and the inbox with a dot in a place of their own, there whether the dot is or not, so that the
-- tabs do not move as it comes and goes.
local function tab(one)
	local t = u.theme
	local id = "tab:" .. one.key
	kit.buttons[id] = true
	local current = S.list == one.key
	local over = u:hovered(id)
	local held = over and u:pressed(id)
	local key = commands.label(one.command) or ""
	-- (The dot is for the eye; the tab says as much to a screen reader.)
	local lit = (one.key == "reviews" or one.key == "inbox") and waiting(one.key)
	local el = b.div()
		:press(id)
		:focusable()
		:role("tab")
		:label(lit and one.title .. ", waiting" or one.title)
		:selected(current)
		:tip("Go to " .. one.title .. ", key " .. key)
		:row()
		:items_center()
		:gap(6)
		:h(t.size.control)
		:px(9)
		:no_shrink()
		:rounded(t.radius.control)
		:bg(current and t.control or held and t.control_press or over and t.control_hover or t.clear)
		:border(1, u:focus_visible(id) and t.ring or t.clear)
		:motion({ seconds = t.motion, color = true })
		:child(b.text(key):text_size(SIZE.tiny):color("dim"):no_shrink())
		:child(
			b.text(one.title)
				:weight(current and 700 or 500)
				:color(current and t.ink or b.alpha("foreground", 0.72))
				:no_shrink()
		)
	if one.key == "reviews" or one.key == "inbox" then
		el:child(dot(waiting(one.key), one.key == "inbox" and "inbox-unread" or "reviews-waiting"))
	end
	return el
end

local function tabs()
	local row = b.div():id("tabs"):row():items_center():gap(2):no_shrink()
	for _, one in lists.ALL do
		row:child(tab(one))
	end
	-- More: the card of lists, which finds the folder's repository and searches GitHub.
	row:child(kit.button("more", "More", { chevron = true, tip = "Go to a repository's pull requests, or search GitHub" }))
	return row
end

-- The words the filter says it filters.
local function what()
	if S.list == "reviews" then
		return "Filter reviews"
	elseif S.list == "inbox" then
		return "Filter notifications"
	elseif S.list == "issues" then
		return "Filter issues"
	elseif S.list == "search" then
		return "Filter the results"
	end
	return "Filter pull requests"
end

-- "4 of 39" while the filter has words, what it lets through of what the list holds.
local function matched_words()
	local snap = S.snap
	if F.value == "" or snap == nil or snap.phase ~= "ready" or snap.list ~= S.list then
		return nil
	end
	return string.format("%d of %d", snap.matched, snap.total)
end

-- The filter, a field of the same width whatever it holds: how many it lets through is inside it, at
-- its end, and so is what clears it. `width` is nil where the field has the whole of its row.
local function filter_box(width)
	local trail = {}
	local words = matched_words()
	if words ~= nil then
		trail[#trail + 1] = b.text(words):text_size(SIZE.small):color("dim"):no_shrink()
	end
	if F.value ~= "" then
		trail[#trail + 1] = u:icon_button("filter-clear", { icon = "close", label = "Clear the filter", keys = "escape" })
	elseif not head.typing() then
		trail[#trail + 1] = u:kbd(commands.first("filter"), { quiet = true })
	end
	local field = u:input("filter", {
		state = F,
		label = what(),
		hint = what(),
		trail = trail,
		escape = true,
	})
	local box = b.div():id("filter-box"):child(field)
	if width ~= nil then
		return box:w(width):no_shrink()
	end
	return box:grow(1):min_w(0)
end

-- Whether the head has room for the button of New issue at its end, beside the filter (as wide as it is
-- whole): the list's room less the margins, what the head has already (the tabs, or the button of the
-- lists), the filter and the button. Where it has not, the key is on the line of keys.
local function holds_new(width)
	local least = head.tabbed() and SIZE.tabbed_least + (SIZE.filter - SIZE.tab_filter) or SIZE.stacked + SIZE.filter
	return width >= least + 10 + SIZE.new_button
end

-- The head, `width` points wide: the list's room.
function head.view(width)
	local stacked = width < SIZE.stacked
	local bar = b.div():row():items_center():gap(10):pt(SIZE.head_top):pb(SIZE.head_bottom):px(SIZE.pad):no_shrink()
	bar:child(head.tabbed() and tabs() or lists_button())
	bar:child(b.spacer())
	if not stacked then
		-- (With the tabs the filter has what they leave: the whole of its hint where the page has room.)
		local roomy = S.width >= SIZE.tabs_from + SIZE.filter - SIZE.tab_filter + 20
		bar:child(filter_box(head.tabbed() and not roomy and SIZE.tab_filter or SIZE.filter))
		if holds_new(width) then
			-- (Dim while a form is open: one at a time.)
			local busy = S.new_open or act.forms_open ~= nil and act.forms_open()
			bar:child(kit.button("new-issue", "New issue", {
				suffix = commands.label("new_issue"),
				disabled = busy,
				tip = busy and "A form is open" or "Write an issue on GitHub",
			}))
		end
	end
	local box = b.div():col():no_shrink():child(bar)
	if stacked then
		box:child(b.div():px(SIZE.pad):pb(8):child(filter_box(nil)))
	end
	return box
end

return head

-- The list: the groups as lines, the line the cursor is on, and what moves it and what a press on a
-- line does (a group's line folds it; a row's is chosen). The program holds the model (what the filter
-- lets through, the groups, the order); the page keeps the cursor and draws the lines that are in view.

local kit = require("../lib/kit")
local virtual = require("../lib/virtual")
local row = require("./row")

local b, u, S, SIZE, act = kit.b, kit.u, kit.S, kit.SIZE, kit.act

local list = {}

local ID = "list"
local HEAD = SIZE.row + SIZE.group_gap

-- The lines as the program last told them: `items` one for each (`{ kind, key, group, row }`),
-- `tops` where each starts (and where the last ends), `at` the place of a key. `moves` counts the times
-- the person put the cursor somewhere (a key, a press), not the times a new list moved it; `seen` is
-- the list and the filter the lines were last made for.
local L = {
	items = {},
	tops = { 0 },
	at = {},
	cursor = nil,
	cursor_group = nil,
	moves = 0,
	seen = nil,
	want = nil,
	hold = nil,
}
list.state = L

-- The room under the last line of the list (what `virtual` is told: `trail`).
local TRAIL = 6

local function index_of(key)
	return key ~= nil and L.at[key] or nil
end

-- The line the cursor goes to where its line is gone from a list of the same view (a pull request was
-- merged, a notification read): the next one that is still there, else the one before.
local function neighbour(old_items, old_at, key, at)
	local index = old_at[key]
	if index == nil then
		return nil
	end
	for step = index + 1, #old_items do
		local item = old_items[step]
		if item.kind == "row" and at[item.key] ~= nil then
			return item.key
		end
	end
	for step = index - 1, 1, -1 do
		local item = old_items[step]
		if item.kind == "row" and at[item.key] ~= nil then
			return item.key
		end
	end
	return nil
end

-- What the program told: the lines made again from it, the cursor kept where it still stands (or on
-- the head of its group, where its line is gone with a fold, or on the first row).
function list.load(snapshot)
	local items, tops, at = {}, { 0 }, {}
	local first_row = nil
	for _, group in snapshot.groups do
		local key = "g:" .. group.key
		items[#items + 1] = { kind = "group", key = key, group = group }
		at[key] = #items
		tops[#items + 1] = tops[#items] + HEAD
		for _, each in group.rows or {} do
			local row_key = "r:" .. each.id
			if at[row_key] ~= nil then
				row_key = row_key .. "|" .. group.key
			end
			items[#items + 1] = { kind = "row", key = row_key, row = each, group = group }
			at[row_key] = #items
			tops[#items + 1] = tops[#items] + SIZE.row
			first_row = first_row or row_key
		end
	end
	local old_items, old_at = L.items, L.at
	L.items, L.tops, L.at = items, tops, at
	local view = snapshot.list .. "\n" .. (S.filter or "")
	local same_view = L.seen == view
	L.seen = view
	local was = L.cursor
	if L.at[L.cursor] == nil then
		-- Where the cursor's line is gone: on the head of its group where the group is folded; where the
		-- view is the same and the row left it, on its neighbour; else (a filter took it away) on the
		-- first row.
		local head = L.cursor_group ~= nil and items[at["g:" .. L.cursor_group] or 0] or nil
		local near = nil
		local lined = was ~= nil and string.sub(was, 1, 2) == "r:"
		if same_view and lined and not (head ~= nil and head.group.folded) then
			near = neighbour(old_items, old_at, was, at)
		end
		L.cursor = head ~= nil and head.group.folded and head.key or near or first_row or (head and head.key)
		-- (Not a move of the person's.)
		local index = L.at[L.cursor]
		if index ~= nil then
			virtual.reveal(ID, index, #L.items, SIZE.row, 0, L.tops)
		end
	end
	-- A row the page asked the cursor to go to (the next unread one, once one was read): where it is now.
	if L.want ~= nil then
		for index, item in items do
			if item.kind == "row" and item.row.id == L.want then
				L.cursor = item.key
				virtual.reveal(ID, index, #L.items, SIZE.row, 0, L.tops)
				break
			end
		end
		L.want = nil
	end
	-- The line the cursor was left on, when the page began anew: where it is in the first list that has come,
	-- else the cursor is where a new list puts it. (Not a move of the person's.)
	if L.hold ~= nil and snapshot.phase ~= "loading" then
		local index = at[L.hold]
		if index ~= nil then
			L.cursor = L.hold
			virtual.reveal(ID, index, #L.items, SIZE.row, 0, L.tops)
		end
		L.hold = nil
	end
	local found = L.items[L.at[L.cursor] or 0]
	L.cursor_group = found and found.group.key or nil
end

-- The cursor goes to the line `key` once the list has it (the line the cursor was left on).
function list.hold(key)
	L.hold = key
end

-- The id of the next unread row after the one `id`, else the one before it, or nil.
function list.next_unread(id)
	local at = nil
	for index, item in L.items do
		if item.kind == "row" and item.row.id == id then
			at = index
		end
	end
	if at == nil then
		return nil
	end
	for index = at + 1, #L.items do
		local item = L.items[index]
		if item.kind == "row" and item.row.unread == true then
			return item.row.id
		end
	end
	for index = at - 1, 1, -1 do
		local item = L.items[index]
		if item.kind == "row" and item.row.unread == true then
			return item.row.id
		end
	end
	return nil
end

-- The row after the one `id`, else the one before it, that `accept` takes (a line, as `{ kind, row, group }`):
-- where the cursor goes as `id` leaves its place. The row (as `panel.show` takes it), or nil where there is none.
local function around(id, accept)
	local at = nil
	for index, item in L.items do
		if item.kind == "row" and item.row.id == id then
			at = index
		end
	end
	if at == nil then
		return nil
	end
	for index = at + 1, #L.items do
		if accept(L.items[index]) then
			return L.items[index].row
		end
	end
	for index = at - 1, 1, -1 do
		if accept(L.items[index]) then
			return L.items[index].row
		end
	end
	return nil
end

-- The groups whose rows are done with: a row that was finished goes to one of them.
local DONE = { ["issues:Closed"] = true, ["mine:merged"] = true, ["mine:closed"] = true }

-- The row after the one `id`, else the one before it, that is not in a group of the finished.
function list.next_open(id)
	return around(id, function(item)
		return item.kind == "row" and not DONE[item.group.key]
	end)
end

-- The row after the one `id`, else the one before it, in whatever group.
function list.neighbour_row(id)
	return around(id, function(item)
		return item.kind == "row"
	end)
end

-- Whether the list has the group `key` in view (one the filter left is not).
function list.has_group(key)
	for _, item in L.items do
		if item.kind == "group" and item.group.key == key then
			return true
		end
	end
	return false
end

-- The cursor goes to the row `id` when the list comes next.
function list.want(id)
	L.want = id
end

function list.count()
	return #L.items
end

-- How many rows (not heads) the list has.
function list.rows()
	local count = 0
	for _, item in L.items do
		if item.kind == "row" then
			count += 1
		end
	end
	return count
end

-- The item the cursor is on, or nil.
function list.current()
	return L.items[L.at[L.cursor] or 0]
end

-- How many times the person has put the cursor somewhere.
function list.moves()
	return L.moves
end

-- The repositories of the rows of the list (`owner/name`), once each, in the order they stand.
function list.repos()
	local out, seen = {}, {}
	for _, item in L.items do
		local repo = item.kind == "row" and item.row.repo or nil
		if type(repo) == "string" and string.find(repo, "/", 1, true) ~= nil and not seen[repo] then
			seen[repo] = true
			out[#out + 1] = repo
		end
	end
	return out
end

-- The line of the row whose id is `id` (`{ kind, key, group, row }`), or nil.
function list.find(id)
	for _, item in L.items do
		if item.kind == "row" and item.row.id == id then
			return item
		end
	end
	return nil
end

-- Puts the cursor on `key` and scrolls it into view.
local function put(key)
	local index = index_of(key)
	if index == nil then
		return false
	end
	L.moves += 1
	L.cursor = key
	L.cursor_group = L.items[index].group.key
	virtual.reveal(ID, index, #L.items, SIZE.row, 0, L.tops)
	return true
end

function list.go_to(key)
	return put(key)
end

-- Moves the cursor as `name` says ("down", "up", "first", "last", "page_down", "page_up"). Whether it
-- moved.
function list.move(name)
	local count = #L.items
	if count == 0 then
		return false
	end
	local at = index_of(L.cursor)
	local page = math.max(math.floor((virtual.views[ID] or 480) / SIZE.row) - 1, 1)
	local to
	if name == "down" then
		to = at and at + 1 or 1
	elseif name == "up" then
		to = at and at - 1 or count
	elseif name == "first" then
		to = 1
	elseif name == "last" then
		to = count
	elseif name == "page_down" then
		to = at and at + page or 1
	else
		to = at and at - page or count
	end
	to = math.min(math.max(to, 1), count)
	local moved = L.items[to].key ~= L.cursor
	put(L.items[to].key)
	return moved
end

-- Takes the cursor to the row after (`way` 1) or before (-1) the line it is on, past the heads of the
-- groups. Whether it moved.
function list.step_row(way)
	local at = index_of(L.cursor) or (way > 0 and 0 or #L.items + 1)
	local to = at + way
	while to >= 1 and to <= #L.items do
		local item = L.items[to]
		if item.kind == "row" then
			return put(item.key)
		end
		to += way
	end
	return false
end

-- Folds (`closed` true) or opens (false) the group of the cursor's line, or turns it over (nil);
-- the program is asked and tells the new list.
function list.fold(closed)
	local item = list.current()
	if item == nil then
		return false
	end
	local group = item.group
	if closed == nil then
		closed = not group.folded
	end
	if closed == (group.folded == true) then
		return false
	end
	-- The cursor goes to the head of the group it folds, where it will be when the lines are gone.
	if closed then
		L.cursor, L.cursor_group = "g:" .. group.key, group.key
		L.moves += 1
	end
	S.folds[group.key] = closed
	act.view({})
	return true
end

-- A press on the lines: the one it landed on takes the cursor, and a group's head turns over too.
-- Whether the press was on a line.
function list.press(event)
	if (event.button or "left") ~= "left" then
		return false
	end
	local hit = b.layout.hit({ x = event.x, y = event.y })
	if hit == nil or string.sub(hit, 1, 4) ~= "row:" then
		return false
	end
	local key = string.sub(hit, 5)
	if index_of(key) == nil then
		return false
	end
	put(key)
	local item = L.items[index_of(key)]
	if item.kind == "group" then
		-- A double press is one press on a head that turned over once.
		if (event.count or 1) < 2 then
			list.fold(nil)
		end
	end
	return true
end

-- A press of the other button on a line of the list: the cursor goes to the line, and the row it is (a head
-- is not one) comes back, for the menu of what is done with it. nil where the press was not on a row.
function list.context(event)
	local hit = b.layout.hit({ x = event.x, y = event.y })
	if hit == nil or string.sub(hit, 1, 4) ~= "row:" then
		return nil
	end
	local key = string.sub(hit, 5)
	local index = index_of(key)
	if index == nil or L.items[index].kind ~= "row" then
		return nil
	end
	put(key)
	return L.items[index].row
end

-- The button came up on the line it went down on (`armed`, `over`: the names under the pointer then
-- and now): a row opens with one click. Not where the line was dragged away, out of the page or to
-- another line. The reply, or nil.
function list.released(armed, over)
	if armed == nil or armed ~= over or string.sub(armed, 1, 4) ~= "row:" then
		return nil
	end
	local item = L.items[index_of(string.sub(armed, 5)) or 0]
	if item == nil or item.kind == "group" then
		return nil
	end
	return act.open(item) or true
end

-- Enter on the cursor's line: a group's head turns over, and a row opens. The reply.
function list.enter()
	local item = list.current()
	if item == nil then
		return nil
	end
	if item.kind == "group" then
		list.fold(nil)
		return true
	end
	return act.open(item) or true
end

-- A key for the cursor. `in_field` is the keyboard being in a field: then only the arrows are the
-- list's, and the words stay in the field. Whether the key was taken, and its reply.
local NAMES = { up = "up", down = "down", home = "first", ["end"] = "last", page_up = "page_up", page_down = "page_down" }
local LETTERS = { j = "down", k = "up" }

function list.key(event, in_field)
	local mods = event.mods or {}
	if mods.command or mods.control or mods.alt then
		return nil
	end
	local name = NAMES[event.key]
	if name == nil and not in_field and not mods.shift then
		name = LETTERS[event.key]
	end
	if name ~= nil then
		if in_field and name ~= "up" and name ~= "down" then
			return nil
		end
		if mods.shift then
			return nil
		end
		list.move(name)
		return true
	end
	-- Enter opens the line the cursor is on, and so does `o`.
	if (event.key == "enter" or (event.key == "o" and not mods.shift)) and not in_field then
		return list.enter()
	end
	return nil
end

-- The lines in view, and the room under them.
function list.view(room)
	local o = {
		list = S.list,
		dated = room >= SIZE.dated,
		labelled = room >= SIZE.labelled,
		-- The agents at work, by the reference of what they work on.
		working = S.topic ~= nil and S.topic.working or nil,
	}
	return virtual.virtual(ID, #L.items, SIZE.row, function(index)
		local item = L.items[index]
		local name = row.name(item.key)
		local look = {
			selected = item.key == L.cursor,
			hovered = u:hovered(name),
		}
		if item.kind == "group" then
			return row.group(item, look)
		end
		return row.item(item, look, o)
	end, { tops = L.tops, px = 0, trail = TRAIL })
end

-- The room the list has to scroll in, as laid out: what `reveal` needs.
function list.settle()
	local extent = b.layout.scroll_extent(ID)
	if extent ~= nil and virtual.views[ID] ~= extent.view then
		virtual.views[ID] = extent.view
		return true
	end
	return false
end

return list

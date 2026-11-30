-- What the page leaves with its program for when the terminal starts it again (it was updated, or the
-- pane moved to another computer): the page begins with nothing then, and the program's library gives
-- back the one value the page left (`lib/kept.lua`). The value is one package of what only the page
-- holds and a person would miss: the words of the filter, the groups folded, the search, the pull request
-- or issue that is open, the file of its diff and the line the caret is on, the line the cursor is on, and
-- the words written and not sent. Which list is shown is the program's (`boot`), and the lines of the
-- list are its answer: neither is in the package. Putting the package back only reads: nothing is sent
-- again, and what asks a person (the palette, a question, a dialog, a form) is not put back.
--
-- It is left after every way into the page (`kit.at_end`), as the state stands, and the words written
-- when they stand still (a place that loses its words, which are sent, is left at once: what GitHub has
-- must not come back). After the page failed and the program showed it again, the words are put back
-- and the places are not, and are left empty: they may be what failed.

local kept = require("../lib/kept")
local kit = require("../lib/kit")
local comment = require("./comment")
local compose = require("./compose")
local diff = require("./diff")
local head = require("./head")
local list = require("./list")
local panel = require("./panel")
local talk = require("./talk")

local S = kit.S

local memory = {}

-- How long the words written stand still before they are left, seconds: they change with every key.
local QUIET = 0.5

-- What is bound, so that a package made of anything is a package of a size: the words of a place, the
-- places, the characters of a name or a query, the groups.
local MOST_WORDS = compose.MOST
local MOST_PLACES = 64
local MOST_NAME = 400
local MOST_QUERY = 200

-- The lists a person goes to (`data.lua`), and the kinds a panel tells of that are asked for again.
local LISTS = { mine = true, reviews = true, inbox = true, issues = true }
local ASKED = { pull = true, issue = true, discussion = true }

-- What is still to be put back once the program says `gh` is there: `{ open, diff, field, asked }`.
local M = { pending = nil, stood = {}, unchecked = false }

local function trimmed(text)
	return string.match(text, "^%s*(.-)%s*$") or ""
end

-- --- What is left ---------------------------------------------------------------------------------

-- The places and their words, in the order of the places (a table is not in an order, and the same
-- words must be the same text): a list of `{ place, words }` pairs, or nil where there are none.
local function by_place(map, of)
	local out = {}
	for place, entry in map do
		local words = of(entry)
		if trimmed(words) ~= "" then
			out[#out + 1] = { place, words }
		end
	end
	if #out == 0 then
		return nil
	end
	table.sort(out, function(a, c)
		return a[1] < c[1]
	end)
	return out
end

-- The words written and not sent: what the editors hold (a comment, a review, a form) and what the fields
-- hold (a comment under a line of a diff, an answer).
local function texts()
	return {
		drafts = by_place(compose.state.drafts, function(words)
			return words
		end),
		words = by_place(talk.state.words, function(entry)
			return entry.value
		end),
	}
end

-- The words that stand in each place, by place (the editors' and the fields' apart).
local function stood_of(now)
	local out = {}
	for _, each in now.drafts or {} do
		out["draft:" .. each[1]] = each[2]
	end
	for _, each in now.words or {} do
		out["words:" .. each[1]] = each[2]
	end
	return out
end

local function folds()
	local out = {}
	for key, folded in S.folds do
		out[#out + 1] = { key, folded == true }
	end
	if #out == 0 then
		return nil
	end
	table.sort(out, function(a, c)
		return a[1] < c[1]
	end)
	return out
end

local function search()
	if S.list ~= "search" or S.search == nil then
		return nil
	end
	return { kind = S.search.kind, query = S.search.query, title = S.search.title, back = S.back_list }
end

-- What is still to be put back of what `info` (what is open now, or nil) is: the pull request or the issue
-- that was open, once it is asked for, and what stood in it.
local function waiting(info)
	local want = M.pending
	if want == nil then
		return nil
	end
	if want.asked then
		return info == want.open and want or nil
	end
	return info == nil and want or nil
end

-- What is open, as it can be asked for again.
local function open()
	local info = panel.info()
	if info == nil then
		local want = waiting(nil)
		return want ~= nil and want.open or nil
	end
	if ASKED[info.kind] ~= true then
		return nil
	end
	return { kind = info.kind, id = info.id, repo = info.repo, number = info.number, title = info.title, state = info.state }
end

local function field_of(field)
	return { path = field.path, line = field.line, side = field.side, start = field.startLine, start_side = field.startSide }
end

-- The package, as the page holds its state now (nil where it holds none).
local function package()
	local value = texts()
	value.filter = S.filter ~= "" and S.filter or nil
	value.folds = folds()
	value.search = search()
	-- (Where the cursor is to go, until the list has come that has it.)
	value.cursor = list.state.hold or list.state.cursor
	value.open = open()
	if value.open ~= nil then
		local want = waiting(panel.info())
		local field = talk.state.field
		value.diff = diff.where() or (want ~= nil and want.diff or nil)
		value.field = field ~= nil and field_of(field) or (want ~= nil and want.field or nil)
	end
	if next(value) == nil then
		return nil
	end
	return value
end

-- --- What is put back -----------------------------------------------------------------------------

local function text(value, most)
	return type(value) == "string" and utf8.len(value) ~= nil and utf8.len(value) <= most and value or nil
end

local function whole(value)
	return type(value) == "number" and value >= 1 and value == math.floor(value) and value or nil
end

local function side(value)
	return (value == "left" or value == "right") and value or nil
end

-- The words of each place, as they were left: a list of `{ place, words }` pairs, each into `put(place, words)`.
local function put_words(told, put)
	if type(told) ~= "table" then
		return
	end
	local taken = 0
	for _, each in told do
		if type(each) == "table" and taken < MOST_PLACES then
			local place, words = text(each[1], MOST_NAME * 2), text(each[2], MOST_WORDS)
			if place ~= nil and words ~= nil and trimmed(words) ~= "" then
				taken += 1
				put(place, words)
			end
		end
	end
end

local function put_folds(told)
	if type(told) ~= "table" then
		return
	end
	local taken = 0
	for _, each in told do
		if type(each) == "table" and taken < MOST_PLACES then
			local key = text(each[1], MOST_NAME)
			if key ~= nil and type(each[2]) == "boolean" then
				taken += 1
				S.folds[key] = each[2]
			end
		end
	end
end

local function put_search(told)
	if type(told) ~= "table" then
		return
	end
	local kind, query = told.kind, text(told.query, MOST_QUERY)
	if (kind ~= "pulls" and kind ~= "issues") or query == nil or query == "" then
		return
	end
	S.search = { kind = kind, query = query, title = text(told.title, MOST_NAME) or ("Search: " .. query) }
	S.list = "search"
	S.back_list = LISTS[told.back] == true and told.back or nil
end

local function put_open(told)
	if type(told) ~= "table" or ASKED[told.kind] ~= true then
		return nil
	end
	local id, repo, number = text(told.id, MOST_NAME), text(told.repo, MOST_NAME), whole(told.number)
	if id == nil or repo == nil or number == nil then
		return nil
	end
	return {
		kind = told.kind,
		id = id,
		repo = repo,
		number = number,
		title = text(told.title, MOST_NAME) or "",
		state = text(told.state, 16),
	}
end

local function put_diff(told)
	if type(told) ~= "table" then
		return nil
	end
	local path = text(told.path, MOST_NAME * 2)
	if path == nil then
		return nil
	end
	local line = whole(told.line)
	return { path = path, side = line ~= nil and (side(told.side) or "right") or nil, line = line }
end

local function put_field(told)
	if type(told) ~= "table" then
		return nil
	end
	local path, line, where = text(told.path, MOST_NAME * 2), whole(told.line), side(told.side)
	if path == nil or line == nil or where == nil then
		return nil
	end
	local start = whole(told.start)
	return { path = path, line = line, side = where, start = start, start_side = start ~= nil and (side(told.start_side) or where) or nil }
end

-- The words that stood under a line the pull request has not any more, or where nothing can be put: they
-- are not taken out of the page, they are put with the comment on the pull request.
local function shelve(info, slot)
	local entry = talk.state.words[slot]
	if entry == nil or trimmed(entry.value) == "" or info == nil then
		return
	end
	local general = comment.slot(info)
	local had = compose.words(general)
	compose.fill(general, trimmed(had) == "" and entry.value or (had .. "\n\n" .. entry.value))
	talk.state.words[slot] = nil
end

-- What the page was left, put back, before the first list is asked for (`data.lua`). `failed`: the page
-- failed and was shown again. The reply, or nil.
function memory.restore(was, failed)
	M.stood = {}
	if type(was) == "table" then
		put_words(was.drafts, function(slot, words)
			compose.state.drafts[slot] = words
		end)
		put_words(was.words, function(slot, words)
			talk.state.words[slot] = { value = words }
		end)
		if not failed then
			local words = text(was.filter, MOST_QUERY)
			if words ~= nil then
				head.field.value, S.filter = words, words
			end
			put_folds(was.folds)
			put_search(was.search)
			local cursor = text(was.cursor, MOST_NAME * 2)
			if cursor ~= nil then
				list.hold(cursor)
			end
			local opened = put_open(was.open)
			if opened ~= nil then
				M.pending = { open = opened, diff = put_diff(was.diff), field = put_field(was.field), asked = false }
			end
		end
	end
	M.stood = stood_of(texts())
	return true
end

-- --- Putting back what has to be asked for -----------------------------------------------------------

-- The pull request is there: its diff is opened again where it was left, and the comment begun.
local function found(info, detail)
	local want = M.pending
	M.pending = nil
	if want == nil or panel.info() ~= info or diff.is_open() then
		return nil
	end
	local at, field = want.diff, want.field
	if at == nil or info.kind ~= "pull" or detail.files == nil then
		return nil
	end
	local place = at.line ~= nil and { side = at.side, line = at.line } or nil
	if field ~= nil and field.path ~= at.path then
		field = nil
	end
	local reply, has = diff.restore(info, detail.files, at.path, place, field)
	if field ~= nil then
		if has then
			M.unchecked = true
		else
			shelve(info, talk.slot(info, field.path, field.line, field.side, field.start))
		end
	end
	return reply
end

-- It is not there any more (the program says so): the list stays as the page began with it.
local function gone()
	M.pending = nil
	return true
end

-- The words of a comment that was begun under a line the file has not any more are not left in a field
-- nobody sees.
local function check_field()
	local field = talk.state.field
	if not M.unchecked or field == nil then
		M.unchecked = false
		return
	end
	local built = diff.read()
	if built == nil then
		return
	end
	M.unchecked = false
	local lines = built and (field.side == "left" and built.by_old or built.by_new) or nil
	if lines == nil or lines[field.line] == nil then
		talk.state.field, talk.state.want = nil, nil
		shelve(panel.info(), field.slot)
	end
end

local function settle()
	local want = M.pending
	if want ~= nil and not want.asked and S.topic ~= nil and S.topic.link == "ready" then
		want.asked = true
		local info = want.open
		panel.restore(info, function(detail)
			return found(info, detail)
		end, gone)
		return true
	end
	return nil
end

-- --- Leaving it -----------------------------------------------------------------------------------

-- Told as every way into the page is done (an event, an answer, a message of a topic): puts back what is
-- left to be put back and leaves the package as the state stands now. The reply, or nil.
function memory.leave()
	if not S.remembered then
		return nil
	end
	compose.keep()
	local reply = settle()
	check_field()
	local stood = stood_of(texts())
	-- (Words are being written where a place has others than it had; one that has lost its words is not.)
	local writing = false
	for place, words in stood do
		if M.stood[place] ~= words then
			writing = true
			break
		end
	end
	M.stood = stood
	kept.keep(package(), writing and QUIET or nil)
	return reply
end

return memory

-- What the page leaves with its program for when the terminal starts it again (it was updated, or the
-- pane moved to another computer): the page begins with nothing then, and the program's library gives
-- back the one value the page left (`lib/kept.lua`). The value is one package of what only the page
-- holds and a person would miss: the words of the filter, the groups folded, the search, the pull request
-- or issue that is open, the file of its diff and the line the caret is on, the line the cursor is on, and
-- the words written and not sent. Which list is shown is the program's (`boot`), and the lines of the
-- list are its answer: neither is in the package. Putting the package back only reads: nothing is sent
-- again, and what asks a person (the palette, a question, a dialog, a form) is not put back.
--
-- It is left after every way into the page (`kit.at_end`) in which what it holds changed, as the state
-- stands; the words written are left once they stand still, and a place that loses its words is left at
-- once. Words that are on their way to GitHub (a comment, a review, a new issue, the start of work) are not
-- in it: GitHub may have them by the time the page is back, and they would be sent a second time. Words
-- of which nothing said whether they went stay, and with them that it is so: the page that comes back
-- says "It may have been sent" where it said it, or they would be sent again by one who was not told.
-- After the page failed and the program showed it again, the words are put back and the places are not,
-- and are left empty: they may be what failed.
--
-- The program takes a package of up to a megabyte and keeps the last it took, so a package is left within
-- a size: the words that would not fit are not left (whole: a part of a comment is a comment that can be
-- sent), the places that would not fit are not either, and what is put back is held to the same bounds.

local kept = require("../lib/kept")
local kit = require("../lib/kit")
local comment = require("./comment")
local compose = require("./compose")
local diff = require("./diff")
local head = require("./head")
local list = require("./list")
local new = require("./new")
local panel = require("./panel")
local review = require("./review")
local talk = require("./talk")
local work = require("./work")

local S = kit.S

local memory = {}

-- How long the words written stand still before they are left, seconds: they change with every key.
local QUIET = 0.5

-- What is bound. The package as text, in bytes: the program takes a megabyte for an answer, and the
-- answer has more than the package in it. What is not words, in bytes, at the most (the places are bound
-- below; six bytes a byte is the most JSON makes of one). The places of a kind, the characters of a name or
-- a query, and the numbers of a line or of a pull request.
local MOST_PACKAGE = 900000
local MOST_ELSE = 262144
local MOST_PLACES = 64
local MOST_NAME = 400
local MOST_QUERY = 200
local MOST_NUMBER = 2147483647

-- The lists a person goes to (`data.lua`), and the kinds a panel tells of that are asked for again.
local LISTS = { mine = true, reviews = true, inbox = true, issues = true }
local ASKED = { pull = true, issue = true, discussion = true }

-- What is still to be put back once the program says `gh` is there: `{ open, diff, field, asked }`; the
-- last that was handed to the library (`left`: false until the first), and the words that stood in each
-- place by then.
local M = { pending = nil, left = false, stood = {}, unchecked = false }

local function filled(words)
	return string.find(words, "%S") ~= nil
end

local function trimmed(words)
	return string.match(words, "^%s*(.-)%s*$") or ""
end

-- --- What is a value -------------------------------------------------------------------------------

local function text(value, most)
	return type(value) == "string" and utf8.len(value) ~= nil and utf8.len(value) <= most and value or nil
end

-- `value` cut to `most` characters, where it is not more: for what is shown and not asked for again.
local function cut(value, most)
	if type(value) ~= "string" or utf8.len(value) == nil then
		return nil
	end
	if utf8.len(value) <= most then
		return value
	end
	return string.sub(value, 1, utf8.offset(value, most + 1) - 1)
end

local function whole(value)
	return type(value) == "number" and value >= 1 and value <= MOST_NUMBER and value == math.floor(value) and value or nil
end

local function side(value)
	return (value == "left" or value == "right") and value or nil
end

local function read_search(told)
	if type(told) ~= "table" then
		return nil
	end
	local kind, query = told.kind, text(told.query, MOST_QUERY)
	if (kind ~= "pulls" and kind ~= "issues") or query == nil or query == "" then
		return nil
	end
	return { kind = kind, query = query, title = cut(told.title, MOST_NAME), back = LISTS[told.back] == true and told.back or nil }
end

local function read_open(told)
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
		title = cut(told.title, MOST_NAME) or "",
		state = text(told.state, 16),
	}
end

local function read_diff(told)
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

local function read_field(told)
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

-- --- What is left ---------------------------------------------------------------------------------

-- Whether the words of `slot` are on their way to GitHub.
local function on_its_way(slot)
	if comment.state.sending[slot] then
		return true
	end
	local id = string.match(slot, "^review:(.+)$")
	if id ~= nil and review.state.sending[id] then
		return true
	end
	local ref = string.match(slot, "^work:(.+)$")
	if ref ~= nil and work.state.starting == ref then
		return true
	end
	return slot == "new" and new.state.creating == true
end

-- The places and their words, in the order of the places (a table is not in an order, and the same
-- words must be the same text): a list of `{ place, words }` pairs, or nil where there are none. `away`
-- says of a place that its words are not to be left.
local function by_place(map, of, away)
	local out = {}
	for place, entry in map do
		local words = of(entry)
		if type(words) == "string" and filled(words) and not away(place) then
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
		end, on_its_way),
		words = by_place(talk.state.words, function(entry)
			return entry.value
		end, function(slot)
			return talk.state.sending[slot] == true
		end),
	}
end

-- The words that stand in each place, by place (the editors' and the fields' apart).
local function stood_of(value)
	local out = {}
	for _, each in value ~= nil and value.drafts or {} do
		out["draft:" .. each[1]] = each[2]
	end
	for _, each in value ~= nil and value.words or {} do
		out["words:" .. each[1]] = each[2]
	end
	return out
end

-- The places of which the page says that their words may have been sent, in order: the comments by their
-- place, the reviews and the fields by theirs with what they are before it. Nil where there are none.
local function doubts()
	local out = {}
	local function add(name)
		if text(name, MOST_NAME * 2) ~= nil then
			out[#out + 1] = name
		end
	end
	for slot in comment.state.problems do
		if comment.maybe(slot) then
			add(slot)
		end
	end
	for id in review.state.problems do
		if review.maybe(id) then
			add("review:" .. id)
		end
	end
	for slot in talk.state.problems do
		if talk.maybe(slot) then
			add("words:" .. slot)
		end
	end
	if #out == 0 then
		return nil
	end
	table.sort(out)
	while #out > MOST_PLACES do
		out[#out] = nil
	end
	return out
end

local function folds()
	local out = {}
	for key, folded in S.folds do
		if text(key, MOST_NAME) ~= nil then
			out[#out + 1] = { key, folded == true }
		end
	end
	if #out == 0 then
		return nil
	end
	table.sort(out, function(a, c)
		return a[1] < c[1]
	end)
	while #out > MOST_PLACES do
		out[#out] = nil
	end
	return out
end

local function search()
	if S.list ~= "search" or S.search == nil then
		return nil
	end
	return read_search({ kind = S.search.kind, query = S.search.query, title = S.search.title, back = S.back_list })
end

-- What of the pull request or the issue that was open is still to be put back, once it is asked for.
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
	return read_open({ kind = info.kind, id = info.id, repo = info.repo, number = info.number, title = info.title, state = info.state })
end

local function field_of(field)
	return { path = field.path, line = field.line, side = field.side, start = field.startLine, start_side = field.startSide }
end

-- The package, as the page holds its state now (nil where it holds none): the words as they stand, whatever
-- they are (`fit` makes it a size).
local function package()
	local value = texts()
	local words = text(S.filter, MOST_QUERY)
	value.filter = (words ~= nil and words ~= "") and words or nil
	value.maybe = doubts()
	value.folds = folds()
	value.search = search()
	-- (Where the cursor is to go, until the list has come that has it.)
	value.cursor = text(list.state.hold or list.state.cursor, MOST_NAME * 2)
	value.open = open()
	if value.open ~= nil then
		local want = waiting(panel.info())
		local field = talk.state.field
		value.diff = read_diff(diff.where()) or (want ~= nil and want.diff or nil)
		value.field = field ~= nil and read_field(field_of(field)) or (want ~= nil and want.field or nil)
	end
	if next(value) == nil then
		return nil
	end
	return value
end

-- Whether two values of the package are the same (strings and numbers by what they are, tables by what is in
-- them): the comparison is of what is small, and a word stays the string it was.
local function same(a, b)
	if a == b then
		return true
	end
	if type(a) ~= "table" or type(b) ~= "table" then
		return false
	end
	for key, value in a do
		if not same(value, b[key]) then
			return false
		end
	end
	for key in b do
		if a[key] == nil then
			return false
		end
	end
	return true
end

-- The pairs of `from` that fit in `room` bytes of the package, in order, and how much room is left: not more
-- than a kind has places, and each whole or not at all (the words of a place are not cut: a cut comment can
-- be sent, and is not what the person wrote).
local function take(from, room)
	local out = {}
	for _, each in from or {} do
		if #out >= MOST_PLACES then
			break
		end
		local size = #pencere.json.encode(each) + 1
		if size <= room then
			out[#out + 1] = each
			room -= size
		end
	end
	return #out > 0 and out or nil, room
end

-- `value` as a package that is left: itself where it fits, and where it does not, the same without the words
-- that would make it over what the program takes (the drafts of the editors first, each kind by place).
-- `value` is not changed.
local function fit(value)
	if value == nil then
		return nil
	end
	local drafts, words = value.drafts or {}, value.words or {}
	local weight = 0
	for _, each in drafts do
		weight += #each[1] + #each[2]
	end
	for _, each in words do
		weight += #each[1] + #each[2]
	end
	for _, name in value.maybe or {} do
		weight += #name
	end
	-- (Most packages are far under it, and are not measured: six bytes a byte is the most JSON makes of one.)
	if weight * 6 + MOST_ELSE <= MOST_PACKAGE and #drafts <= MOST_PLACES and #words <= MOST_PLACES then
		return value
	end
	local out = {}
	for key, each in value do
		if key ~= "drafts" and key ~= "words" then
			out[key] = each
		end
	end
	local room = MOST_PACKAGE - #pencere.json.encode(out)
	out.drafts, room = take(drafts, room)
	out.words, room = take(words, room)
	if next(out) == nil then
		return nil
	end
	return out
end

-- --- What is put back -----------------------------------------------------------------------------

-- The words of each place, as they were left: a list of `{ place, words }` pairs, each into `put(place, words)`.
local function put_words(told, put)
	if type(told) ~= "table" then
		return
	end
	local taken = 0
	for _, each in told do
		if type(each) == "table" and taken < MOST_PLACES then
			local place, words = text(each[1], MOST_NAME * 2), text(each[2], MOST_PACKAGE)
			if place ~= nil and words ~= nil and filled(words) then
				taken += 1
				put(place, words)
			end
		end
	end
end

-- The places of which it was said that their words may have been sent say it again.
local function put_doubts(told)
	if type(told) ~= "table" then
		return
	end
	for index = 1, math.min(#told, MOST_PLACES) do
		local name = text(told[index], MOST_NAME * 2)
		if name ~= nil then
			local id, slot = string.match(name, "^review:(.+)$"), string.match(name, "^words:(.+)$")
			if id ~= nil then
				review.doubt(id)
			elseif slot ~= nil then
				talk.doubt(slot)
			elseif string.find(name, "^comment:") ~= nil then
				comment.doubt(name)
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
	local search = read_search(told)
	if search == nil then
		return
	end
	S.search = { kind = search.kind, query = search.query, title = search.title or ("Search: " .. search.query) }
	S.list = "search"
	S.back_list = search.back
end

-- The words of a comment under a line (`slot`) are put with the comment on the pull request they are of, which
-- is a place a person sees: where the line cannot be shown again (the page failed, the file or the line is not
-- there any more, the person went elsewhere), they are not left where no field shows them.
local function shelve(slot)
	local entry = talk.state.words[slot]
	local repo, number = string.match(slot, "^([^#:]+)#(%d+):")
	if entry == nil or repo == nil or not filled(entry.value) then
		return
	end
	local general = comment.slot({ repo = repo, number = number })
	local had = compose.words(general)
	compose.fill(general, trimmed(had) == "" and entry.value or (had .. "\n\n" .. entry.value))
	talk.state.words[slot] = nil
	if talk.maybe(slot) then
		-- (They may have been sent, and are said to be where they are now.)
		talk.state.problems[slot] = nil
		comment.doubt(general)
	end
end

-- The comment that was begun under `field` of `open` is not shown again.
local function unshown(open, field)
	if field ~= nil then
		shelve(talk.slot(open, field.path, field.line, field.side, field.start))
	end
end

-- What the page was left, put back, before the first list is asked for (`data.lua`). `failed`: the page
-- failed and was shown again. The reply, or nil.
function memory.restore(was, failed)
	M.stood = {}
	M.left = false
	if type(was) == "table" then
		put_words(was.drafts, function(slot, words)
			compose.state.drafts[slot] = words
		end)
		put_words(was.words, function(slot, words)
			talk.state.words[slot] = { value = words }
		end)
		-- (Of the words and not of a place: it is said after the page failed too.)
		put_doubts(was.maybe)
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
			local opened = read_open(was.open)
			if opened ~= nil then
				M.pending = { open = opened, diff = read_diff(was.diff), field = read_field(was.field), asked = false }
			end
		else
			-- (The place is not put back, and the comment that was being written under a line is a place.)
			local opened, field = read_open(was.open), read_field(was.field)
			if opened ~= nil and field ~= nil then
				unshown(opened, field)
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
	if want == nil then
		return nil
	end
	local at, field = want.diff, want.field
	if panel.info() ~= info or diff.is_open() or at == nil or info.kind ~= "pull" or detail.files == nil then
		unshown(info, field)
		return nil
	end
	if field ~= nil and field.path ~= at.path then
		unshown(info, field)
		field = nil
	end
	local place = at.line ~= nil and { side = at.side, line = at.line } or nil
	local reply, has = diff.restore(info, detail.files, at.path, place, field)
	if field ~= nil then
		if has then
			M.unchecked = true
		else
			unshown(info, field)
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
		shelve(field.slot)
	end
end

local function settle()
	local want = M.pending
	if want == nil then
		return nil
	end
	if not want.asked then
		if S.topic ~= nil and S.topic.link == "ready" then
			want.asked = true
			local info = want.open
			panel.restore(info, function(detail)
				return found(info, detail)
			end, gone)
			return true
		end
		return nil
	end
	if panel.info() ~= want.open then
		-- The person went elsewhere before the pull request was read: what was begun under a line is put with
		-- its comment, and it is not asked for what it was.
		M.pending = nil
		unshown(want.open, want.field)
	end
	return nil
end

-- --- Leaving it -----------------------------------------------------------------------------------

-- Told as every way into the page is done (an event, an answer, a message of a topic): puts back what is
-- left to be put back and leaves the package as the state stands now, where that is not what was left.
-- The reply, or nil.
function memory.leave()
	if not S.remembered then
		return nil
	end
	compose.keep()
	local reply = settle()
	check_field()
	local value = package()
	if same(value, M.left) then
		-- (Nothing the package holds changed: an event of the pointer, a frame. Nothing is made of it, nor
		-- sent, and the words that are to stand still go when they have.)
		return reply
	end
	M.left = value
	-- Words are being written where a place has others than it had; one that has lost its words (they were
	-- sent) is left at once.
	local stood = stood_of(value)
	local writing = false
	for place, words in stood do
		if M.stood[place] ~= words then
			writing = true
			break
		end
	end
	M.stood = stood
	kept.keep(fit(value), writing and QUIET or nil)
	return reply
end

return memory

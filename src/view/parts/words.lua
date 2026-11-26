-- The pieces the panels are made of: a date as the list writes it, the heading of a section, the pill
-- that says how far a pull request or an issue is, and the words of someone else (Markdown, drawn as
-- text by the kit).

local markdown = require("@pencere/markdown")
local kit = require("../lib/kit")
local icons = require("./icons")

local b, SIZE = kit.b, kit.SIZE

local words = {}

local MONTHS = { "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec" }

-- `2026-11-07T09:00:00Z` as `Nov 7`.
function words.date(iso)
	local month, day = string.match(iso or "", "^%d+%-(%d+)%-(%d+)")
	month, day = tonumber(month), tonumber(day)
	if month == nil or day == nil or MONTHS[month] == nil then
		return ""
	end
	return MONTHS[month] .. " " .. day
end

-- The heading of a section: its name in small capitals' place (upper case, dim), how many it holds, and
-- at its end what `right` is (an element), if given.
function words.heading(name, count, right)
	local row = b.div():row():items_center():gap(8):no_shrink():mb(8)
	row:child(b.text(string.upper(name)):text_size(SIZE.small):color("dim"):no_shrink())
	if count ~= nil then
		row:child(b.text(tostring(count)):text_size(SIZE.small):color("dim"):no_shrink())
	end
	if right ~= nil then
		row:child(b.spacer())
		row:child(right)
	end
	return row
end

-- A section: its heading and what it holds.
function words.section(heading, content)
	return b.div():col():no_shrink():child(heading):child(content)
end

-- The word a state is said as, and the colour it has.
local STATE_WORDS = { open = "Open", draft = "Draft", merged = "Merged", closed = "Closed" }

-- The pill at the end of the line that names the item: how far it is, in the shape and the colour it
-- has in the list. `kind` is `pull` or `issue`.
function words.pill(kind, state)
	local color = icons.colour(kind == "issue" and (state == "closed" and "merged" or "open") or state)
	local shape = kind == "issue" and icons.issue(state == "closed") or icons.pull(state)
	return b.div()
		:row()
		:items_center()
		:gap(6)
		:h(26)
		:px(10)
		:no_shrink()
		:rounded(13)
		:border(1, b.alpha(color, 0.5))
		:bg(b.alpha(color, 0.1))
		:label(STATE_WORDS[state] or "Open")
		:child(shape)
		:child(b.text(STATE_WORDS[state] or "Open"):weight(700):color(color):no_shrink())
end

-- The pill at the end of the line of a discussion: its category, and a tick where an answer was chosen.
function words.category(name, answered)
	local color = answered and "success" or "dim"
	local pill = b.div()
		:row()
		:items_center()
		:gap(6)
		:h(26)
		:px(10)
		:no_shrink()
		:rounded(13)
		:border(1, b.alpha(color, 0.5))
		:bg(b.alpha(color, 0.1))
		:label(answered and (name .. ", answered") or name)
	if answered then
		pill:child(icons.tick("success"))
	end
	return pill:child(b.text(name ~= "" and name or "Discussion"):weight(700):color(color):no_shrink())
end

-- The documents kept, by name: a text read once is kept, and read again only where it changed.
local docs = {}

-- The words of someone else, as an element (Markdown drawn as text, HTML in it never run), or nil where
-- there are none. `name` is this text's own, and names the elements it draws.
function words.markdown(name, text)
	if text == nil or string.match(text, "^%s*$") then
		return nil
	end
	local entry = docs[name]
	if entry == nil then
		entry = { doc = markdown.document(), text = nil }
		docs[name] = entry
	end
	if entry.text ~= text then
		entry.doc:set(text)
		entry.text = text
	end
	return entry.doc:render({ id = "md-" .. name, gap = 8, size = SIZE.body })
end

-- A click on a link in what was drawn: the reply, or nil.
function words.click(event)
	return markdown.handle(event)
end

return words

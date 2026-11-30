-- What is said on the lines of a file in the diff: the conversations of the pull request that stand
-- under their lines (the editor keeps a gap open after the line, a zone, and the page puts the box in
-- it), the field of a comment that is being written under the last line it is on, and the keys and the
-- calls of both. A comment and a reply go into the person's review that waits (`thread_add`,
-- `thread_reply`); resolving a conversation is made at once.
--
-- The words written are the page's, kept for the place they are written (a conversation, the lines of a
-- comment) until GitHub has them: a field is not an editor of the kit, which an editor does not hold in
-- a zone, but a field of the host's (`text_field`, kind `lines`).

local kit = require("../lib/kit")
local commands = require("./commands")
local finish = require("./finish")
local feel = require("./feel")
local words = require("./words")

local b, u, S, SIZE, act = kit.b, kit.u, kit.S, kit.SIZE, kit.act

local talk = {}

-- The most a box is as wide as, points; the room it keeps at its start is the numbers' (set by the diff).
local WIDE = 760

-- The words of the new comment's field, and what its rows measure.
local FIELD_HEIGHT = 63
local REPLY_HEIGHT = 28

local T = {
	-- The words written, by place: a table `{ value = "" }` each.
	words = {},
	-- The comment being written: `{ slot, path, line, side, startLine, startSide, at }` (`at` is the line of
	-- the document it stands under), or nil.
	field = nil,
	-- A resolved conversation shown, by its id.
	shown = {},
	-- The conversation that has the keyboard (framed), by its id.
	focus = nil,
	-- What went wrong with the words of a place, by place.
	problems = {},
	-- Places whose words are on their way.
	sending = {},
	-- How tall each zone measured last, by its name; the zones drawn in the last frame, and the
	-- signature of the ones the editor was last told of.
	heights = {},
	drawn = {},
	sent = nil,
	-- The fields drawn in this frame and in the one before: one that is gone is forgotten by the kit, which
	-- would take it still to hold what it did (`u:field_text`).
	fields = {},
	before = {},
	-- The fields the host has made since they were drawn, whose words were said once the host had them.
	filled = {},
	-- The field the keyboard is to go to once it is on the page (a zone is made a frame or two after the
	-- page asks for it), and how many times it was asked to.
	want = nil,
	tries = 0,
}
talk.state = T

local function state_of(slot)
	local entry = T.words[slot]
	if entry == nil then
		entry = { value = "" }
		T.words[slot] = entry
	end
	return entry
end

local function field_name(slot)
	return u:name("talk:" .. slot, "field")
end

-- Whether the keyboard is in one of the fields of the diff.
function talk.typing()
	local holder = u:keyboard()
	if holder == "page" or holder == nil then
		return false
	end
	return string.sub(holder, 1, 5) == "talk:"
end

-- The slot of the field that has the keyboard, or nil.
local function typing_slot()
	if not talk.typing() then
		return nil
	end
	local holder = u:keyboard()
	local slot = string.match(holder, "^talk:(.-)[%.:/]field$") or string.match(holder, "^talk:(.*)$")
	return slot
end

local function trimmed(text)
	return string.match(text or "", "^%s*(.-)%s*$") or ""
end

-- --- Where a conversation is -----------------------------------------------------------------------

-- The conversations of the file `path` that stand on a line of its diff, in the order GitHub told them.
function talk.threads_of(detail, path, built)
	local out = {}
	if detail == nil or detail.codeThreads == nil or built == nil then
		return out
	end
	for _, thread in detail.codeThreads do
		if thread.path == path and not thread.outdated then
			local index = (thread.side == "left" and built.by_old or built.by_new)[thread.line]
			if index ~= nil then
				out[#out + 1] = { thread = thread, index = index, order = #out }
			end
		end
	end
	table.sort(out, function(a, c)
		if a.index ~= c.index then
			return a.index < c.index
		end
		return a.order < c.order
	end)
	return out
end

local function pending_only(thread)
	for _, comment in thread.comments do
		if not comment.pending then
			return false
		end
	end
	return true
end

-- Whether the person has a comment of theirs that waits in `thread`.
local function own_pending(thread)
	for _, comment in thread.comments do
		if comment.pending and comment.mine then
			return comment
		end
	end
	return nil
end

-- The conversation `id` of the file, with where it is.
local function find(id, ctx)
	for _, each in talk.threads_of(ctx.detail, ctx.path, ctx.built) do
		if each.thread.id == id then
			return each.thread, each.index
		end
	end
	return nil
end

-- --- What a box looks like ----------------------------------------------------------------------------

-- Whether the key that sends is written on the button of `slot`: where the keyboard is in a field it is that
-- field's, and where it is not, the framed conversation's (`framed`), so that the key shows once.
local function sends_from(slot, framed)
	local at = typing_slot()
	if at ~= nil then
		return at == slot
	end
	return framed
end

local function chip(text, color)
	return b.div()
		:row()
		:items_center()
		:no_shrink()
		:h(20)
		:px(7)
		:rounded(10)
		:bg(b.alpha(color, 0.13))
		:border(1, b.alpha(color, 0.45))
		:child(b.text(text):text_size(SIZE.tiny):color(color):no_shrink())
end

-- The box of a field, in the look of the theme's fields: `height` points at the least, the room inside it
-- (10 across, 6 down) filled by what it holds.
local function field_look(ringed, height)
	local t = u.theme
	return b.div()
		:row()
		:min_h(height)
		:grow(1)
		:min_w(0)
		:px(10)
		:py(6)
		:rounded(t.radius.control)
		:bg(t.field)
		:border(1, ringed and t.ring or t.line)
		:motion({ seconds = t.motion, color = true })
end

-- The field of the host's that holds `slot`'s words, in a box of `height` points at the least: the hint while
-- it is empty. (The host gives a field of lines its whole room from the top: the room inside the box is the
-- box's padding, which the page knows, and no line of text is centred in it, which the page cannot know.)
local function area(slot, label, hint, height)
	local t = u.theme
	local name = u:field(field_name(slot))
	local entry = state_of(slot)
	T.fields[name] = true
	u:field_text(name, entry.value)
	local field = b.div()
		:text_field(name, "lines")
		:focusable()
		:label(label)
		:grow(1)
		:min_w(0)
		:child(b.text(hint):color(t.ink_quiet))
	return field_look(u:keyboard() == name, height):child(field)
end

-- The box of an answer: a box the page draws while nothing is written in it and the keyboard is not (the
-- hint, a row high; a press takes the keyboard into it: Enter in the conversation does the same), and the
-- field of the host's, as the field of a comment is, while it has the keyboard or holds words. It becomes
-- small again only when it is empty and the keyboard is gone; what was written is never taken out of it.
local function reply_box(thread)
	local t = u.theme
	local slot = "reply:" .. thread.id
	local name = field_name(slot)
	if u:keyboard() == name or T.want == name or trimmed(state_of(slot).value) ~= "" then
		return area(slot, "Reply", "Reply", FIELD_HEIGHT)
	end
	local id = "talk-answer:" .. thread.id
	kit.buttons[id] = true
	return b.div()
		:row()
		:items_center()
		:h(REPLY_HEIGHT)
		:grow(1)
		:min_w(0)
		:px(10)
		:rounded(t.radius.control)
		:bg(u:hovered(id) and t.control_hover or t.field)
		:border(1, u:focus_visible(id) and t.ring or t.line)
		:motion({ seconds = t.motion, color = true })
		:press(id)
		:focusable()
		:role("button")
		:label("Reply")
		:tip("Answer it: it waits in your review until you submit it")
		:child(b.text("Reply"):color(t.ink_quiet))
end

-- A text event of the field of a comment: what it holds is kept. A reply, or nil.
function talk.text(event)
	for slot, entry in T.words do
		if event.field == field_name(slot) then
			entry.value = event.text or ""
			return true
		end
	end
	return nil
end

local function comment_head(comment, framed, thread)
	local row = b.div():row():items_center():gap(8):no_shrink():min_w(0)
	row:child(b.text(comment.author):text_size(SIZE.small):weight(700):no_shrink())
	row:child(b.text(words.date(comment.at)):text_size(SIZE.tiny):color("dim"):no_shrink())
	if comment.pending then
		row:child(chip("Pending", "warning"))
	end
	row:child(b.spacer())
	if comment.pending and comment.mine then
		row:child(kit.button("talk-delete:" .. comment.id, "Delete", {
			small = true,
			-- (The key takes out the first of yours that waits: it is written on that one.)
			suffix = framed and own_pending(thread) == comment and commands.label("talk_delete") or nil,
			tip = "Take it out of your review (it asks first)",
		}))
	end
	return row
end

-- The frame of a box under a line, `quiet` where the keyboard is not in it and the accent, twice as thick, where
-- it is. Where the kit has borders take room (and has the ring of `outline`), the border stays 1 point and the
-- accent's ring of 2 lies inside it: a border that grows would move what the box holds.
local function frame(box, framed, quiet)
	if kit.has("element.outline") then
		box:border(1, framed and "accent" or quiet)
		if framed then
			box:outline(2, "accent", -2)
		end
		return box
	end
	return box:border(framed and 2 or 1, framed and "accent" or quiet)
end

-- The box of a conversation: what was said (yours that wait in your review marked Pending), then
-- Reply and Resolve conversation.
local function box_of(thread, framed, ctx)
	local t = u.theme
	local box = frame(
		b.div():col():no_shrink():max_w(WIDE):px(12):pt(10):pb(12):rounded(8):bg(b.alpha("foreground", 0.05)),
		framed,
		b.alpha("foreground", 0.2)
	):label("Conversation on " .. thread.path .. ", line " .. thread.line)
	if thread.startLine ~= nil and thread.startLine < thread.line then
		box:child(
			b.text(string.format("Lines %d to %d", thread.startLine, thread.line)):text_size(SIZE.tiny):color("dim"):mb(6)
		)
	end
	for index, comment in thread.comments do
		local one = b.div():col():gap(3):no_shrink():mt(index == 1 and 0 or 12)
		one:child(comment_head(comment, framed, thread))
		local text = words.markdown("talk:" .. comment.id, comment.body)
		if text ~= nil then
			one:child(text)
		end
		if comment.cut then
			one:child(b.text("The rest is on GitHub"):text_size(SIZE.small):color("dim"))
		end
		box:child(one)
	end
	if thread.total ~= nil and thread.total > #thread.comments then
		box:child(
			b.text(string.format("%d more on GitHub", thread.total - #thread.comments)):text_size(SIZE.small):color("dim"):mt(8)
		)
	end
	-- (A comment that is all yours and waiting is not a conversation on GitHub yet: nothing to answer.)
	if not pending_only(thread) then
		local slot = "reply:" .. thread.id
		-- (The buttons stand at the top of the row, where they were: the box grows down as words are written.)
		local row = b.div():row():items_start():gap(10):no_shrink():mt(12)
		if thread.canReply ~= false then
			local sending = T.sending[slot]
			row:child(reply_box(thread))
			row:child(kit.button("talk-reply:" .. thread.id, "Reply", {
				suffix = sends_from(slot, framed) and commands.label("talk_send") or nil,
				disabled = sending or trimmed(state_of(slot).value) == "",
				busy = sending,
				tip = "It waits in your review until you submit it",
			}))
		end
		local resolved = thread.resolved
		if (resolved and thread.canUnresolve) or (not resolved and thread.canResolve) then
			row:child(kit.button("talk-resolve:" .. thread.id, resolved and "Unresolve conversation" or "Resolve conversation", {
				suffix = framed and commands.label("talk_resolve") or nil,
				tip = resolved and "Opens it again now" or "Resolves it now; your reply goes when you submit your review",
			}))
		end
		box:child(row)
		if T.problems[slot] ~= nil then
			box:child(b.text(T.problems[slot]):text_size(SIZE.small):color("warning"):wrap():mt(6))
		end
	end
	return box
end

-- A resolved conversation as one line, until it is shown.
local function line_of(thread, framed)
	local first = thread.comments[1]
	local row = b.div()
		:row()
		:items_center()
		:gap(9)
		:h(30)
		:no_shrink()
		:max_w(WIDE)
		:pl(10)
		:pr(6)
		:rounded(8)
		:bg(b.alpha("foreground", 0.04))
	frame(row, framed, b.alpha("foreground", 0.13))
	row:label("A resolved conversation on " .. thread.path .. ", line " .. thread.line)
	row:child(b.text("Resolved"):text_size(SIZE.small):color("dim"):no_shrink())
	if first ~= nil then
		row:child(b.text(first.author):text_size(SIZE.small):weight(700):no_shrink())
		row:child(b.text((string.gsub(first.body or "", "%s+", " "))):text_size(SIZE.small):color("dim"):truncate():min_w(0):grow(1))
	else
		row:child(b.spacer())
	end
	row:child(kit.button("talk-show:" .. thread.id, "Show", {
		small = true,
		suffix = framed and commands.label("talk_reply") or nil,
		tip = "Show the conversation",
	}))
	return row
end

-- The field of a comment: where it is, the words, and what is done with them.
local function field_box(field)
	local box = b.div()
		:col()
		:no_shrink()
		:max_w(WIDE)
		:px(12)
		:pt(10)
		:pb(12)
		:rounded(8)
		:bg(b.alpha("foreground", 0.05))
		:border(1, b.alpha("foreground", 0.2))
		:label("Comment")
	local where = (field.startLine ~= nil and field.startLine < field.line)
			and string.format("Comment on lines %d to %d", field.startLine, field.line)
		or string.format("Comment on line %d", field.line)
	box:child(b.text(where):text_size(SIZE.tiny):color("dim"))
	box:child(b.div():col():mt(6):child(area(field.slot, "Comment", "Leave a comment", FIELD_HEIGHT)))
	local sending = T.sending[field.slot]
	local row = b.div():row():items_center():gap(10):no_shrink():mt(10)
	row:child(b.spacer())
	row:child(kit.button("talk-cancel", "Cancel", { suffix = commands.label("talk_cancel"), tip = "Put the words away" }))
	row:child(kit.button("talk-send", "Add review comment", {
		primary = true,
		suffix = sends_from(field.slot, true) and commands.label("talk_send") or nil,
		disabled = sending or trimmed(state_of(field.slot).value) == "",
		busy = sending,
		tip = "It waits in your review until you submit it",
	}))
	box:child(row)
	if T.problems[field.slot] ~= nil then
		box:child(b.text(T.problems[field.slot]):text_size(SIZE.small):color("warning"):wrap():mt(6))
	end
	return box
end

-- --- The zones of a file ----------------------------------------------------------------------------

-- How tall a zone is until it is measured: the box's rows, as nearly as can be said.
local function estimate(kind, thread)
	if kind == "field" then
		return 150
	elseif kind == "line" then
		return 46
	end
	local rows = 0
	for _, comment in thread.comments do
		rows += 1 + math.max(1, math.ceil(#comment.body / 90))
	end
	return 34 + rows * 22 + (pending_only(thread) and 0 or 54)
end

-- The zones the editor is to hold for the file open: `{ name, index, height, build }` in the order they
-- stand in, `index` the line of the document each stands under. `ctx` is `{ detail, path, built }`.
function talk.zones(ctx)
	local out = {}
	local entries = talk.threads_of(ctx.detail, ctx.path, ctx.built)
	local field = T.field
	local field_index = nil
	if field ~= nil then
		field_index = (field.side == "left" and ctx.built.by_old or ctx.built.by_new)[field.line]
	end
	local seen = {}
	local function add(zone)
		out[#out + 1] = zone
		seen[#seen + 1] = zone.name
	end
	for _, entry in entries do
		local thread = entry.thread
		local one = thread.resolved and not T.shown[thread.id]
		local name = "talk-" .. thread.id
		add({
			name = name,
			index = entry.index,
			side = thread.side == "left" and "left" or "right",
			height = T.heights[name] or estimate(one and "line" or "box", thread),
			build = function()
				local framed = T.focus == thread.id
				return one and line_of(thread, framed) or box_of(thread, framed, ctx)
			end,
		})
	end
	if field ~= nil and field_index ~= nil then
		local name = "talk-comment"
		add({
			name = name,
			index = field_index,
			side = field.side == "left" and "left" or "right",
			height = T.heights[name] or estimate("field"),
			build = function()
				return field_box(field)
			end,
		})
	end
	-- (Zones in the order of their lines: the editor keeps that order at one place.)
	local order = {}
	for place, zone in out do
		order[zone] = place
	end
	table.sort(out, function(a, c)
		if a.index ~= c.index then
			return a.index < c.index
		end
		return order[a] < order[c]
	end)
	return out
end

-- The element that stands in a zone: `indent` points from the room's edge, so that it stands under the code.
function talk.element(zone, indent)
	local inner = b.div():id(zone.name .. "/m"):col():no_shrink():pl(indent):pr(16):pt(6):pb(8):child(zone.build())
	return b.div():id(zone.name .. "/e"):zone(zone.name):h(zone.height):col():child(inner)
end

-- What the editor is told of the zones: a gap after each line, as tall as its box.
function talk.decorations(zones, starts)
	local out = {}
	for _, zone in zones do
		local at = starts[zone.index]
		if at ~= nil then
			out[#out + 1] = { from = at, to = at, zone = zone.name, height = zone.height }
		end
	end
	return out
end

local function signature(zones)
	local parts = {}
	for _, zone in zones do
		parts[#parts + 1] = zone.name .. "@" .. zone.index .. ":" .. zone.height
	end
	return table.concat(parts, ",")
end

-- A frame is begun: the fields of the one before are known.
function talk.begin()
	T.before, T.fields = T.fields, {}
end

-- The frame was made: a field that was on the page and is not now holds nothing for the kit any more.
function talk.finish()
	for name in T.before do
		if not T.fields[name] then
			u:field_text(name, false)
			T.filled[name] = nil
		end
	end
	T.before = {}
end

-- The zones drawn in this frame (`talk.zones`), kept for `settle`.
function talk.drawn(zones)
	T.drawn = zones
end

-- The page was laid out: what each box measures is its zone's height from now. Whether the editor is
-- to be told (the zones are not what it was last told of).
function talk.settle(send)
	local moved = false
	for _, zone in T.drawn do
		local box = b.layout.bounds(zone.name .. "/m")
		if box ~= nil and box.h ~= nil and box.h > 0 then
			-- (A whole number: a fraction would have the gap written again for nothing.)
			local height = math.ceil(box.h)
			if T.heights[zone.name] ~= height then
				T.heights[zone.name] = height
				zone.height = height
				moved = true
			end
		end
	end
	-- The words a field is drawn with from the first (words kept for its place) are said to the host again
	-- once it has the field: it makes one a frame after the page lays it out, and what is said before is lost.
	for slot, entry in T.words do
		local name = field_name(slot)
		if T.fields[name] and not T.filled[name] and b.layout.bounds(name) ~= nil then
			T.filled[name] = true
			if entry.value ~= "" then
				u:field_text(name, false)
				u:field_text(name, entry.value)
				moved = true
			end
		end
	end
	if T.want ~= nil then
		local name = T.want
		if u:keyboard() == name then
			T.want, T.tries = nil, 0
		elseif b.layout.bounds(name) ~= nil and T.tries < 20 then
			-- (Asked again until the field has it: the host makes the field a frame after the page lays it out.)
			T.tries += 1
			b.time.after(0, function()
				return kit.take(u:focus(name))
			end)
			moved = true
		end
	end
	local sig = signature(T.drawn)
	if sig ~= T.sent then
		T.sent = sig
		send()
		moved = true
	end
	return moved
end

-- The editor lost the page's decorations (its text was loaded): they are told again.
function talk.forget()
	T.sent = nil
end

function talk.close()
	T.field = nil
	T.focus = nil
	T.want = nil
	T.drawn = {}
	T.sent = nil
	for slot in T.words do
		u:field_text(field_name(slot), false)
	end
end

-- --- Keys, presses and calls -----------------------------------------------------------------------

function talk.focused()
	return T.focus
end

-- Where the keyboard is among the boxes: the framed conversation, if any.
function talk.is_talking()
	return T.focus ~= nil and u:keyboard() == "page"
end

function talk.field_open()
	return T.field ~= nil
end

-- Words are written in the field that has the keyboard, and are fit to send.
function talk.sendable()
	local slot = typing_slot()
	if slot == nil then
		return false
	end
	return trimmed(state_of(slot).value) ~= "" and not T.sending[slot]
end

-- What is said under a box where nothing says whether its words went.
local MAYBE = "It may have been sent. Look at the pull request before sending it again."

-- Whether the words of `slot` may have been sent: it is said under them until they are sent again.
function talk.maybe(slot)
	return T.problems[slot] == MAYBE
end

-- The words of `slot` may have been sent, and it is said so under them (a page that starts again says what
-- it said).
function talk.doubt(slot)
	T.problems[slot] = MAYBE
end

-- The place the words of a comment on `line` (or on the lines `start` to `line`) of `side` of `path` are written.
function talk.slot(open, path, line, side, start)
	return string.format("%s#%d:%s:%s:%d-%d", open.repo, open.number, path, side, start or line, line)
end

-- Opens the field of a comment on `line` (or on the lines `start` to `line`) of the side `side`, under
-- that line (`index` of the document). The keyboard goes into it. The reply.
function talk.comment(open, path, line, side, start, start_side, index)
	local slot = talk.slot(open, path, line, side, start)
	T.field = { slot = slot, path = path, line = line, side = side, startLine = start, startSide = start_side, index = index }
	T.focus = nil
	-- (What went wrong the last time is not said of a field opened anew; that its words may have been sent
	-- is, for as long as they are there to be sent again.)
	if not talk.maybe(slot) then
		T.problems[slot] = nil
	end
	T.want, T.tries = u:field(field_name(slot)), 0
	return b.merge({ redraw = true }, u:focus(nil))
end

-- Puts the words of the field away (they are kept). The keyboard goes back to the code. The reply.
function talk.cancel(back)
	local slot = typing_slot()
	T.want = nil
	if slot ~= nil and T.focus ~= nil and string.sub(slot, 1, 6) == "reply:" then
		-- (An answer begun from the conversation that is framed: Esc goes back to the conversation, and a
		-- second one to the code.)
		return u:focus(nil)
	end
	T.field = nil
	return back()
end

-- The next conversation after the one framed (the first, after the last): it is framed, and with its
-- place in the document (`index`) is what comes back. Resolved ones that are not shown are not gone to.
function talk.next(ctx)
	local open = {}
	for _, entry in talk.threads_of(ctx.detail, ctx.path, ctx.built) do
		if not entry.thread.resolved or T.shown[entry.thread.id] then
			open[#open + 1] = entry
		end
	end
	if #open == 0 then
		return nil
	end
	local at = 0
	for index, entry in open do
		if entry.thread.id == T.focus then
			at = index
		end
	end
	local chosen = open[at % #open + 1]
	T.want, T.tries = nil, 0
	T.focus = chosen.thread.id
	return chosen.thread, chosen.index
end

-- Gives the keyboard back to the code. The reply.
function talk.leave(back)
	T.focus = nil
	T.want, T.tries = nil, 0
	return back()
end

local function refreshed()
	act.panel_refresh()
end

-- The words of `slot` were taken: the keyboard goes back to the code, unless the person has gone elsewhere
-- (into another conversation, or the code) while they were on their way.
local function gone_back(slot, back)
	local holder = u:keyboard()
	if holder == field_name(slot) or (holder == "page" and T.focus == nil) then
		return back()
	end
	return true
end

-- What went wrong with `slot` is told under its box.
local function problem(slot, err)
	if err.code == "may-have-been-sent" then
		T.problems[slot] = MAYBE
	else
		T.problems[slot] = err.message or err.code
	end
	kit.gather(feel.refused())
	refreshed()
	return true
end

-- The words of `slot` were not taken: they stay, and the slot is free to send again.
local function failed(slot, err)
	T.sending[slot] = nil
	return problem(slot, err)
end

-- Sends the words of the field that has the keyboard: a comment on lines, or an answer. They stay where
-- they are until GitHub says it has them. `info` is the pull request (`repo`, `number`), `detail` what
-- the program told of it. The reply.
function talk.send(info, detail, back, place)
	local slot = place or typing_slot()
	if slot == nil or detail == nil or detail.nodeId == nil or T.sending[slot] then
		return true
	end
	local text = state_of(slot).value
	if trimmed(text) == "" then
		return true
	end
	local field = T.field
	if field ~= nil and field.slot == slot then
		T.sending[slot], T.problems[slot] = true, nil
		kit.call("thread_add", {
			id = detail.nodeId,
			path = field.path,
			line = field.line,
			side = field.side,
			startLine = field.startLine,
			startSide = field.startSide,
			body = text,
		}, function(_, err)
			if err then
				return failed(slot, err)
			end
			T.sending[slot] = nil
			state_of(slot).value = ""
			if T.field ~= nil and T.field.slot == slot then
				T.field = nil
			end
			refreshed()
			return gone_back(slot, back)
		end)
		return true
	end
	local thread_id = string.match(slot, "^reply:(.+)$")
	if thread_id ~= nil then
		T.sending[slot], T.problems[slot] = true, nil
		kit.call("thread_reply", {
			id = detail.nodeId,
			thread = thread_id,
			review = detail.pending ~= nil and detail.pending.id or nil,
			body = text,
		}, function(_, err)
			if err then
				return failed(slot, err)
			end
			T.sending[slot] = nil
			state_of(slot).value = ""
			if T.focus ~= nil and string.sub(slot, 7) == T.focus then
				T.focus = nil
			end
			refreshed()
			return gone_back(slot, back)
		end)
	end
	return true
end

-- Resolves the conversation, or opens it again. It is made at once.
function talk.resolve(thread)
	local slot = "reply:" .. thread.id
	if T.sending[thread.id] then
		return true
	end
	T.sending[thread.id], T.problems[slot] = true, nil
	kit.call("thread_resolve", { thread = thread.id, resolved = not thread.resolved }, function(_, err)
		T.sending[thread.id] = nil
		if err then
			-- (Not `failed`: an answer on its way from the same box is still on its way.)
			return problem(slot, err)
		end
		-- A resolved one folds to its line, as GitHub folds it; the keyboard stays on it, and Enter or Show
		-- opens it again. One opened again is a box whatever it was.
		T.shown[thread.id] = nil
		refreshed()
		return true
	end)
	return true
end

-- Asks, then takes the person's comment that waits out of the review.
function talk.delete(comment, detail)
	if detail == nil or detail.nodeId == nil then
		return true
	end
	local pull = detail.nodeId
	return finish.ask(
		"Delete this comment?",
		"It is taken out of your review, and cannot be brought back.",
		"Delete",
		function()
			kit.call("pending_delete", { id = pull, comment = comment }, function(_, err)
				if err then
					kit.toast(err.message or err.code, "warn")
					kit.gather(feel.refused())
				end
				refreshed()
				return true
			end)
		end
	)
end

-- A press of a button of a box. `ctx` is `{ detail, path, built }`. Nil where it is not one of these.
function talk.press(id, ctx, info, back)
	if id == "talk-cancel" then
		return talk.cancel(back)
	elseif id == "talk-send" then
		-- (The pointer sends what is in the field, wherever the keyboard is.)
		local slot = T.field ~= nil and T.field.slot or nil
		if slot == nil then
			return true
		end
		return talk.send(info, ctx.detail, back, slot)
	end
	local verb, rest = string.match(id, "^talk%-(%a+):(.+)$")
	if verb == nil then
		return nil
	end
	if verb == "delete" then
		return talk.delete(rest, ctx.detail)
	elseif verb == "reply" then
		return talk.send(info, ctx.detail, back, "reply:" .. rest)
	elseif verb == "resolve" then
		local thread = find(rest, ctx)
		return thread ~= nil and talk.resolve(thread) or true
	elseif verb == "show" then
		T.shown[rest] = true
		return true
	elseif verb == "answer" then
		T.focus = rest
		return talk.reply(ctx)
	end
	return nil
end

-- Enter in a framed conversation: answers it, or shows it if it is resolved. The reply.
function talk.reply(ctx)
		local thread = T.focus ~= nil and find(T.focus, ctx) or nil
	if thread == nil then
		return true
	end
	if thread.resolved and not T.shown[thread.id] then
		T.shown[thread.id] = true
		return true
	end
	if pending_only(thread) or thread.canReply == false then
		return true
	end
	T.want, T.tries = u:field(field_name("reply:" .. thread.id)), 0
	return b.merge({ redraw = true }, u:focus(nil))
end

-- ⇧R in a framed conversation. The reply.
function talk.resolving(ctx)
	local thread = T.focus ~= nil and find(T.focus, ctx) or nil
	if thread == nil then
		return true
	end
	local resolved = thread.resolved
	if (resolved and thread.canUnresolve) or (not resolved and thread.canResolve) then
		return talk.resolve(thread)
	end
	return true
end

-- ⌫ in a framed conversation: the comment of the person's that waits in it, taken out.
function talk.deleting(ctx)
	local thread = T.focus ~= nil and find(T.focus, ctx) or nil
	local comment = thread ~= nil and own_pending(thread) or nil
	if comment == nil then
		return true
	end
	return talk.delete(comment.id, ctx.detail)
end

-- Whether the framed conversation has a comment of the person's waiting in it.
function talk.deletable(ctx)
	local thread = T.focus ~= nil and find(T.focus, ctx) or nil
	return thread ~= nil and own_pending(thread) ~= nil
end

-- Whether a conversation is framed that can be resolved or opened again.
function talk.resolvable(ctx)
	local thread = T.focus ~= nil and find(T.focus, ctx) or nil
	if thread == nil then
		return false
	end
	return (thread.resolved and thread.canUnresolve == true) or (not thread.resolved and thread.canResolve == true)
end

-- The conversations of a file the pointer or the keyboard comes to: the one at `id`, its place. Opens the
-- box of a conversation (a resolved one is shown) and frames it.
function talk.reveal(id)
	T.focus = id
	T.shown[id] = true
end

-- The count of the conversations of the file that are not resolved, for the column of files.
function talk.count(detail, path)
	local count = 0
	if detail == nil or detail.codeThreads == nil then
		return 0
	end
	for _, thread in detail.codeThreads do
		if thread.path == path and not thread.resolved and not thread.outdated and not pending_only(thread) then
			count += 1
		end
	end
	return count
end

return talk

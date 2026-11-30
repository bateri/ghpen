-- The review of a pull request: the form that has the panel (Comment, Approve or Request changes, the
-- words, and Submit review). The verdict is chosen with the arrows, Tab goes to the words and on to
-- Submit review; the words are kept for each pull request while the form is closed. They go to the
-- program once for each press; where the answer is lost nothing is sent again.

local kit = require("../lib/kit")
local feel = require("./feel")
local commands = require("./commands")
local compose = require("./compose")
local finish = require("./finish")

local b, u, SIZE, act = kit.b, kit.u, kit.SIZE, kit.act

local review = {}

local VERDICTS = {
	{ id = "comment", name = "Comment", flag = "--comment", hint = "Say what you think of it" },
	{ id = "approve", name = "Approve", flag = "--approve", hint = "Add a note (you may leave it empty)" },
	{ id = "changes", name = "Request changes", flag = "--request-changes", hint = "Say what has to change" },
}

-- Which pull request the form is of (its id in the panel), the verdict chosen for each, the reviews on
-- their way and why one was not sent.
local R = { open = nil, verdicts = {}, sending = {}, problems = {} }
review.state = R

function review.is_open()
	return R.open ~= nil
end

-- The key of the pull request `info` (what the panel has open): the review is of it, whichever list it
-- was opened from.
function review.of(info)
	return info.repo .. "#" .. info.number
end

-- The key of the pull request whose review is open, or nil.
function review.id()
	return R.open
end

local function slot_of(id)
	return "review:" .. id
end

-- What is said in the form where nothing says whether the review went.
local MAYBE = "It may have been sent. Look at the pull request before sending it again."

-- Whether the review of the pull request `id` may have been sent: the form says so until it is sent again.
function review.maybe(id)
	return R.problems[id] == MAYBE
end

-- The review of `id` may have been sent, and its form says so (a page that starts again says what it said).
function review.doubt(id)
	R.problems[id] = MAYBE
end

-- The review the person has begun and not sent (`pull`'s `pending`), or nil.
local function pending_of(detail)
	return detail ~= nil and detail.pending or nil
end

-- Whether GitHub takes only a comment from the person: it is their own pull request.
local function own(detail)
	return detail ~= nil and detail.mine == true
end

local function verdict_of(id)
	return R.verdicts[id] or "comment"
end

-- The verdicts the person may choose: all three, and on their own pull request the comment alone.
local function allowed(id, detail)
	return id == "comment" or not own(detail)
end

local function find(id)
	for _, each in VERDICTS do
		if each.id == id then
			return each
		end
	end
	return VERDICTS[1]
end

-- Opens the form for the pull request `info` (what the panel has open). The reply.
function review.open(info, detail)
	if info == nil or info.kind ~= "pull" or detail == nil then
		return true
	end
	R.open = review.of(info)
	return true
end

function review.close()
	R.open = nil
	return u:focus(nil)
end

-- Cancel: the form is put away, and the diff it was begun from (where it was) is on the page again.
function review.cancel()
	local reply = review.close()
	if act.diff_unpark ~= nil then
		return b.merge(reply, act.diff_unpark())
	end
	return reply
end

-- Chooses the verdict that is `way` (1, -1) from the one chosen, as far as there are some.
function review.choose(way, detail)
	if R.open == nil then
		return nil
	end
	local at = 1
	for index, each in VERDICTS do
		if each.id == verdict_of(R.open) then
			at = index
		end
	end
	local to = math.min(math.max(at + way, 1), #VERDICTS)
	if allowed(VERDICTS[to].id, detail) then
		R.verdicts[R.open] = VERDICTS[to].id
	end
	return true
end

-- Whether Submit review can be pressed: an approval may have no words, the others need some, unless the
-- review has comments in it (they say something).
function review.sendable(detail)
	local id = R.open
	if id == nil or R.sending[id] then
		return false
	end
	local pending = pending_of(detail)
	if verdict_of(id) == "approve" or (pending ~= nil and pending.count > 0) then
		return compose.words(slot_of(id)) == "" or compose.filled(slot_of(id))
	end
	return compose.filled(slot_of(id))
end

local function why_not()
	local id = R.open
	if compose.words(slot_of(id)) ~= "" and not compose.filled(slot_of(id)) then
		return "The words are up to " .. compose.MOST .. " characters"
	end
	return "Say what you think of it first"
end

-- Sends the review. They stay where they are until GitHub says it has them. The reply.
function review.send(detail)
	local id = R.open
	if id == nil or detail == nil or detail.nodeId == nil or not review.sendable(detail) then
		return true
	end
	local slot = slot_of(id)
	local words = compose.words(slot)
	local verdict = verdict_of(id)
	if not allowed(verdict, detail) then
		return true
	end
	local pending = pending_of(detail)
	R.sending[id], R.problems[id] = true, nil
	kit.call("review", {
		id = detail.nodeId,
		verdict = verdict,
		body = words,
		pending = pending ~= nil and pending.id or nil,
	}, function(_, err)
		R.sending[id] = nil
		if err then
			if err.code == "may-have-been-sent" then
				-- Nothing says whether it was: the pull request is read again, the form stays with the words,
				-- and the person looks at the reviews before sending it again.
				R.problems[id] = MAYBE
				act.panel_refresh()
			else
				R.problems[id] = err.message or err.code
				-- (What GitHub says of a review begun elsewhere is read again, so that the form is told of it.)
				act.panel_refresh()
			end
			kit.gather(feel.refused())
			return true
		end
		-- Sent: the form is closed, the pull request stays open and shows the review, and the lists are
		-- asked again at once.
		compose.reset(slot)
		R.verdicts[id], R.problems[id] = nil, nil
		if R.open == id then
			R.open = nil
		end
		if act.diff_forget_parked ~= nil then
			act.diff_forget_parked()
		end
		kit.toast(verdict == "approve" and "Approved" or verdict == "changes" and "Changes requested" or "Review sent", "ok")
		act.panel_refresh()
		act.refresh()
		return u:focus(nil)
	end)
	return true
end

-- Throws away the review that was begun, with every comment in it, once the person has said yes.
local function discard(detail)
	local id = R.open
	local pending = pending_of(detail)
	if id == nil or pending == nil or R.sending[id] then
		return true
	end
	R.sending[id], R.problems[id] = true, nil
	kit.call("review_discard", { review = pending.id }, function(_, err)
		R.sending[id] = nil
		if err then
			R.problems[id] = err.message or err.code
			act.panel_refresh()
			kit.gather(feel.refused())
			return true
		end
		compose.reset(slot_of(id))
		R.verdicts[id], R.problems[id] = nil, nil
		if R.open == id then
			R.open = nil
		end
		if act.diff_forget_parked ~= nil then
			act.diff_forget_parked()
		end
		kit.toast("Review discarded", "ok")
		act.panel_refresh()
		return u:focus(nil)
	end)
	return true
end

-- Asks, then throws the review away: what is in it was seen by no one and cannot be had again.
function review.discard(detail)
	local pending = pending_of(detail)
	if R.open == nil or pending == nil or R.sending[R.open] then
		return true
	end
	local n = pending.count
	return finish.ask(
		"Discard your review?",
		n > 0 and (n .. (n == 1 and " comment is" or " comments are") .. " in it, and nobody has seen them. They cannot be had again.")
			or "Nothing is in it.",
		"Discard review",
		function()
			discard(detail)
		end
	)
end

-- Whether Discard review can be done: the form is open and the person has a review begun.
function review.discardable(detail)
	return R.open ~= nil and pending_of(detail) ~= nil and not R.sending[R.open]
end

-- Tab, which the form takes whoever holds the keyboard (the library would take it to any control of the
-- page): the words, Submit review where it can be pressed, Cancel, and round again. A reply, or nil.
function review.tab(event, detail)
	local mods = event.mods or {}
	if R.open == nil or event.key ~= "tab" or mods.command or mods.control or mods.alt then
		return nil
	end
	local slot = slot_of(R.open)
	local names = { compose.field(slot) }
	if review.sendable(detail) then
		names[#names + 1] = "review-send"
	end
	if review.discardable(detail) then
		names[#names + 1] = "review-discard"
	end
	names[#names + 1] = "review-cancel"
	local now = compose.typing(slot) and names[1] or u:target()
	local at = 0
	for index, name in names do
		if name == now then
			at = index
		end
	end
	local step = mods.shift and -1 or 1
	return u:focus(names[((at - 1 + step) % #names) + 1])
end

-- The keys of the form while it is open: Esc takes the keyboard from the words, or closes the form;
-- the arrows choose the verdict where the words do not have the keyboard; Tab goes to the words and on
-- to Submit review. A reply, or nil.
function review.key(event, detail)
	if R.open == nil then
		return nil
	end
	local mods = event.mods or {}
	local plain = not (mods.command or mods.control or mods.alt or mods.shift)
	local slot = slot_of(R.open)
	if compose.typing(slot) then
		local typed = compose.key(event, review.sendable(detail) and "review-send" or nil)
		return typed
	end
	if event.key == "escape" and plain then
		return review.cancel()
	elseif plain and event.key == "left" then
		return review.choose(-1, detail)
	elseif plain and event.key == "right" then
		return review.choose(1, detail)
	elseif plain and (event.key == "up" or event.key == "down" or event.key == "j" or event.key == "k") then
		-- (The pull request stays: the list does not move under the form.)
		return true
	end
	return nil
end

-- What a press on a part of the form does. Nil where it is not the form's.
function review.press(id, detail)
	if id == "review-cancel" then
		return review.cancel()
	elseif id == "review-send" then
		return review.send(detail)
	elseif id == "review-discard" then
		return review.discard(detail)
	end
	local verdict = string.match(id, "^review%-verdict:(%a+)$")
	if verdict ~= nil and R.open ~= nil then
		if allowed(find(verdict).id, detail) then
			R.verdicts[R.open] = find(verdict).id
		end
		return true
	end
	return nil
end

-- --- Drawing -----------------------------------------------------------------------------------------

local OWN_WHY = "You opened it: GitHub takes a comment alone"

local function segments(chosen, detail)
	local t = u.theme
	local row = b.div()
		:row()
		:items_center()
		:gap(2)
		:p(3)
		:no_shrink()
		:rounded(t.radius.control + 2)
		:border(1, t.line)
		:role("radiogroup")
		:label("What the review says")
	for _, each in VERDICTS do
		local id = "review-verdict:" .. each.id
		local may = allowed(each.id, detail)
		if may then
			kit.buttons[id] = true
		end
		local on = each.id == chosen
		local over = may and u:hovered(id)
		local part = b.div()
			:row()
			:items_center()
			:justify_center()
			:h(28)
			:px(14)
			:rounded(t.radius.control)
			:no_shrink()
			:role("radio")
			:label(each.name)
			:bg(on and t.control_press or over and t.control_hover or nil)
			:child(b.text(each.name):weight(on and 700 or 500):color(on and t.ink or "dim"))
		if may then
			part:press(id)
		else
			part:opacity(0.45):tip(OWN_WHY)
		end
		row:child(part)
	end
	return row
end

-- What the form shows, as the whole of the panel's content: its head and the form under it. `info` is
-- what the panel has open, `detail` what GitHub told of it.
function review.view(info, detail)
	local id = review.of(info)
	local slot = slot_of(id)
	local chosen = verdict_of(id)
	local kind = find(chosen)
	local sending = R.sending[id] == true
	local pending = pending_of(detail)
	local head = b.div():col():no_shrink():pt(SIZE.head_top):px(SIZE.pad):pb(14)
	head:child(
		b.div()
			:row()
			:items_center()
			:gap(8)
			:no_shrink()
			:child(b.text("Review " .. info.repo .. " #" .. info.number):text_size(16):weight(700):truncate():min_w(0))
			:child(b.spacer())
			:child(kit.button("review-cancel", "Cancel", { suffix = "Esc" }))
	)
	head:child(b.text(detail ~= nil and detail.title or info.title):color("dim"):truncate():min_w(0):mt(10))
	local form = b.div():col():gap(14):pt(14):px(SIZE.pad):pb(SIZE.pad):no_shrink()
	-- What waits in the review: how many comments, and the way to throw it away.
	if pending ~= nil then
		local n = pending.count
		form:child(
			b.div()
				:row()
				:items_center()
				:gap(9)
				:h(28)
				:no_shrink()
				:child(b.text(n > 0 and tostring(n) or "No"):weight(700):color("accent"):no_shrink())
				:child(b.text((n == 1 and "pending comment" or "pending comments") .. " in your review"):truncate():min_w(0))
				:child(b.spacer())
				:child(kit.button("review-discard", "Discard review", {
					small = true,
					suffix = commands.label("review_discard"),
					tip = "Delete the review and its comments: nobody has seen them (it asks first)",
				}))
		)
	end
	-- (In a row of its own, so that it is as wide as its words and not as the form.)
	form:child(b.div():row():no_shrink():child(segments(chosen, detail)))
	form:child(compose.view(slot, { hint = kind.hint, label = "Review", sending = sending, height = 150 }))
	local ready = review.sendable(detail)
	local actions = b.div():row():items_start():gap(12):no_shrink()
	local problem = R.problems[id]
	local said = b.spacer()
	if problem ~= nil then
		said = b.div():row():items_start():gap(8):grow(1):min_w(0):child(
			b.div():size(7, 7):rounded(4):bg("warning"):no_shrink():mt(11)
		):child(b.text(problem):text_size(SIZE.small):color("warning"):wrap():min_w(0):grow(1):mt(7))
	end
	actions:child(kit.button("review-send", "Submit review", {
		primary = true,
		disabled = not ready,
		busy = sending,
		suffix = commands.label("review_send"),
		tip = ready
				and (pending ~= nil and pending.count > 0
					and string.format("Sends the review and its %d comment%s: one notification", pending.count, pending.count == 1 and "" or "s")
					or "Send the review to GitHub")
			or why_not(),
	}))
	actions:child(said)
	form:child(actions)
	-- What the same review is as a command: the person who would rather type it sees how (not where one was
	-- begun and has comments in it: `gh pr review` sends no review that waits).
	if pending == nil then
		form:child(
			b.div():row():no_shrink():child(
				b.div()
					:row()
					:items_center()
					:no_shrink()
					:px(10)
					:h(28)
					:rounded(u.theme.radius.control)
					:border(1, u.theme.line)
					:child(
						b.text(string.format("Same as: gh pr review %d -R %s %s", info.number, info.repo, kind.flag))
							:text_size(SIZE.small)
							:color("dim")
							:truncate()
							:min_w(0)
					)
			)
		)
	end
	local box = b.div():col():grow(1):min_w(0):min_h(0)
	box:child(head)
	box:child(b.div():h(1):bg(b.alpha("foreground", 0.18)):no_shrink())
	box:child(b.div():grow(1):min_h(0):scroll():col():child(form))
	return box
end

return review

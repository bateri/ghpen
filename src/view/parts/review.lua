-- The review of a pull request: the form that has the panel (Comment, Approve or Request changes, the
-- words, and Submit review). The verdict is chosen with the arrows, Tab goes to the words and on to
-- Submit review; the words are kept for each pull request while the form is closed. They go to the
-- program once for each press; where the answer is lost nothing is sent again.

local kit = require("../lib/kit")
local feel = require("./feel")
local commands = require("./commands")
local compose = require("./compose")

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

local function verdict_of(id)
	return R.verdicts[id] or "comment"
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
	if info == nil or info.kind ~= "pull" or detail == nil or detail.mine == true then
		return true
	end
	R.open = review.of(info)
	return true
end

function review.close()
	R.open = nil
	return u:focus(nil)
end

-- Chooses the verdict that is `way` (1, -1) from the one chosen, as far as there are some.
function review.choose(way)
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
	R.verdicts[R.open] = VERDICTS[to].id
	return true
end

-- Whether Submit review can be pressed: an approval may have no words, the others need some.
function review.sendable()
	local id = R.open
	if id == nil or R.sending[id] then
		return false
	end
	if verdict_of(id) == "approve" then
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
	if id == nil or detail == nil or detail.nodeId == nil or not review.sendable() then
		return true
	end
	local slot = slot_of(id)
	local words = compose.words(slot)
	local verdict = verdict_of(id)
	R.sending[id], R.problems[id] = true, nil
	kit.call("review", { id = detail.nodeId, verdict = verdict, body = words }, function(_, err)
		R.sending[id] = nil
		if err then
			if err.code == "may-have-been-sent" then
				-- Nothing says whether it was: the pull request is read again, the form stays with the words,
				-- and the person looks at the reviews before sending it again.
				R.problems[id] = "It may have been sent. Look at the pull request before sending it again."
				act.panel_refresh()
			else
				R.problems[id] = err.message or err.code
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
		kit.toast(verdict == "approve" and "Approved" or verdict == "changes" and "Changes requested" or "Review sent", "ok")
		act.panel_refresh()
		act.refresh()
		return u:focus(nil)
	end)
	return true
end

-- Tab, which the form takes whoever holds the keyboard (the library would take it to any control of the
-- page): the words, Submit review where it can be pressed, Cancel, and round again. A reply, or nil.
function review.tab(event)
	local mods = event.mods or {}
	if R.open == nil or event.key ~= "tab" or mods.command or mods.control or mods.alt then
		return nil
	end
	local slot = slot_of(R.open)
	local names = { compose.field(slot) }
	if review.sendable() then
		names[#names + 1] = "review-send"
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
function review.key(event)
	if R.open == nil then
		return nil
	end
	local mods = event.mods or {}
	local plain = not (mods.command or mods.control or mods.alt or mods.shift)
	local slot = slot_of(R.open)
	if compose.typing(slot) then
		local typed = compose.key(event, review.sendable() and "review-send" or nil)
		return typed
	end
	if event.key == "escape" and plain then
		return review.close()
	elseif plain and event.key == "left" then
		return review.choose(-1)
	elseif plain and event.key == "right" then
		return review.choose(1)
	elseif plain and (event.key == "up" or event.key == "down" or event.key == "j" or event.key == "k") then
		-- (The pull request stays: the list does not move under the form.)
		return true
	end
	return nil
end

-- What a press on a part of the form does. Nil where it is not the form's.
function review.press(id, detail)
	if id == "review-cancel" then
		return review.close()
	elseif id == "review-send" then
		return review.send(detail)
	end
	local verdict = string.match(id, "^review%-verdict:(%a+)$")
	if verdict ~= nil and R.open ~= nil then
		R.verdicts[R.open] = find(verdict).id
		return true
	end
	return nil
end

-- --- Drawing -----------------------------------------------------------------------------------------

local function segments(chosen)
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
		kit.buttons[id] = true
		local on = each.id == chosen
		local over = u:hovered(id)
		row:child(
			b.div()
				:row()
				:items_center()
				:justify_center()
				:h(28)
				:px(14)
				:rounded(t.radius.control)
				:no_shrink()
				:press(id)
				:role("radio")
				:label(each.name)
				:bg(on and t.control_press or over and t.control_hover or nil)
				:child(b.text(each.name):weight(on and 700 or 500):color(on and t.ink or "dim"))
		)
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
	-- (In a row of its own, so that it is as wide as its words and not as the form.)
	form:child(b.div():row():no_shrink():child(segments(chosen)))
	form:child(compose.view(slot, { hint = kind.hint, label = "Review", sending = sending, height = 150 }))
	local ready = review.sendable()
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
		tip = ready and "Send the review to GitHub" or why_not(),
	}))
	actions:child(said)
	form:child(actions)
	-- What the same review is as a command: the person who would rather type it sees how.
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
	local box = b.div():col():grow(1):min_w(0):min_h(0)
	box:child(head)
	box:child(b.div():h(1):bg(b.alpha("foreground", 0.18)):no_shrink())
	box:child(b.div():grow(1):min_h(0):scroll():col():child(form))
	return box
end

return review

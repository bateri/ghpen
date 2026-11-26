-- The comment the person writes at the end of a pull request or an issue: a field of several lines,
-- the words kept for each while it is not on the page, and the call that sends them. The words go to
-- the program as they were written, once for each press of Comment; what GitHub does with them comes
-- back as it is (the comment is in the conversation, or why not is said under the field with the words
-- kept). Where the answer is lost nothing is sent again.

local kit = require("../lib/kit")
local commands = require("./commands")
local compose = require("./compose")
local feel = require("./feel")

local b, u, SIZE, act = kit.b, kit.u, kit.SIZE, kit.act

local comment = {}

-- The comments on their way, by slot, and why one was not sent.
local C = { sending = {}, problems = {} }
comment.state = C

-- The place the words are written: the pull request or the issue, whichever list it was opened from.
local function slot_of(info)
	return "comment:" .. info.repo .. "#" .. info.number
end

function comment.slot(info)
	return slot_of(info)
end

-- Whether Comment can be pressed now: there are words, and none is on its way.
function comment.sendable(info)
	local slot = slot_of(info)
	return not C.sending[slot] and compose.filled(slot)
end

local function why_not(info)
	local slot = slot_of(info)
	if compose.words(slot) ~= "" and not compose.filled(slot) then
		return "A comment is up to " .. compose.MOST .. " characters"
	end
	return "Write the comment first"
end

-- Sends the words of the comment on `info` (what the panel has open, `detail` what GitHub told of it).
-- They stay where they are until GitHub says it has them. The reply.
function comment.send(info, detail)
	if detail == nil or detail.nodeId == nil or not comment.sendable(info) then
		return true
	end
	local slot = slot_of(info)
	local words = compose.words(slot)
	C.sending[slot], C.problems[slot] = true, nil
	kit.call("comment", { id = detail.nodeId, body = words }, function(_, err)
		C.sending[slot] = nil
		if err then
			if err.code == "may-have-been-sent" then
				-- Nothing says whether it was: the conversation is read again, and the words stay for the
				-- person to look at it first.
				C.problems[slot] = "It may have been sent. Look at the conversation before sending it again."
				act.panel_refresh()
			else
				C.problems[slot] = err.message or err.code
			end
			kit.gather(feel.refused())
			return true
		end
		-- Sent: the words are GitHub's now, the field is another with nothing in it, and the pull request
		-- or the issue is read again with the comment among its own.
		local had = compose.typing(slot)
		compose.reset(slot)
		kit.toast("Comment sent", "ok")
		act.panel_refresh()
		return had and u:focus(nil) or true
	end)
	return true
end

-- Gives the keyboard to the field of the comment on `info`. The reply.
function comment.focus(info)
	return compose.focus(slot_of(info))
end

-- The field and Comment, at the end of the conversation of `info`.
function comment.view(info)
	local slot = slot_of(info)
	local sending = C.sending[slot] == true
	local field = compose.view(slot, { hint = "Leave a comment", label = "Comment", sending = sending, height = 84 })
	if compose.words(slot) == "" and not compose.typing(slot) then
		-- (The key that takes the keyboard to it, in the empty field.)
		field:child(b.div():no_shrink():mt(8):pr(8):child(u:kbd(commands.first("comment"))))
	end
	local box = b.div():id("panel-comment"):col():gap(8):no_shrink():child(field)
	local ready = comment.sendable(info)
	local button = kit.button("comment-send", "Comment", {
		primary = true,
		disabled = not ready,
		busy = sending,
		suffix = commands.label("comment_send"),
		tip = ready and "Send the comment to GitHub" or why_not(info),
	})
	-- What GitHub did not do is said at the start of the row of Comment, which stays where it is: a
	-- refusal moves nothing.
	local said = b.spacer()
	local problem = C.problems[slot]
	if problem ~= nil then
		said = b.div():row():items_start():gap(8):grow(1):min_w(0):child(
			b.div():size(7, 7):rounded(4):bg("warning"):no_shrink():mt(11)
		):child(b.text(problem):text_size(SIZE.small):color("warning"):wrap():min_w(0):grow(1):mt(7))
	end
	box:child(b.div():row():items_start():gap(12):no_shrink():child(said):child(button))
	return box
end

return comment

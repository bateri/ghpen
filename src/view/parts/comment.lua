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

-- What is said under the field where nothing says whether the words went.
local MAYBE = "It may have been sent. Look at the conversation before sending it again."

-- Whether the words of `slot` may have been sent: it is said under them until they are sent again.
function comment.maybe(slot)
	return C.problems[slot] == MAYBE
end

-- The words of `slot` may have been sent, and it is said so under them (a page that starts again says
-- what it said, and words that are put with the comment bring it with them).
function comment.doubt(slot)
	C.problems[slot] = MAYBE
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
-- They stay where they are until GitHub says it has them; where they have gone, `follow` is done (Close
-- with comment: the closing). The reply.
function comment.send(info, detail, follow)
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
				C.problems[slot] = MAYBE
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
		act.panel_refresh()
		if follow ~= nil then
			-- (A comment sent to close with: what follows says the rest.)
			follow()
		else
			kit.toast("Comment sent", "ok")
		end
		return had and u:focus(nil) or true
	end)
	return true
end

-- Says `words` under the field of the comment on `info`, where what was sent is not all that was meant.
function comment.say(info, words)
	C.problems[slot_of(info)] = words
end

-- Gives the keyboard to the field of the comment on `info`. The reply.
function comment.focus(info)
	return compose.focus(slot_of(info))
end

-- The field and Comment, at the end of the conversation of `info`; left of Comment is `place`, the one place
-- that closes or reopens it (the panel makes it: it is of what is open, not of the words), or nil.
function comment.view(info, place)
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
	-- What GitHub did not do is said under the field, across the whole of its width: the row under it is
	-- the close place and Comment, which leave a line of words no room.
	local problem = C.problems[slot]
	if problem ~= nil then
		box:child(
			b.div():row():items_start():gap(8):no_shrink():child(
				b.div():size(7, 7):rounded(4):bg("warning"):no_shrink():mt(7)
			):child(b.text(problem):text_size(SIZE.small):color("warning"):wrap():min_w(0):grow(1):mt(3))
		)
	end
	local row = b.div():row():items_start():gap(12):no_shrink():child(b.spacer())
	if place ~= nil then
		row:child(place)
	end
	box:child(row:child(button))
	return box
end

return comment

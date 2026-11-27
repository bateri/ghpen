-- What is finished from the panel: an issue or a pull request closed or opened again, a pull request merged
-- or made ready for review, the person put on an issue or taken off it. Each is one call to the program, which
-- makes it once (`docs/calls.md`); the page says what came of it and the list shows it at once. The buttons
-- are drawn here (the panel puts them where the design has them), and the keys and the pointer do the same.

local kit = require("../lib/kit")
local commands = require("./commands")
local comment = require("./comment")
local compose = require("./compose")
local feel = require("./feel")
local list = require("./list")

local b, u, SIZE, act = kit.b, kit.u, kit.SIZE, kit.act

local finish = {}

-- `busy` the writes on their way, by what they are and of what; `serial` numbers the menu and the dialog,
-- so that an answer of one that is gone does nothing; `merge` the dialog of Merge pull request, while it is open;
-- `menu` the card of the reasons to close an issue, while it is open.
local F = { busy = {}, serial = 0, merge = nil, ask = nil, menu = nil }
finish.state = F

local CLOSE_MENU = "close-menu"
local MERGE_DIALOG = "merge-dialog"

-- What the close place of `info` (the pull request or the issue open; `detail` is what GitHub told of it) does
-- now: `words`, `menu` (it opens the menu of the reasons), `enabled` and what its tip says. nil where there
-- is none to do (a pull request that was merged).
local function close_place(info, detail)
	if info.kind == "issue" then
		local typed = compose.words(comment.slot(info)) ~= ""
		if detail.state == "closed" then
			local may = detail.canReopen == true
			return {
				words = "Reopen issue",
				enabled = may,
				tip = may and "Open it again" or "You may not open this issue again",
			}
		end
		local may = detail.canClose == true
		return {
			words = typed and "Close with comment" or "Close issue",
			menu = true,
			enabled = may,
			tip = not may and "You may not close this issue"
				or typed and "Send the comment, then close the issue"
				or "Close the issue: as completed, or as not planned",
		}
	elseif info.kind == "pull" then
		if detail.state == "merged" then
			return nil
		elseif detail.state == "closed" then
			local may = detail.canReopen == true
			return {
				words = "Reopen pull request",
				enabled = may,
				tip = may and "Open it again" or "You may not open this pull request again",
			}
		end
		local may = detail.canClose == true
		return {
			words = "Close pull request",
			enabled = may,
			tip = may and "Close it without merging" or "You may not close this pull request",
		}
	end
	return nil
end

-- Whether the close place can be pressed now.
function finish.can_close(info, detail)
	if info == nil or detail == nil then
		return false
	end
	local place = close_place(info, detail)
	return place ~= nil and place.enabled
end

-- The button left of Comment, as wide as its words, as GitHub's is: Comment stays where it is as they
-- change. The element, or nil where there is nothing to close or open, or the panel is not of a pull request
-- or an issue.
function finish.close_slot(info, detail)
	if detail == nil or (info.kind ~= "pull" and info.kind ~= "issue") then
		return nil
	end
	local place = close_place(info, detail)
	if place == nil then
		return nil
	end
	return kit.button("close-slot", place.words, {
		chevron = place.menu,
		suffix = commands.label("close_item"),
		disabled = not place.enabled,
		busy = F.busy[info.id .. ":close"] == true,
		tip = place.tip,
	})
end

-- --- The writes -----------------------------------------------------------------------------------------

-- Makes the write `name` once for `key` (what it is and of what): `made` is done when GitHub has it, and
-- `unmade` where it did not take it (its words say why). Where the answer was lost nothing says whether
-- GitHub has it: the panel is read again and the person looks, and nothing is sent again.
local function write(key, name, params, made, unmade)
	if F.busy[key] then
		return true
	end
	F.busy[key] = true
	kit.call(name, params, function(_, err)
		F.busy[key] = nil
		if err then
			if err.code == "may-have-been-sent" then
				kit.toast("It may have gone through. Look at it on GitHub before trying again.", "warn")
				act.panel_refresh()
			else
				kit.toast(err.message or err.code, "warn")
			end
			if unmade ~= nil then
				unmade(err)
			end
			kit.gather(feel.refused())
			return true
		end
		made()
		return true
	end)
	return true
end

local function item(info, detail)
	return { id = detail.nodeId, repo = info.repo, number = info.number }
end

-- Closes the issue as `reason` (`completed` or `not-planned`). Where the person has written a comment it
-- goes first, once, and the issue is closed after it: where the comment did not go, nothing is closed and the
-- words stay; where the comment went and the closing did not, the field is empty and says so.
function finish.close_issue(info, detail, reason)
	if not finish.can_close(info, detail) or detail.nodeId == nil then
		return true
	end
	-- The cursor, if it is on this issue, goes on to the next open one, which the panel then opens.
	local onward = nil
	local current = list.current()
	if current ~= nil and current.kind == "row" and current.row.id == info.id then
		onward = list.next_open(info.id)
	end
	-- Whether a comment went before the closing: then the closing that does not take leaves the field empty
	-- and says so.
	local commented = false
	local function close()
		local params = item(info, detail)
		params.reason = reason
		write(info.id .. ":close", "close_issue", params, function()
			kit.toast(
				"Closed #" .. info.number .. (reason == "not-planned" and " as not planned" or " as completed"),
				"ok"
			)
			act.view({})
			if onward ~= nil then
				list.want(onward.id)
				act.panel_show(onward)
			else
				act.panel_refresh()
			end
		end, function(err)
			if commented then
				comment.say(
					info,
					err ~= nil and err.code == "may-have-been-sent"
						and "The comment was sent; the issue may be closed: look at it on GitHub"
						or "The comment was sent; the issue is still open"
				)
			end
		end)
	end
	if compose.words(comment.slot(info)) ~= "" then
		if not comment.sendable(info) then
			return true
		end
		return comment.send(info, detail, function()
			commented = true
			close()
		end)
	end
	close()
	return true
end

-- What the close place does: the menu of the reasons for an open issue; else the one thing it says.
function finish.close(info, detail)
	if not finish.can_close(info, detail) then
		return true
	end
	if info.kind == "issue" and detail.state ~= "closed" then
		-- The kit's card of choices by the button (as the labels' and the tasks' are), not the host's menu; pressed
		-- again, it closes.
		if F.menu ~= nil then
			F.menu = nil
			return true
		end
		F.serial += 1
		F.menu = { serial = F.serial, state = { query = "", cursor = "completed" } }
		return true
	end
	local params = item(info, detail)
	if info.kind == "issue" then
		return write(info.id .. ":close", "reopen_issue", params, function()
			kit.toast("Opened #" .. info.number .. " again", "ok")
			act.view({})
			act.panel_refresh()
		end)
	elseif detail.state == "closed" then
		return write(info.id .. ":close", "reopen_pull", params, function()
			kit.toast("Opened #" .. info.number .. " again", "ok")
			act.view({})
			act.panel_refresh()
		end)
	end
	return write(info.id .. ":close", "close_pull", params, function()
		kit.toast("Closed #" .. info.number, "ok")
		act.view({})
		act.panel_refresh()
	end)
end

-- --- Merge and Ready for review ---------------------------------------------------------------------------

-- The button at the end of the merge line: Ready for review on a draft, Merge pull request on an open pull
-- request (soft where GitHub would not merge it, and its tip says why), nothing on one that is over.
function finish.merge_button(info, detail)
	local action = detail.action
	if action == nil then
		return nil
	end
	if action.kind == "ready" then
		return kit.button("panel-ready", "Ready for review", {
			suffix = commands.label("ready"),
			disabled = not action.enabled,
			busy = F.busy[info.id .. ":ready"] == true,
			tip = action.enabled and "Ask for reviews: it leaves the drafts" or action.why,
		})
	end
	return kit.button("panel-merge", "Merge pull request", {
		suffix = commands.label("merge"),
		disabled = not action.enabled,
		busy = F.busy[info.id .. ":merge"] == true,
		tip = action.enabled and ("Choose how to merge it into " .. detail.base) or action.why,
	})
end

-- Whether `kind` (`merge` or `ready`) is what the pull request can do now.
function finish.can(info, detail, kind)
	return info ~= nil
		and info.kind == "pull"
		and detail ~= nil
		and detail.action ~= nil
		and detail.action.kind == kind
		and detail.action.enabled == true
end

-- Opens the dialog of the ways to merge. It is not opened where GitHub would not merge (the button is soft).
function finish.open_merge(info, detail)
	if not finish.can(info, detail, "merge") then
		return true
	end
	F.serial += 1
	F.merge = { id = info.id, serial = F.serial, head = detail.headOid }
	return true
end

function finish.dialog_open()
	return F.merge ~= nil or F.ask ~= nil
end

function finish.menu_open()
	return F.menu ~= nil
end

local ASK_DIALOG = "ask-dialog"

-- Asks before something that cannot be taken back: `yes` are the words of the action that does it (the
-- other is Cancel, and Esc), `done` what yes does. The reply.
function finish.ask(title, message, yes, done)
	F.serial += 1
	F.ask = { serial = F.serial, title = title, message = message, yes = yes, done = done }
	return true
end

-- The dialog, over the page, while it is open: what it merges and into what, and the ways the repository
-- merges in GitHub's words, the one it prefers first and primary; Cancel (and Esc) gives it up.
function finish.overlay(root, info, detail)
	if F.menu ~= nil then
		if b.layout.bounds("close-slot") == nil then
			F.menu = nil
		else
			root:child(u:picker(CLOSE_MENU .. F.menu.serial, {
				anchor = "close-slot",
				items = {
					{ key = "completed", title = "Close as completed" },
					{ key = "not-planned", title = "Close as not planned" },
				},
				state = F.menu.state,
				label = "Close",
				search = false,
				rows = 2,
				-- Up, as a menu at the bottom of the screen opens: the button is at the foot of the panel, and
				-- below it the card would lie over the line of keys.
				side = "above",
				align = "end",
			}))
		end
	end
	if F.ask ~= nil then
		root:child(u:dialog(ASK_DIALOG .. F.ask.serial, {
			title = F.ask.title,
			message = F.ask.message,
			actions = { { key = "yes", title = F.ask.yes, primary = true }, { key = "cancel", title = "Cancel" } },
		}))
		return
	end
	if F.merge == nil then
		return
	end
	if not finish.can(info, detail, "merge") or F.merge.id ~= info.id then
		F.merge = nil
		return
	end
	local actions = {}
	for _, way in detail.action.methods do
		actions[#actions + 1] = { key = way.id, title = way.name, primary = way.id == detail.action.default }
	end
	actions[#actions + 1] = { key = "cancel", title = "Cancel" }
	root:child(u:dialog(MERGE_DIALOG .. F.merge.serial, {
		title = "Merge #" .. info.number .. " into " .. detail.base .. "?",
		message = detail.title .. "\n" .. detail.head .. " \u{2192} " .. detail.base,
		width = SIZE.merge_dialog,
		actions = actions,
	}))
end

-- Merges `info` by `method`, onto the commit the person looked at when the dialog opened (`head`): where
-- the pull request has another by the time they answer, nothing is merged.
local function merge(info, detail, method, head)
	if not finish.can(info, detail, "merge") then
		return true
	end
	if head == nil or detail.headOid ~= head then
		kit.toast("The pull request changed while you were deciding. Look at it again.", "warn")
		return true
	end
	local params = item(info, detail)
	params.method = method
	params.head = head
	return write(info.id .. ":merge", "merge_pull", params, function()
		kit.toast("Merged #" .. info.number .. " into " .. detail.base, "ok")
		act.view({})
		act.panel_refresh()
	end)
end

-- Makes the draft ready for review.
function finish.ready(info, detail)
	if not finish.can(info, detail, "ready") then
		return true
	end
	return write(info.id .. ":ready", "ready_pull", item(info, detail), function()
		kit.toast("Marked #" .. info.number .. " ready for review", "ok")
		act.view({})
		act.panel_refresh()
	end)
end

-- --- Assignees ----------------------------------------------------------------------------------------------

-- The button at the end of the Assignees row: Unassign me where the person is on the issue, Assign yourself
-- where they are not.
function finish.assign_button(info, detail)
	local mine = detail.assigned == true
	return kit.button("assign-me", mine and "Unassign me" or "Assign yourself", {
		small = true,
		suffix = commands.label("assign"),
		busy = F.busy[info.id .. ":assign"] == true,
		tip = mine and "Take yourself off it: it leaves My issues" or "Put yourself on it: it comes to My issues",
	})
end

function finish.assign(info, detail)
	if info == nil or detail == nil or info.kind ~= "issue" or detail.nodeId == nil then
		return true
	end
	local params = item(info, detail)
	if detail.assigned == true then
		return write(info.id .. ":assign", "unassign_me", params, function()
			kit.toast("Took you off #" .. info.number, "ok")
			act.view({})
			act.panel_refresh()
		end)
	end
	params.title = detail.title
	params.url = detail.url
	params.closed = detail.state == "closed"
	return write(info.id .. ":assign", "assign_me", params, function()
		kit.toast("Put you on #" .. info.number, "ok")
		act.view({})
		act.panel_refresh()
	end)
end

-- --- What the person does -------------------------------------------------------------------------------------

-- What a press of a button of this file does, of `info` (what the panel has open) and `detail` (what GitHub
-- told of it). The reply, or nil where it was not one of these.
function finish.press(id, info, detail)
	if info == nil or detail == nil then
		return nil
	end
	if id == "close-slot" then
		return finish.close(info, detail)
	elseif id == "panel-merge" then
		return finish.open_merge(info, detail)
	elseif id == "panel-ready" then
		return finish.ready(info, detail)
	elseif id == "assign-me" then
		return finish.assign(info, detail)
	end
	return nil
end

-- What a pick of the menu of reasons, or an answer of the dialog of the ways to merge, chose. The reply, or nil
-- where it was not of these.
function finish.action(action, info, detail)
	if F.menu ~= nil and action.from == CLOSE_MENU .. F.menu.serial then
		if action.kind == "pick" and action.item ~= nil then
			F.menu = nil
			if info == nil or detail == nil then
				return true
			end
			return finish.close_issue(info, detail, action.item.key)
		elseif action.kind == "dismiss" then
			F.menu = nil
			return u:focus("close-slot")
		end
		return true
	end
	if F.ask ~= nil and action.from == ASK_DIALOG .. F.ask.serial and action.kind == "answer" then
		local ask = F.ask
		F.ask = nil
		if action.key == "yes" then
			ask.done()
		end
		return true
	end
	if F.merge ~= nil and action.from == MERGE_DIALOG .. F.merge.serial and action.kind == "answer" then
		local head = F.merge.head
		F.merge = nil
		if action.key == nil or action.key == "cancel" or info == nil or detail == nil then
			return true
		end
		return merge(info, detail, action.key, head)
	end
	return nil
end

return finish

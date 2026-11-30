-- What stands beside the list (or has the pane, where there is no room for both): the pull request or the
-- issue the cursor was on when it was opened. Its head, which is always there (what is done with it, what
-- it is, how it stands), and under it a box that scrolls with what GitHub told of it. The program's
-- `pull` and `issue` answers are what is drawn (`pull.lua`, `issue.lua`); this file asks for them, keeps
-- them, and takes what the person does to the panel.

local kit = require("../lib/kit")
local commands = require("./commands")
local diff = require("./diff")
local finish = require("./finish")
local review = require("./review")
local work = require("./work")
local comment = require("./comment")
local icons = require("./icons")
local issue = require("./issue")
local list = require("./list")
local pull = require("./pull")
local words = require("./words")

local b, u, S, SIZE, act = kit.b, kit.u, kit.S, kit.SIZE, kit.act

local panel = {}

-- The box that scrolls.
local SCROLL = "panel-scroll"

-- How long the cursor rests on a line before the panel follows it, seconds: a key held down the list does
-- not ask GitHub about every line it passes.
local FOLLOW = 0.18

-- `open` is what is shown (`{ kind, id, repo, number, url, title, state }`); `kept` what GitHub told of
-- each, by id (`{ status, detail, error, again }`); `asks` numbers the questions of each, so that an answer
-- older than the last is not shown; `logs` the lines of a failed check's log, `folded` which are shown
-- (both by `id:name`); `width` what the person sized it to; `moves` the cursor's moves when it was
-- opened (a move after it is the person's, and the panel follows it); `want` the id the cursor has rested
-- on since `want_at`; `updated` when the list last came, as it was seen; `serial` numbers the menus of
-- what an issue is tied to, so that a pick from one that is gone opens nothing.
local P = {
	open = nil,
	kept = {},
	asks = {},
	logs = {},
	folded = {},
	width = nil,
	moves = 0,
	want = nil,
	want_at = 0,
	updated = nil,
	serial = 0,
	-- What is done when what the page began anew with is read (`panel.restore`): `{ info, found, gone }`.
	restoring = nil,
}
panel.state = P

-- --- How wide it is -------------------------------------------------------------------------------

-- The most it takes of a page `page` points wide: what leaves the list the room of its head at its
-- narrowest (the tabs and the filter, or the list's button over the filter), past the edge between them;
-- never less than the least.
function panel.most(page)
	local head = page >= SIZE.tabs_from and SIZE.tabbed_least or SIZE.stacked
	return math.max(page - SIZE.edge - head, SIZE.side_least)
end

-- The room it takes beside the list, the page this wide: as wide as the person left it, or until they do a
-- part of the page up to `side_most`; between the least (its four buttons are whole) and what leaves the
-- list its head. A pane too narrow for both gives it the whole of the pane.
function panel.width(page)
	if page < SIZE.beside then
		return page
	end
	local want = P.width or math.min(SIZE.side_most, page * SIZE.side_share)
	return math.floor(math.min(math.max(want, SIZE.side_least), panel.most(page)) + 0.5)
end

-- Keeps the width the person sized it to.
function panel.keep(width)
	P.width = width
end
act.keep_width = panel.keep

-- --- What is open ---------------------------------------------------------------------------------

function panel.is_open()
	return P.open ~= nil
end

function panel.id()
	return P.open and P.open.id or nil
end

function panel.info()
	return P.open
end

-- What GitHub told of what is open, once it has; the old answer stays while a new one is asked for.
function panel.detail()
	local entry = P.open and P.kept[P.open.id]
	return entry ~= nil and entry.detail or nil
end

-- What the panel tells of: a pull request, an issue, a discussion (read only) and, of what the Inbox has
-- besides (a release, a check suite), the title and the way to GitHub (`note`).
local KINDS = { pr = "pull", issue = "issue", discussion = "discussion", release = "note", other = "note" }

-- Whether a row of the list is something the panel tells of.
function panel.openable(row)
	if row == nil or KINDS[row.kind] == nil then
		return false
	end
	return KINDS[row.kind] == "note" or row.number ~= nil
end

-- Where the page began anew with `info` open (`panel.restore`), what is read of it is told to `restoring.found`
-- the first time it comes, however many times it is asked for (a retry, the lists coming anew). Where the
-- program says it is not there (and nothing was shown before), that is not shown as a failure: it is put
-- away and `restoring.gone` is told. Any other failure is shown as it is for anything opened, and the
-- place stays.
local function ask(info)
	local restoring = P.restoring ~= nil and P.restoring.info == info and P.restoring or nil
	local number = (P.asks[info.id] or 0) + 1
	P.asks[info.id] = number
	if info.kind == "note" then
		-- (Nothing of it is asked: a release or a check suite is its title and its place on GitHub.)
		P.kept[info.id] = { status = "ready", detail = { note = true, title = info.title, reason = info.reason } }
		return
	end
	local entry = P.kept[info.id]
	if entry == nil then
		entry = { status = "loading" }
		P.kept[info.id] = entry
	else
		entry.again = true
	end
	kit.call(info.kind, { repo = info.repo, number = info.number }, function(result, err)
		if P.asks[info.id] ~= number then
			return true
		end
		local held = P.kept[info.id]
		held.again = false
		if result ~= nil then
			held.status, held.detail, held.error = "ready", result, nil
			-- (What was opened from the lines of an issue came without its place on GitHub.)
			if (info.url == nil or info.url == "") and type(result.url) == "string" then
				info.url = result.url
			end
			if restoring ~= nil then
				P.restoring = nil
				return restoring.found(result) or true
			end
		else
			held.error = err ~= nil and (err.message or err.code) or "GitHub did not answer"
			if held.detail == nil then
				held.status = "failed"
				if restoring ~= nil and err ~= nil and err.code == "gone" then
					P.restoring = nil
					P.kept[info.id] = nil
					if P.open == info then
						panel.close()
					end
					return restoring.gone() or true
				end
			end
		end
		return true
	end)
end

-- Opens the pull request or the issue of `row` (a line of the list) in the panel. Whether it can be.
function panel.show(row)
	if not panel.openable(row) then
		return false
	end
	local changed = P.open == nil or P.open.id ~= row.id
	-- (A form of a new issue that was open is put away, its draft kept: the line pressed is the person's
	-- choice.)
	if act.new_away ~= nil then
		act.new_away()
	end
	P.open = {
		kind = KINDS[row.kind],
		id = row.id,
		repo = row.repo,
		number = row.number,
		url = row.url,
		title = row.title,
		state = row.state,
		reason = row.reason,
	}
	P.moves = list.moves()
	P.want = nil
	P.restoring = nil
	if changed then
		kit.scroll_to(SCROLL, 0)
		-- (The review or the form of Work on that was being written is of the one that was open: its words
		-- are kept.)
		if review.is_open() then
			review.close()
		end
		if work.is_open() then
			work.close()
		end
	end
	ask(P.open)
	return true
end

-- Puts back what was open (the issue a form of a sub-issue was opened from): its answer is kept.
function panel.reopen(info)
	if info == nil then
		return
	end
	P.open = info
	P.moves = list.moves()
	P.want = nil
	ask(info)
end

-- Opens again what was open when the page began anew (`info`: `{ kind, id, repo, number, title, state }`). Where
-- the pull request or the issue is not there any more the list is as it is.
function panel.restore(info, found, gone)
	P.open = info
	P.moves = list.moves()
	P.want = nil
	P.restoring = { info = info, found = found, gone = gone }
	ask(info)
end

function panel.close()
	P.open = nil
	P.want = nil
	P.restoring = nil
	-- (The review or the form that was being written is of what was open: its words are kept.)
	if review.is_open() then
		review.close()
	end
	if work.is_open() then
		work.close()
	end
end
act.panel_close = panel.close

-- --- What an issue is tied to ---------------------------------------------------------------------

local LINKED = "linked-menu"
local TITLE_MOST = 45

-- The issues under the issue open and the pull requests that close it (`issue.links`), or none.
local function links()
	local detail = panel.detail()
	if P.open == nil or P.open.kind ~= "issue" or detail == nil then
		return {}
	end
	return issue.links(detail)
end

-- How many there are.
function panel.linked()
	return #links()
end

-- Opens the `index`-th of them, as a press on its line does. Where the list holds it, the cursor goes to it
-- and the panel follows; else it is read beside the list as it is, and stays until the person moves the
-- cursor (which is still on the issue: Esc, then Enter, opens the issue again). The reply.
function panel.open_linked(index)
	local link = links()[index]
	if link == nil then
		return true
	end
	local item = link.item
	local id = item.repo .. "#" .. tostring(item.number)
	local line = list.find(id)
	if line ~= nil then
		list.go_to(line.key)
		panel.show(line.row)
		return true
	end
	panel.show({
		kind = link.kind == "pull" and "pr" or "issue",
		id = id,
		repo = item.repo,
		number = item.number,
		title = item.title,
		state = item.state,
	})
	return true
end

-- A title as a line of a menu has room for it: cut, with the mark, where it is long.
local function short(title)
	local length = utf8.len(title)
	if length == nil or length <= TITLE_MOST then
		return title
	end
	local cut = string.sub(title, 1, utf8.offset(title, TITLE_MOST + 1) - 1)
	return string.gsub(cut, "%s+$", "") .. "\u{2026}"
end

-- Opens what the issue open is tied to: the one there is, where there is one; else the host's menu of
-- them, each with its way (`#225  Count 304s in the usage numbers  · Sub-issue`). The reply.
function panel.open_links()
	local all = links()
	if #all == 0 then
		return true
	elseif #all == 1 then
		return panel.open_linked(1)
	end
	P.serial += 1
	local items = {}
	for index, link in all do
		items[#items + 1] = {
			key = P.serial .. "|" .. index,
			title = "#" .. tostring(link.item.number) .. "  " .. short(link.item.title) .. "  \u{b7} " .. link.way,
		}
	end
	local where = { at = { x = S.width / 2 - 100, y = S.height / 3 } }
	if b.layout.bounds("linked:1") ~= nil then
		where = { near = "linked:1" }
	end
	return u:menu(LINKED, items, where) or true
end

-- What a pick of that menu chose. The reply, or nil where it was not the menu's.
function panel.action(action)
	if action.from ~= LINKED or action.kind ~= "menu" then
		return nil
	end
	local serial, index = string.match(action.entry, "^(%d+)|(%d+)$")
	if serial == nil or tonumber(serial) ~= P.serial then
		return true
	end
	return panel.open_linked(tonumber(index))
end

-- The reference (`acme/api#231`) of the pull request or the issue the keys are for: the one that is open,
-- else the one under the cursor. nil where there is none.
function panel.agent_ref()
	local info = P.open
	if info ~= nil and info.number ~= nil and (info.kind == "pull" or info.kind == "issue") then
		return work.of(info)
	end
	if info ~= nil then
		return nil
	end
	local item = list.current()
	local row = item ~= nil and item.kind == "row" and item.row or nil
	if row ~= nil and row.number ~= nil and (row.kind == "pr" or row.kind == "issue") then
		return row.repo .. "#" .. tostring(row.number)
	end
	return nil
end

-- Asks again for what is open (the lists were asked for again).
function panel.refresh()
	if P.open ~= nil then
		ask(P.open)
	end
end
act.panel_refresh = panel.refresh
act.panel_detail = panel.detail
act.panel_info = panel.info
act.panel_show = panel.show

-- Before each render: the panel follows the cursor once it rests on another line, and asks again when
-- the list has come anew.
function panel.begin()
	if P.open == nil then
		P.want = nil
		return
	end
	local updated = S.snap ~= nil and S.snap.updated or nil
	if P.updated ~= nil and updated ~= P.updated then
		ask(P.open)
	end
	P.updated = updated
	local item = list.current()
	local row = item ~= nil and item.kind == "row" and item.row or nil
	if row == nil or row.id == P.open.id or not panel.openable(row) or list.moves() == P.moves then
		P.want = nil
		return
	end
	if P.want ~= row.id then
		P.want, P.want_at = row.id, S.now
	end
	if S.now - P.want_at >= FOLLOW then
		panel.show(row)
	else
		u:wake_at(P.want_at + FOLLOW)
	end
end

-- The next (`way` 1) or the previous (-1) pull request or issue of the list, opened at once: where the
-- panel has the pane, the list is not drawn, and these keys are the list's. Whether it moved.
function panel.step(way)
	if not list.step_row(way) then
		return false
	end
	local item = list.current()
	if item ~= nil and item.kind == "row" then
		panel.show(item.row)
	end
	return true
end

-- --- Scrolling ------------------------------------------------------------------------------------

function panel.scroll(way)
	if P.open == nil then
		return false
	end
	local extent = b.layout.scroll_extent(SCROLL)
	local room = extent ~= nil and extent.view or 0
	kit.scroll_to(SCROLL, (kit.offset(SCROLL) or 0) + way * math.max(room - 48, 48), true)
	return true
end

function panel.scroll_by(points, to)
	if P.open == nil then
		return false
	end
	local extent = b.layout.scroll_extent(SCROLL)
	local last = extent ~= nil and extent.max_offset or 0
	local y = (kit.offset(SCROLL) or 0) + (points or 0)
	if to == "top" then
		y = 0
	elseif to == "end" then
		y = last
	end
	kit.scroll_to(SCROLL, math.min(math.max(y, 0), math.max(last, 0)), true)
	return true
end

-- Takes the box to the conversation: to the first conversation on the code that is not resolved where
-- there is one, else to the start of the conversation.
function panel.to_conversation()
	local at, box = b.layout.bounds("panel-thread") or b.layout.bounds("panel-conversation"), b.layout.bounds(SCROLL)
	if at == nil or box == nil then
		return false
	end
	kit.scroll_to(SCROLL, math.max((kit.offset(SCROLL) or 0) + at.y - box.y - 12, 0), true)
	return true
end

-- The id of the first conversation on the code that can be gone to (not resolved, its code unchanged), or nil.
function panel.first_thread()
	local detail = panel.detail()
	for _, thread in (detail ~= nil and detail.threads) or {} do
		if not thread.outdated and thread.line ~= nil and thread.id ~= nil then
			return "thread:" .. thread.id
		end
	end
	return nil
end

-- Takes the box to the field of the comment, at its end.
function panel.to_comment()
	local at, box = b.layout.bounds("panel-comment"), b.layout.bounds(SCROLL)
	if at == nil or box == nil then
		return false
	end
	kit.scroll_to(SCROLL, math.max((kit.offset(SCROLL) or 0) + at.y - box.y - 12, 0), true)
	return true
end

-- A key the panel takes while the list has the keyboard: the space bar reads on. Where the panel has the
-- pane (`covered`) the arrows and the page keys are its too. A reply, or nil.
function panel.key(event, covered)
	if P.open == nil then
		return nil
	end
	local mods = event.mods or {}
	if mods.command or mods.control or mods.alt then
		return nil
	end
	if event.key == " " then
		return panel.scroll(mods.shift and -1 or 1)
	end
	if not covered then
		return nil
	end
	if event.key == "down" then
		return panel.scroll_by(48)
	elseif event.key == "up" then
		return panel.scroll_by(-48)
	elseif event.key == "page_down" then
		return panel.scroll(1)
	elseif event.key == "page_up" then
		return panel.scroll(-1)
	elseif event.key == "home" then
		return panel.scroll_by(nil, "top")
	elseif event.key == "end" then
		return panel.scroll_by(nil, "end")
	end
	return nil
end

-- --- The checks ------------------------------------------------------------------------------------

local function check_key(row)
	return P.open.id .. ":" .. row.name
end

-- What the pull request part of the panel asks of the panel.
local host = {
	files_open = true,
	-- The field of the comment, at the end of the conversation.
	comment = function()
		return comment.view(P.open, finish.close_slot(P.open, panel.detail()))
	end,
	label = function(id)
		return commands.label(id)
	end,
	first = function(id)
		return commands.first(id)
	end,
	unfolded = function(row)
		return P.folded[check_key(row)] == true
	end,
	log = function(row)
		return P.logs[check_key(row)]
	end,
}

-- A failed check unfolds to the lines of its log, or folds again.
local function toggle_check(index)
	local detail = panel.detail()
	local row = detail ~= nil and detail.checks ~= nil and detail.checks.rows[index] or nil
	if row == nil or row.job == nil then
		return
	end
	local key = check_key(row)
	P.folded[key] = not P.folded[key]
	local held = P.logs[key]
	if P.folded[key] and (held == nil or held.status == "failed") then
		P.logs[key] = { status = "loading" }
		kit.call("failure_log", { repo = P.open.repo, job = row.job }, function(result, err)
			if result ~= nil then
				P.logs[key] = { status = "ready", lines = result.lines, more = result.more }
			else
				P.logs[key] = { status = "failed", error = err ~= nil and err.message or "The log could not be read" }
			end
			return true
		end)
	end
end

-- Where the log of the first check that shows one is, on GitHub; nil where none is shown.
function panel.log_url()
	local detail = panel.detail()
	if detail == nil or detail.checks == nil then
		return nil
	end
	for _, row in detail.checks.rows do
		if P.folded[check_key(row)] and row.url ~= nil and row.url ~= "" then
			return row.url
		end
	end
	return nil
end

-- --- Drawing ---------------------------------------------------------------------------------------

-- The tone of the merge line: its mark and its colour.
local TONES = {
	ok = { icons.tick, "success" },
	warn = { icons.warn, "warning" },
	wait = { function() return icons.ring("warning") end, "warning" },
	bad = { icons.cross, "error" },
	dim = { icons.ring, "dim" },
}

local function merge_line(info, detail)
	local tone = TONES[detail.tone] or TONES.dim
	local line = b.div()
		:row()
		:items_center()
		:gap(8)
		:mt(14)
		:no_shrink()
		:child(tone[1]())
		:child(b.text(detail.merge):color(tone[2]):wrap():min_w(0):grow(1):id("panel-merge-words"))
	-- (At its end, the one place: Ready for review on a draft, Merge pull request on an open pull request.)
	local button = finish.merge_button(info, detail)
	if button ~= nil then
		line:child(b.div():id("panel-merge-end"):no_shrink():child(button))
	end
	return line
end

-- The buttons at the head: what is done with it at the start of the line (Work on and Review are there
-- where the page can do them), Open on GitHub and Close at the end.
local function buttons(info, detail)
	local row = b.div():row():items_center():gap(8):no_shrink()
	-- (Where Work on is not, its place is kept empty: Review stands where it will when it comes.)
	if act.work_form ~= nil and info.kind ~= "note" and info.kind ~= "discussion" then
		row:child(kit.button("panel-work", "Work on", {
			primary = true,
			disabled = detail == nil,
			suffix = commands.label("work"),
			tip = detail == nil and "Asking GitHub" or "Start an agent on it, in a pane beside this one",
		}))
	elseif info.kind == "pull" then
		row:child(b.div():w(SIZE.work_slot):no_shrink())
	end
	if info.kind == "pull" and act.review_form ~= nil then
		row:child(kit.button("panel-review", "Review", {
			suffix = commands.label("review"),
			disabled = detail == nil,
			tip = detail == nil and "Asking GitHub"
				or detail.mine == true and "Comment on your own pull request: GitHub takes a comment alone"
				or "Say what you think of it",
		}))
	end
	row:child(b.spacer())
	row:child(kit.button("panel-github", "Open on GitHub", {
		suffix = commands.label("link"),
		tip = "Open it in your browser",
	}))
	row:child(kit.button("panel-close", "Close", { suffix = "Esc" }))
	return row
end

-- The agent at work on what is open, one line under what stands at its head: where it is, and the way to its
-- pane. Where the pane is too narrow for the list, this is the only place it is seen.
local function agent_line(info)
	if info.number == nil or (info.kind ~= "pull" and info.kind ~= "issue") then
		return nil
	end
	local ref = work.of(info)
	local working = work.agent_of(ref)
	if working == nil then
		return nil
	end
	local line = b.div():row():items_center():gap(8):mt(10):no_shrink()
	if working.idle then
		line:child(
			b.div():size(13, 13):items_center():justify_center():no_shrink():child(
				b.div():size(7, 7):rounded(4):bg("warning")
			)
		)
		line:child(b.text(working.agent .. " has stopped"):color("warning"):truncate():min_w(0))
	else
		line:child(kit.spinner(13, "accent"))
		line:child(b.text(working.agent .. " is at work on it"):color("accent"):truncate():min_w(0))
	end
	line:child(b.spacer())
	line:child(kit.button("panel-agent", "Go to " .. working.agent, {
		small = true,
		suffix = commands.label("go_to_agent"),
		tip = "Take the keyboard to its pane",
	}))
	return line
end

-- How many comments wait in the person's review, in a place of its own width (so that nothing beside it
-- moves as the number comes and goes); empty while none waits.
local function pending_slot(detail)
	local slot = b.div():id("panel-pending"):row():items_center():justify_end():gap(4):w(SIZE.pending):h(16):no_shrink()
	local pending = detail ~= nil and detail.pending or nil
	if pending ~= nil and pending.count > 0 then
		slot:child(b.text(tostring(pending.count)):text_size(SIZE.small):weight(700):color("accent"):no_shrink())
		slot:child(b.text(pending.count == 1 and "pending comment" or "pending comments"):text_size(SIZE.small):color("dim"):no_shrink())
		slot:tip("They wait in your review until you submit it: Review, " .. (commands.label("review") or "V"))
	end
	return slot
end

local function top(info, entry, detail)
	local box = b.div():col():no_shrink():pt(SIZE.head_top):px(SIZE.pad):pb(14)
	box:child(buttons(info, detail))
	local ref = b.div():row():items_center():gap(8):mt(14):no_shrink()
	ref:child(b.text(info.number ~= nil and (info.repo .. " #" .. info.number) or info.repo):color("dim"):truncate():min_w(0))
	ref:child(b.spacer())
	if info.kind == "pull" then
		ref:child(pending_slot(detail))
	end
	if info.kind == "pull" or info.kind == "issue" then
		ref:child(words.pill(info.kind, detail ~= nil and detail.state or info.state))
	elseif info.kind == "discussion" and detail ~= nil then
		ref:child(words.category(detail.category, detail.answered))
	end
	box:child(ref)
	box:child(b.text(detail ~= nil and detail.title or info.title):text_size(16):weight(700):wrap():mt(6):no_shrink())
	if detail ~= nil and info.kind == "pull" then
		box:child(
			b.div()
				:row()
				:gap(8)
				:mt(6)
				:no_shrink()
				:child(b.text(detail.author):weight(700):no_shrink())
				:child(b.text(detail.head .. " \u{2192} " .. detail.base):color("dim"):truncate():min_w(0))
		)
		box:child(merge_line(info, detail))
	elseif detail ~= nil and (info.kind == "issue" or info.kind == "discussion") then
		box:child(
			b.div()
				:row()
				:gap(6)
				:mt(6)
				:mb(10)
				:no_shrink()
				:child(b.text(detail.author):weight(700):no_shrink())
				:child(b.text("opened it on " .. words.date(detail.created)):color("dim"):no_shrink())
		)
		if info.kind == "issue" then
			box:child(issue.facts(detail, info))
		end
	elseif info.kind == "note" then
		-- (Why it is in the Inbox, as the list says it.)
		box:child(b.text(info.reason or ""):color("dim"):mt(6))
	end
	local at_work = agent_line(info)
	if at_work ~= nil then
		box:child(at_work)
	end
	return box
end

local function waiting()
	return b.div():row():items_center():gap(10):mt(8):child(kit.spinner(16, "dim")):child(b.text("Asking GitHub"):color("dim"))
end

local function failed(entry)
	return b.div()
		:col()
		:gap(10)
		:items_start()
		:child(b.text("GitHub did not answer"):weight(650))
		:child(b.text(entry.error or ""):color("dim"):wrap())
		:child(kit.button("panel-retry", "Try again", { suffix = commands.label("refresh") }))
end

local function body(info, entry, detail)
	if detail == nil then
		if entry == nil or entry.status == "loading" then
			return waiting()
		end
		return failed(entry)
	end
	if info.kind == "pull" then
		return pull.body(detail, host)
	elseif info.kind == "discussion" then
		return issue.discussion(detail)
	elseif info.kind == "note" then
		return b.text("GitHub has the rest of it."):color("dim")
	end
	return issue.body(detail, host)
end

-- What stands beside the list, `width` points wide.
function panel.view(width)
	local info = P.open
	local entry = P.kept[info.id]
	local detail = entry ~= nil and entry.detail or nil
	-- The review of the pull request, or the form of Work on, has the panel while it is open.
	if info.kind == "pull" and detail ~= nil and review.is_open() and review.id() == review.of(info) then
		return b.div():row():w(width):no_shrink():min_h(0):child(review.view(info, detail))
	end
	if (info.kind == "pull" or info.kind == "issue") and detail ~= nil and work.is_open() and work.id() == work.of(info) then
		return b.div():row():w(width):no_shrink():min_h(0):child(work.view(info, detail))
	end
	local content = b.div():col():grow(1):min_w(0):min_h(0)
	content:child(top(info, entry, detail))
	content:child(b.div():h(1):bg(b.alpha("foreground", 0.18)):no_shrink())
	content:child(
		b.div()
			:id(SCROLL)
			:grow(1)
			:min_h(0)
			:scroll()
			:col()
			:pt(14)
			:px(SIZE.pad)
			:pb(SIZE.pad)
			:child(body(info, entry, detail))
	)
	return b.div():row():w(width):no_shrink():min_h(0):child(content)
end

-- How many checks of the pull request open have failed and have lines to read.
function panel.failing()
	local detail = panel.detail()
	local count = 0
	if P.open ~= nil and detail ~= nil and detail.checks ~= nil then
		for _, row in detail.checks.rows do
			if row.state == "fail" and row.job ~= nil then
				count += 1
			end
		end
	end
	return count
end

-- Unfolds the lines of the next failed check and folds the one that was unfolded (the keyboard's way to
-- every line of the checks: the first press unfolds the first, the next goes on, the last folds it).
function panel.next_check()
	local detail = panel.detail()
	if P.open == nil or detail == nil or detail.checks == nil then
		return true
	end
	local failing = {}
	for index, row in detail.checks.rows do
		if row.state == "fail" and row.job ~= nil then
			failing[#failing + 1] = index
		end
	end
	local at = nil
	for position, index in failing do
		if P.folded[check_key(detail.checks.rows[index])] then
			at = position
		end
	end
	if at ~= nil then
		toggle_check(failing[at])
	end
	local after = failing[(at or 0) + 1]
	if after ~= nil then
		toggle_check(after)
	end
	return true
end

-- The diff of the file a conversation on the code is on, at its line, with the keyboard in the conversation.
function panel.open_thread(id)
	local detail = panel.detail()
	if P.open == nil or detail == nil or detail.files == nil or detail.codeThreads == nil then
		return true
	end
	for _, thread in detail.codeThreads do
		if thread.id == id and not thread.outdated then
			for index, file in detail.files do
				if file.path == thread.path then
					return diff.show(P.open, detail.files, index, { side = thread.side, line = thread.line }, thread.id)
				end
			end
		end
	end
	return true
end

-- The diff of the pull request open, from its first file (`n` and `p` go on from there).
function panel.open_diff()
	local detail = panel.detail()
	if P.open ~= nil and detail ~= nil and detail.files ~= nil and #detail.files > 0 then
		return diff.show(P.open, detail.files, 1)
	end
	return true
end

-- --- What the person does ------------------------------------------------------------------------

-- A press on a button or a line of the panel, by its name. A reply, or nil where it is not the panel's.
function panel.press(id)
	if id == "panel-close" then
		panel.close()
		return true
	elseif id == "panel-github" then
		return P.open ~= nil and P.open.url ~= nil and { link = P.open.url } or true
	elseif string.sub(id, 1, 5) == "file:" then
		-- A file of the pull request: its diff has the pane.
		local detail = panel.detail()
		local index = tonumber(string.sub(id, 6))
		if P.open ~= nil and detail ~= nil and detail.files ~= nil and index ~= nil then
			return diff.show(P.open, detail.files, index)
		end
		return true
	elseif string.sub(id, 1, 7) == "thread:" then
		return panel.open_thread(string.sub(id, 8))
	elseif id == "panel-unresolved" then
		panel.to_conversation()
		return true
	elseif id == "panel-retry" then
		panel.refresh()
		return true
	elseif id == "panel-agent" then
		return P.open ~= nil and work.go_to(work.of(P.open)) or true
	elseif id == "panel-work" and act.work_form ~= nil then
		return act.work_form()
	elseif id == "panel-review" and act.review_form ~= nil then
		return act.review_form()
	end
	local linked = string.match(id, "^linked:(%d+)$")
	if linked ~= nil then
		return panel.open_linked(tonumber(linked))
	end
	local finished = finish.press(id, P.open, panel.detail())
	if finished ~= nil then
		return finished
	end
	local sent = review.press(id, panel.detail())
	if sent == nil then
		sent = work.press(id, P.open, panel.detail())
	end
	if sent ~= nil then
		return sent
	end
	if id == "comment-send" then
		return comment.send(P.open, panel.detail())
	end
	local index = string.match(id, "^check:(%d+)$")
	if index ~= nil then
		toggle_check(tonumber(index))
		return true
	end
	index = string.match(id, "^check%-github:(%d+)$")
	if index ~= nil then
		local detail = panel.detail()
		local row = detail ~= nil and detail.checks.rows[tonumber(index)] or nil
		return row ~= nil and row.url ~= "" and { link = row.url } or true
	end
	return nil
end

return panel

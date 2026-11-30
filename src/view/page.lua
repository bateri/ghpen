-- ghpen: GitHub in a pane of bateri. The page of the kit (Lua); the program (Rust) asks `gh`.
-- Each file of parts/ is one piece of it; this one draws the screens and gives what the person does to
-- the piece it is for.

local kit = require("./lib/kit")
local comment = require("./parts/comment")
local commands = require("./parts/commands")
local compose = require("./parts/compose")
local data = require("./parts/data")
local diff = require("./parts/diff")
local feel = require("./parts/feel")
local finish = require("./parts/finish")
local head = require("./parts/head")
local help = require("./parts/help")
local list = require("./parts/list")
local lists = require("./parts/lists")
local memory = require("./parts/memory")
local new = require("./parts/new")
local palette = require("./parts/palette")
local panel = require("./parts/panel")
local review = require("./parts/review")
local work = require("./parts/work")
local screens = require("./parts/screens")
local status = require("./parts/status")
local words = require("./parts/words")

local b, u, S, SIZE, act, lib = kit.b, kit.u, kit.S, kit.SIZE, kit.act, kit.lib

-- --- The commands -----------------------------------------------------------------------------------

-- What a command can be done under: what the page shows, never where the keyboard is, but for the one
-- whose key a field would take (`idle`).
local function modal()
	return palette.is_open()
		or help.is_open()
		or lists.is_open()
		or work.menu_open()
		or new.menu_open()
		or finish.menu_open()
		or finish.dialog_open()
end

-- Whether the form of a review or of Work on is open: the button of New issue is dim under it.
act.forms_open = function()
	return review.is_open() or work.is_open()
end

-- (Where the words of a comment or a review are being written, no key of the list is the list's.)
commands.when.list = function()
	-- (The form of a new issue has the keyboard: a plain key is its field's.)
	return S.screen == "list" and not modal() and not compose.typing() and not new.is_open()
end
-- The head and the list are on the page: not where the pull request or the issue has the pane.
local function listed()
	return commands.when.list() and not S.covered
end
commands.when.helpable = function()
	-- (A question mark is a letter of the words of a comment.)
	return (S.screen == "list" or S.screen == "diff") and not modal() and not compose.typing() and not new.is_open() and not diff.typing()
end
commands.when.keyed = function()
	return S.screen ~= "boot" and not modal()
end
commands.when.chord = function()
	return (S.screen == "list" or S.screen == "diff" or S.screen == "missing" or S.screen == "signed_out") and not modal()
end
-- The diff of a file has the pane.
commands.when.diffing = function()
	return S.screen == "diff" and not modal()
end
-- The diff, where no field of a comment has the keyboard (a letter is a field's own).
commands.when.diff_idle = function()
	return commands.when.diffing() and not diff.typing()
end
-- The keyboard is the code's: the editor has it.
commands.when.diff_coding = function()
	return commands.when.diff_idle() and diff.coding()
end
-- The keyboard is in a conversation (framed).
commands.when.diff_talking = function()
	return commands.when.diff_idle() and diff.talking()
end
commands.when.diff_resolvable = function()
	return commands.when.diff_talking() and diff.resolvable()
end
commands.when.diff_deletable = function()
	return commands.when.diff_talking() and diff.deletable()
end
-- The choice between one column and two sides can be made, and no field has the keyboard.
commands.when.diff_view = function()
	return commands.when.diff_idle() and diff.switchable()
end
-- The file is in two sides and the keyboard is the code's.
commands.when.diff_sides = function()
	return commands.when.diff_coding() and diff.two()
end
-- The words of a comment are being written.
commands.when.diff_field = function()
	return commands.when.diffing() and diff.typing()
end
commands.when.idle = function()
	return commands.when.list() and not head.typing()
end
commands.when.headed = function()
	return listed()
end
commands.when.shown = function()
	-- (The arrows of the review form choose what it says.)
	return listed() and not review.is_open() and not work.is_open()
end
-- What GitHub told of the pull request or the issue open, and the person is not writing.
commands.when.detailed = function()
	return commands.when.list() and panel.detail() ~= nil and not head.typing()
end
-- A pull request GitHub has told of (an issue has no branch to take).
commands.when.pulled = function()
	local info = panel.info()
	return commands.when.detailed() and info ~= nil and info.kind == "pull"
end
-- A pull request, whose review is not being written (the person's own too: GitHub takes a comment of them).
commands.when.reviewable = function()
	local info, detail = panel.info(), panel.detail()
	return commands.when.detailed()
		and info.kind == "pull"
		and detail ~= nil
		and not review.is_open()
		and not work.is_open()
end
-- A pull request or an issue that GitHub has told of, with no form open: Work on is its.
commands.when.workable = function()
	local info, detail = panel.info(), panel.detail()
	return commands.when.detailed()
		and (info.kind == "pull" or info.kind == "issue")
		and detail ~= nil
		and not review.is_open()
		and not work.is_open()
end
commands.when.working = function()
	return S.screen == "list" and not modal() and work.is_open() and work.startable()
end
-- An agent is at work on the pull request or the issue the keys are for.
commands.when.agent_at_work = function()
	return commands.when.list()
		and not head.typing()
		and not review.is_open()
		and not work.is_open()
		and work.agent_of(panel.agent_ref()) ~= nil
end
-- A review the person has begun is open in its form and the words do not have the keyboard (where they do,
-- the editor's own key is the editor's): Discard review.
commands.when.idle_discarding = function()
	return S.screen == "list" and not modal() and review.discardable(panel.detail()) and not compose.typing()
end
commands.when.reviewing = function()
	return S.screen == "list" and not modal() and review.is_open() and review.sendable(panel.detail())
end
commands.when.commentable = function()
	local info, detail = panel.info(), panel.detail()
	return commands.when.detailed()
		and (info.kind == "pull" or info.kind == "issue")
		and detail ~= nil
		and not review.is_open()
		and not work.is_open()
end
commands.when.postable = function()
	local info = panel.info()
	return S.screen == "list"
		and not modal()
		and info ~= nil
		and (info.kind == "pull" or info.kind == "issue")
		and compose.typing(comment.slot(info))
		and comment.sendable(info)
end
-- What is finished from the panel: the pull request or the issue open can be closed or opened again, the pull
-- request merged or made ready for review, the person put on the issue or taken off it.
commands.when.closable = function()
	return commands.when.detailed()
		and finish.can_close(panel.info(), panel.detail())
		and not review.is_open()
		and not work.is_open()
end
commands.when.mergeable = function()
	return commands.when.detailed()
		and finish.can(panel.info(), panel.detail(), "merge")
		and not review.is_open()
		and not work.is_open()
end
commands.when.readyable = function()
	return commands.when.detailed()
		and finish.can(panel.info(), panel.detail(), "ready")
		and not review.is_open()
		and not work.is_open()
end
commands.when.assignable = function()
	local info = panel.info()
	return commands.when.detailed()
		and info.kind == "issue"
		and panel.detail() ~= nil
		and not review.is_open()
		and not work.is_open()
end
-- No form is open and no field has the keyboard: New issue is the list's.
commands.when.newable = function()
	return commands.when.list() and not head.typing() and not review.is_open() and not work.is_open()
end
-- An issue GitHub has told of, open beside the list: Create sub-issue is its.
commands.when.subbable = function()
	local info = panel.info()
	return commands.when.detailed()
		and info.kind == "issue"
		and panel.detail() ~= nil
		and panel.detail().nodeId ~= nil
		and not review.is_open()
		and not work.is_open()
end
-- The form of a new issue is open and can be sent.
commands.when.creating = function()
	return S.screen == "list" and not modal() and new.creatable()
end
-- The menus of the form: its repository, and its template where the repository has some.
commands.when.choosing_repo = function()
	return S.screen == "list" and not modal() and new.choosable("repo")
end
commands.when.choosing_template = function()
	return S.screen == "list" and not modal() and new.choosable("template")
end
commands.when.logged = function()
	return commands.when.detailed() and panel.log_url() ~= nil
end
commands.when.searching = function()
	return listed() and head.typing() and head.words() ~= ""
end
-- The row the keys are for: the one under the cursor.
local function current_row()
	local item = list.current()
	return item ~= nil and item.kind == "row" and item.row or nil
end
-- What the keys of one thing (Open on GitHub, the copies) are for: the pull request or the issue open in
-- the panel, which may be one an issue is tied to and the list does not hold; else the row under the
-- cursor. Its reference (`acme/api#231`) and its place on GitHub, or nil.
local function subject()
	local info = panel.info()
	if info ~= nil and info.number ~= nil and info.kind ~= "note" then
		return { id = info.repo .. "#" .. tostring(info.number), url = info.url or "" }
	end
	local row = current_row()
	if row == nil then
		return nil
	end
	local id = row.number ~= nil and (row.repo .. "#" .. tostring(row.number)) or row.id
	return { id = id, url = row.url or "" }
end
commands.when.single = function()
	return commands.when.list() and subject() ~= nil
end
commands.when.linkable = function()
	if S.screen == "diff" then
		return commands.when.diffing() and diff.url() ~= nil
	end
	local one = subject()
	return commands.when.list() and one ~= nil and one.url ~= "" and not head.typing()
end
-- An issue open that has sub-issues or pull requests that close it.
commands.when.linked = function()
	return commands.when.detailed() and panel.linked() > 0
end
-- A notification that is unread, under the cursor of the Inbox.
commands.when.unread = function()
	local row = current_row()
	return commands.when.list() and S.list == "inbox" and row ~= nil and row.unread == true and not head.typing()
end
-- A notification under the cursor of the Inbox, read or not: Done is for it.
commands.when.notified = function()
	local row = current_row()
	return commands.when.list() and S.list == "inbox" and row ~= nil and row.thread ~= nil and not head.typing()
end
-- The Inbox with a notification unread in view: Mark all as read is for the whole of them.
commands.when.unread_any = function()
	return commands.when.list() and S.list == "inbox" and list.has_group("inbox:unread") and not head.typing()
end
commands.when.signed_out = function()
	return S.screen == "signed_out" and not modal()
end
-- `gh` is not installed.
commands.when.no_gh = function()
	return S.screen == "missing" and not modal()
end
-- A pull request open, with files whose diff can be had.
commands.when.filed = function()
	local detail = panel.detail()
	return commands.when.pulled()
		and detail ~= nil
		and detail.files ~= nil
		and #detail.files > 0
		and not review.is_open()
		and not work.is_open()
end
-- A pull request open, with a check that failed and has lines to read.
commands.when.failing = function()
	return commands.when.pulled() and panel.failing() > 0 and not review.is_open() and not work.is_open()
end

-- The review form of the pull request the panel has open (the panel's Review).
act.review_form = function()
	return review.open(panel.info(), panel.detail())
end
-- The form of Work on for what the panel has open (the panel's Work on).
act.work_form = function()
	return work.open(panel.info(), panel.detail())
end

local cmds = lib.commands(commands.for_library())

-- Opens a row: a pull request or an issue in the panel beside the list; the rest on GitHub.
act.open = function(item)
	local row = item.row
	if panel.show(row) then
		return true
	end
	if row ~= nil and row.url ~= nil and row.url ~= "" then
		return { link = row.url }
	end
	return nil
end

act.enter = list.enter

-- The edge between the list and the panel, the kit's split: dragged, or moved with the arrow keys while it
-- has the keyboard, it sizes the panel between its least and what leaves the list its head (`panel.most`).
local EDGE = "side-edge"
local edge = { size = SIZE.side_least, drawer = false }

local function on_the_edge()
	return u:target() == u:name(EDGE, "handle")
end

-- Sizes the panel by `by` points, as far as it goes, and keeps it. The reply.
local function size_side(by)
	local now = panel.width(S.width)
	local to = math.min(math.max(now + by, SIZE.side_least), panel.most(S.width))
	if to ~= now then
		panel.keep(to)
		act.panel_width(to)
	end
	return true
end

local function command(id)
	if (id == "fold" or id == "unfold") and on_the_edge() then
		-- (The keyboard is on the edge: its arrows move it, left to widen the panel.)
		return size_side(id == "fold" and SIZE.edge_step or -SIZE.edge_step)
	elseif id == "fold" then
		list.fold(true)
	elseif id == "unfold" then
		list.fold(false)
	elseif id == "link" then
		if S.screen == "diff" then
			local url = diff.url()
			return url ~= nil and { link = url } or true
		end
		local one = subject()
		return one ~= nil and one.url ~= "" and { link = one.url } or true
	elseif id == "linked" then
		return panel.open_links()
	elseif id == "review" then
		return act.review_form()
	elseif id == "review_send" then
		return review.send(panel.detail())
	elseif id == "review_discard" then
		return review.discard(panel.detail())
	elseif id == "work" then
		return act.work_form()
	elseif id == "work_start" then
		return work.start(panel.info(), panel.detail())
	elseif id == "go_to_agent" then
		return work.go_to(panel.agent_ref())
	elseif id == "comment" then
		local info = panel.info()
		if info ~= nil then
			panel.to_comment()
			return comment.focus(info)
		end
	elseif id == "comment_send" then
		return comment.send(panel.info(), panel.detail())
	elseif id == "new_issue" then
		return new.show(nil)
	elseif id == "sub_issue" then
		local info, detail = panel.info(), panel.detail()
		if info ~= nil and detail ~= nil and detail.nodeId ~= nil then
			return new.show({ info = info, node = detail.nodeId, title = detail.title })
		end
	elseif id == "create_issue" then
		return new.create()
	elseif id == "new_repo" then
		return new.choose("repo")
	elseif id == "new_template" then
		return new.choose("template")
	elseif id == "close_item" then
		return finish.close(panel.info(), panel.detail())
	elseif id == "merge" then
		return finish.open_merge(panel.info(), panel.detail())
	elseif id == "ready" then
		return finish.ready(panel.info(), panel.detail())
	elseif id == "assign" then
		return finish.assign(panel.info(), panel.detail())
	elseif id == "mark_read" then
		return act.mark_read(current_row())
	elseif id == "done" then
		return act.done(current_row())
	elseif id == "mark_all" then
		return act.mark_all_read()
	elseif id == "diff_previous" then
		return diff.step(-1)
	elseif id == "diff_next" then
		return diff.step(1)
	elseif id == "diff_close" then
		return diff.close()
	elseif id == "diff_comment" then
		return diff.comment()
	elseif id == "talk_next" then
		return diff.next_talk()
	elseif id == "talk_reply" then
		return diff.reply()
	elseif id == "talk_resolve" then
		return diff.resolving()
	elseif id == "talk_delete" then
		return diff.deleting()
	elseif id == "talk_back" then
		return diff.leave()
	elseif id == "talk_send" then
		return diff.send()
	elseif id == "talk_cancel" then
		return diff.cancel()
	elseif id == "diff_viewed" then
		return diff.viewed()
	elseif id == "diff_review" then
		return diff.review()
	elseif id == "diff_view" then
		return diff.toggle()
	elseif id == "diff_left" then
		return diff.to_side("left")
	elseif id == "diff_right" then
		return diff.to_side("right")
	elseif id == "copy_id" then
		local one = subject()
		return one ~= nil and { copy = one.id } or true
	elseif id == "copy_link" then
		local one = subject()
		return one ~= nil and one.url ~= "" and { copy = one.url } or true
	elseif id == "lists" then
		lists.show()
	elseif id == "list_mine" then
		act.go("mine")
	elseif id == "list_reviews" then
		act.go("reviews")
	elseif id == "list_inbox" then
		act.go("inbox")
	elseif id == "list_issues" then
		act.go("issues")
	elseif id == "filter" then
		return head.focus()
	elseif id == "refresh" then
		if S.screen == "diff" then
			return diff.refresh()
		end
		if new.is_open() then
			-- (What the repository says is asked again with the lists.)
			new.again()
		end
		act.refresh()
	elseif id == "copy_login" then
		return { copy = screens.LOGIN }
	elseif id == "log_link" then
		local url = panel.log_url()
		return url ~= nil and { link = url } or true
	elseif id == "conversation" then
		panel.to_conversation()
		-- (The keyboard is in the first conversation that can be gone to: Enter opens the diff at its line.)
		local first = panel.first_thread()
		if first ~= nil then
			return u:focus(first)
		end
	elseif id == "copy_branch" then
		local detail = panel.detail()
		return detail ~= nil and detail.head ~= nil and { copy = detail.head } or true
	elseif id == "copy_checkout" then
		local info = panel.info()
		if info ~= nil and info.kind == "pull" then
			return { copy = string.format("gh pr checkout %d -R %s", info.number, info.repo) }
		end
	elseif id == "search" then
		local text = head.words()
		if text ~= "" then
			act.search("pulls", text, "Search: " .. text)
			return head.leave()
		end
	elseif id == "open_cli" then
		return { link = screens.CLI_URL }
	elseif id == "sign_in" then
		act.sign_in()
	elseif id == "diff_open" then
		return panel.open_diff()
	elseif id == "check_lines" then
		return panel.next_check()
	elseif id == "palette" then
		palette.show()
	elseif id == "help" then
		help.show()
	end
	return true
end
act.run = command

-- --- The screens ----------------------------------------------------------------------------------------

-- Which of the screens the page is on: the boot, the two Connect screens, the list that is asked for or
-- could not be, or the list.
local function screen()
	if S.boot == nil or S.topic == nil or not S.remembered then
		return "boot"
	end
	local link = S.topic.link
	if link == "missing" then
		return "missing"
	elseif link == "signed-out" then
		return "signed_out"
	elseif link == "unknown" then
		return "loading"
	end
	local snap = S.snap
	if snap == nil or snap.list ~= S.list then
		return "list"
	end
	return "list"
end

local function booting()
	local box = b.div():grow(1):col():items_center():justify_center():gap(8)
	if S.boot_error then
		box:child(b.text("The program did not answer"):weight(650))
		box:child(b.text(S.boot_error):color("dim"):wrap():max_w(520):align("center"))
	else
		box:child(kit.spinner(20, "quiet"))
	end
	return box
end

-- The list's room: the lines, or what stands where they would.
local function body()
	local snap = S.snap
	if snap == nil or snap.list ~= S.list or snap.phase == "loading" then
		return screens.coming()
	elseif snap.phase == "error" then
		return screens.failed(snap.error)
	elseif snap.phase == "paused" then
		return screens.paused(snap["until"])
	end
	if list.rows() == 0 then
		return screens.nothing(S.filter)
	end
	return list.view(S.room):motion({ enter = { opacity = 0, seconds = 0.24 } })
end

-- What stands beside the list (or has the pane), `width` points wide, in a box that fades in as it opens.
-- (It does not slide: going from one pull request to the next does not bring it in again.)
local function beside(width)
	return b.div()
		:id("side")
		:row()
		:w(width)
		:h_full()
		:min_h(0)
		:no_shrink()
		:motion({ enter = { opacity = 0, seconds = 0.24 } })
		:child(new.is_open() and new.view(width) or panel.view(width))
end

-- How long the light takes to cross the line, and how much of the page's width it is.
local SWEEP, LIGHT = 1.2, 0.3

-- The line along the top of the page, over the list and its head and what stands beside it, while GitHub is
-- asked for the lists again (`⌘R`, the five minutes, a list gone to): the same in every width. It is out
-- of the flow, so nothing moves when it comes or goes. A list that is coming says so in its own place and
-- has none. Its light crosses it, moved by the terminal (a loop: the page is not drawn again for it), or by
-- the page frame by frame where the terminal's kit has no loop. Under Reduce Motion it is lit and still.
local function refreshing()
	local told = S.topic ~= nil and S.topic.refreshing == true
	if not (S.refreshing or told) or S.screen ~= "list" or S.snap == nil or S.snap.phase ~= "ready" then
		return nil
	end
	local line = b.div():id("refreshing"):absolute():inset(0, 0, nil, 0):h(2):clip():bg(b.alpha("accent", 0.2))
	if u.reduce_motion then
		return line:bg(b.alpha("accent", 0.6))
	end
	local light = S.width * LIGHT
	local lit = b.div():id("refreshing-light"):absolute():size(light, 2):bg("accent")
	if kit.has("motion.loop") then
		return line:child(lit:inset(0, nil, nil, -light):motion({
			loop = { seconds = SWEEP, dx = S.width + light, ease = "linear", alternate = false },
		}))
	end
	u:animate()
	local at = (S.now % SWEEP) / SWEEP * (S.width + light) - light
	return line:child(lit:inset(0, nil, nil, at))
end

-- The list and its head and, beside them, the pull request or the issue from the top of the page to the
-- line of keys, with the edge between them. In a pane too narrow for both the panel has the pane to
-- itself: the head is the list's, and it goes with the list.
local function listing()
	local page = b.div():col():grow(1):min_h(0)
	local line = refreshing()
	if line ~= nil then
		page:child(line)
	end
	if S.covered then
		return page:child(b.div():row():grow(1):min_h(0):child(beside(S.width)))
	end
	local left = b.div():col():grow(1):min_w(0):min_h(0)
	left:child(head.view(S.room))
	left:child(body())
	local row = b.div():row():grow(1):min_h(0)
	if not S.panel_open then
		return page:child(row:child(left))
	end
	local width = panel.width(S.width)
	edge.size = width
	return page:child(row:child(u:split(EDGE, {
		state = edge,
		side = "end",
		min = SIZE.side_least,
		max = panel.most(S.width),
		label = "Panel width",
		first = left,
		second = beside(width),
	})))
end

local function render(size, now, reduce_motion)
	u:begin(size, now, reduce_motion)
	S.now, S.width, S.height = now, size.w, size.h
	S.screen = screen()
	if S.screen == "list" and diff.is_open() then
		S.screen = "diff"
	end
	if S.screen ~= "list" and S.screen ~= "diff" then
		panel.close()
		diff.close()
		new.close(false)
	end
	-- (The keys the buttons of this render carry are told as they are drawn.)
	for key in kit.shown_keys do
		kit.shown_keys[key] = nil
	end
	diff.begin()
	panel.begin()
	S.new_open = S.screen == "list" and new.is_open()
	S.panel_open = S.screen == "list" and (panel.is_open() or S.new_open)
	-- The panel has the whole pane (it is too narrow for the list beside it): the list and its head are not
	-- on the page, and no key is theirs.
	S.covered = S.panel_open and S.width < SIZE.beside
	-- The list's room, and its head's: the page's, less what stands beside it and the edge between them.
	S.room = (S.panel_open and not S.covered) and S.width - panel.width(S.width) - SIZE.edge or S.width
	local root = b.div():size_full():col():bg("background"):color("foreground"):family("terminal")
	if S.screen == "boot" then
		root:child(booting())
	elseif S.screen == "loading" then
		root:child(screens.loading())
		root:child(status.empty())
	elseif S.screen == "missing" then
		root:child(screens.missing())
		root:child(status.connect())
		palette.view(root)
	elseif S.screen == "signed_out" then
		root:child(screens.signed_out())
		root:child(status.connect())
		palette.view(root)
	elseif S.screen == "diff" then
		root:child(diff.view())
		root:child(status.diff():no_shrink())
		palette.view(root)
		help.view(root)
		finish.overlay(root, panel.info(), panel.detail())
	else
		root:child(listing())
		-- (The line of keys is as high as it is whatever the list is long: it does not give way.)
		root:child(status.view():no_shrink())
		palette.view(root)
		lists.view(root)
		work.overlay(root, panel.info(), panel.detail())
		new.overlay(root)
		finish.overlay(root, panel.info(), panel.detail())
		help.view(root)
	end
	kit.start_toasts(u.now)
	kit.lib.toasts_prune(S.toasts, u.now)
	if #S.toasts > 0 then
		root:child(u:toasts("toasts", { items = S.toasts }))
	end
	commands.settle()
	cmds:write(u, root)
	return u:finish(root)
end

-- --- What the person does ------------------------------------------------------------------------------

local function press(id)
	local taken = diff.press(id)
	if taken == nil then
		taken = new.press(id)
	end
	if taken == nil then
		taken = panel.press(id)
	end
	if taken ~= nil then
		return taken
	end
	local agent = string.match(id, "^agent:(.+)$")
	if agent ~= nil then
		return work.go_to(agent)
	end
	if id == "refresh" or id == "retry" or id == "again" then
		act.refresh()
	elseif id == "open-cli" then
		return { link = screens.CLI_URL }
	elseif id == "sign-in" then
		act.sign_in()
	elseif id == "copy-login" then
		return { copy = screens.LOGIN }
	elseif id == "lists" or id == "more" then
		lists.show()
	elseif string.sub(id, 1, 4) == "tab:" then
		-- (A tab of the head: the list of its key.)
		act.go(string.sub(id, 5))
	elseif id == "help-close" then
		help.hide()
	elseif id == "mark-all" then
		return act.mark_all_read()
	elseif id == "new-issue" then
		return command("new_issue")
	elseif id == "sub-issue" then
		return command("sub_issue")
	end
	return true
end

local function on_action(action)
	local from, kind = action.from, action.kind
	local reply = head.action(action)
	if reply == nil then
		reply = palette.action(action)
	end
	if reply == nil then
		reply = lists.action(action)
	end
	if reply == nil then
		reply = work.action(action)
	end
	if reply == nil then
		reply = new.action(action)
	end
	if reply == nil then
		reply = help.action(action)
	end
	if reply == nil then
		reply = act.row_menu_pick(action)
	end
	if reply == nil then
		reply = finish.action(action, panel.info(), panel.detail())
	end
	if reply == nil then
		reply = panel.action(action)
	end
	if reply ~= nil then
		return reply
	end
	if from == "toasts" and kind == "close" then
		for index, item in S.toasts do
			if item.key == action.key then
				table.remove(S.toasts, index)
				break
			end
		end
		return true
	elseif from == "status" then
		status.action(action)
		return true
	elseif from == "commands" and kind == "command" then
		return command(action.id)
	elseif from == EDGE and kind == "resize" then
		-- The edge goes with the pointer; where it is let go (or a key moved it) the width is kept. Dragged
		-- into one of its ends, it knocks (`feel.lua`).
		local width = math.floor(action.size + 0.5)
		panel.keep(width)
		if action.final then
			act.panel_width(width)
		end
		return feel.edge(action.size, SIZE.side_least, panel.most(S.width), action.final) or true
	end
	return true
end

-- Esc closes what is on top: the pull request or the issue beside the list, the words of the filter, a
-- search (back to the list it came from). A reply, or nil.
local function back()
	if panel.is_open() then
		panel.close()
		return true
	end
	if head.field.value ~= "" then
		head.set("")
		return true
	end
	if S.list == "search" then
		act.leave_search()
		return true
	end
	return nil
end

local function key(event)
	local mods = event.mods or {}
	local plain = not (mods.command or mods.control or mods.alt or mods.shift)
	local target = u:target()
	if
		plain
		and (event.key == "enter" or event.key == " ")
		and target ~= nil
		and kit.buttons[target]
		-- (A button that is not drawn any more, such as the one the person pressed and that went with its
		-- screen, is not pressed by a key.)
		and b.layout.bounds(target) ~= nil
	then
		return press(target)
	end
	if (S.screen == "list" or S.screen == "diff") and help.is_open() then
		return help.key(event)
	end
	if S.screen == "signed_out" or S.screen == "missing" then
		-- Enter on the screen's first button.
		if plain and event.key == "enter" and not modal() then
			if S.screen == "missing" then
				return press("open-cli")
			end
			return press("sign-in")
		end
		return nil
	end
	if S.screen ~= "list" or modal() then
		return nil
	end
	-- The review form takes Esc, Tab and the arrows, and the list's keys are not its own.
	if review.is_open() then
		return review.key(event, panel.detail())
	end
	if work.is_open() then
		return work.key(event, panel.info())
	end
	-- The form of a new issue takes Esc, and no key of the list is its own.
	if new.is_open() then
		return new.key(event)
	end
	-- Where the words of a comment are being written, the editor's keys are its own: Esc gives the keyboard
	-- back, Tab goes on to Comment, and none is the list's.
	local info = panel.info()
	if compose.typing() then
		return compose.key(event, info ~= nil and comment.sendable(info) and "comment-send" or nil)
	end
	if u.holder ~= "page" then
		-- In the field the arrows are the list's and the words stay in it.
		if S.covered then
			return nil
		end
		return list.key(event, true)
	end
	-- A control the keyboard is on (a button of the panel, a line of its checks) is there to press and for
	-- nothing else: any other key is the list's and takes the keyboard back first. Esc gives it back and
	-- does no more. The edge between the list and the panel is moved by the arrows, not pressed.
	local gave = nil
	if u:target() ~= nil and not on_the_edge() and event.key ~= "tab" and event.key ~= "enter" and event.key ~= " " then
		local mods = event.mods or {}
		if not (event.key == "shift" or event.key == "control" or event.key == "alt" or event.key == "command") then
			gave = u:focus(nil)
			if event.key == "escape" and plain then
				return gave
			end
		end
	end
	local reply = nil
	if S.covered then
		-- The panel has the pane: j and k are the next and the previous pull request, and the arrows and
		-- the space bar read.
		if plain and (event.key == "j" or event.key == "k") then
			panel.step(event.key == "j" and 1 or -1)
			reply = true
		else
			reply = panel.key(event, true)
		end
	elseif event.key == " " and panel.is_open() then
		reply = panel.key(event, false)
	end
	if reply == nil and event.key == "escape" then
		reply = back()
	end
	if reply == nil and not S.covered then
		reply = list.key(event, false)
	end
	if reply == nil and S.covered and plain and (event.key == "enter" or event.key == "o") then
		reply = true
	end
	return b.merge(gave, reply)
end

-- The pointer's shape over what the page answers itself, `over` being under it: the hand over a line or
-- a button, nil elsewhere.
local POINTER = { move = true, press = true, release = true, wheel = true }
local function shape(over)
	if over ~= nil and (kit.buttons[over] or string.sub(over, 1, 4) == "row:") then
		return "pointer"
	end
	return nil
end

-- A press of the pointer does not leave the keyboard on the control it pressed: after a click on a
-- button or a tab the arrows and Enter are still the list's (Tab is what takes the keyboard to a
-- button). A card and a field keep the keyboard they have. The reply that gives it back, or nil.
local function keyboard_back(reply)
	if modal() or u.holder ~= "page" or u:target() == nil then
		return nil
	end
	if S.screen == "diff" then
		-- (The code has the keyboard again: a conversation framed by the keyboard is let go.)
		return diff.to_code()
	end
	if S.screen ~= "list" then
		return nil
	end
	return u:focus(nil)
end

local function handle(event)
	local kind = event.type
	-- What is written in a comment or a review is kept before the event can take the field from the page.
	compose.keep()
	-- The review form takes Tab before the library takes it to any control of the page.
	if kind == "key" and S.screen == "list" and review.is_open() and not modal() then
		local stepped = review.tab(event, panel.detail())
		if stepped ~= nil then
			return kit.take(stepped)
		end
	end
	if kind == "key" and S.screen == "list" and work.is_open() and not modal() then
		local stepped = work.tab(event, panel.info())
		if stepped ~= nil then
			return kit.take(stepped)
		end
	end
	if kind == "key" and S.screen == "list" and new.is_open() and not modal() then
		local stepped = new.tab(event)
		if stepped ~= nil then
			return kit.take(stepped)
		end
	end
	local reply, actions, taken = u:handle(event)
	if kind == "editor_ready" then
		reply = b.merge(reply, compose.ready(event))
	elseif kind == "edit" then
		reply = b.merge(reply, compose.edited(event))
	elseif kind == "text" and S.screen == "diff" then
		reply = b.merge(reply, diff.text(event))
	end
	for _, action in actions do
		reply = b.merge(reply, on_action(action))
	end
	-- What the editor of the diff tells: its language's colours are made against it, and the numbers and
	-- the grounds of its lines are laid once its text is loaded.
	if diff.owns(event.editor) then
		reply = b.merge(reply, diff.event(event))
	elseif kind == "scrolled" and S.screen == "diff" then
		reply = b.merge(reply, diff.scrolled(event))
	end
	-- A link in the words of someone else, clicked.
	if panel.is_open() and (kind == "press" or kind == "release") then
		reply = b.merge(reply, words.click(event))
	end
	local over = nil
	if POINTER[kind] then
		over = b.layout.hit({ x = event.x, y = event.y })
	end
	if kind == "move" then
		-- The finger is told when the pointer comes onto another line (`feel.lua`): not while a button is
		-- held (a drag), nor where something is over the list.
		if S.screen ~= "list" or modal() then
			feel.off()
		elseif S.armed == nil then
			reply = b.merge(reply, feel.moved(over))
		end
	elseif kind == "leave" then
		feel.off()
	end
	if kind == "press" then
		S.armed = (event.button or "left") == "left" and over or nil
		if not taken and S.screen == "list" and not modal() and list.press(event) then
			reply = b.merge(reply, true)
		elseif not taken and S.screen == "list" and not modal() and event.button == "right" then
			-- (The other button on a notification: the menu of what is done with it.)
			reply = b.merge(reply, act.row_menu(event))
		end
	elseif kind == "release" then
		local armed = S.armed
		S.armed = nil
		if armed ~= nil and armed == over and kit.buttons[armed] and (event.button or "left") == "left" then
			reply = b.merge(reply, press(armed))
		elseif S.screen == "list" and not modal() and (event.button or "left") == "left" then
			local opened = list.released(armed, over)
			if opened ~= nil then
				reply = b.merge(reply, opened)
			end
		end
		reply = b.merge(reply, keyboard_back(reply))
	elseif kind == "key" and not taken then
		reply = b.merge(reply, key(event))
	end
	-- Every reply to the pointer says its shape: one that says none is the arrow, and none is kept from
	-- the last.
	if POINTER[kind] then
		local wanted = shape(over)
		if wanted ~= nil and not (type(reply) == "table" and reply.cursor ~= nil) then
			reply = b.merge(reply, { cursor = wanted })
		end
	end
	return kit.take(reply)
end

-- --- Starting -----------------------------------------------------------------------------------------------

kit.at_end(memory.leave)
data.start(memory.restore)

return {
	render = render,
	settle = function()
		local moved = list.settle()
		if diff.settle() then
			moved = true
		end
		return u:settle() or moved
	end,
	handle = handle,
}

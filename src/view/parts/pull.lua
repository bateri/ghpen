-- What the panel tells of a pull request, under its head: the checks (the failing ones with the lines of
-- their log), the review, the files, the description and the conversation. The program's `pull` answer is
-- what is drawn; `host` is the panel's, which knows what is open (the log of a check, whether it is
-- unfolded) and what a press on a line does.

local kit = require("../lib/kit")
local icons = require("./icons")
local words = require("./words")

local b, u, SIZE = kit.b, kit.u, kit.SIZE

local pull = {}

-- What a review's verdict is called, and its colour.
local VERDICTS = {
	approved = { "Approved", "success" },
	changes = { "Changes requested", "error" },
	commented = { "Commented", "dim" },
	dismissed = { "Dismissed", "dim" },
}

local function plural(count, one, many)
	return count == 1 and one or many
end

-- A mark and its words on one line.
local function marked(mark, text, color)
	return b.div()
		:row()
		:items_center()
		:gap(8)
		:no_shrink()
		:child(mark)
		:child(b.text(text):color(color or "foreground"):wrap():min_w(0):grow(1))
end

-- The marks of the checks, by how they stand: a cross, a ring that turns, a tick, a dash.
local function check_mark(state)
	if state == "fail" then
		return icons.cross()
	end
	return kit.spinner(13, "warning")
end

-- How many checks stand each way, as one line of marks and counts.
local function summary(checks)
	local row = b.div():row():wrap():items_center():gap(14):no_shrink()
	local function part(mark, count, text, color)
		if count > 0 then
			row:child(
				b.div()
					:row()
					:items_center()
					:gap(6)
					:no_shrink()
					:child(mark)
					:child(b.text(string.format("%d %s", count, text)):color(color):no_shrink())
			)
		end
	end
	part(icons.cross(), checks.failed, "failed", "error")
	part(kit.spinner(13, "warning"), checks.running, "running", "warning")
	part(icons.tick(), checks.passed, "passed", "success")
	part(icons.skip(), checks.skipped, "skipped", "dim")
	return row
end

-- A line of a log that says what went wrong is drawn in the colour of an error.
local function wrong(line)
	return string.find(line, "panicked", 1, true) ~= nil
		or string.find(line, "FAILED", 1, true) ~= nil
		or string.find(line, "assertion", 1, true) ~= nil
		or string.find(line, "rror", 1, true) ~= nil
		or string.find(line, "FAIL", 1, true) ~= nil
end

-- What is unfolded under a failing check: the lines of its log, as they were asked for.
local function log_box(entry)
	local box = b.div():col():gap(1):p(10):mt(6):rounded(6):border(1, b.alpha("foreground", 0.12)):no_shrink()
	if entry == nil or entry.status == "loading" then
		box:child(b.div():row():items_center():gap(8):child(kit.spinner(13, "dim")):child(b.text("Reading the log"):color("dim")))
	elseif entry.status == "failed" then
		box:child(b.text(entry.error or "The log could not be read"):color("warning"):wrap())
	else
		for _, line in entry.lines do
			if line == "" then
				box:child(b.div():h(8):no_shrink())
			else
				box:child(b.text(line):text_size(SIZE.small):color(wrong(line) and "error" or "foreground"):wrap())
			end
		end
	end
	return box
end

-- One check that is not passing. A failed run of GitHub Actions unfolds to the lines of its log, with a
-- button for the whole of it on GitHub; an older status says what it says and has the link.
local function check_row(d, row, index, host)
	local box = b.div():col():no_shrink()
	local id = "check:" .. index
	local line = b.div():row():items_center():gap(8):h(32):no_shrink():rounded(6):px(2)
	line:child(check_mark(row.state))
	line:child(b.text(row.name):truncate():min_w(0):grow(1))
	local open = host.unfolded(row)
	if row.job ~= nil and row.state == "fail" then
		kit.buttons[id] = true
		local over = u:hovered(id)
		line:press(id)
			:focusable()
			:role("button")
			:label(row.name .. ", failed, " .. (open and "hide the log" or "show the log"))
			:bg(over and b.alpha("foreground", 0.07) or nil)
			:border(1, u:focus_visible(id) and u.theme.ring or u.theme.clear)
		line:child(icons.arrow(not open, "dim"))
	elseif row.says ~= nil and row.says ~= "" then
		line:child(b.text(row.says):text_size(SIZE.small):color("dim"):truncate():min_w(0))
	end
	box:child(line)
	if open then
		box:child(log_box(host.log(row)))
		if row.url ~= nil and row.url ~= "" then
			box:child(
				b.div():row():mt(6):no_shrink():child(kit.button("check-github:" .. index, "Open the log on GitHub", {
					small = true,
					suffix = host.label("log_link"),
				}))
			)
		end
	elseif row.job == nil and row.url ~= nil and row.url ~= "" and row.state == "fail" then
		box:child(
			b.div():row():mt(2):mb(4):no_shrink():child(kit.button("check-github:" .. index, "Open on GitHub", { small = true }))
		)
	end
	return box
end

local function checks_section(d, host)
	local checks = d.checks
	local total = checks.failed + checks.running + checks.passed + checks.skipped
	if total == 0 then
		return nil
	end
	local content = b.div():col():gap(4):no_shrink():child(summary(checks))
	for index, row in checks.rows do
		content:child(check_row(d, row, index, host))
	end
	return words.section(words.heading("Checks", total), content)
end

-- The line of the conversations on the code: how many are not resolved, and the key that goes to them;
-- where none is, the same line, dim, that does nothing. It is there whatever the review is, so that it is
-- in the same place from one pull request to the next.
local function unresolved_line(count, host)
	local text = count > 0
			and string.format("%d unresolved %s", count, plural(count, "conversation", "conversations"))
		or "No unresolved conversations"
	local row = b.div():row():items_center():gap(8):h(30):px(8):ml(-8):mr(-8):rounded(6):no_shrink()
	row:child(icons.comment(count > 0 and "foreground" or "dim"))
	row:child(b.text(text):color(count > 0 and "foreground" or "dim"):truncate():min_w(0):grow(1))
	if count > 0 then
		local id = "panel-unresolved"
		kit.buttons[id] = true
		row:press(id)
			:focusable()
			:role("button")
			:label(text .. ", go to them")
			:bg(u:hovered(id) and b.alpha("foreground", 0.1) or b.alpha("foreground", 0.05))
			:border(1, u:focus_visible(id) and u.theme.ring or u.theme.clear)
		local key = host.first("conversation")
		if key ~= nil then
			row:child(u:kbd(key, { quiet = true }))
		end
	end
	return row
end

local function review_section(d, host)
	local review = d.review
	local content = b.div():col():gap(6):no_shrink()
	if review.decision == "approved" then
		content:child(marked(icons.tick(), "Approved", "success"))
	elseif review.decision == "changes" then
		content:child(marked(icons.cross(), "Changes requested", "error"))
	elseif review.decision == "required" then
		content:child(marked(icons.ring("warning"), "Review required", "warning"))
	end
	for _, person in review.people do
		local verdict = VERDICTS[person.state] or VERDICTS.commented
		content:child(
			b.div()
				:row()
				:gap(8)
				:ml(21)
				:no_shrink()
				:child(b.text(person.login):weight(700):no_shrink())
				:child(b.text(verdict[1]):color(verdict[2]):no_shrink())
		)
	end
	if #review.waiting > 0 then
		content:child(marked(icons.ring(), "Waiting for " .. table.concat(review.waiting, ", "), "dim"))
	end
	content:child(unresolved_line(review.unresolved, host))
	return words.section(words.heading("Review"), content)
end

-- The bar of a file: five blocks, as many coloured as its lines are of those of the file that changes
-- most (at least one where it changes any), shared between what it adds and what it takes away; the rest
-- grey.
local BLOCKS = 5

local function stat(additions, deletions, most)
	local total = additions + deletions
	local filled = total > 0 and math.max(1, math.ceil(BLOCKS * total / math.max(most, 1))) or 0
	filled = math.min(filled, BLOCKS)
	local green = total > 0 and math.floor(filled * additions / total + 0.5) or 0
	local box = b.div():row():gap(2):no_shrink()
	for index = 1, BLOCKS do
		local color = index <= green and "success" or index <= filled and "error" or b.alpha("foreground", 0.2)
		box:child(b.div():size(8, 8):rounded(1):bg(color):no_shrink())
	end
	return box
end

local function file_row(file, index, host, most)
	local name = string.match(file.path, "([^/]+)$") or file.path
	local dir = string.sub(file.path, 1, #file.path - #name)
	local id = "file:" .. index
	local line = b.div():row():items_center():gap(10):h(28):no_shrink():rounded(6):px(2)
	line:label(file.path .. string.format(", %d added, %d removed", file.additions, file.deletions))
	if host.files_open then
		kit.buttons[id] = true
		line:press(id)
			:focusable()
			:role("button")
			:bg(u:hovered(id) and b.alpha("foreground", 0.07) or nil)
			:border(1, u:focus_visible(id) and u.theme.ring or u.theme.clear)
	end
	line:child(stat(file.additions, file.deletions, most))
	line:child(
		b.text(string.format("+%d", file.additions)):color(file.additions > 0 and "success" or "dim"):w(46):no_shrink():align("end")
	)
	line:child(
		b.text(string.format("\u{2212}%d", file.deletions)):color(file.deletions > 0 and "error" or "dim"):w(46):no_shrink():align("end")
	)
	line:child(
		b.div()
			:row()
			:gap(6)
			:grow(1)
			:min_w(0)
			:child(b.text(name):truncate():min_w(0))
			:child(b.text(dir):text_size(SIZE.small):color("dim"):truncate():min_w(0))
	)
	return line
end

local function files_section(d, host)
	if #d.files == 0 then
		return nil
	end
	local totals = b.div():row():gap(8):no_shrink()
	totals:child(b.text(string.format("+%d", d.additions)):color("success"):no_shrink())
	totals:child(b.text(string.format("\u{2212}%d", d.deletions)):color("error"):no_shrink())
	local content = b.div():col():gap(2):no_shrink()
	local most = 0
	for _, file in d.files do
		most = math.max(most, file.additions + file.deletions)
	end
	for index, file in d.files do
		content:child(file_row(file, index, host, most))
	end
	if d.filesTotal > #d.files then
		content:child(
			b.text(string.format("and %d more on GitHub", d.filesTotal - #d.files)):text_size(SIZE.small):color("dim"):mt(4)
		)
	end
	return words.section(words.heading("Files", d.filesTotal, totals), content)
end

local function description(d)
	local body = words.markdown("body", d.body)
	local content = body or b.text("No description was given"):color("dim")
	if d.bodyCut then
		content = b.div():col():gap(6):no_shrink():child(content):child(
			b.text("The rest is on GitHub"):text_size(SIZE.small):color("dim")
		)
	end
	return words.section(words.heading("Description"), content)
end

-- One comment or review of the conversation: who, when and (of a review) what it said, then the words.
function pull.entry(entry, index)
	local box = b.div():col():gap(4):no_shrink()
	local head = b.div():row():wrap():gap(8):items_center():no_shrink()
	head:child(b.text(entry.author):weight(700):no_shrink())
	head:child(b.text(words.date(entry.at)):color("dim"):no_shrink())
	if entry.state ~= nil then
		local verdict = VERDICTS[entry.state] or VERDICTS.commented
		head:child(b.text(verdict[1]):color(verdict[2]):no_shrink())
	end
	box:child(head)
	local text = words.markdown("c" .. index, entry.body)
	if text ~= nil then
		box:child(text)
	end
	if entry.cut then
		box:child(b.text("The rest is on GitHub"):text_size(SIZE.small):color("dim"))
	end
	return box
end

-- A conversation on the code that is not resolved: where it is (dim), who began it and when, what they
-- said, and how many answered, with a bar at its side. The first one is what `C` goes to.
local function thread_block(thread, index, host)
	local place = thread.path
	if thread.line ~= nil then
		place = place .. ":" .. thread.line
	end
	local box = b.div():col():gap(4):grow(1):min_w(0)
	box:child(b.text(place):text_size(SIZE.tiny):color("dim"):truncate():min_w(0))
	local head = b.div():row():wrap():gap(8):items_center():no_shrink()
	head:child(b.text(thread.author):weight(700):no_shrink())
	head:child(b.text(words.date(thread.at)):color("dim"):no_shrink())
	if thread.outdated then
		head:child(b.text("the code has changed since"):text_size(SIZE.tiny):color("dim"):no_shrink())
	end
	box:child(head)
	local text = words.markdown("t" .. index, thread.body)
	if text ~= nil then
		box:child(text)
	end
	if thread.cut then
		box:child(b.text("The rest is on GitHub"):text_size(SIZE.small):color("dim"))
	end
	box:child(
		b.text(thread.replies == 0 and "No replies" or string.format("%d %s", thread.replies, plural(thread.replies, "reply", "replies")))
			:text_size(SIZE.tiny)
			:color("dim")
	)
	local block = b.div():row():gap(10):no_shrink():child(b.div():w(2):no_shrink():rounded(1):bg(b.alpha("foreground", 0.2))):child(box)
	if index == 1 then
		block:id("panel-thread")
	end
	-- A conversation whose code has not changed is pressed: the diff opens at its line, the keyboard in it.
	-- (The block keeps its own name, which the panel scrolls to.)
	if host ~= nil and host.files_open and not thread.outdated and thread.line ~= nil and thread.id ~= nil then
		local id = "thread:" .. thread.id
		kit.buttons[id] = true
		return b.div()
			:col()
			:no_shrink()
			:press(id)
			:focusable()
			:role("button")
			:rounded(6)
			:label("Conversation on " .. place)
			:bg(u:hovered(id) and b.alpha("foreground", 0.06) or nil)
			:tip("Open the diff at " .. place .. " (Enter)")
			:child(block)
	end
	return block
end

-- The line that says how many conversations on the code are resolved: one dim line, nothing to open.
local function resolved_line(count)
	return b.div()
		:row()
		:items_center()
		:gap(9)
		:h(24)
		:no_shrink()
		:child(icons.tick("dim"))
		:child(b.text(string.format("%d resolved %s", count, plural(count, "conversation", "conversations"))):color("dim"))
end

local function conversation(d, host)
	local threads, resolved = d.threads or {}, d.resolved or 0
	local total = #d.conversation + #threads + resolved
	if total == 0 then
		return nil
	end
	local content = b.div():col():gap(16):no_shrink():id("panel-conversation")
	for index, entry in d.conversation do
		content:child(pull.entry(entry, index))
	end
	for index, thread in threads do
		content:child(thread_block(thread, index, host))
	end
	if resolved > 0 then
		content:child(resolved_line(resolved))
	end
	return words.section(words.heading("Conversation", total), content)
end

-- The body of the panel of a pull request, whose answer is `d`.
function pull.body(d, host)
	local box = b.div():col():gap(26):no_shrink()
	for _, section in { checks_section(d, host), review_section(d, host), files_section(d, host), description(d), conversation(d, host) } do
		if section ~= nil then
			box:child(section)
		end
	end
	-- The field of the comment, at the end.
	if host ~= nil and host.comment ~= nil then
		box:child(host.comment())
	end
	return box
end

return pull

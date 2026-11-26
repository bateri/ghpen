-- What the panel tells of an issue, under its head: its labels, assignees, milestone and status, the
-- issues under it and the pull requests that close it, the description and the comments.

local kit = require("../lib/kit")
local commands = require("./commands")
local finish = require("./finish")
local icons = require("./icons")
local pull = require("./pull")
local words = require("./words")

local b, u, SIZE = kit.b, kit.u, kit.SIZE

local issue = {}

local LABEL = 108

-- A line of the table: the name of a field, then what it holds.
local function field(name, content)
	return b.div()
		:row()
		:items_center()
		:gap(14)
		:min_h(26)
		:no_shrink()
		:child(b.text(name):color("dim"):w(LABEL):no_shrink())
		:child(content)
end

-- What the issue is tied to, in the order the panel tells them: the issues under it, then the pull
-- requests that close it. Each `{ way, kind, item }`; the n-th is the line `linked:n`, which opens it.
function issue.links(d)
	local out = {}
	for _, item in d.subIssues or {} do
		out[#out + 1] = { way = "Sub-issue", kind = "issue", item = item }
	end
	for _, item in d.pulls or {} do
		out[#out + 1] = { way = "Development", kind = "pull", item = item }
	end
	return out
end

-- The line of an issue or a pull request that is tied to this one: how, its shape, its number and its
-- title. A press opens it in the panel.
local function related(link, index)
	local item = link.item
	local mark = link.kind == "pull" and icons.pull(item.state) or icons.issue(item.state == "closed")
	local id = "linked:" .. index
	kit.buttons[id] = true
	return field(
		link.way,
		b.div()
			:row()
			:items_center()
			:gap(8)
			:grow(1)
			:min_w(0)
			:child(mark)
			:child(b.text("#" .. item.number):color("dim"):no_shrink())
			:child(b.text(item.title):truncate():min_w(0))
	)
		-- (Its ground stands out past the words, which stay under the other fields'.)
		:px(8)
		:ml(-8)
		:mr(-8)
		:rounded(6)
		:press(id)
		:focusable()
		:role("button")
		:label(link.way .. " #" .. item.number .. ", " .. item.title)
		:bg(u:hovered(id) and b.alpha("foreground", 0.07) or nil)
		:border(1, u:focus_visible(id) and u.theme.ring or u.theme.clear)
end

local function labels(list)
	local row = b.div():row():wrap():items_center():gap_x(12):gap_y(4):min_w(0)
	for _, label in list do
		row:child(
			b.div()
				:row()
				:items_center()
				:gap(6)
				:no_shrink()
				:child(icons.dot("#" .. label.color))
				:child(b.text(label.name):no_shrink())
		)
	end
	return row
end

-- The table at the head of the panel: what GitHub holds of the issue besides its words.
function issue.facts(d, info)
	local box = b.div():col():no_shrink()
	if #d.labels > 0 then
		box:child(field("Labels", labels(d.labels)))
	end
	-- (Assignees is there on every issue, with no one named where there is none: at its end is the one
	-- button that puts the person on the issue or takes them off it.)
	local assignees = #d.assignees > 0 and b.text(table.concat(d.assignees, ", ")):truncate():min_w(0):grow(1)
		or b.text("No one"):color("dim"):grow(1):min_w(0)
	local who = b.div():row():items_center():gap(8):grow(1):min_w(0):child(assignees)
	if info ~= nil then
		who:child(finish.assign_button(info, d))
	end
	box:child(field("Assignees", who))
	if d.milestone ~= nil then
		box:child(field("Milestone", b.text(d.milestone):truncate():min_w(0)))
	end
	if d.status ~= nil then
		box:child(field("Status", b.text(d.status):truncate():min_w(0)))
	end
	return box
end

-- What the issue is tied to, and under it Create sub-issue: an issue that has nothing under it has the part
-- with the button alone.
local function links(d)
	local all = issue.links(d)
	local box = b.div():col():no_shrink()
	for index, link in all do
		box:child(related(link, index))
	end
	box:child(
		b.div():row():no_shrink():mt(#all > 0 and 6 or 0):child(kit.button("sub-issue", "Create sub-issue", {
			small = true,
			suffix = commands.label("sub_issue"),
			tip = "Write an issue under this one",
		}))
	)
	return box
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

local function comments(d)
	if #d.conversation == 0 then
		return nil
	end
	local content = b.div():col():gap(16):no_shrink():id("panel-conversation")
	for index, entry in d.conversation do
		content:child(pull.entry(entry, index))
	end
	return words.section(words.heading("Comments", #d.conversation), content)
end

-- The body of the panel of an issue, whose answer is `d`.
function issue.body(d, host)
	local box = b.div():col():gap(26):no_shrink()
	for _, section in { links(d), description(d), comments(d) } do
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

-- The body of the panel of a discussion, whose answer is `d`: its words and the comments under them. It
-- is read only (a comment on a discussion is another thing than a comment on an issue).
function issue.discussion(d)
	local box = b.div():col():gap(26):no_shrink()
	for _, section in { description(d), comments(d) } do
		if section ~= nil then
			box:child(section)
		end
	end
	return box
end

return issue

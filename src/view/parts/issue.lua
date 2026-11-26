-- What the panel tells of an issue, under its head: its labels, assignees, milestone and status, the
-- issues under it and the pull requests that close it, the description and the comments.

local kit = require("../lib/kit")
local icons = require("./icons")
local pull = require("./pull")
local words = require("./words")

local b, SIZE = kit.b, kit.SIZE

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

-- The line of an issue or a pull request that is of this one: its shape, its number and its title.
local function related(name, item, kind)
	local state = item.state
	local mark = kind == "pull" and icons.pull(state) or icons.issue(state == "closed")
	return field(
		name,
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
function issue.facts(d)
	local box = b.div():col():no_shrink()
	if #d.labels > 0 then
		box:child(field("Labels", labels(d.labels)))
	end
	if #d.assignees > 0 then
		box:child(field("Assignees", b.text(table.concat(d.assignees, ", ")):truncate():min_w(0)))
	end
	if d.milestone ~= nil then
		box:child(field("Milestone", b.text(d.milestone):truncate():min_w(0)))
	end
	if d.status ~= nil then
		box:child(field("Status", b.text(d.status):truncate():min_w(0)))
	end
	return box
end

local function links(d)
	if #d.subIssues == 0 and #d.pulls == 0 then
		return nil
	end
	local box = b.div():col():no_shrink()
	for _, item in d.subIssues do
		box:child(related("Sub-issue", item, "issue"))
	end
	for _, item in d.pulls do
		box:child(related("Pull request", item, "pull"))
	end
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

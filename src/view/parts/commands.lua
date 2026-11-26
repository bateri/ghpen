-- The commands of the page, once: the id, the title, the group and the keys each has. The palette,
-- the card of keys, the line of keys and the host's list of commands are all made of this table, so
-- that a key is written in one place. `native` are the keys the page reads itself from the
-- keyboard (the cursor's); they are listed and shown, but not given to the host, which would take
-- them from the field that has the keyboard.

local kit = require("../lib/kit")

local commands = {}

local TABLE = {
	{ id = "down", title = "Next pull request", group = "Move", keys = { "down", "j" }, native = true },
	{ id = "up", title = "Previous pull request", group = "Move", keys = { "up", "k" }, native = true },
	{ id = "first", title = "First pull request", group = "Move", keys = { "home" }, native = true },
	{ id = "last", title = "Last pull request", group = "Move", keys = { "end" }, native = true },
	{ id = "fold", title = "Close the group", group = "Move", keys = { "left" }, when = "shown" },
	{ id = "unfold", title = "Open the group", group = "Move", keys = { "right" }, when = "shown" },
	{ id = "open", title = "Open", group = "Pull request", keys = { "enter", "o" }, native = true },
	{ id = "link", title = "Open on GitHub", group = "Pull request", keys = { "shift+o" }, when = "linkable" },
	{ id = "log_link", title = "Open the log on GitHub", group = "Pull request", keys = { "shift+l" }, when = "logged" },
	{ id = "diff_previous", title = "Previous file", group = "Diff", keys = { "p" }, when = "diff_idle" },
	{ id = "diff_next", title = "Next file", group = "Diff", keys = { "n" }, when = "diff_idle" },
	{ id = "diff_comment", title = "Comment on the line, or on the lines selected", group = "Diff", keys = { "enter" }, when = "diff_coding" },
	{ id = "talk_next", title = "Go to the next conversation on the code", group = "Diff", keys = { "shift+c" }, when = "diff_idle" },
	{ id = "talk_reply", title = "Answer the conversation, or show it", group = "Diff", keys = { "enter" }, when = "diff_talking" },
	{ id = "talk_resolve", title = "Resolve the conversation, or open it again", group = "Diff", keys = { "shift+r" }, when = "diff_resolvable" },
	{ id = "talk_delete", title = "Delete your comment that waits in the conversation", group = "Diff", keys = { "backspace" }, when = "diff_deletable" },
	{ id = "talk_send", title = "Add the words to your review", group = "Diff", keys = { "mod+enter" }, when = "diff_field" },
	-- (Esc is one line of the card, Go back.)
	{ id = "talk_back", title = "Back to the code", group = "Diff", keys = { "escape" }, when = "diff_talking", card = false },
	{ id = "talk_cancel", title = "Put the words of the comment away", group = "Diff", keys = { "escape" }, when = "diff_field", card = false },
	{ id = "diff_viewed", title = "Mark the file viewed, or not", group = "Diff", keys = { "shift+v" }, when = "diff_idle" },
	{ id = "diff_review", title = "Go to the review of the pull request", group = "Diff", keys = { "v" }, when = "diff_idle" },
	{ id = "diff_view", title = "Show the diff in two sides, or in one column", group = "Diff", keys = { "s" }, when = "diff_view" },
	{ id = "diff_left", title = "Go to the side before the change", group = "Diff", keys = { "h" }, when = "diff_sides" },
	{ id = "diff_right", title = "Go to the side after the change", group = "Diff", keys = { "l" }, when = "diff_sides" },
	{ id = "diff_close", title = "Back to the pull request", group = "Diff", keys = { "escape" }, when = "diffing", card = false },
	{ id = "linked", title = "Open a sub-issue or a pull request of the issue", group = "Pull request", keys = { "mod+shift+down" }, when = "linked" },
	{ id = "conversation", title = "Go to the unresolved conversations", group = "Pull request", keys = { "shift+c" }, when = "detailed" },
	{ id = "diff_open", title = "Show the diff, from the first file", group = "Pull request", keys = { "d" }, when = "filed" },
	{ id = "check_lines", title = "Show the lines of a failed check, one after the other", group = "Pull request", keys = { "e" }, when = "failing" },
	{ id = "review", title = "Review the pull request", group = "Pull request", keys = { "v" }, when = "reviewable" },
	{ id = "review_send", title = "Send the review", group = "Pull request", keys = { "mod+enter" }, when = "reviewing" },
	{ id = "review_discard", title = "Discard the review and its comments", group = "Pull request", keys = { "mod+backspace" }, when = "idle_discarding" },
	{ id = "work", title = "Work on it with an agent", group = "Pull request", keys = { "w" }, when = "workable" },
	{ id = "work_start", title = "Start the agent", group = "Pull request", keys = { "mod+enter" }, when = "working" },
	{ id = "go_to_agent", title = "Go to the agent", group = "Pull request", keys = { "shift+w" }, when = "agent_at_work" },
	{ id = "comment", title = "Leave a comment", group = "Pull request", keys = { "shift+m" }, when = "commentable" },
	{ id = "comment_send", title = "Send the comment", group = "Pull request", keys = { "mod+enter" }, when = "postable" },
	{ id = "close_item", title = "Close it, or open it again", group = "Pull request", keys = { "x" }, when = "closable" },
	{ id = "merge", title = "Merge the pull request", group = "Pull request", keys = { "m" }, when = "mergeable" },
	{ id = "ready", title = "Make the draft ready for review", group = "Pull request", keys = { "r" }, when = "readyable" },
	{ id = "assign", title = "Assign yourself, or unassign me", group = "Pull request", keys = { "a" }, when = "assignable" },
	{ id = "sub_issue", title = "Create a sub-issue", group = "Pull request", keys = { "shift+n" }, when = "subbable" },
	{ id = "create_issue", title = "Create the issue", group = "Pull request", keys = { "mod+enter" }, when = "creating" },
	{ id = "new_repo", title = "Go to the repository of the issue", group = "Pull request", keys = {}, when = "choosing_repo" },
	{ id = "new_template", title = "Go to the template of the issue", group = "Pull request", keys = {}, when = "choosing_template" },
	{ id = "mark_read", title = "Mark as read", group = "Inbox", keys = { "u" }, when = "unread" },
	{ id = "done", title = "Done: take it out of the Inbox", group = "Inbox", keys = { "y" }, when = "notified" },
	{ id = "mark_all", title = "Mark all as read", group = "Inbox", keys = { "shift+u" }, when = "unread_any" },
	{ id = "copy_id", title = "Copy the reference", group = "Copy", keys = { "mod+shift+i" }, when = "single" },
	{ id = "copy_branch", title = "Copy the branch name", group = "Copy", keys = { "mod+shift+b" }, when = "pulled" },
	{ id = "copy_checkout", title = "Copy the checkout command", group = "Copy", keys = {}, when = "pulled" },
	{ id = "copy_link", title = "Copy the link", group = "Copy", keys = { "mod+shift+l" }, when = "single" },
	{ id = "new_issue", title = "New issue", group = "Everywhere", keys = { "c" }, when = "newable" },
	{ id = "lists", title = "Go to a list", group = "Everywhere", keys = { "g" }, when = "headed" },
	{ id = "list_mine", title = "Show my pull requests", group = "Everywhere", keys = { "1" }, when = "headed" },
	{ id = "list_reviews", title = "Show the reviews", group = "Everywhere", keys = { "2" }, when = "headed" },
	{ id = "list_inbox", title = "Show the inbox", group = "Everywhere", keys = { "3" }, when = "headed" },
	{ id = "list_issues", title = "Show my issues", group = "Everywhere", keys = { "4" }, when = "headed" },
	{ id = "filter", title = "Filter the list", group = "Everywhere", keys = { "/" }, when = "headed" },
	{ id = "search", title = "Search GitHub for the words", group = "Everywhere", keys = { "mod+enter" }, when = "searching" },
	{ id = "refresh", title = "Ask GitHub again", group = "Everywhere", keys = { "mod+r" }, when = "keyed" },
	{ id = "copy_login", title = "Copy gh auth login", group = "Everywhere", keys = { "mod+shift+c" }, when = "signed_out" },
	{ id = "palette", title = "Find a command", group = "Everywhere", keys = { "mod+k" }, when = "chord" },
	{ id = "help", title = "Show the keys", group = "Everywhere", keys = { "?" }, when = "helpable" },
	{ id = "open_cli", title = "Open cli.github.com", group = "Everywhere", keys = {}, when = "no_gh" },
	{ id = "sign_in", title = "Sign in, in a new pane", group = "Everywhere", keys = {}, when = "signed_out" },
	{ id = "back", title = "Go back, close or cancel", group = "Everywhere", keys = { "escape" }, native = true },
}

-- The conditions, by name; page.lua gives them: what the page shows, never where the keyboard is
-- (a condition that must know the keyboard says so in its name: `idle`).
commands.when = {}

function commands.all()
	return TABLE
end

function commands.get(id)
	for _, command in TABLE do
		if command.id == id then
			return command
		end
	end
	return nil
end

-- The words of the first key of `id`, or nil.
function commands.first(id)
	local command = commands.get(id)
	return command ~= nil and command.keys[1] or nil
end

-- The first key of `id` as this keyboard writes it.
function commands.label(id)
	local first = commands.first(id)
	return first ~= nil and kit.keys_of(first) or nil
end

-- Whether `command` can be done now.
function commands.enabled(command)
	local name = command.when
	if name == nil then
		return true
	end
	local when = commands.when[name]
	return when ~= nil and when() == true
end

-- The entries given to the library, by id: the library keeps these tables and writes their keys
-- every time the page is drawn, so that `settle` can change them.
local LIBRARY = {}

-- The list for the library's `ui.commands`: what the host is given, each with its `when` made a
-- function.
function commands.for_library()
	local out = {}
	for _, command in TABLE do
		-- (A command with no key is the palette's alone.)
		if not command.native and #command.keys > 0 then
			local entry = {
				id = command.id,
				title = command.title,
				group = command.group,
				keys = command.keys,
				when = function()
					return commands.enabled(command)
				end,
			}
			LIBRARY[command.id] = entry
			out[#out + 1] = entry
		end
	end
	return out
end

-- Whether `command` lists `words` among its keys.
local function lists(command, words)
	for _, keys in command.keys do
		if keys == words then
			return true
		end
	end
	return false
end

-- Commands share keys, and the host gives a key to the first command that lists it, whether it can be
-- done or not. So a key that several list is written on one of them: the first that can be done now,
-- else the first. Before the page is drawn.
function commands.settle()
	for _, command in TABLE do
		local entry = LIBRARY[command.id]
		if entry ~= nil then
			local kept = {}
			for _, words in command.keys do
				local owner = nil
				for _, other in TABLE do
					if not other.native and lists(other, words) then
						if owner == nil or (not commands.enabled(owner) and commands.enabled(other)) then
							owner = other
						end
					end
				end
				if owner == command then
					kept[#kept + 1] = words
				end
			end
			entry.keys = kept
		end
	end
end

-- The commands that can be done now and are not the cursor's keys, as the items of the palette.
function commands.items()
	local items = {}
	for _, command in TABLE do
		if not command.native and not command.hidden and commands.enabled(command) then
			items[#items + 1] = {
				key = command.id,
				title = command.title,
				hint = command.group,
				-- (A command with no key has none: the palette takes keys as a list that is not empty.)
				keys = #command.keys > 0 and command.keys or nil,
			}
		end
	end
	return items
end

return commands

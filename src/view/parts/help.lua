-- The card of keys: every command with the keys it has, in groups, from the same table as the palette
-- and the status line. A modal over the page; Esc closes it.

local kit = require("../lib/kit")
local commands = require("./commands")

local b, u, S, act = kit.b, kit.u, kit.S, kit.act

local help = {}

local H = { open = false }

-- The box of the card that scrolls.
local SCROLL = "help/scroll"

-- The groups of the card, in the order they stand.
local ORDER = { "Move", "Pull request", "Diff", "Inbox", "Copy", "Everywhere" }

function help.is_open()
	return H.open
end

function help.show()
	H.open = true
end

function help.hide()
	H.open = false
end

local function label(words)
	return b.text(string.upper(words)):text_size(11.5):color("dim")
end

-- The keys of a line, as caps, and its words (which wrap where the card is narrow). A command with no
-- key is reached from the palette, and its line says so where the caps would stand.
local function line(command, title)
	local row = b.div():row():items_start():gap(8):min_h(22):no_shrink()
	local caps = b.div():row():items_center():gap(8):h(22):no_shrink()
	if #command.keys == 0 then
		caps:child(b.text("palette"):text_size(11.5):color("dim"))
	end
	for index, words in command.keys do
		if index > 3 then
			break
		end
		caps:child(u:kbd(words))
	end
	row:child(caps)
	row:child(b.div():row():items_center():min_h(22):grow(1):min_w(0):child(b.text(title):text_size(13):wrap():min_w(0):grow(1)))
	return row
end

-- The lines of the card by group: one for each set of keys, so that a key is written once (⌘Enter sends
-- a review, a comment and starts an agent: one line), in the group of the first command that has them;
-- a command with no key has a line of its own. A command can be left off (`card = false`) where another
-- line says it.
local function lines_by_group()
	local by_group, seen = {}, {}
	for _, command in commands.all() do
		if command.card ~= false then
			local signature = #command.keys > 0 and table.concat(command.keys, " ") or ("id:" .. command.id)
			local found = seen[signature]
			if found ~= nil then
				found.title = found.title .. ", " .. string.lower(string.sub(command.title, 1, 1)) .. string.sub(command.title, 2)
			else
				found = { command = command, title = command.title }
				seen[signature] = found
				local group = by_group[command.group]
				if group == nil then
					group = {}
					by_group[command.group] = group
				end
				group[#group + 1] = found
			end
		end
	end
	return by_group
end

-- A group of the card: its name and its lines.
local function group(name, lines)
	local box = b.div():id("help/group/" .. name):col():gap(7):mb(18)
	box:child(label(name))
	for _, each in lines do
		box:child(line(each.command, each.title))
	end
	return box
end

function help.view(root)
	if not H.open then
		return
	end
	local width = math.min(1040, S.width - 32)
	local inner = width - 36
	local body = b.div():col():p(16):pb(0):w(width)
	local head = b.div():row():items_center():gap(8):mb(16):w(inner)
	head:child(b.text("Keys"):text_size(15):weight(700))
	head:child(b.spacer())
	head:child(kit.button("help-close", "Close", { suffix = "Esc" }))
	body:child(head)
	local columns = b.div():row():items_start():gap(28):w(inner)
	local by_group = lines_by_group()
	local names, total = {}, 0
	for _, name in ORDER do
		if by_group[name] ~= nil then
			names[#names + 1] = name
			total += #by_group[name] + 2
		end
	end
	if width >= 620 then
		-- The groups are shared between two columns by how many lines they have; a narrower card has one
		-- column, so that no line of it is cut.
		local left_width = math.floor((inner - 28) / 2)
		local left = b.div():col():w(left_width):no_shrink()
		local right = b.div():col():w(inner - 28 - left_width):no_shrink()
		local held = 0
		for _, name in names do
			local count = #by_group[name] + 2
			local side = (held + count / 2 <= total / 2) and left or right
			held += count
			side:child(group(name, by_group[name]))
		end
		columns:child(left):child(right)
	else
		local single = b.div():col():w(inner):no_shrink()
		for _, name in names do
			single:child(group(name, by_group[name]))
		end
		columns:child(single)
	end
	body:child(b.div():id(SCROLL):scroll():max_h(math.max(S.height - 160, 160)):w(inner):child(columns))
	root:child(u:modal("help", { width = width, label = "the keys", top = 40 }, body))
end

-- A key while the card is open: the arrows and Page Up and Page Down scroll a card taller than the
-- pane, which the keyboard could not read to its end otherwise. (Space is the button's that has the
-- keyboard, Close.) Whether the key was the card's.
local STEPS = { down = 1, j = 1, up = -1, k = -1 }
local PAGES = { page_down = 1, page_up = -1 }

function help.key(event)
	if not H.open then
		return nil
	end
	local mods = event.mods or {}
	if mods.command or mods.control or mods.alt or mods.shift then
		return nil
	end
	local extent = b.layout.scroll_extent(SCROLL)
	local room = extent ~= nil and extent.view or 0
	local step = STEPS[event.key]
	local by = step ~= nil and step * 44 or nil
	if by == nil and PAGES[event.key] ~= nil then
		by = PAGES[event.key] * math.max(room - 44, 44)
	end
	if by == nil then
		return nil
	end
	kit.scroll_to(SCROLL, (kit.offset(SCROLL) or 0) + by, true)
	return true
end

function help.action(action)
	if action.from == "help" and action.kind == "dismiss" then
		H.open = false
		return true
	end
	return nil
end

act.open_help = help.show

return help

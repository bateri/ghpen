-- What every file of the page shares: the kit's builders, the library's context `u` (which remembers
-- the pointer and the keyboard and gives the components), the page's state, the reply that what the
-- page does is gathered into, and the few pieces the page is made of more than once (a button that
-- carries its key, an icon).

local keys = require("@pencere/keys")
local lib = require("@pencere/ui")
local SIZE = require("./sizes")

local b = pencere
-- Compact: a list of pull requests is a dense page.
local u = lib.new({ density = "compact" })

-- The page's state: what the program said and what the person did, in one place, so that `render` is
-- a function of it.
local S = {
	now = 0,
	width = 1000,
	height = 700,
	-- The room the list has: the page's width, less what a pull request beside it takes.
	room = 1000,
	-- A pull request is open beside the list (or over it).
	panel_open = false,
	-- What `boot` said, and why there is none.
	boot = nil,
	boot_error = nil,
	-- What the page left for itself (`parts/memory.lua`) is put back, and `boot` was said: the page is a
	-- screen a person can use only after both.
	remembered = false,
	-- What the topic `lists` last said (`docs/calls.md`): whether `gh` is there and signed in, who the
	-- person is, the dots of the tabs.
	topic = nil,
	-- What `view` last said of the list the person looks at, and which list that is.
	snap = nil,
	list = "mine",
	-- The words of the filter, as the program was last told them.
	filter = "",
	-- The groups the person folded or opened, by key; sent with every `view`.
	folds = {},
	-- Calls out that the person waits on.
	refreshing = false,
	-- Mark all as read is on its way.
	marking_all = false,
	-- The form of a new issue is shown beside the list (or over it).
	new_open = false,
	-- What is said for a moment (a copy was made): the library's toasts.
	toasts = {},
}

-- The sizes (lib/sizes.lua) and the theme's.
local SIZES = SIZE

-- --- What the page does is gathered into one reply ----------------------------------------------

local gathered = nil
-- What is told as a way into the page is done, before its reply is made (`at_end`).
local ending = nil
-- The colouring of an editor's language (`@pencere/syntax`), by the editor's name: what each has for its
-- editor goes out with every reply, before the page's own (they were made against the text as it was).
local syntaxes = {}

local function gather(reply)
	gathered = b.merge(gathered, reply)
end

-- The reply of a way into the page: `reply` with what was gathered and what the languages have for their
-- editors.
local function take(reply)
	if ending ~= nil then
		reply = b.merge(reply, ending())
	end
	local out = nil
	for name, syntax in syntaxes do
		local asks = syntax:asks()
		if #asks > 0 then
			out = b.merge(out, { editor = { [name] = asks } })
		end
	end
	out = b.merge(out, gathered)
	gathered = nil
	return b.merge(out, reply)
end

-- Asks the program to do `method`; `done(result, err)` is called with its answer, and what it
-- gathered goes out with that answer's reply. `err` is { code =, message = }.
local function call(method, params, done)
	return b.call(method, params, function(result, err)
		local reply = nil
		if done then
			reply = done(result, err)
		end
		return take(reply == nil and true or reply)
	end)
end

-- --- Words and pieces ---------------------------------------------------------------------------

-- One of the pictures of src/assets/icons (Tabler's, MIT), `size` points, in a colour of the theme.
local function icon(name, size, color)
	size = size or 15
	return b.image("assets/icons/" .. name .. ".svg"):size(size, size):tint(color or "dim"):no_shrink()
end

-- A picture turning round, for what is being waited for: the host turns it, a frame at a time.
local function spinner(size, color)
	return icon("loader-2", size, color):motion({ spin = 1 })
end

-- The keys of a command as the host's keyboard writes them (`@pencere/keys`).
local function keys_of(spec)
	if type(spec) == "table" then
		spec = spec[1]
	end
	if not spec then
		return nil
	end
	return keys.label(spec)
end

-- The names of the buttons drawn in this render (`button`), so that a press on one is told from a
-- press on anything else.
local buttons = {}

-- The keys the buttons drawn in this render carry in them (`o.suffix`, as written): the line of keys
-- leaves out a key that a button on the page shows already.
local shown_keys = {}

-- A button: a verb, the key that does the same dim inside it. `o`: `primary`, `disabled`, `suffix`
-- (the key, as it is written), `tip`, `busy` (a turning picture before the words), `small`, `bar` (the
-- size of the buttons in the bar of the selection, which is as high as the line of keys), `bold`, `count` (a
-- number after the words, dim) and `chevron` (the mark of a button that opens a card). It is
-- named `id` and pressed with the pointer, or with enter or the space bar while it has the keyboard
-- (`page.lua`'s `on_button`). A disabled one answers nothing and says why in its tip.
local function button(id, label, o)
	o = o or {}
	local t = u.theme
	buttons[id] = not o.disabled and true or nil
	if o.suffix ~= nil and not o.disabled then
		shown_keys[o.suffix] = true
	end
	local over = u:hovered(id) and not o.disabled
	local held = over and u:pressed(id)
	local ground, ink
	if o.primary then
		ground = held and b.mix("accent", "foreground", 0.2) or over and b.mix("accent", "foreground", 0.12) or "accent"
		ink = "background"
	else
		ground = held and t.control_press or over and t.control_hover or t.control
		ink = t.ink
	end
	local el = b.div()
		:row()
		:items_center()
		:justify_center()
		:gap(o.bar and 6 or 9)
		:h(o.bar and SIZE.bar_control or o.small and SIZE.small_control or t.size.control)
		:px(o.bar and 7 or o.small and 8 or t.size.pad)
		:no_shrink()
		:rounded(t.radius.control)
		:bg(ground)
		:border(1, u:focus_visible(id) and t.ring or t.clear)
		:color(ink)
		:role("button")
		:label(label)
		:motion({ seconds = t.motion, color = true })
	if not o.disabled then
		el:press(id):focusable()
	end
	if o.busy then
		el:child(spinner(13, ink))
	end
	if o.lead then
		el:child(o.lead)
	end
	local words = b.text(label):weight(o.bold and 700 or o.primary and 600 or 500)
	if o.bar then
		words = words:text_size(SIZE.tiny + 0.5)
	end
	el:child(words)
	if o.count then
		el:child(b.text(o.count):text_size(SIZE.small):color(b.alpha(ink, 0.6)):no_shrink())
	end
	if o.chevron then
		el:child(icon("chevron-down", 13, b.alpha(ink, 0.7)))
	end
	if o.suffix then
		el:child(b.text(o.suffix):text_size(SIZE.tiny):color(b.alpha(ink, 0.6)))
	end
	if o.tip then
		el:tip(o.tip)
	end
	if o.disabled then
		el:disabled(true):opacity(0.45)
	end
	return el
end

-- What is said for a moment. The kit's `pencere.time.now()` is the time the host last gave the page,
-- which a page left idle is far behind (a toast made then would have run out when it is drawn), so the
-- toast has no end until it is drawn, and its seconds run from that frame (`kit.start_toasts`).
local function toast(words, tone, seconds)
	local item = lib.toast(S.toasts, words, tone, 0)
	item.lasts = seconds or 4
	return item
end

local function start_toasts(now)
	for _, item in S.toasts do
		if item.lasts ~= nil then
			item.at, item.lasts = now + item.lasts, nil
		end
	end
end

-- A box that zooms, on a terminal whose kit has them (`zoom`, `layout.zoom_of`). On an older kit the box
-- only scrolls: a picture stays at its fit, and the page goes on as it was. The kit's own new yoke is
-- asked about, as it is not told by the version (`rules/penler.md`).
local function zoom(element, rule)
	if element.zoom ~= nil then
		element:zoom(rule)
	end
	return element
end

-- The actions of the page, by name, filled by the parts that do them: a part calls another's action
-- through here, so that no two parts require each other.
local act = {}

-- Whether the terminal's kit has `name`, one of what came to it after its first (`pencere.has`: a
-- motion's `loop`, an element's `transform`): the page is run by the terminal's kit, which may be older
-- than the page, and draws without what it has not.
local function has(name)
	return b.has ~= nil and b.has(name) == true
end

-- The colours of lines added and taken away, textpen's (its `compare.lua`): terminals lay colours over one
-- another in linear light, where the same opacity of a theme's green is loud on a dark ground and nearly
-- grey on a light one (a theme whose `success` is a blue made a grey of it). The theme's green and red,
-- pulled toward the pure ones, read as the same pale tint on both and leave the text its contrast. The
-- ground alone: the words and the marks of a change (`+`, `−`, the bar, the counts) stay `success` and `error`,
-- as textpen's do.
local PURE = { added = "#00ff5a", removed = "#ff1f3d" }
local ROLE = { added = "green", removed = "red" }

local function change(kind)
	return b.mix(ROLE[kind], PURE[kind], 0.75)
end

local function change_ground(kind, opacity)
	return b.alpha(change(kind), opacity)
end

return {
	change_ground = change_ground,
	b = b,
	u = u,
	lib = lib,
	S = S,
	SIZE = SIZES,
	act = act,
	has = has,
	gather = gather,
	syntaxes = syntaxes,
	take = take,
	-- `fn` is told as every way into the page is done (an event, an answer, a message of a topic), before
	-- its reply is made, and may add to it: what the page leaves with its program.
	at_end = function(fn)
		ending = fn
	end,
	call = call,
	icon = icon,
	zoom = zoom,
	toast = toast,
	start_toasts = start_toasts,
	keys_of = keys_of,
	spinner = spinner,
	button = button,
	buttons = buttons,
	shown_keys = shown_keys,
	scroll_to = function(id, y, animate)
		b.layout.scroll_to(id, { y = math.max(y, 0), animate = animate == true })
	end,
	offset = function(id)
		local y = b.layout.scroll_offset(id)
		return y
	end,
	-- How many lines a card of the palette (the commands, the lists) has room for in a pane this high:
	-- the card stands 18% of the height from the top (140 points at most) and has the field, the
	-- rules and the foot of about 90 points besides its lines, which are 32 high. Ten where there is room.
	card_rows = function()
		local height = S.height or 600
		local top = math.min(height * 0.18, 140)
		return math.max(math.min(math.floor((height - top - 100) / 32), 10), 3)
	end,
}

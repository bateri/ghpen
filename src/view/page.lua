-- ghpen: GitHub in a pane of bateri. The page of the kit (Lua); the program (Rust) asks `gh`.
-- Each file of parts/ is one piece of it; this one draws the screens and gives what the person does to
-- the piece it is for.

local kit = require("./lib/kit")
local commands = require("./parts/commands")
local data = require("./parts/data")
local head = require("./parts/head")
local help = require("./parts/help")
local list = require("./parts/list")
local lists = require("./parts/lists")
local palette = require("./parts/palette")
local screens = require("./parts/screens")
local status = require("./parts/status")

local b, u, S, SIZE, act, lib = kit.b, kit.u, kit.S, kit.SIZE, kit.act, kit.lib

-- --- The commands -----------------------------------------------------------------------------------

-- What a command can be done under: what the page shows, never where the keyboard is, but for the one
-- whose key a field would take (`idle`).
local function modal()
	return palette.is_open() or help.is_open() or lists.is_open()
end

commands.when.list = function()
	return S.screen == "list" and not modal()
end
commands.when.helpable = function()
	return S.screen == "list" and not modal()
end
commands.when.keyed = function()
	return S.screen ~= "boot" and not modal()
end
commands.when.chord = function()
	return S.screen == "list" and not modal()
end
commands.when.idle = function()
	return commands.when.list() and not head.typing()
end
commands.when.headed = function()
	return commands.when.list()
end
commands.when.shown = function()
	return commands.when.list()
end
-- The row the keys are for: the one under the cursor.
local function current_row()
	local item = list.current()
	return item ~= nil and item.kind == "row" and item.row or nil
end
commands.when.single = function()
	return commands.when.list() and current_row() ~= nil
end
commands.when.linkable = function()
	local row = current_row()
	return commands.when.list() and row ~= nil and row.url ~= nil and row.url ~= ""
end
commands.when.signed_out = function()
	return S.screen == "signed_out" and not modal()
end

local cmds = lib.commands(commands.for_library())

-- Opens a row: the pull request, the issue or the notification on GitHub for now (the panel beside the
-- list comes with the panel).
act.open = function(item)
	local row = item.row
	if row ~= nil and row.url ~= nil and row.url ~= "" then
		return { link = row.url }
	end
	return nil
end

act.enter = list.enter

local function command(id)
	if id == "fold" then
		list.fold(true)
	elseif id == "unfold" then
		list.fold(false)
	elseif id == "link" then
		local row = current_row()
		return row ~= nil and { link = row.url } or true
	elseif id == "copy_id" then
		local row = current_row()
		return row ~= nil and { copy = row.id } or true
	elseif id == "copy_link" then
		local row = current_row()
		return row ~= nil and row.url ~= "" and { copy = row.url } or true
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
		act.refresh()
	elseif id == "copy_login" then
		return { copy = screens.LOGIN }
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
	if S.boot == nil or S.topic == nil then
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

local function listing()
	local page = b.div():col():grow(1):min_h(0)
	page:child(head.view(S.room))
	page:child(body())
	return page
end

local function render(size, now, reduce_motion)
	u:begin(size, now, reduce_motion)
	S.now, S.width, S.height = now, size.w, size.h
	S.room = S.width
	S.screen = screen()
	local root = b.div():size_full():col():bg("background"):color("foreground"):family("terminal")
	if S.screen == "boot" then
		root:child(booting())
	elseif S.screen == "loading" then
		root:child(screens.loading())
		root:child(status.empty())
	elseif S.screen == "missing" then
		root:child(screens.missing())
		root:child(status.connect())
	elseif S.screen == "signed_out" then
		root:child(screens.signed_out())
		root:child(status.connect())
	else
		root:child(listing())
		-- (The line of keys is as high as it is whatever the list is long: it does not give way.)
		root:child(status.view():no_shrink())
		palette.view(root)
		lists.view(root)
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
	if id == "refresh" or id == "retry" or id == "again" then
		act.refresh()
	elseif id == "open-cli" then
		return { link = screens.CLI_URL }
	elseif id == "sign-in" then
		act.sign_in()
	elseif id == "copy-login" then
		return { copy = screens.LOGIN }
	elseif id == "lists" then
		lists.show()
	elseif string.sub(id, 1, 4) == "tab:" then
		-- (A tab of the head: the list of its key.)
		act.go(string.sub(id, 5))
	elseif id == "help-close" then
		help.hide()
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
		reply = help.action(action)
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
	end
	return true
end

-- Esc closes what is on top: the words of the filter. A reply, or nil.
local function back()
	if head.field.value ~= "" then
		head.set("")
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
	if S.screen == "list" and help.is_open() then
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
	if u.holder ~= "page" then
		-- In the field the arrows are the list's and the words stay in it.
		return list.key(event, true)
	end
	if event.key == "escape" then
		return back()
	end
	return list.key(event, false)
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
	if S.screen ~= "list" or modal() or u.holder ~= "page" or u:target() == nil then
		return nil
	end
	return u:focus(nil)
end

local function handle(event)
	local kind = event.type
	local reply, actions, taken = u:handle(event)
	for _, action in actions do
		reply = b.merge(reply, on_action(action))
	end
	local over = nil
	if POINTER[kind] then
		over = b.layout.hit({ x = event.x, y = event.y })
	end
	if kind == "press" then
		S.armed = (event.button or "left") == "left" and over or nil
		if not taken and S.screen == "list" and not modal() and list.press(event) then
			reply = b.merge(reply, true)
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

data.start()

return {
	render = render,
	settle = function()
		local moved = list.settle()
		return u:settle() or moved
	end,
	handle = handle,
}

-- The words the person writes for GitHub (a comment, a review): one editor at a time on the page, and
-- the words kept for each place they are written (`slot`) while it is not on the page. They are the
-- person's: nothing is sent unless it is pressed, and they stay where they are until GitHub has taken
-- them (or says it may have, when nothing is sent again).

local kit = require("../lib/kit")

local b, u = kit.b, kit.u

local compose = {}

-- The most characters of the words: the program says no to more.
compose.MOST = 65536

-- What the page holds: the words kept of each slot (`drafts`), the slot of the editor drawn last
-- (`drawn`) and which editor of it that is (`serial`: another, empty, once the words are sent), the slot
-- whose kept words are being put into an editor just made (`loading`: what the editor holds is not the
-- words yet, and is not kept) and the version of each editor as it was last read.
local C = { drafts = {}, drawn = nil, serial = {}, loading = nil, seen = {} }
compose.state = C

local function editor_name(slot)
	return "compose-" .. slot .. "-" .. (C.serial[slot] or 0)
end

-- The words the editor of `slot` holds now, or nil where it is not on the page.
local function words_of(slot)
	local name = editor_name(slot)
	local length = b.layout.editor_length(name)
	if length == nil then
		return nil
	end
	return b.layout.editor_text(name, 1, length + 1) or ""
end

local function trimmed(words)
	return string.match(words, "^%s*(.-)%s*$") or ""
end

-- Keeps the words of the editor drawn last, as they are: called before every event is done, while the
-- editor is on the page still (an event may take it away: another pull request, Esc), so that what was
-- written is never lost to a change of the page. Nothing is read while the editor has not changed.
function compose.keep()
	local slot = C.drawn
	if slot == nil then
		return
	end
	local name = editor_name(slot)
	local version = b.layout.editor_version(name)
	-- (A version below the one last read is another document's: the editor was made again, and is not
	-- read until it has said it is ready, which is when its kept words go in.)
	if version == nil or (C.seen[name] ~= nil and version <= C.seen[name]) then
		return
	end
	local words = words_of(slot)
	if words == nil then
		return
	end
	if C.loading == slot then
		-- The kept words are not in the editor yet: what it holds is not them.
		if words == "" then
			return
		end
		C.loading = nil
	end
	C.seen[name] = version
	C.drafts[slot] = words
end

-- The editor was just made: the words kept of its slot are put in it, with the caret after them. The
-- reply, or nil.
function compose.ready(event)
	local slot = C.drawn
	if slot == nil or event.editor ~= editor_name(slot) then
		return nil
	end
	C.seen[event.editor] = nil
	local kept = C.drafts[slot]
	if kept == nil or kept == "" then
		C.loading = nil
		return nil
	end
	return { editor = { [event.editor] = { { load = kept }, { command = "move", movement = "document_end" } } } }
end

-- The editor changed (the person typed, undid, or the kept words were put in): a frame is drawn, for
-- what is in it says whether the words can be sent. The reply, or nil.
function compose.edited(event)
	if C.drawn ~= nil and event.editor == editor_name(C.drawn) then
		return true
	end
	return nil
end

-- Whether the keyboard is in the editor of `slot` (or of the one drawn, where none is named).
function compose.typing(slot)
	local mine = slot or C.drawn
	return mine ~= nil and C.drawn == mine and u:keyboard() == editor_name(mine)
end

-- The slot of the editor drawn last, or nil.
function compose.drawn()
	return C.drawn
end

-- The words that would be sent from `slot` (what the editor holds, else what was kept).
function compose.words(slot)
	local live = words_of(slot)
	if live ~= nil and C.loading ~= slot then
		return live
	end
	return C.drafts[slot] or ""
end

-- Whether there are words, and not more than are taken.
function compose.filled(slot)
	local words = compose.words(slot)
	local length = utf8.len(words)
	return trimmed(words) ~= "" and length ~= nil and length <= compose.MOST
end

-- Whether the words are not more than are taken (none is as good as any).
function compose.fits(slot)
	local length = utf8.len(compose.words(slot))
	return length ~= nil and length <= compose.MOST
end

-- `words` are what the editor of `slot` holds from now on (a template's, put where the person had written
-- nothing): the editor is another one, which has them when it is made.
function compose.fill(slot, words)
	C.drafts[slot] = words
	C.serial[slot] = (C.serial[slot] or 0) + 1
	if C.loading == slot then
		C.loading = nil
	end
end

-- The words of `slot` are GitHub's now: the editor of it is another one, with nothing in it.
function compose.reset(slot)
	C.drafts[slot] = nil
	C.serial[slot] = (C.serial[slot] or 0) + 1
	if C.loading == slot then
		C.loading = nil
	end
end

-- The name the page's focus knows the editor of `slot` by.
function compose.field(slot)
	return u:field(editor_name(slot))
end

-- Gives the keyboard to the editor of `slot`. The reply.
function compose.focus(slot)
	return u:focus(compose.field(slot))
end

-- A key while the editor has the keyboard: Esc takes it back (the words stay). Tab is the page's: it goes
-- on to the next control (`onward`, a name, where there is one). The reply, or nil.
function compose.key(event, onward)
	if not compose.typing() then
		return nil
	end
	local mods = event.mods or {}
	if mods.command or mods.control or mods.alt then
		return nil
	end
	if event.key == "escape" and not mods.shift then
		return u:focus(nil)
	elseif event.key == "tab" then
		if not mods.shift and onward ~= nil then
			return u:focus(onward)
		end
		return u:focus(nil)
	end
	return nil
end

-- The editor of `slot` in its box: `height` points tall, `hint` said while it is empty, read only while
-- the words are being sent. `name` is what the box is called, for the pointer and a screen reader.
function compose.view(slot, o)
	local t = u.theme
	-- An editor that is not on the page yet (the place was not open, or another was) is made now, empty:
	-- the words kept are put in it when it says it is ready.
	local fresh = b.layout.editor_version(editor_name(slot)) == nil
	if C.drawn ~= slot or fresh then
		C.drawn = slot
		C.seen[editor_name(slot)] = nil
		local kept = C.drafts[slot]
		C.loading = (kept ~= nil and kept ~= "") and slot or nil
	end
	local name = u:field(editor_name(slot))
	local ringed = u:keyboard() == name
	local editor = b.editor(name, {
		wrap = true,
		gutter = false,
		padding = 8,
		line_height = 1.5,
		hint = o.hint,
		read_only = o.sending == true,
		-- Tab is the page's: it goes on to the next control.
		keymap = { tab = false, ["shift+tab"] = false },
	}):grow(1):min_h(0):label(o.label or "Words")
	return b.div()
		:row()
		:gap(6)
		:h(o.height or 76)
		:no_shrink()
		:rounded(t.radius.control)
		:bg(t.field)
		:border(1, ringed and t.ring or t.line)
		:motion({ seconds = t.motion, color = true })
		:child(editor)
end

return compose

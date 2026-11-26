-- What the page says where there is no list to show: the two Connect screens (no `gh`, or no account
-- signed in to it), the skeleton of the list while it is first asked for, the error where GitHub cannot
-- be reached, GitHub's asking to wait, and the empty lists.

local kit = require("../lib/kit")
local commands = require("./commands")
local icons = require("./icons")
local lists = require("./lists")

local b, u, S, SIZE = kit.b, kit.u, kit.S, kit.SIZE

local screens = {}

-- Where `gh` is got.
screens.CLI_URL = "https://cli.github.com"

-- What the person types to sign in, where the pane cannot do it.
screens.LOGIN = "gh auth login"

local function centered(card)
	return b.div():grow(1):min_h(0):row():items_center():justify_center():child(card)
end

local function card(width)
	return b.div():col():w(width):max_w(S.width - 32):gap(12):no_shrink()
end

-- `gh` is not installed: the way to get it, and a button that looks again.
function screens.missing()
	local box = card(440)
	box:child(icons.pull("open", 36))
	box:child(b.text("Install GitHub CLI"):text_size(16):weight(700))
	box:child(b.text("ghpen asks GitHub through gh, as you are signed in to it."):color("dim"):wrap())
	box:child(
		b.div():row():items_center():gap(8):child(kit.button("open-cli", "Open cli.github.com", {
			primary = true,
			suffix = "Enter",
		})):child(kit.button("again", "Check again", { suffix = commands.label("refresh") }))
	)
	return centered(box)
end

-- `gh` is there and no account is signed in: the pane that signs in (where this is a pane of bateri),
-- and the command to type where it is not.
function screens.signed_out()
	local box = card(520)
	box:child(icons.pull("open", 36))
	box:child(b.text("Sign in to GitHub"):text_size(16):weight(700))
	box:child(b.text("gh is installed, and no account is signed in to it."):color("dim"):wrap())
	local can = S.boot ~= nil and S.boot.inBateri == true and S.boot.noPane == nil
	local reason = nil
	if not can then
		reason = (S.boot ~= nil and S.boot.noPane) or "This is not a pane of bateri: sign in in a terminal"
	end
	box:child(
		b.div():row():items_center():gap(8):child(kit.button("sign-in", "Sign in, in a new pane", {
			primary = true,
			suffix = "Enter",
			busy = S.topic ~= nil and S.topic.signingIn == true,
			disabled = not can or (S.topic ~= nil and S.topic.signingIn == true),
			tip = reason,
		})):child(kit.button("again", "Check again", { suffix = commands.label("refresh") }))
	)
	box:child(
		b.div():row():items_center():gap(8):child(
			b.div()
				:row()
				:items_center()
				:h(u.theme.size.control)
				:px(u.theme.size.pad)
				:rounded(u.theme.radius.control)
				:border(1, b.alpha("foreground", 0.12))
				:child(b.text(screens.LOGIN):color("dim"))
		):child(kit.button("copy-login", "Copy", { suffix = commands.label("copy_login") }))
	)
	return centered(box)
end

-- The heads of three groups and their lines, in `box`: where the lines of a list will stand, bars as
-- high as a line's letters.
local GROUPS = { { 112, { 52, 38, 61, 44 } }, { 96, { 47, 58 } }, { 60, { 41, 66, 35 } } }

local function bars(box)
	for _, group in GROUPS do
		box:child(
			b.div():h(SIZE.row + SIZE.group_gap):pt(SIZE.group_gap):px(18):row():items_center():child(
				b.div():w(group[1]):h(10):rounded(5):bg(b.alpha("foreground", 0.16))
			)
		)
		for _, width in group[2] do
			box:child(
				b.div():h(SIZE.row):pl(42):pr(18):row():items_center():gap(12):child(
					b.div():w(54):h(9):rounded(5):bg(b.alpha("foreground", 0.08)):no_shrink()
				):child(b.div():w_pct(width):h(9):rounded(5):bg(b.alpha("foreground", 0.1)))
			)
		end
	end
	return box
end

-- How the lines that stand for a list go when it comes: they fade as its own come in their place.
local GOING = { opacity = 0, seconds = 0.24 }

-- The list while it is first asked for: lines that stand where the rows will. Nothing is to be read in
-- that moment: the words are for a screen reader and an agent.
function screens.loading()
	local box = b.div():id("list-loading"):col():grow(1):min_h(0):clip():motion({ exit = GOING })
	box:child(
		b.div():row():items_center():gap(10):pt(SIZE.head_top):pb(SIZE.head_bottom):px(SIZE.pad):h(SIZE.control + SIZE.head_top + SIZE.head_bottom):no_shrink():child(
			b.text(lists.name()):text_size(15):weight(700)
		):child(b.text("Loading"):text_size(SIZE.small):color("dim"))
	)
	return bars(box)
end

-- A list the person went to that has not come: the lines that stand where its rows will, which come
-- in slowly, so that a list that comes at once is not preceded by a flash of them.
function screens.coming()
	local box = b.div()
		:id("list-coming")
		:col()
		:grow(1)
		:min_h(0)
		:clip()
		:role("progress")
		:label("Asking GitHub for " .. lists.name())
		:motion({ enter = { opacity = 0, seconds = 0.48 }, exit = GOING })
	return bars(box)
end

-- GitHub could not be asked, or did not answer as it should: why, and the way to try again.
function screens.failed(why)
	local box = b.div():col():items_center():gap(10)
	box:child(b.text("GitHub did not answer"):text_size(15):weight(700))
	box:child(b.text(why or "No more is known"):color("dim"):wrap():max_w(520):align("center"))
	box:child(b.div():row():gap(8):mt(6):child(kit.button("retry", "Try again", {
		primary = true,
		suffix = commands.label("refresh"),
		busy = S.refreshing,
		disabled = S.refreshing,
	})))
	return centered(box)
end

-- GitHub asked to wait: until when, where it said, and that the lists are not asked until then.
function screens.paused(until_epoch)
	local box = b.div():col():items_center():gap(10)
	local when = nil
	if until_epoch ~= nil then
		local seconds, offset = b.time.wall()
		if seconds ~= nil then
			local day = math.floor(((until_epoch + (offset or 0)) % 86400))
			when = string.format("%02d:%02d", math.floor(day / 3600), math.floor((day % 3600) / 60))
		end
	end
	box:child(b.text(when ~= nil and ("GitHub asks to wait until " .. when) or "GitHub asks to wait"):text_size(15):weight(700))
	box:child(b.text("ghpen does not ask again before then."):color("dim"))
	box:child(b.div():row():gap(8):mt(6):child(kit.button("retry", "Try again", { suffix = commands.label("refresh") })))
	return centered(box)
end

-- The list has no row: nothing is open, or the words of the filter let nothing through.
local EMPTY = {
	mine = "No pull requests of yours are open.",
	reviews = "Nobody is waiting for your review.",
	inbox = "No notifications.",
	issues = "No issues are assigned to you.",
	search = "GitHub found nothing for these words.",
}

function screens.nothing(words)
	local box = b.div():col():items_center():gap(6)
	if words ~= nil and words ~= "" then
		box:child(b.text("Nothing in " .. lists.name() .. " matches"):text_size(15):weight(700):truncate():max_w(520))
		box:child(b.text(words):color("dim"):truncate():max_w(420))
	else
		box:child(b.text(EMPTY[S.list] or "Nothing here."):text_size(15):weight(700))
	end
	return centered(box)
end

return screens

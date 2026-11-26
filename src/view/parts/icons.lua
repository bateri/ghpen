-- The small pictures of the lists: the shape of a pull request (open, draft, merged, closed), of an
-- issue, of what a notification is about, the marks of a check, the arrow of a group and the dot of a
-- label. They are drawn with the kit's canvas, in the roles of the theme, so that they follow its colours.

local kit = require("../lib/kit")

local b = kit.b

local icons = {}

local SIDE = 14

local function canvas(paths)
	return b.canvas(paths):size(SIDE, SIDE)
end

-- The colour of a pull request by how far it is: open is the green of GitHub's, a draft is quiet, a
-- merged one is the purple, a closed one the red.
local COLOURS = { open = "success", draft = "dim", merged = "magenta", closed = "error" }

function icons.colour(state)
	return COLOURS[state] or "dim"
end

-- A pull request: two commits on a line, and the line of the branch that comes back to it, its arrow at
-- the end (Tabler's git-pull-request, drawn at this size). A merged one is the two branches joined; a
-- closed one has a cross where the arrow was; a draft is the same in a quiet colour and its line broken.
-- `size` is the side it is drawn at (14 in a row; the mark of a screen is larger).
function icons.pull(state, size)
	local color = icons.colour(state)
	local k = (size or SIDE) / 14
	local w = 1.3 * k
	local function ring(x, y)
		return b.path():circle(x * k, y * k, 1.2 * k):stroke(w, color)
	end
	local function dash(x1, y1, x2, y2)
		return b.path():move_to(x1 * k, y1 * k):line_to(x2 * k, y2 * k):stroke(w, color)
	end
	local paths
	if state == "merged" then
		paths = {
			ring(3.5, 3.5),
			ring(3.5, 10.5),
			ring(10.5, 7),
			dash(3.5, 4.7, 3.5, 9.3),
			b.path():move_to(3.5 * k, 5.5 * k):cubic_to(3.5 * k, 7 * k, 6 * k, 7 * k, 9.3 * k, 7 * k):stroke(w, color),
		}
	else
		paths = { ring(3.5, 3.5), ring(3.5, 10.5), ring(10.5, 10.5) }
		if state == "draft" then
			paths[#paths + 1] = dash(3.5, 4.9, 3.5, 5.9)
			paths[#paths + 1] = dash(3.5, 8.1, 3.5, 9.1)
			paths[#paths + 1] = dash(10.5, 4.9, 10.5, 5.9)
			paths[#paths + 1] = dash(10.5, 8.1, 10.5, 9.1)
		else
			paths[#paths + 1] = dash(3.5, 4.7, 3.5, 9.3)
			paths[#paths + 1] = dash(10.5, 4.7, 10.5, 9.3)
		end
		if state == "closed" then
			paths[#paths + 1] = dash(8.4, 1.8, 5.4, 4.8)
			paths[#paths + 1] = dash(5.4, 1.8, 8.4, 4.8)
		elseif state ~= "draft" then
			paths[#paths + 1] = b.path()
				:move_to(6.4 * k, 3.5 * k)
				:line_to(9.3 * k, 3.5 * k)
				:cubic_to(10 * k, 3.5 * k, 10.5 * k, 4 * k, 10.5 * k, 4.7 * k)
				:stroke(w, color)
			paths[#paths + 1] = b.path()
				:move_to(8.2 * k, 5.2 * k)
				:line_to(6.4 * k, 3.5 * k)
				:line_to(8.2 * k, 1.8 * k)
				:stroke(w, color)
		end
	end
	local side = size or SIDE
	return b.canvas(paths):size(side, side):no_shrink()
end

-- An issue: a ring with a dot in it (open), or a ring with a tick (closed).
function icons.issue(closed)
	if closed then
		return canvas({
			b.path():circle(7, 7, 5.4):stroke(1.4, "magenta"),
			b.path():move_to(4.8, 7.2):line_to(6.4, 8.8):line_to(9.3, 5.4):stroke(1.4, "magenta"),
		}):no_shrink()
	end
	return canvas({
		b.path():circle(7, 7, 5.4):stroke(1.4, "success"),
		b.path():circle(7, 7, 1.5):fill("success"),
	}):no_shrink()
end

-- A discussion: a speech bubble.
function icons.discussion()
	local color = b.alpha("foreground", 0.75)
	return canvas({
		b.path()
			:move_to(2.5, 3)
			:line_to(11.5, 3)
			:line_to(11.5, 9)
			:line_to(6.5, 9)
			:line_to(4, 11.4)
			:line_to(4, 9)
			:line_to(2.5, 9)
			:close()
			:stroke(1.3, color),
	}):no_shrink()
end

-- A release: a tag.
function icons.release()
	local color = b.alpha("foreground", 0.75)
	return canvas({
		b.path():move_to(2.5, 2.5):line_to(7.5, 2.5):line_to(11.5, 6.5):line_to(7.5, 10.5):line_to(2.5, 5.5):close():stroke(1.3, color),
		b.path():circle(5, 5, 0.9):fill(color),
	}):no_shrink()
end

-- What else GitHub notifies of: a quiet dot.
function icons.other()
	return canvas({ b.path():circle(7, 7, 2.2):fill(b.alpha("foreground", 0.45)) }):no_shrink()
end

-- The shape of what a row of the inbox is about.
function icons.subject(kind, state)
	if kind == "pr" then
		return icons.pull(state or "open")
	elseif kind == "issue" then
		return icons.issue(state == "closed")
	elseif kind == "discussion" then
		return icons.discussion()
	elseif kind == "release" then
		return icons.release()
	end
	return icons.other()
end

-- The arrow before a group's name: down while it is open, to the right while it is folded.
function icons.arrow(closed, color)
	local path = b.path()
	if closed then
		path:move_to(2.5, 1):line_to(2.5, 8):line_to(7, 4.5):close()
	else
		path:move_to(1, 2.5):line_to(8, 2.5):line_to(4.5, 7):close()
	end
	return b.canvas({ path:fill(color or "dim") }):size(9, 9):no_shrink()
end

-- A check that passed: a tick.
function icons.tick(color)
	return canvas({
		b.path():move_to(3.2, 7.4):line_to(5.9, 10):line_to(10.8, 4.2):stroke(1.6, color or "success"),
	}):no_shrink()
end

-- A conversation: a speech bubble (a rounded box with a tail at its foot).
function icons.talk(color)
	color = color or "dim"
	return canvas({
		b.path()
			:move_to(3, 2.5)
			:line_to(11, 2.5)
			:line_to(12, 3.5)
			:line_to(12, 8.5)
			:line_to(11, 9.5)
			:line_to(7.5, 9.5)
			:line_to(4.5, 12)
			:line_to(4.5, 9.5)
			:line_to(3, 9.5)
			:line_to(2, 8.5)
			:line_to(2, 3.5)
			:close()
			:stroke(1.2, color),
	}):size(12, 12):no_shrink()
end

-- A check that failed: a cross.
function icons.cross(color)
	color = color or "error"
	return canvas({
		b.path():move_to(4, 4):line_to(10, 10):stroke(1.6, color),
		b.path():move_to(10, 4):line_to(4, 10):stroke(1.6, color),
	}):no_shrink()
end

-- A warning: a triangle with a stroke and a dot in it (a branch that conflicts).
function icons.warn(color)
	color = color or "warning"
	return canvas({
		b.path():move_to(7, 2.6):line_to(11.9, 11.2):line_to(2.1, 11.2):close():stroke(1.3, color),
		b.path():move_to(7, 6):line_to(7, 8.3):stroke(1.4, color),
		b.path():circle(7, 9.9, 0.75):fill(color),
	}):no_shrink()
end

-- A check that was skipped: a dash.
function icons.skip(color)
	return canvas({ b.path():move_to(4, 7):line_to(10, 7):stroke(1.6, color or "dim") }):no_shrink()
end

-- A review waited for: a ring.
function icons.ring(color)
	return canvas({ b.path():circle(7, 7, 3.6):stroke(1.5, color or "dim") }):no_shrink()
end

-- A conversation: a speech bubble, drawn small (a line of the panel's).
function icons.comment(color)
	return canvas({
		b.path()
			:move_to(3, 4.5)
			:line_to(11, 4.5)
			:line_to(11, 9.5)
			:line_to(6.8, 9.5)
			:line_to(4.2, 11.5)
			:line_to(4.2, 9.5)
			:line_to(3, 9.5)
			:close()
			:stroke(1.3, color or "dim"),
	}):no_shrink()
end

-- The mark of a group of the inbox: a dot lit where it is the unread, a ring where it is the read.
function icons.inbox(unread)
	if unread then
		return canvas({ b.path():circle(7, 7, 3.5):fill("accent") }):no_shrink()
	end
	return canvas({ b.path():circle(7, 7, 3.5):stroke(1.4, b.alpha("foreground", 0.45)) }):no_shrink()
end

-- The dot of a label, in the colour GitHub gave it: data, not a role of the theme.
function icons.dot(color)
	return b.div():size(7, 7):rounded(4):bg(color or "dim"):no_shrink()
end

return icons

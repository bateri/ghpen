-- What the program tells and what the page asks of it (docs/calls.md): `boot`, the topic `lists`, `view`.

local kit = require("../lib/kit")
local list = require("./list")

local b, S, act = kit.b, kit.S, kit.act

local data = {}

local LISTS = { mine = true, reviews = true, inbox = true, issues = true }

-- Takes a list of the program's (the answer of `view`).
local function apply(snap)
	-- (A list the person has gone from since is not the one shown.)
	if snap.list ~= S.list then
		return
	end
	S.snap = snap
	list.load(snap)
end

-- The folds as the program takes them: nothing where none were made (an empty table is no map).
local function folds()
	for _ in S.folds do
		return S.folds
	end
	return nil
end

-- Tells the program what the page looks at (the list, the words of the filter, the groups folded) and
-- takes the list it answers with. `after`, where there is one, is called when the program has answered.
function act.view(params, after)
	local topic = S.topic
	if topic == nil or topic.link ~= "ready" then
		return
	end
	if params.filter ~= nil then
		S.filter = params.filter
	end
	-- The calls run at the same time in the program: each is numbered, so that one told late does not
	-- undo a later one.
	S.view_seq = (S.view_seq or 0) + 1
	local seq = S.view_seq
	kit.call("view", { list = S.list, filter = S.filter ~= "" and S.filter or nil, folds = folds(), seq = seq }, function(result, err)
		if result and seq == S.view_seq then
			apply(result)
		elseif err then
			S.view_error = err.message or err.code
		end
		if after ~= nil then
			after()
		end
		return true
	end)
end

-- Goes to the list `key`: the words of the filter were the other list's, and go with it.
function act.go(key)
	if LISTS[key] ~= true or key == S.list then
		return
	end
	S.list = key
	S.filter = ""
	if act.field_clear ~= nil then
		act.field_clear()
	end
	kit.call("remember_list", { list = key })
	act.view({})
end

-- Asks GitHub for the lists again; the same for `Check again` and `Try again`.
function act.refresh()
	if S.refreshing then
		return
	end
	S.refreshing = true
	kit.call("refresh", {}, function(_, err)
		if err then
			S.refreshing = false
		end
		return true
	end)
end

-- Signs in to `gh` in a pane of bateri.
function act.sign_in()
	kit.call("sign_in", {}, function(_, err)
		if err then
			kit.toast(err.message or "The pane could not be opened", "warn")
		end
		return true
	end)
end

-- The topic of the lists: told as the program has something new (whether `gh` is there and signed in,
-- who the person is, the dots of the tabs).
local function listen()
	b.subscribe("lists", {}, function(told)
		local before = S.topic ~= nil and S.topic.generation or nil
		S.topic = told
		S.refreshing = false
		if told.link == "ready" and told.generation ~= before then
			act.view({})
		end
		return kit.take(true)
	end, function(err)
		S.topic_error = err.message or err.code
		return kit.take(true)
	end)
end

-- Boots: what the program knows of `gh` and of where it runs, and then the lists.
function data.start()
	kit.call("boot", {}, function(boot, err)
		if err then
			S.boot_error = err.message or err.code
			return true
		end
		S.boot = boot
		if boot.list ~= nil and LISTS[boot.list] == true then
			S.list = boot.list
		end
		listen()
		return true
	end)
end

return data

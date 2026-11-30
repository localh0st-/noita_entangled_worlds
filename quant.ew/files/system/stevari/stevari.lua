ModLuaFileAppend("data/scripts/biomes/temple_shared.lua", "mods/quant.ew/files/system/stevari/append.lua")

local rpc = net.new_rpc_namespace()
local announced_cells = {}

rpc.opts_everywhere()
rpc.opts_reliable()
function rpc.angered_gods(cell_key)
    if announced_cells[cell_key] then
        return
    end
    announced_cells[cell_key] = true
    local who = (ctx.rpc_player_data and ctx.rpc_player_data.name) or "Someone"
    GamePrint(who .. " angered the gods!")
end

local function request_flag_slow(x, y)
    local cell_key = math.floor(x / 1024 + 0.5) .. ":" .. math.floor(y / 1024 + 0.5)
    local flag = "ew_spawn_stevari:" .. cell_key
    net.send_flags("3" .. math.floor(x) .. " " .. math.floor(y) .. " " .. flag)
    if not announced_cells[cell_key] then
        rpc.angered_gods(cell_key)
    end
end

util.add_cross_call("ew_spawn_stevari", function(x, y)
    local guard_spawn_id = EntityGetClosestWithTag(x, y, "guardian_spawn_pos")
    local guard_x = x
    local guard_y = y
    if guard_spawn_id ~= 0 then
        guard_x, guard_y = EntityGetTransform(guard_spawn_id)
    end
    request_flag_slow(guard_x, guard_y)
end)

return {}

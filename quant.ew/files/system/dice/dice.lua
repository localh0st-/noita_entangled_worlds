local rpc = net.new_rpc_namespace()

local s = "local function get_num()\n"
    .. "local var\n"
    .. 'for _, v in ipairs(EntityGetComponentIncludingDisabled(entity_id, "VariableStorageComponent") or {}) do\n'
    .. 'if ComponentGetValue2(v, "name") == "ew_rng" then\n'
    .. "var = v\n"
    .. "end\n"
    .. "end\n"
    .. "if var ~= nil then\n"
    .. 'return ComponentGetValue2(var, "value_int")\n'
    .. "else\n"
    .. "return 0\n"
    .. "end\n"
    .. "end\n"
    .. "SetRandomSeed(get_num(), 0)\n"
    .. 'local util = dofile_once("mods/quant.ew/files/resource/util_min.lua")\n'
    .. "local shoot = shoot_projectile\n"
    .. "function shoot_projectile(...)\n"
    .. "if util.do_i_own(entity_id) then\n"
    .. "shoot(...)\n"
    .. "end\n"
    .. "end"
util.prepend(
    "data/scripts/items/greed_die_status.lua",
    "SetRandomSeed( GameGetFrameNum(), pos_x + pos_y + entity_id )",
    s
)
util.prepend("data/scripts/items/die_status.lua", "SetRandomSeed( GameGetFrameNum(), pos_x + pos_y + entity_id )", s)

s = "GetUpdatedEntityID()\n"
    .. 'local util = dofile_once("mods/quant.ew/files/resource/util_min.lua")\n'
    .. "if not util.do_i_own(entity_id) then\n"
    .. "return\n"
    .. "end"
local lst = {
    "data/scripts/items/broken_wand_spells.lua",
    "data/scripts/items/die_roll.lua",
    "data/scripts/buildings/sun/spot_2.lua",
    "data/scripts/items/broken_wand_throw.lua",
}
for _, f in ipairs(lst) do
    util.prepend(f, "GetUpdatedEntityID()", s)
end

ModLuaFileAppend("data/scripts/items/die_roll.lua", "mods/quant.ew/files/system/dice/append_die_roll.lua")

rpc.opts_reliable()
rpc.opts_everywhere()
function rpc.roll_die(gid)
    local entity_id = ewext.find_by_gid(gid)
    if entity_id == nil or not EntityGetIsAlive(entity_id) or not util.do_i_own(entity_id) then
        return
    end
    local old_get_updated = GetUpdatedEntityID
    GetUpdatedEntityID = function()
        return entity_id
    end
    local ok, err = pcall(function()
        dofile("data/scripts/items/die_roll.lua")
        if type(kick) == "function" then
            kick(ctx.my_player and ctx.my_player.entity or entity_id)
        end
    end)
    GetUpdatedEntityID = old_get_updated
    if not ok then
        print("ew dice roll error: " .. tostring(err))
    end
end

util.add_cross_call("ew_die_kicked", function(entity, entity_who_kicked)
    if entity_who_kicked ~= (ctx.my_player and ctx.my_player.entity) then
        return
    end
    local gid
    for _, v in ipairs(EntityGetComponent(entity, "VariableStorageComponent") or {}) do
        if ComponentGetValue2(v, "name") == "ew_gid_lid" then
            gid = v
            break
        end
    end
    if gid ~= nil then
        rpc.roll_die(ComponentGetValue2(gid, "value_string"))
    end
end)

return {}

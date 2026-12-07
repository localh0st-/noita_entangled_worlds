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
    .. "_ew_orig_shoot_projectile = _ew_orig_shoot_projectile or shoot_projectile\n"
    .. "function shoot_projectile(who_shot, ...)\n"
    .. "if util.do_i_own(who_shot) then\n"
    .. "return _ew_orig_shoot_projectile(who_shot, ...)\n"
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

local function get_entity_gid(entity)
    for _, v in ipairs(EntityGetComponentIncludingDisabled(entity, "VariableStorageComponent") or {}) do
        if ComponentGetValue2(v, "name") == "ew_gid_lid" then
            return ComponentGetValue2(v, "value_string")
        end
    end
    return nil
end

rpc.opts_reliable()
rpc.opts_everywhere()
function rpc.roll_die(gid)
    local entity_id = ewext.find_by_gid(gid)
    if entity_id == nil or not EntityGetIsAlive(entity_id) or not util.do_i_own(entity_id) then
        return
    end
    local pos_x, pos_y = EntityGetTransform(entity_id)
    local variablestorages = EntityGetComponent(entity_id, "VariableStorageComponent")
    if variablestorages ~= nil then
        for _, storage_id in ipairs(variablestorages) do
            if ComponentGetValue2(storage_id, "name") == "rolling" then
                if ComponentGetValue2(storage_id, "value_int") == 0 then
                    local players = EntityGetInRadiusWithTag(pos_x, pos_y, 480, "player_unit")
                    if #players > 0 then
                        GamePrint("$item_die_roll")
                    end
                end
                ComponentSetValue2(storage_id, "value_int", 1)
                for _, sprite in ipairs(EntityGetComponent(entity_id, "SpriteComponent") or {}) do
                    ComponentSetValue2(sprite, "rect_animation", "roll")
                end
                break
            end
        end
    end
end

util.add_cross_call("ew_die_kicked", function(entity, entity_who_kicked)
    local my_ent = ctx.my_player and ctx.my_player.entity
    if entity_who_kicked ~= nil and entity_who_kicked ~= 0 and entity_who_kicked ~= my_ent then
        return
    end
    local gid = get_entity_gid(entity)
    if gid ~= nil then
        rpc.roll_die(gid)
    end
end)

util.add_cross_call("ew_die_damaged", function(entity, entity_thats_responsible)
    local my_ent = ctx.my_player and ctx.my_player.entity
    if entity_thats_responsible ~= my_ent then
        return
    end
    local gid = get_entity_gid(entity)
    if gid ~= nil then
        rpc.roll_die(gid)
    end
end)

return {}

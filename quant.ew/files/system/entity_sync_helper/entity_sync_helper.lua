ModLuaFileAppend("data/scripts/items/utility_box.lua", "mods/quant.ew/files/resource/cbs/chest_sync.lua")
ModLuaFileAppend("data/scripts/items/chest_random.lua", "mods/quant.ew/files/resource/cbs/chest_sync.lua")
ModLuaFileAppend("data/scripts/buildings/chest_steel.lua", "mods/quant.ew/files/resource/cbs/chest_sync.lua")
ModLuaFileAppend("data/scripts/items/chest_random_super.lua", "mods/quant.ew/files/resource/cbs/chest_sync.lua")
ModLuaFileAppend("data/scripts/buildings/chest_light.lua", "mods/quant.ew/files/resource/cbs/chest_sync.lua")
ModLuaFileAppend("data/scripts/buildings/chest_dark.lua", "mods/quant.ew/files/resource/cbs/chest_sync.lua")
ModLuaFileAppend("data/biome_impl/static_tile/chest_darkness.lua", "mods/quant.ew/files/resource/cbs/chest_sync.lua")

ModLuaFileAppend("data/scripts/buildings/forge_item_convert.lua", "mods/quant.ew/files/system/forge/append.lua")
util.prepend(
    "data/scripts/buildings/forge_item_convert.lua",
    "local converted = false",
    "local converted = false\n"
        .. 'local util = dofile_once("mods/quant.ew/files/resource/util_min.lua")\n'
        .. "local kill = EntityKill\n"
        .. "local function EntityKill(ent)\n"
        .. 'if EntityHasTag(ent, "broken_wand") then\n'
        .. "local x, y = EntityGetTransform(ent)\n"
        .. 'CrossCall("ew_broken_wand", ent, x, y)\n'
        .. "end\n"
        .. "return kill(ent)\n"
        .. "end\n"
        .. "local first = false\n"
        .. "local rt = EntityGetRootEntity\n"
        .. "local function EntityGetRootEntity(ent)\n"
        .. "if util.do_i_own(ent) then\n"
        .. "return rt(ent)\n"
        .. "else\n"
        .. "if rt(ent) == ent then\n"
        .. "converted = true\n"
        .. "end\n"
        .. "return 0\n"
        .. "end\n"
        .. "end"
)

util.prepend(
    "data/scripts/buildings/sun/spot_1_finish.lua",
    "local converted = false",
    "local converted = false\n"
        .. 'local util = dofile_once("mods/quant.ew/files/resource/util_min.lua")\n'
        .. "local rt = EntityGetRootEntity\n"
        .. "local function EntityGetRootEntity(ent)\n"
        .. "if util.do_i_own(ent) then\n"
        .. "return rt(ent)\n"
        .. "else\n"
        .. "if rt(ent) == ent then\n"
        .. "converted = true\n"
        .. "end\n"
        .. "return 0\n"
        .. "end\n"
        .. "end"
)

util.prepend(
    "data/scripts/animals/helpless_death.lua",
    'GlobalsSetValue( "HELPLESS_KILLS", tostring(anger) )',
    'local util = dofile_once("mods/quant.ew/files/resource/util_min.lua")\n'
        .. "ent = GetUpdatedEntityID()\n"
        .. "if util.do_i_own(ent) then\n"
        .. 'GlobalsSetValue( "HELPLESS_KILLS", tostring(anger) )\n'
        .. "end"
)

util.prepend(
    "data/scripts/animals/ultimate_killer_death.lua",
    'GlobalsSetValue( "ULTIMATE_KILLER_KILLS", tostring( count ) )',
    'local util = dofile_once("mods/quant.ew/files/resource/util_min.lua")\n'
        .. "ent = GetUpdatedEntityID()\n"
        .. "if util.do_i_own(ent) then\n"
        .. 'GlobalsSetValue( "ULTIMATE_KILLER_KILLS", tostring( count ) )\n'
        .. "end"
)

util.prepend("data/scripts/props/forcefield_generator.lua", '"player_unit"', '"ew_peer"')

local nxml = dofile_once("mods/quant.ew/files/lib/nxml.lua")

local thrown = {}

local dead = {}

local chest = {}

local broken_wands = {}

-- Add extra entities to entity sync
for filename, _ in pairs(constants.phys_sync_allowed) do
    util.add_tag_to(filename, "ew_synced")

    local added_anything = false
    for content in nxml.edit_file(filename) do
        for elem in content:each_of("PhysicsBody2Component") do
            elem:set("destroy_body_if_entity_destroyed", true)
            elem:set("kill_entity_after_initialized", false)
            added_anything = true
        end
    end
    --[[if not added_anything then
        -- print("No PhysicsBody2Component to edit in", filename)
    else
        -- print("Updated PhysicsBody2Component in", filename)
    end]]
end
local unique = {
    "data/entities/misc/orb_07_pitcheck_b.xml",
    "data/entities/misc/orb_07_pitcheck_a.xml",
    "data/entities/buildings/maggotspot.xml",
    "data/entities/buildings/essence_eater.xml",
    "data/entities/props/music_machines/music_machine_00.xml",
    "data/entities/props/music_machines/music_machine_01.xml",
    "data/entities/props/music_machines/music_machine_02.xml",
    "data/entities/props/music_machines/music_machine_03.xml",
    "data/entities/animals/boss_fish/fish_giga.xml",
    "data/entities/animals/chest_mimic.xml",
    "data/entities/animals/chest_leggy.xml",
    "data/entities/animals/illusions/dark_alchemist.xml",
    "data/entities/animals/illusions/shaman_wind.xml",
}
--"data/entities/items/pickup/potion_empty.xml"
for _, filename in ipairs(unique) do
    util.add_tag_to(filename, "ew_unique")
end

local projs = {
    "data/entities/projectiles/deck/rock.xml",
    "data/entities/projectiles/deck/levitation_field.xml",
    "data/entities/projectiles/bomb.xml",
    "data/entities/projectiles/propane_tank.xml",
    "data/entities/projectiles/deck/disc_bullet_big.xml",
    "data/entities/projectiles/deck/disc_bullet_bigger.xml",
    "data/entities/projectiles/deck/black_hole.xml",
    "data/entities/projectiles/deck/black_hole_giga.xml",
    "data/entities/projectiles/deck/white_hole.xml",
    "data/entities/projectiles/deck/white_hole_giga.xml",
    "data/entities/projectiles/deck/orb_laseremitter_four.xml",
    "data/entities/projectiles/deck/projectile_transmutation_field.xml",
}

for _, proj in ipairs(projs) do
    util.add_tag_to(proj, "ew_projectile_position_sync")
end

util.add_cross_call("ew_broken_wand", function(ent, x, y)
    local gid
    for _, v in ipairs(EntityGetComponent(ent, "VariableStorageComponent") or {}) do
        if ComponentGetValue2(v, "name") == "ew_gid_lid" then
            gid = v
            break
        end
    end
    if gid ~= nil then
        table.insert(broken_wands, { x, y })
    end
end)

util.add_cross_call("ew_make_personal_chest_drop", function(ent)
    if ent == nil or ent == 0 or not EntityGetIsAlive(ent) then
        return
    end
    ewext.notrack(ent)
    EntityAddTag(ent, "ew_no_enemy_sync")
    EntityAddTag(ent, "ew_personal_wand")
    if EntityGetFirstComponentIncludingDisabled(ent, "LuaComponent", "ew_des_lua") == nil then
        EntityAddComponent2(ent, "LuaComponent", {
            _tags = "enabled_in_world,enabled_in_hand,enabled_in_inventory,ew_des_lua,ew_remove_on_send",
            script_throw_item = "mods/quant.ew/files/system/entity_sync_helper/item_notify.lua",
            execute_every_n_frame = -1,
        })
    end
end)

util.add_cross_call("ew_thrown", function(thrown_item)
    if
        thrown_item ~= nil
        and not EntityHasTag(thrown_item, "polymorphed_player")
        and not EntityHasTag(thrown_item, "ew_peer")
        and not EntityHasTag(thrown_item, "ew_client")
    then
        if EntityHasTag(thrown_item, "ew_personal_wand") then
            EntityRemoveTag(thrown_item, "ew_personal_wand")
            EntityRemoveTag(thrown_item, "ew_no_enemy_sync")
        end
        table.insert(thrown, thrown_item)
    end
end)

local rpc = net.new_rpc_namespace()

local BOSS_FILES = {
    ["data/entities/animals/boss_alchemist/boss_alchemist.xml"] = "alchemist",
    ["data/entities/animals/boss_dragon.xml"] = "dragon",
    ["data/entities/animals/boss_pit/boss_pit.xml"] = "pit",
    ["data/entities/animals/boss_limbs/boss_limbs.xml"] = "limbs",
    ["data/entities/animals/boss_wizard/boss_wizard.xml"] = "wizard",
    ["data/entities/animals/boss_ghost/boss_ghost.xml"] = "ghost",
    ["data/entities/animals/boss_meat/boss_meat.xml"] = "meat",
    ["data/entities/animals/boss_robot/boss_robot.xml"] = "robot",
    ["data/entities/animals/boss_fish/fish_giga.xml"] = "fish",
    ["data/entities/animals/boss_spirit/islandspirit.xml"] = "deer",
    ["data/entities/animals/boss_centipede/boss_centipede.xml"] = "kolmi",
}

local BOSS_NAMES = {
    alchemist = "Alchemist",
    dragon = "Dragon",
    pit = "Squidward",
    limbs = "Pyramid Boss",
    wizard = "Master of Masters",
    ghost = "The Forgotten",
    gate = "Gate Guardian",
    meat = "Meat Boss",
    robot = "Mecha-Kolmi",
    fish = "Leviathan",
    deer = "Deer Boss",
    kolmi = "Kolmisilma",
}

rpc.opts_everywhere()
rpc.opts_reliable()
function rpc.boss_defeated(name)
    GamePrint("Boss defeated: " .. tostring(name) .. "!")
end

util.add_cross_call("ew_death_notify", function(entity, wait_on_kill, x, y, file, responsible)
    if file ~= nil then
        local boss_id = BOSS_FILES[file]
        if boss_id == nil and string.find(file, "boss_gate_monster_", 1, true) ~= nil then
            boss_id = "gate"
        end
        if boss_id ~= nil then
            local flag = "ew_boss_killed_" .. boss_id
            if not GameHasFlagRun(flag) then
                GameAddFlagRun(flag)
                rpc.boss_defeated(BOSS_NAMES[boss_id] or boss_id)
            end
        end
    end
    table.insert(dead, { entity, wait_on_kill, x, y, file, responsible })
end)

util.add_cross_call("ew_chest_opened", function(x, y, rx, ry, file, gid, is_mine)
    table.insert(chest, { x, y, rx, ry, file, gid, is_mine })
end)

local mod = {}

--[[local function bool_to_truefalse(v)
    if v then
        return "true"
    else
        return "false"
    end
end]]

function mod.on_world_update()
    local c_thrown = thrown
    local c_chest = chest
    local wands = broken_wands
    thrown = {}
    chest = {}
    broken_wands = {}
    for _, ent in ipairs(c_thrown) do
        if EntityGetIsAlive(ent) then
            ewext.des_item_thrown(ent)
        end
    end
    for _, data in ipairs(c_chest) do
        ewext.des_chest_opened(data[1], data[2], data[3], data[4], data[5], data[6], data[7])
    end
    for _, data in ipairs(wands) do
        ewext.des_broken_wand(data[1], data[2])
    end
end

function mod.on_world_update_post()
    local c_dead = dead
    dead = {}
    for _, data in ipairs(c_dead) do
        ewext.des_death_notify(data[1], data[2], data[3], data[4], data[5], data[6])
    end
end

return mod

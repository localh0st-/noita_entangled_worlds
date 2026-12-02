local net_handling = dofile_once("mods/quant.ew/files/core/net_handling.lua")

local module = {}

local function request_flag(flag)
    net.send_flags("0" .. flag)
end

function module.request_flag(flag)
    local current = coroutine.running()
    local waiters = net_handling.pending_requests[flag]
    if waiters ~= nil then
        table.insert(waiters, current)
        return coroutine.yield()
    end
    net_handling.pending_requests[flag] = { current }
    request_flag(flag)
    return coroutine.yield()
end

local function request_flag_slow(flag, ent)
    net.send_flags("1" .. ent .. " " .. flag)
end

local cached_wand_biomes_raw = nil
local cached_wand_biomes = {}

local function get_personal_wand_biomes()
    local raw = ctx.proxy_opt.per_player_wand_biomes or ""
    if raw ~= cached_wand_biomes_raw then
        cached_wand_biomes_raw = raw
        cached_wand_biomes = {}
        for id in string.gmatch(raw, "[^,%s]+") do
            cached_wand_biomes[string.upper(id)] = true
        end
    end
    return cached_wand_biomes
end

function module.is_personal_wand_biome(x, y)
    if x == nil or y == nil then
        return false
    end
    local biome = BiomeMapGetName(x, y) or ""
    if string.sub(biome, 1, 7) == "$biome_" then
        biome = string.sub(biome, 8)
    end
    return get_personal_wand_biomes()[string.upper(biome)] == true
end

function module.make_personal_wand(ent)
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
end

function module.on_new_entity(arr)
    for _, ent in ipairs(arr) do
        if
            not EntityHasTag(ent, "ew_des")
            and not EntityHasTag(ent, "ew_no_enemy_sync")
            and EntityGetRootEntity(ent) == ent
            and not EntityHasTag(ent, "polymorphed_player")
            and not EntityHasTag(ent, "ew_peer")
        then
            local f = EntityGetFilename(ent)
            local seed = EntityGetFirstComponentIncludingDisabled(ent, "PositionSeedComponent")
            local x, y = EntityGetTransform(ent)
            local lx, ly = math.floor(x / 64), math.floor(y / 64)
            if EntityHasTag(ent, "ew_unique") then
                local flag = f .. ":" .. math.floor(x / 512) .. ":" .. math.floor(y / 512)
                ewext.notrack(ent)
                request_flag_slow(flag, ent)
            elseif
                (
                    f == "data/entities/props/physics_fungus.xml"
                    and (lx == -29 or lx == -28 or lx == -27)
                    and (ly == -20 or ly == -19)
                )
                or (f == "data/entities/props/physics_fungus_big.xml" and lx == -29 and ly == -20)
                or (f == "data/entities/props/physics_fungus_small.xml" and lx == -27 and ly == -19)
                or (f == "data/entities/items/pickup/evil_eye.xml" and lx == -39 and ly == -4)
            then
                local flag = f .. ":" .. lx .. ":" .. ly
                ewext.notrack(ent)
                request_flag_slow(flag, ent)
            elseif
                seed ~= nil
                and string.sub(f, 1, 46) ~= "data/entities/items/wands/wand_good/wand_good_"
            then
                local sx = ComponentGetValue2(seed, "pos_x")
                local sy = ComponentGetValue2(seed, "pos_y")
                if sx ~= 0 or sy ~= 0 then
                    if
                        ctx.proxy_opt.per_player_wands
                        and EntityHasTag(ent, "wand")
                        and EntityGetFirstComponentIncludingDisabled(ent, "ItemCostComponent") == nil
                        and module.is_personal_wand_biome(x, y)
                    then
                        module.make_personal_wand(ent)
                    else
                        local flag = f .. ":" .. sx .. ":" .. sy
                        ewext.notrack(ent)
                        request_flag_slow(flag, ent)
                    end
                end
            end
        end
    end
end

local function request_moon_flag_slow(x, y, dark)
    local flag = "ew_moon_spawn" .. ":" .. math.floor(x / 512) .. ":" .. math.floor(y / 512)
    local b = "0"
    if dark then
        b = "1"
    end
    net.send_flags("2" .. math.floor(x) .. " " .. math.floor(y) .. " " .. b .. " " .. flag)
end

util.add_cross_call("ew_moon_spawn", function(x, y, dark)
    request_moon_flag_slow(x, y, dark)
end)

return module

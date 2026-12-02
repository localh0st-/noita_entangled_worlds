local nxml = dofile_once("mods/quant.ew/files/lib/nxml.lua")
local uniq_flags = dofile_once("mods/quant.ew/files/system/uniq_flags/uniq_flags.lua")

local rpc = net.new_rpc_namespace()

local module = {}

util.copy_file_content("mods/quant.ew/files/system/wang_hooks/wang_scripts.csv", "data/scripts/wang_scripts.csv")

module.files_with_spawnhooks = {}

local files = ModTextFileGetContent("mods/quant.ew/files/system/wang_hooks/files_with_spawnhooks.txt")
if string.sub(files, -1, -1) ~= "\n" then
    files = files .. "\n"
end
for line in string.gmatch(files, "(.-)\n") do
    -- print("Interned", line)
    table.insert(module.files_with_spawnhooks, line)
end

local function detour_name(orig_fn_name)
    return "ew_detour_" .. orig_fn_name
end

local function generate_detour_fn(orig_fn_name)
    local detour_fn_name = detour_name(orig_fn_name)

    local detour_fn = "\n"
        .. "function "
        .. detour_fn_name
        .. [[(x, y, w, h, is_open_path)
    CrossCall("ew_wang_detour", EW_CURRENT_FILE, "]]
        .. orig_fn_name
        .. [[", x, y, w, h, is_open_path)
    end]]

    return detour_fn
end

local function generate_dummy_detour_fn(orig_fn_name)
    local detour_fn_name = detour_name(orig_fn_name)

    local detour_fn = "\n"
        .. "function "
        .. detour_fn_name
        .. "(x, y, w, h, is_open_path)"
        .. orig_fn_name
        .. [[(x, y, w, h, is_open_path)
    end]]

    return detour_fn
end

local allow_patching = {
    spawn_all_shopitems = { "data/scripts/biomes/mountain/mountain_hall.lua" },
    spawn_shopitem = {},
    spawn_statue = {},
    spawn_crate = {},
    spawn_brimstone = {},
    -- That one in lava lake.
    spawn_corpse = {},
    spawn_boss_limbs_trigger = {},
    spawn_spirit_spawner = {},
    spawn_dragonspot = {},
    spawn_gate = {},
    spawn_essence = {},
    spawn_friend = {},
    spawn_killer = {},
    spawn_hanging_prop = {},
    spawn_worm_deflector = {},
    spawn_potion_mimic_empty = {},
    spawn_potion_mimic = {},
    spawn_fish_many = {},
    spawn_book_barren = {},
    spawn_potion_beer = {},
    spawn_potion_milk = {},
    spawn_scorpion = {},
    --spawn_puzzle_potion_mimics = {},
    spawn_boss = {},
    spawn_book = {},
    spawn_secret = { "data/scripts/biomes/mountain_tree.lua" },
    spawn_fruit = {},
    spawn_specialshop = {},
    spawn_rock1 = {},
    spawn_rock2 = {},
    spawn_prize = {},
    spawn_physics_fungus = {},
    spawn_physics_acid_fungus = {},
    --spawn_chest = {},
    spawn_bbqbox = {},
    spawn_trapwand = {},
    spawn_turret = {},
    spawn_fungi = {},
    spawn_robots = {},
    spawn_nest = {},
    spawn_mouth = {},
    spawn_fungitrap = {},
    spawn_bunker = {},
    spawn_bunker2 = {},
    spawn_statue_hand = {},
    spawn_burning_barrel = {},
    spawn_electricity_trap = {},
    spawn_fish = {},
    --spawn_stones = {},
    --spawn_skulls = {},
    spawn_scavenger_party = {},
    load_furniture = {},
    load_furniture_bunk = {},
    spawn_bigfish = {},
    spawn_cook = {},
    spawn_ghost_crystal = {},
    spawn_rainbow_card = {},
    spawn_reward_wands = {},
    spawn_scavengers = {},
    spawn_small_animals = {},
    spawn_swing_puzzle_box = {},
    spawn_vasta_or_vihta = {},
    spawn_wheel = {},
    spawn_wheel_small = {},
    spawn_wheel_tiny = {},
    spawn_large_enemies = {},
    spawn_rubble = {},
    spawn_bones = {},
    spawn_barricade = {},
    spawn_rock = {},
    spawn_scorpions = {},
    --spawn_lamp = {},
    --spawn_lamp2 = {},
    --spawn_lamp_long = {},
}

local current_file

local function patch_fn(color, orig_fn_name)
    -- print(color, orig_fn_name)
    -- Seems like init is special and doesn't work with this detour approach.
    if orig_fn_name == "init" then
        return nil
    end

    if allow_patching[orig_fn_name] == nil or table.contains(allow_patching[orig_fn_name], current_file) then
        return nil
    end

    local detour_fn_name = detour_name(orig_fn_name)
    local detour_fn = generate_detour_fn(orig_fn_name)

    local new_fn_call = "RegisterSpawnFunction( " .. color .. ', "' .. detour_fn_name .. '" )'
    local repl = new_fn_call .. "\n" .. detour_fn
    -- print(repl)
    return repl
end

local wang_scripts = ModTextFileGetContent("data/scripts/wang_scripts.csv")

local function patch_file(filename)
    --print("Patching", filename)
    local content = ModTextFileGetContent(filename)
    if string.sub(content, 1, 3) == "\239\187\191" then
        content = string.sub(content, 4)
    end
    current_file = filename
    -- Match RegisterSpawnFunction with arbitrary whitespace and either quote style.
    content = string.gsub(content, 'RegisterSpawnFunction%(%s*(.-)%s*,%s*["\'](.-)["\']%s*%)', patch_fn)
    -- Set EW_CURRENT_FILE once for the outermost biome script so nested dofile()s
    -- (e.g. biome_scripts.lua, temples_common.lua) cannot clobber it.
    content = "EW_CURRENT_FILE = EW_CURRENT_FILE or " .. string.format("%q", filename) .. "\n" .. content
    -- .. "dofile_once('mods/quant.ew/files/system/wang_hooks/synced_pixel_scenes.lua')\n"

    for val in string.gmatch(wang_scripts, "ew_detour_(.-),") do
        -- print("Generating detour fn for", val)
        content = content .. generate_detour_fn(val)
    end

    -- content = content .. generate_detour_fn("spawn_small_enemies")
    -- content = content .. generate_detour_fn("spawn_big_enemies")
    -- content = content .. generate_detour_fn("spawn_items")

    ModTextFileSetContent(filename, content)
end

local function patch_file_dummy_detour(filename)
    local content = ModTextFileGetContent(filename)

    for val in string.gmatch(wang_scripts, "ew_detour_(.-),") do
        content = content .. generate_dummy_detour_fn(val)
    end

    ModTextFileSetContent(filename, content)
end

function module.on_late_init()
    -- Get list of all files to hook into
    print("Entangled: discovering biome scripts. Expect some error messages from nxml.")
    local already_found = {}
    local ignore = {
        ["data/scripts/biomes/moon_room.lua"] = true,
        ["data/scripts/biomes/watercave.lua"] = true,
        ["data/scripts/biomes/tower_end.lua"] = true,
    }
    local biomes_to_load = nxml.parse_file("data/biome/_biomes_all.xml")
    for biome in biomes_to_load:each_of("Biome") do
        local biome_filename = biome.attr.biome_filename
        if biome_filename == nil then
            goto continue
        end
        local ok, biome_file = pcall(nxml.parse_file, biome_filename)
        if not ok then
            print("Failed to parse file: " .. biome_filename)
            goto continue
        end
        for topology in biome_file:each_of("Topology") do
            local script = topology.attr.lua_script
            if script ~= nil and not already_found[script] and not ignore[script] then
                -- print("Discovered script", script)
                already_found[script] = true
                table.insert(module.files_with_spawnhooks, script)
            end
        end
        ::continue::
    end
    print("Complete")

    for _, filename in ipairs(module.files_with_spawnhooks) do
        if string.sub(filename, 1, 1) ~= "#" then
            patch_file(filename)
        elseif filename ~= "#" then
            patch_file_dummy_detour(string.sub(filename, 2, -1))
        end
    end
end

-- Runs a wang spawn fn if it wasn't called for these coordinates yet.
local function run_spawn_fn(file, fn, x, y, w, h, is_open_path)
    local is_open_str = "false"
    if is_open_path then
        is_open_str = "true"
    end
    local w_str = w ~= nil and tostring(w) or "nil"
    local h_str = h ~= nil and tostring(h) or "nil"

    local sync_scenes = ""
    if fn == "spawn_all_shopitems" or fn == "spawn_specialshop" then
        sync_scenes = "dofile_once('mods/quant.ew/files/system/wang_hooks/synced_pixel_scenes.lua')\n"
    end

    util.run_in_new_context(
        "function RegisterSpawnFunction(...) end\n"
            .. "dofile_once('"
            .. file
            .. "')\n"
            .. sync_scenes
            -- .. "print("..x..","..y..","..w_str..","..h_str..",'"..is_open_str.."')\n"
            .. fn
            .. "("
            .. x
            .. ","
            .. y
            .. ","
            .. w_str
            .. ","
            .. h_str
            .. ","
            .. is_open_str
            .. ")\n"
    )
end

local PERSONAL_WAND_SPAWN_FNS = {
    spawn_wands = true,
    spawn_trapwand = true,
}

local discovered_personal_wands = {}
local pending_personal_wands = {}
local PERSONAL_WAND_SPAWN_RADIUS_SQ = 360 * 360

local function is_personal_wand_spawn(fn, x, y)
    return ctx.proxy_opt.per_player_wands
        and PERSONAL_WAND_SPAWN_FNS[fn] == true
        and uniq_flags.is_personal_wand_biome(x, y)
end

local function personal_wand_key(fn, x, y)
    return fn .. "_" .. tostring(x) .. "_" .. tostring(y)
end

local function queue_personal_wand(file, fn, x, y, w, h, is_open_path)
    local key = personal_wand_key(fn, x, y)
    local entry = {
        file = file,
        fn = fn,
        x = x,
        y = y,
        w = w,
        h = h,
        is_open_path = is_open_path == true,
    }
    discovered_personal_wands[key] = entry
    if not GameHasFlagRun("ew_pwand_" .. key) then
        pending_personal_wands[key] = entry
    end
end

local function spawn_personal_wand_local(entry)
    local max_before = EntitiesGetMaxID()
    run_spawn_fn(entry.file, entry.fn, entry.x, entry.y, entry.w, entry.h, entry.is_open_path)
    local max_after = EntitiesGetMaxID()
    local spawned_any = false
    for ent = max_before + 1, max_after do
        if EntityGetIsAlive(ent) then
            spawned_any = true
            if
                EntityGetRootEntity(ent) == ent
                and EntityHasTag(ent, "wand")
                and EntityGetFirstComponentIncludingDisabled(ent, "ItemCostComponent") == nil
            then
                uniq_flags.make_personal_wand(ent)
            end
        end
    end
    return spawned_any
end

rpc.opts_reliable()
rpc.opts_everywhere()
function rpc.register_personal_wand(file, fn, x, y, w, h, is_open_path)
    if ctx.proxy_opt.per_player_wands then
        queue_personal_wand(file, fn, x, y, w, h, is_open_path)
    end
end

rpc.opts_reliable()
function rpc.sync_personal_wands(entries)
    if not ctx.proxy_opt.per_player_wands or entries == nil then
        return
    end
    for _, entry in ipairs(entries) do
        queue_personal_wand(entry.file, entry.fn, entry.x, entry.y, entry.w, entry.h, entry.is_open_path)
    end
end

function module.on_client_spawned(peer_id)
    if not ctx.proxy_opt.per_player_wands then
        return
    end
    if not ctx.is_host and peer_id ~= ctx.host_id then
        return
    end
    local entries = {}
    for _, entry in pairs(discovered_personal_wands) do
        table.insert(entries, entry)
    end
    if #entries > 0 then
        rpc.sync_personal_wands(entries)
    end
end

function module.on_world_update()
    if GameGetFrameNum() % 10 ~= 0 or next(pending_personal_wands) == nil then
        return
    end
    if
        not ctx.proxy_opt.per_player_wands
        or (ctx.spectating_over_peer_id ~= nil and ctx.spectating_over_peer_id ~= ctx.my_id)
    then
        return
    end
    local my_ent = ctx.my_player and ctx.my_player.entity
    if my_ent == nil or not EntityGetIsAlive(my_ent) or EntityHasTag(my_ent, "ew_notplayer") then
        return
    end
    local px, py = EntityGetTransform(my_ent)
    if px == nil or py == nil then
        return
    end
    local to_spawn = nil
    for key, entry in pairs(pending_personal_wands) do
        if GameHasFlagRun("ew_pwand_" .. key) then
            pending_personal_wands[key] = nil
        else
            local dx = px - entry.x
            local dy = py - entry.y
            if
                dx * dx + dy * dy <= PERSONAL_WAND_SPAWN_RADIUS_SQ
                and DoesWorldExistAt(entry.x - 16, entry.y - 32, entry.x + 16, entry.y + 64)
            then
                to_spawn = to_spawn or {}
                to_spawn[key] = entry
            end
        end
    end
    if to_spawn ~= nil then
        for key, entry in pairs(to_spawn) do
            local flag = "ew_pwand_" .. key
            if GameHasFlagRun(flag) then
                pending_personal_wands[key] = nil
            elseif spawn_personal_wand_local(entry) then
                pending_personal_wands[key] = nil
                GameAddFlagRun(flag)
            end
        end
    end
end

local function run_spawn_fn_if_uniq(file, fn, x, y, w, h, is_open_path)
    -- Check if we have been called already.
    -- file shouldn't be significant, as (fn, x, y) seem to be always unique
    async(function()
        local flag = "wspwn_" .. fn .. "_" .. x .. "_" .. y
        if uniq_flags.request_flag(flag) then
            if is_personal_wand_spawn(fn, x, y) then
                rpc.register_personal_wand(file, fn, x, y, w, h, is_open_path)
                return
            end
            -- Wait briefly for the terrain around the spawn point to finish
            -- streaming in so shop shelves (LoadPixelScene), spells/wands,
            -- worm crystals, and tall Holy Mountain statues do not land in an
            -- unloaded void.
            local is_shop = fn == "spawn_all_shopitems" or fn == "spawn_specialshop"
            local is_tall_prop = fn == "spawn_statue" or fn == "spawn_worm_deflector"
            local lx = is_shop and (x - 64) or (is_tall_prop and (x - 32) or (x - 16))
            local ty = is_shop and (y - 128) or (y - 32)
            local rx = is_shop and (x + 384) or (is_tall_prop and (x + 32) or (x + 16))
            local by = is_tall_prop and (y + 96) or (y + 64)
            local max_tries = is_shop and 120 or 60
            local tries = 0
            while tries < max_tries and not DoesWorldExistAt(lx, ty, rx, by) do
                wait(1)
                tries = tries + 1
            end
            run_spawn_fn(file, fn, x, y, w, h, is_open_path)
        end
    end)
end

util.add_cross_call("ew_wang_detour", function(file, fn, x, y, w, h, is_open_path)
    run_spawn_fn_if_uniq(file, fn, x, y, w, h, is_open_path)

    -- Make so that whatever items get spawned won't be free because they count as "stolen".
    if fn == "spawn_all_shopitems" then
        EntityLoad("data/entities/buildings/shop_hitbox.xml", x, y)
    end
end)

rpc.opts_reliable()
function rpc.sync_pixel_scene(
    materials_filename,
    colors_filename,
    x,
    y,
    background_file,
    skip_biome_checks,
    skip_edge_textures
)
    async(function()
        local tries = 0
        while tries < 180 and not DoesWorldExistAt(x - 16, y - 16, x + 64, y + 64) do
            wait(1)
            tries = tries + 1
        end
        LoadPixelScene(
            materials_filename,
            colors_filename,
            x,
            y,
            background_file,
            skip_biome_checks,
            skip_edge_textures
        )
    end)
end

util.add_cross_call("ew_sync_pixel_scene", rpc.sync_pixel_scene)

return module

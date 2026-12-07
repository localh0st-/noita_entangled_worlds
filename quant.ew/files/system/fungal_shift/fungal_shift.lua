local rpc = net.new_rpc_namespace()

local module = {}

ModLuaFileAppend(
    "data/scripts/magic/fungal_shift.lua",
    "mods/quant.ew/files/system/fungal_shift/append/fungal_shift.lua"
)

local log_messages = {
    "$log_reality_mutation_00",
    "$log_reality_mutation_01",
    "$log_reality_mutation_02",
    "$log_reality_mutation_03",
    "$log_reality_mutation_04",
    "$log_reality_mutation_05",
}

local function get_shifted_from_set()
    local shifted = {}
    local world = GameGetWorldStateEntity()
    if world == nil or world == 0 then
        return shifted
    end
    local com = EntityGetFirstComponentIncludingDisabled(world, "WorldStateComponent")
    if com == nil then
        return shifted
    end
    local changed = ComponentGetValue2(com, "changed_materials")
    if changed ~= nil then
        for i = 1, #changed, 2 do
            if changed[i] ~= nil then
                shifted[changed[i]] = true
            end
        end
    end
    return shifted
end

local function material_display_name(mat_id, shifted_set)
    if mat_id == nil then
        return "?"
    end
    local raw = CellFactory_GetName(mat_id)
    local already_shifted = raw ~= nil and shifted_set ~= nil and shifted_set[raw] == true
    if not already_shifted and CellFactory_GetUIName ~= nil then
        local ui_name = CellFactory_GetUIName(mat_id)
        if ui_name ~= nil and ui_name ~= "" then
            local translated = GameTextGetTranslatedOrNot(ui_name)
            if translated ~= nil and translated ~= "" and string.sub(translated, 1, 1) ~= "$" then
                return translated
            end
        end
    end
    if raw ~= nil and raw ~= "" then
        local key = "$mat_" .. raw
        local translated = GameTextGetTranslatedOrNot(key)
        if translated ~= nil and translated ~= "" and translated ~= key and string.sub(translated, 1, 1) ~= "$" then
            return translated
        end
        return string.gsub(raw, "_", " ")
    end
    return tostring(mat_id)
end

local function format_conversions(convs)
    if convs == nil or #convs == 0 then
        return ""
    end
    local shifted_set = nil
    local from_names = {}
    local from_seen = {}
    local to_name = nil
    for _, conv in ipairs(convs) do
        local fn = conv[3]
        if fn == nil or fn == "" then
            if shifted_set == nil then
                shifted_set = get_shifted_from_set()
            end
            fn = material_display_name(conv[1], shifted_set)
        end
        if not from_seen[fn] then
            from_seen[fn] = true
            from_names[#from_names + 1] = fn
        end
        if to_name == nil then
            local tn = conv[4]
            if tn == nil or tn == "" then
                if shifted_set == nil then
                    shifted_set = get_shifted_from_set()
                end
                tn = material_display_name(conv[2], shifted_set)
            end
            to_name = tn
        end
    end
    local from_str
    if #from_names > 3 then
        from_str = from_names[1] .. ", " .. from_names[2] .. " (+" .. tostring(#from_names - 2) .. ")"
    else
        from_str = table.concat(from_names, ", ")
    end
    return from_str .. " -> " .. tostring(to_name or "?")
end

local function format_flat_pairs(mats, start_idx)
    local shifted_set = get_shifted_from_set()
    local parts = {}
    local seen = {}
    for i = start_idx, #mats, 2 do
        local pair = material_display_name(mats[i], shifted_set)
            .. " -> "
            .. material_display_name(mats[i + 1], shifted_set)
        if not seen[pair] then
            seen[pair] = true
            parts[#parts + 1] = pair
        end
    end
    if #parts > 4 then
        return parts[1] .. ", " .. parts[2] .. ", " .. parts[3] .. " (+" .. tostring(#parts - 3) .. ")"
    end
    return table.concat(parts, ", ")
end

local function show_shift_banner(who, iter, shift_summary, from_material_name, is_self)
    local log_msg = ""
    if shift_summary ~= "" then
        log_msg = shift_summary
        if is_self then
            GamePrint("Fungal Shift #" .. tostring(iter) .. ": " .. shift_summary)
        else
            GamePrint("Fungal Shift #" .. tostring(iter) .. " (" .. who .. "): " .. shift_summary)
        end
    elseif from_material_name ~= "" then
        log_msg = GameTextGet("$logdesc_reality_mutation", from_material_name)
        GamePrint(log_msg)
    end
    local title
    if is_self then
        title = "You shifted reality (#" .. tostring(iter) .. ")"
    else
        title = who .. " shifted reality (#" .. tostring(iter) .. ")"
    end
    GamePrintImportant(
        title,
        log_msg ~= "" and log_msg or random_from_array(log_messages),
        "data/ui_gfx/decorations/3piece_fungal_shift.png"
    )
end

rpc.opts_reliable()
function rpc.fungal_shift(conversions, iter, from_material_name)
    GlobalsSetValue("fungal_shift_iteration", tostring(iter))
    -- Format before ConvertMaterialEverywhere mutates CellFactory_GetUIName(conv[1]) to conv[2]'s name!
    local shift_summary = format_conversions(conversions)
    local entity = ctx.my_player and ctx.my_player.entity
    local x, y
    if entity ~= nil and EntityGetIsAlive(entity) then
        x, y = EntityGetTransform(entity)
    end

    for _, conv in ipairs(conversions) do
        ConvertMaterialEverywhere(conv[1], conv[2])
        if x ~= nil and y ~= nil then
            local mat_name = CellFactory_GetName(conv[1])
            GameCreateParticle(mat_name, x - 10, y - 10, 20, rand(-100, 100), rand(-100, -30), true, true)
            GameCreateParticle(mat_name, x + 10, y - 10, 20, rand(-100, 100), rand(-100, -30), true, true)
        end
    end

    if entity ~= nil and EntityGetIsAlive(entity) and x ~= nil and y ~= nil then
        -- remove tripping effect
        EntityRemoveIngestionStatusEffect(entity, "TRIP")

        -- audio
        GameTriggerMusicFadeOutAndDequeueAll(5.0)
        GameTriggerMusicEvent("music/oneshot/tripping_balls_01", false, x, y)

        -- particle fx
        local eye = EntityLoad("data/entities/particles/treble_eye.xml", x, y - 10)
        if eye ~= 0 then
            EntityAddChild(entity, eye)
        end

        -- add ui icon
        local add_icon = true
        local children = EntityGetAllChildren(entity)
        if children ~= nil then
            for _, it in ipairs(children) do
                if EntityGetName(it) == "fungal_shift_ui_icon" then
                    add_icon = false
                    break
                end
            end
        end

        if add_icon then
            local icon_entity = EntityCreateNew("fungal_shift_ui_icon")
            EntityAddComponent(icon_entity, "UIIconComponent", {
                name = "$status_reality_mutation",
                description = "$statusdesc_reality_mutation",
                icon_sprite_file = "data/ui_gfx/status_indicators/fungal_shift.png",
            })
            EntityAddChild(entity, icon_entity)
        end
    end

    -- log + banner with exact material conversion
    local who = (ctx.rpc_player_data and ctx.rpc_player_data.name) or "A teammate"
    show_shift_banner(who, iter, shift_summary, from_material_name, false)
    local frame = GameGetFrameNum()
    GlobalsSetValue("fungal_shift_last_frame", tostring(frame))
end

local conversions = {}

util.add_cross_call("ew_fungal_shift_conversion", function(from_mat, to_mat)
    local shifted_set = get_shifted_from_set()
    local from_name = material_display_name(from_mat, shifted_set)
    local to_name = material_display_name(to_mat, shifted_set)
    table.insert(conversions, { from_mat, to_mat, from_name, to_name })
end)

util.add_cross_call("ew_fungal_shift", function(iter, from_material_name)
    local shift_summary = format_conversions(conversions)
    local who = (ctx.my_player and ctx.my_player.name) or "You"
    show_shift_banner(who, iter, shift_summary, from_material_name, true)
    rpc.fungal_shift(conversions, iter, from_material_name)
    conversions = {}
end)

local last_fungals

rpc.opts_reliable()
function rpc.give_fungals(changed_materials, immediate, host_iter)
    if host_iter ~= nil then
        local cur_iter = tonumber(GlobalsGetValue("fungal_shift_iteration", "0")) or 0
        if host_iter > cur_iter then
            GlobalsSetValue("fungal_shift_iteration", tostring(host_iter))
        end
    end
    local world = GameGetWorldStateEntity()
    if world == nil or world == 0 then
        return
    end
    local com = EntityGetFirstComponentIncludingDisabled(world, "WorldStateComponent")
    if com == nil then
        return
    end
    local my_changed_materials = ComponentGetValue2(com, "changed_materials")
    local n = my_changed_materials ~= nil and #my_changed_materials or 0
    if #changed_materials > n then
        if immediate or (last_fungals ~= nil and #last_fungals == #changed_materials) then
            -- Format before ConvertMaterialEverywhere mutates CellFactory_GetUIName!
            local summary = format_flat_pairs(changed_materials, n + 1)
            for i = n + 1, #changed_materials, 2 do
                ConvertMaterialEverywhere(changed_materials[i], changed_materials[i + 1])
            end
            if summary ~= "" then
                GamePrint("Synced fungal shifts: " .. summary)
            end
            last_fungals = nil
        else
            last_fungals = changed_materials
        end
    end
end

local function broadcast_changed_materials(immediate)
    if ctx.my_id ~= ctx.host_id then
        return
    end
    local world = GameGetWorldStateEntity()
    local com = EntityGetFirstComponentIncludingDisabled(world, "WorldStateComponent")
    if com == nil then
        return
    end
    local changed_materials = ComponentGetValue2(com, "changed_materials")
    local host_iter = tonumber(GlobalsGetValue("fungal_shift_iteration", "0")) or 0
    if changed_materials ~= nil and #changed_materials > 0 then
        local mats = {}
        for _, mat in ipairs(changed_materials) do
            table.insert(mats, CellFactory_GetType(mat))
        end
        rpc.give_fungals(mats, immediate, host_iter)
    elseif host_iter > 0 then
        rpc.give_fungals({}, immediate, host_iter)
    end
end

function module.on_client_spawned()
    broadcast_changed_materials(true)
end

function module.on_world_update()
    if ctx.my_id == ctx.host_id and GameGetFrameNum() % 600 == 34 then
        broadcast_changed_materials(false)
    end
end

return module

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

local function material_display_name(mat_id)
    if mat_id == nil then
        return "?"
    end
    local ui_name = CellFactory_GetUIName(mat_id)
    if ui_name ~= nil and ui_name ~= "" then
        local translated = GameTextGetTranslatedOrNot(ui_name)
        if translated ~= nil and translated ~= "" then
            return translated
        end
    end
    local raw = CellFactory_GetName(mat_id)
    if raw ~= nil and raw ~= "" then
        return string.gsub(raw, "_", " ")
    end
    return tostring(mat_id)
end

local function format_conversions(convs)
    if convs == nil or #convs == 0 then
        return ""
    end
    local from_names = {}
    local from_seen = {}
    local to_name = nil
    for _, conv in ipairs(convs) do
        local fn = material_display_name(conv[1])
        if not from_seen[fn] then
            from_seen[fn] = true
            from_names[#from_names + 1] = fn
        end
        if to_name == nil then
            to_name = material_display_name(conv[2])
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
    local parts = {}
    local seen = {}
    for i = start_idx, #mats, 2 do
        local pair = material_display_name(mats[i]) .. " -> " .. material_display_name(mats[i + 1])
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

rpc.opts_reliable()
function rpc.fungal_shift(conversions, iter, from_material_name)
    GlobalsSetValue("fungal_shift_iteration", tostring(iter))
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
    local shift_summary = format_conversions(conversions)
    local who = (ctx.rpc_player_data and ctx.rpc_player_data.name) or "A teammate"
    local log_msg = ""
    if shift_summary ~= "" then
        log_msg = shift_summary
        GamePrint("Fungal Shift #" .. tostring(iter) .. " (" .. who .. "): " .. shift_summary)
    elseif from_material_name ~= "" then
        log_msg = GameTextGet("$logdesc_reality_mutation", from_material_name)
        GamePrint(log_msg)
    end
    GamePrintImportant(
        who .. " shifted reality (#" .. tostring(iter) .. ")",
        log_msg ~= "" and log_msg or random_from_array(log_messages),
        "data/ui_gfx/decorations/3piece_fungal_shift.png"
    )
    local frame = GameGetFrameNum()
    GlobalsSetValue("fungal_shift_last_frame", tostring(frame))
end

local conversions = {}

util.add_cross_call("ew_fungal_shift_conversion", function(from_mat, to_mat)
    table.insert(conversions, { from_mat, to_mat })
end)

util.add_cross_call("ew_fungal_shift", function(iter, from_material_name)
    local shift_summary = format_conversions(conversions)
    if shift_summary ~= "" then
        GamePrint("Fungal Shift #" .. tostring(iter) .. ": " .. shift_summary)
    end
    rpc.fungal_shift(conversions, iter, from_material_name)
    conversions = {}
end)

local last_fungals

rpc.opts_reliable()
function rpc.give_fungals(changed_materials, immediate)
    local world = GameGetWorldStateEntity()
    local com = EntityGetFirstComponentIncludingDisabled(world, "WorldStateComponent")
    local my_changed_materials = ComponentGetValue2(com, "changed_materials")
    local n = my_changed_materials ~= nil and #my_changed_materials or 0
    if #changed_materials > n then
        if immediate or (last_fungals ~= nil and #last_fungals == #changed_materials) then
            for i = n + 1, #changed_materials, 2 do
                ConvertMaterialEverywhere(changed_materials[i], changed_materials[i + 1])
            end
            local summary = format_flat_pairs(changed_materials, n + 1)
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
    if changed_materials ~= nil and #changed_materials > 0 then
        local mats = {}
        for _, mat in ipairs(changed_materials) do
            table.insert(mats, CellFactory_GetType(mat))
        end
        rpc.give_fungals(mats, immediate)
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

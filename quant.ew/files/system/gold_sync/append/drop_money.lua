local util = dofile_once("mods/quant.ew/files/resource/util_min.lua")

local ew_in_gold_drop = false

local function ew_run_with_gold_capture(fn, ...)
    if ew_in_gold_drop then
        return fn(...)
    end
    ew_in_gold_drop = true
    local orig_load = EntityLoad
    local orig_load_cb = EntityLoadCameraBound

    EntityLoad = function(filename, x, y)
        local id = orig_load(filename, x, y)
        if id ~= nil and id ~= 0 and EntityHasTag(id, "gold_nugget") then
            CrossCall("ew_gold_nugget_spawned", id)
        end
        return id
    end
    EntityLoadCameraBound = function(filename, x, y)
        local id = orig_load_cb(filename, x, y)
        if id ~= nil and id ~= 0 and EntityHasTag(id, "gold_nugget") then
            CrossCall("ew_gold_nugget_spawned", id)
        end
        return id
    end

    local ok, res = pcall(fn, ...)
    EntityLoad = orig_load
    EntityLoadCameraBound = orig_load_cb
    ew_in_gold_drop = false
    if not ok then
        error(res)
    end
    return res
end

if type(do_money_drop) == "function" then
    local old_do_money_drop = do_money_drop
    function do_money_drop(...)
        local ent = GetUpdatedEntityID()
        if ent ~= nil and ent ~= 0 and not util.do_i_own(ent) then
            return
        end
        return ew_run_with_gold_capture(old_do_money_drop, ...)
    end
end

if type(death) == "function" then
    local old_death = death
    function death(damage_type_bit_field, damage_message, entity_thats_responsible, drop_items)
        local ent = GetUpdatedEntityID()
        if ent ~= nil and ent ~= 0 and not util.do_i_own(ent) then
            return
        end
        return ew_run_with_gold_capture(
            old_death,
            damage_type_bit_field,
            damage_message,
            entity_thats_responsible,
            drop_items
        )
    end
end

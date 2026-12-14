local old = on_open
function on_open(entity_item)
    local gid
    for _, v in ipairs(EntityGetComponent(entity_item, "VariableStorageComponent") or {}) do
        if ComponentGetValue2(v, "name") == "ew_gid_lid" then
            gid = v
            break
        end
    end
    if gid ~= nil then
        local rand_x, rand_y = -1, -1
        local x, y = EntityGetTransform(entity_item)
        local position_comp = EntityGetFirstComponent(entity_item, "PositionSeedComponent")
        if position_comp ~= nil then
            rand_x = tonumber(ComponentGetValue(position_comp, "pos_x"))
            rand_y = tonumber(ComponentGetValue(position_comp, "pos_y"))
        end
        local is_mine = false
        if ComponentGetValue2(gid, "value_bool") then
            is_mine = true
        end
        gid = ComponentGetValue2(gid, "value_string")
        CrossCall("ew_chest_opened", x, y, rand_x, rand_y, EntityGetFilename(entity_item), gid, is_mine)
    else
        old(entity_item)
        EntityKill(entity_item)
    end
end

local function mark_personal_chest_drops(max_before, max_after)
    for ent = max_before + 1, max_after do
        if EntityGetIsAlive(ent) and EntityGetRootEntity(ent) == ent then
            local is_wand = EntityHasTag(ent, "wand")
            local is_spell = EntityHasTag(ent, "card_action")
            local is_pickup_item = false
            if
                not is_wand
                and not is_spell
                and not EntityHasTag(ent, "gold_nugget")
                and not EntityHasTag(ent, "chest")
                and not EntityHasTag(ent, "heart")
            then
                local item_comp = EntityGetFirstComponentIncludingDisabled(ent, "ItemComponent")
                if
                    item_comp ~= nil
                    and ComponentGetValue2(item_comp, "is_pickable") == true
                    and ComponentGetValue2(item_comp, "auto_pickup") ~= true
                then
                    local fname = EntityGetFilename(ent) or ""
                    if
                        not string.find(fname, "heart", 1, true)
                        and not string.find(fname, "spell_refresh", 1, true)
                        and not string.find(fname, "chest", 1, true)
                    then
                        is_pickup_item = true
                    end
                end
            end
            if is_wand or is_spell or is_pickup_item then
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
        end
    end
end

function init(entity_id)
    if
        ComponentGetValue2(GetUpdatedComponentID(), "call_init_function")
        and ComponentGetValue2(GetUpdatedComponentID(), "execute_on_added")
    then
        local max_before = EntitiesGetMaxID()
        if GlobalsGetValue("ew_shared_gold_drops", "0") == "1" then
            local is_remote = EntityHasTag(entity_id, "ew_remote_chest")
            local orig_load = EntityLoad
            local orig_load_cb = EntityLoadCameraBound
            local function handle_spawn(id)
                if id ~= nil and id ~= 0 and EntityHasTag(id, "gold_nugget") then
                    if is_remote then
                        EntityKill(id)
                    else
                        CrossCall("ew_gold_nugget_spawned", id)
                    end
                end
                return id
            end
            EntityLoad = function(filename, x, y)
                return handle_spawn(orig_load(filename, x, y))
            end
            EntityLoadCameraBound = function(filename, x, y)
                return handle_spawn(orig_load_cb(filename, x, y))
            end
            local ok, err = pcall(old, entity_id)
            EntityLoad = orig_load
            EntityLoadCameraBound = orig_load_cb
            if not ok then
                EntityKill(entity_id)
                error(err)
            end
        else
            old(entity_id)
        end
        pcall(mark_personal_chest_drops, max_before, EntitiesGetMaxID())
        EntityKill(entity_id)
    end
end

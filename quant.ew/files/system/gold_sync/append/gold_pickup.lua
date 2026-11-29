local old_item_pickup = item_pickup

function item_pickup(entity_item, entity_who_picked, item_name)
    local gold_id
    for _, comp in ipairs(EntityGetComponentIncludingDisabled(entity_item, "VariableStorageComponent") or {}) do
        if ComponentGetValue2(comp, "name") == "ew_gold_id" then
            gold_id = ComponentGetValue2(comp, "value_string")
            break
        end
    end

    if gold_id == nil or gold_id == "" then
        old_item_pickup(entity_item, entity_who_picked, item_name)
        return
    end

    if entity_who_picked ~= nil and EntityHasTag(entity_who_picked, "ew_client") then
        return
    end

    if not CrossCall("ew_gold_pickup_begin", gold_id) then
        EntityKill(entity_item)
        return
    end

    local wallet = entity_who_picked ~= nil
        and EntityGetFirstComponentIncludingDisabled(entity_who_picked, "WalletComponent")
        or nil
    local before = wallet ~= nil and ComponentGetValue2(wallet, "money") or nil

    old_item_pickup(entity_item, entity_who_picked, item_name)

    local after = wallet ~= nil and ComponentGetValue2(wallet, "money") or nil
    local earned = (before ~= nil and after ~= nil) and (after - before) or 0
    CrossCall("ew_gold_pickup_done", gold_id, earned)
end

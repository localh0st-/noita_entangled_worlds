function damage_about_to_be_received(damage, x, y, entity_thats_responsible, critical_hit_chance)
    local ent = GetUpdatedEntityID()
    for _, v in ipairs(EntityGetComponentIncludingDisabled(ent, "VariableStorageComponent") or {}) do
        if ComponentGetValue2(v, "name") == "ew_gid_lid" then
            if ComponentGetValue2(v, "value_bool") then
                local dmg = EntityGetFirstComponentIncludingDisabled(ent, "DamageModelComponent")
                if dmg ~= nil then
                    ComponentSetValue2(dmg, "wait_for_kill_flag_on_death", false)
                    ComponentSetValue2(dmg, "physics_objects_damage", true)
                end
                for _, lua in ipairs(EntityGetComponentIncludingDisabled(ent, "LuaComponent", "ew_immortal") or {}) do
                    EntityRemoveComponent(ent, lua)
                end
                return damage, critical_hit_chance
            end
            break
        end
    end
    local dtypes = GetDamageDetails().damage_types
    if dtypes == 524288 or dtypes == 8192 then
        return damage, 0
    elseif damage == 0 then
        return 0, 0
    elseif damage > 0 then
        return 2 ^ -38, 0
    else
        return -2 ^ -38, 0
    end
end

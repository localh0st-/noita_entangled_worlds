-- Attached to enemy/boss entities so the owning peer reports outgoing player damage to noita_proxy.
local function is_player_entity(ent)
    if ent == nil or ent == 0 or not EntityGetIsAlive(ent) then
        return false
    end
    if EntityHasTag(ent, "ew_notplayer") then
        return false
    end
    return EntityHasTag(ent, "player_unit") or EntityHasTag(ent, "ew_peer") or EntityHasTag(ent, "ew_client")
end

local function do_i_own(ent)
    local comps = EntityGetComponentIncludingDisabled(ent, "VariableStorageComponent")
    if comps ~= nil then
        for i = 1, #comps do
            local v = comps[i]
            if ComponentGetValue2(v, "name") == "ew_gid_lid" then
                return ComponentGetValue2(v, "value_bool") == true
            end
        end
    end
    return true
end

function damage_received(damage, message, entity_thats_responsible, is_fatal, projectile_thats_responsible)
    if damage == nil or damage < 1e-4 then
        return
    end
    local target = GetUpdatedEntityID()
    if not do_i_own(target) then
        return
    end
    local attacker = entity_thats_responsible
    if not is_player_entity(attacker) then
        attacker = nil
        if
            projectile_thats_responsible ~= nil
            and projectile_thats_responsible ~= 0
            and EntityGetIsAlive(projectile_thats_responsible)
        then
            local proj = EntityGetFirstComponentIncludingDisabled(projectile_thats_responsible, "ProjectileComponent")
            if proj ~= nil then
                local who = ComponentGetValue2(proj, "mWhoShot")
                if is_player_entity(who) then
                    attacker = who
                end
            end
        end
    end
    if attacker == nil or attacker == target then
        return
    end
    CrossCall("ew_combat_log_dealt", target, damage, message, attacker, is_fatal == true)
end

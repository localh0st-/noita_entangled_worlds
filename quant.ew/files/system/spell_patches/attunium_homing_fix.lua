-- Fix Apotheosis Attunium homing on teammates when a player's projectile
-- lacks the "projectile_player" tag (e.g. remote teammates via np.UseItem or
-- triggered/sub-projectiles), which caused attunium_homing_shoot.lua to fall
-- back to target_tag="prey" (matching players) at monster homing speed (40).
local _ew_orig_attunium_shot = shot

function shot(entity_id)
    if _ew_orig_attunium_shot ~= nil then
        _ew_orig_attunium_shot(entity_id)
    end
    local effect_ent = GetUpdatedEntityID()
    local shooter = effect_ent ~= nil and effect_ent ~= 0 and EntityGetRootEntity(effect_ent) or 0
    local is_player = shooter ~= 0
        and (EntityHasTag(shooter, "player_unit") or EntityHasTag(shooter, "ew_peer"))
        and not EntityHasTag(shooter, "ew_notplayer")
    if is_player then
        local homings = EntityGetComponentIncludingDisabled(entity_id, "HomingComponent")
        if homings ~= nil then
            for _, homing in ipairs(homings) do
                if ComponentGetValue2(homing, "target_tag") == "prey" then
                    ComponentSetValue2(homing, "target_tag", "homing_target")
                    if ComponentGetValue2(homing, "homing_targeting_coeff") == 40 then
                        ComponentSetValue2(homing, "homing_targeting_coeff", 100)
                    end
                end
            end
        end
    end
end

-- Attached to the local player entity to stream personal combat events to noita_proxy.
function damage_received(damage, message, entity_thats_responsible, is_fatal, projectile_thats_responsible)
    if damage ~= nil and math.abs(damage) >= 1e-5 then
        CrossCall(
            "ew_combat_log_damage",
            damage,
            message,
            entity_thats_responsible,
            is_fatal == true,
            projectile_thats_responsible
        )
    end
end

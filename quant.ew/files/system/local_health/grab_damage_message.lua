-- Called on clients when they get damage and records the last real damage source.
function damage_received(damage, message, entity_thats_responsible, is_fatal, projectile_thats_responsible)
    if damage ~= nil and damage > 0 then
        CrossCall("ew_damage_message", damage, message, entity_thats_responsible)
    end
end

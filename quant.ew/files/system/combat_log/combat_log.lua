local module = {}

local LISTENER_SCRIPT = "mods/quant.ew/files/system/combat_log/damage_listener.lua"
local LISTENER_TAG = "ew_combat_log"
local ENEMY_LISTENER_SCRIPT = "mods/quant.ew/files/system/combat_log/enemy_damage_listener.lua"
local ENEMY_LISTENER_TAG = "ew_combat_log_enemy"
local DEALT_FLUSH_INTERVAL = 15

local last_attached_ent = nil
local pending_dealt = {}
local pending_dealt_order = {}

local function sanitize(s)
    if s == nil then
        return ""
    end
    s = tostring(s)
    s = string.gsub(s, "[|\r\n]", " ")
    s = string.gsub(s, "^%s+", "")
    s = string.gsub(s, "%s+$", "")
    return s
end

local function translate_or_clean(raw, prefix_pattern)
    if raw == nil or raw == "" then
        return ""
    end
    local translated = GameTextGetTranslatedOrNot(raw)
    if translated ~= nil and translated ~= "" and string.sub(translated, 1, 1) ~= "$" then
        return sanitize(translated)
    end
    local cleaned = raw
    if prefix_pattern ~= nil then
        cleaned = string.gsub(cleaned, prefix_pattern, "")
    end
    cleaned = string.gsub(cleaned, "^%$", "")
    cleaned = string.gsub(cleaned, "_", " ")
    return sanitize(cleaned)
end

local function basename_clean(path)
    if path == nil or path == "" then
        return ""
    end
    local base = string.match(path, "([^/\\]+)$") or path
    base = string.gsub(base, "%.xml$", "")
    base = string.gsub(base, "_", " ")
    return sanitize(base)
end

local function resolve_entity_label(ent, my_ent)
    if ent == nil or ent == 0 then
        return ""
    end
    if my_ent ~= nil and ent == my_ent then
        return "Self"
    end
    local maybe_player = player_fns.get_player_data_by_local_entity_id(ent)
    if maybe_player ~= nil then
        if maybe_player.peer_id == ctx.my_id then
            return "Self"
        end
        return sanitize((maybe_player.name or "Teammate") .. " (teammate)")
    end
    if not EntityGetIsAlive(ent) then
        return ""
    end
    local raw_name = EntityGetName(ent)
    if raw_name ~= nil and raw_name ~= "" and raw_name ~= "unknown" then
        local translated = translate_or_clean(raw_name, "^%$animal_")
        if translated ~= "" then
            return translated
        end
    end
    return basename_clean(EntityGetFilename(ent))
end

local function biome_name_for_entity(ent)
    if ent == nil or ent == 0 or not EntityGetIsAlive(ent) then
        return ""
    end
    local x, y = EntityGetTransform(ent)
    if x == nil or y == nil then
        return ""
    end
    local raw = BiomeMapGetName(x, y) or ""
    if raw == "" or raw == "_EMPTY_" then
        return ""
    end
    return translate_or_clean(raw, "^%$biome_")
end

local function current_biome_name()
    local ent = ctx.my_player and ctx.my_player.entity
    return biome_name_for_entity(ent)
end

local function current_hp_display()
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
        return 0, 0
    end
    local hp, max_hp = util.get_ent_health(ent)
    return math.max(0, (hp or 0) * 25), math.max(0, (max_hp or 0) * 25)
end

local function my_actor_info()
    local peer_id = ctx.my_id or ""
    local name = (ctx.my_player and ctx.my_player.name) or ""
    return peer_id, name
end

local function send_event(kind, amount_hp, hp_after, max_hp, hits, actor_peer_id, actor_name, biome, cause, source)
    local payload = table.concat({
        sanitize(kind),
        string.format("%.2f", amount_hp or 0),
        string.format("%.2f", hp_after or 0),
        string.format("%.2f", max_hp or 0),
        tostring(hits or 1),
        sanitize(actor_peer_id),
        sanitize(actor_name),
        sanitize(biome),
        sanitize(cause),
        sanitize(source),
    }, "|")
    net.proxy_send("combat_log", payload)
end

local function flush_dealt_key(key)
    local item = pending_dealt[key]
    if item == nil then
        return
    end
    pending_dealt[key] = nil
    send_event(
        "dealt",
        item.amount,
        item.hp_after,
        item.max_hp,
        item.hits,
        item.actor_peer_id,
        item.actor_name,
        item.biome,
        item.cause,
        item.source
    )
end

local function flush_all_dealt()
    if #pending_dealt_order == 0 then
        return
    end
    for i = 1, #pending_dealt_order do
        flush_dealt_key(pending_dealt_order[i])
    end
    pending_dealt = {}
    pending_dealt_order = {}
end

local function ensure_listener(ent)
    if ent == nil or ent == 0 or not EntityGetIsAlive(ent) then
        return
    end
    if EntityHasTag(ent, "ew_notplayer") then
        return
    end
    local existing = EntityGetFirstComponentIncludingDisabled(ent, "LuaComponent", LISTENER_TAG)
    if existing ~= nil then
        last_attached_ent = ent
        return
    end
    EntityAddComponent2(ent, "LuaComponent", {
        _tags = LISTENER_TAG .. ",enabled_in_world,enabled_in_hand,enabled_in_inventory",
        script_damage_received = LISTENER_SCRIPT,
    })
    last_attached_ent = ent
end

local function maybe_attach_enemy_listener(ent)
    if ent == nil or ent == 0 or not EntityGetIsAlive(ent) then
        return
    end
    if
        not (
            EntityHasTag(ent, "enemy")
            or EntityHasTag(ent, "boss")
            or EntityHasTag(ent, "miniboss")
            or EntityHasTag(ent, "homing_target")
        )
    then
        return
    end
    if
        EntityHasTag(ent, "player_unit")
        or EntityHasTag(ent, "ew_peer")
        or EntityHasTag(ent, "ew_client")
        or EntityHasTag(ent, "ew_notplayer")
        or EntityHasTag(ent, "item_physics")
        or EntityHasTag(ent, "prop_physics")
        or EntityHasTag(ent, "card_action")
    then
        return
    end
    if EntityGetFirstComponentIncludingDisabled(ent, "DamageModelComponent") == nil then
        return
    end
    if EntityGetFirstComponentIncludingDisabled(ent, "LuaComponent", ENEMY_LISTENER_TAG) ~= nil then
        return
    end
    EntityAddComponent2(ent, "LuaComponent", {
        _tags = ENEMY_LISTENER_TAG .. ",enabled_in_world",
        script_damage_received = ENEMY_LISTENER_SCRIPT,
    })
end

local function scan_existing_enemies()
    for _, tag in ipairs({ "enemy", "boss", "miniboss" }) do
        local ents = EntityGetWithTag(tag)
        if ents ~= nil then
            for i = 1, #ents do
                maybe_attach_enemy_listener(ents[i])
            end
        end
    end
end

util.add_cross_call(
    "ew_combat_log_damage",
    function(damage, message, entity_thats_responsible, _is_fatal, projectile_thats_responsible)
        local my_ent = ctx.my_player and ctx.my_player.entity
        if my_ent == nil or not EntityGetIsAlive(my_ent) or EntityHasTag(my_ent, "ew_notplayer") then
            return
        end
        if damage == nil or math.abs(damage) < 1e-5 then
            return
        end
        local hp_after, max_hp = current_hp_display()
        local amount_hp = math.abs(damage) * 25
        local kind = damage < 0 and "heal" or "dmg"
        local cause = translate_or_clean(message, "^%$damage_")
        if cause == "" then
            cause = kind == "heal" and "Healing" or "Damage"
        end
        local source = resolve_entity_label(entity_thats_responsible, my_ent)
        if source == "" and projectile_thats_responsible ~= nil and projectile_thats_responsible ~= 0 then
            source = resolve_entity_label(projectile_thats_responsible, my_ent)
        end
        local actor_peer_id, actor_name = my_actor_info()
        send_event(kind, amount_hp, hp_after, max_hp, 1, actor_peer_id, actor_name, current_biome_name(), cause, source)
    end
)

util.add_cross_call("ew_combat_log_dealt", function(target_ent, damage, message, attacker_ent, is_fatal)
    if target_ent == nil or not EntityGetIsAlive(target_ent) then
        return
    end
    if damage == nil or damage < 1e-4 then
        return
    end
    if player_fns.get_player_data_by_local_entity_id(target_ent) ~= nil then
        return
    end
    local attacker_data = player_fns.get_player_data_by_local_entity_id(attacker_ent)
    if attacker_data == nil and ctx.my_player ~= nil and attacker_ent == ctx.my_player.entity then
        attacker_data = ctx.my_player
    end
    if attacker_data == nil then
        return
    end
    local actor_peer_id = attacker_data.peer_id or ctx.my_id or ""
    local actor_name = sanitize(attacker_data.name or "")
    local target_name = resolve_entity_label(target_ent, nil)
    if target_name == "" then
        target_name = "Enemy"
    end
    local cause = translate_or_clean(message, "^%$damage_")
    if cause == "" then
        cause = "Hit"
    end
    local hp, max_hp = util.get_ent_health(target_ent)
    local hp_after = math.max(0, (hp or 0) * 25)
    local max_hp_disp = math.max(0, (max_hp or 0) * 25)
    if is_fatal then
        hp_after = 0
    end
    local biome = biome_name_for_entity(target_ent)
    if biome == "" then
        biome = biome_name_for_entity(attacker_ent)
    end
    if biome == "" then
        biome = current_biome_name()
    end
    local amount_hp = damage * 25
    local key = actor_peer_id .. "|" .. target_name .. "|" .. cause
    local existing = pending_dealt[key]
    if existing ~= nil then
        existing.amount = existing.amount + amount_hp
        existing.hits = existing.hits + 1
        existing.hp_after = hp_after
        if max_hp_disp > 0 then
            existing.max_hp = max_hp_disp
        end
        if biome ~= "" then
            existing.biome = biome
        end
    else
        pending_dealt[key] = {
            amount = amount_hp,
            hp_after = hp_after,
            max_hp = max_hp_disp,
            hits = 1,
            actor_peer_id = actor_peer_id,
            actor_name = actor_name,
            biome = biome,
            cause = cause,
            source = target_name,
        }
        table.insert(pending_dealt_order, key)
    end
    if is_fatal or hp_after <= 0 then
        flush_dealt_key(key)
    end
end)

local function log_death(untranslated_message, source_name)
    flush_all_dealt()
    local _, max_hp = current_hp_display()
    local cause = translate_or_clean(untranslated_message, "^%$damage_")
    if cause == "" then
        cause = "Unknown"
    end
    local actor_peer_id, actor_name = my_actor_info()
    send_event("death", 0, 0, max_hp, 1, actor_peer_id, actor_name, current_biome_name(), cause, sanitize(source_name or ""))
end

local function log_revive(reason)
    local hp_after, max_hp = current_hp_display()
    local actor_peer_id, actor_name = my_actor_info()
    send_event("revive", 0, hp_after, max_hp, 1, actor_peer_id, actor_name, current_biome_name(), sanitize(reason or "Revived"), "")
end

ctx.cap.combat_log = {
    log_death = log_death,
    log_revive = log_revive,
}

function module.on_local_player_spawn(my_player)
    if my_player ~= nil then
        ensure_listener(my_player.entity)
    end
    scan_existing_enemies()
end

function module.on_new_entity(arr)
    for i = 1, #arr do
        maybe_attach_enemy_listener(arr[i])
    end
end

function module.on_world_update()
    local ent = ctx.my_player and ctx.my_player.entity
    if ent ~= nil and ent ~= last_attached_ent then
        ensure_listener(ent)
    end
    local frame = GameGetFrameNum()
    if frame % DEALT_FLUSH_INTERVAL == 0 then
        flush_all_dealt()
    end
    if frame % 120 == 45 then
        scan_existing_enemies()
    end
end

return module

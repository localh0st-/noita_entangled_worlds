local module = {}

local LISTENER_SCRIPT = "mods/quant.ew/files/system/combat_log/damage_listener.lua"
local LISTENER_TAG = "ew_combat_log"

local last_attached_ent = nil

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

local function current_biome_name()
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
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

local function current_hp_display()
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
        return 0, 0
    end
    local hp, max_hp = util.get_ent_health(ent)
    return (hp or 0) * 25, (max_hp or 0) * 25
end

local function send_event(kind, amount_hp, hp_after, max_hp, cause, source)
    local biome = current_biome_name()
    local payload = table.concat({
        sanitize(kind),
        string.format("%.2f", amount_hp or 0),
        string.format("%.2f", hp_after or 0),
        string.format("%.2f", max_hp or 0),
        sanitize(biome),
        sanitize(cause),
        sanitize(source),
    }, "|")
    net.proxy_send("combat_log", payload)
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
        send_event(kind, amount_hp, hp_after, max_hp, cause, source)
    end
)

local function log_death(untranslated_message, source_name)
    local _, max_hp = current_hp_display()
    local cause = translate_or_clean(untranslated_message, "^%$damage_")
    if cause == "" then
        cause = "Unknown"
    end
    send_event("death", 0, 0, max_hp, cause, sanitize(source_name or ""))
end

local function log_revive(reason)
    local hp_after, max_hp = current_hp_display()
    send_event("revive", 0, hp_after, max_hp, sanitize(reason or "Revived"), "")
end

ctx.cap.combat_log = {
    log_death = log_death,
    log_revive = log_revive,
}

function module.on_local_player_spawn(my_player)
    if my_player ~= nil then
        ensure_listener(my_player.entity)
    end
end

function module.on_world_update()
    local ent = ctx.my_player and ctx.my_player.entity
    if ent ~= nil and ent ~= last_attached_ent then
        ensure_listener(ent)
    end
end

return module

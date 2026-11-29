ModLuaFileAppend("data/scripts/items/drop_money.lua", "mods/quant.ew/files/system/gold_sync/append/drop_money.lua")
ModLuaFileAppend("data/scripts/items/gold_pickup.lua", "mods/quant.ew/files/system/gold_sync/append/gold_pickup.lua")

local rpc = net.new_rpc_namespace()
local module = {}

local next_seq = 1
local pending_out = {}
local pending_out_seen = {}

-- gold_id ("<peer>:<seq>") -> entity_id
local active_nuggets = {}
-- gold_id -> true (bounded FIFO so GOLD_IS_FOREVER reloads never re-loot)
local claimed = {}
local claimed_order = {}
local claimed_head = 1
local claimed_tail = 0
-- gold_id -> { earned = number, frame = number } for same-frame race resolution
local local_pickups = {}
-- gold_id -> { data = tuple, expire_frame = number|nil } for far peers
local deferred_spawns = {}
local deferred_count = 0

local SPAWN_DIST_SQ = 550 * 550
local MAX_DEFERRED = 500
local MAX_CLAIMED = 20000
local RACE_TTL_FRAMES = 60 * 10

local function mark_claimed(gold_id)
    if claimed[gold_id] then
        return
    end
    claimed[gold_id] = true
    claimed_tail = claimed_tail + 1
    claimed_order[claimed_tail] = gold_id
    if claimed_tail - claimed_head + 1 > MAX_CLAIMED then
        local oldest = claimed_order[claimed_head]
        claimed_order[claimed_head] = nil
        claimed_head = claimed_head + 1
        if oldest ~= nil then
            claimed[oldest] = nil
        end
    end
end

local function get_var_comp(ent, name)
    for _, comp in ipairs(EntityGetComponentIncludingDisabled(ent, "VariableStorageComponent") or {}) do
        if ComponentGetValue2(comp, "name") == name then
            return comp
        end
    end
    return nil
end

local function set_or_add_int_var(ent, name, val)
    local comp = get_var_comp(ent, name)
    if comp ~= nil then
        ComponentSetValue2(comp, "value_int", val)
    else
        EntityAddComponent2(ent, "VariableStorageComponent", {
            name = name,
            value_int = val,
        })
    end
end

local function spawn_remote_nugget(gold_id, d, rem_lifetime)
    local filename = d[2]
    local x, y = d[3], d[4]
    local vx, vy = d[5], d[6]
    local gold_value = d[7]
    local hp_value = d[8]

    local ent = EntityLoad(filename, x, y)
    if ent == nil or ent == 0 then
        return
    end

    local vel = EntityGetFirstComponentIncludingDisabled(ent, "VelocityComponent")
    if vel ~= nil then
        ComponentSetValue2(vel, "mVelocity", vx, vy)
    end

    if gold_value >= 0 then
        set_or_add_int_var(ent, "gold_value", gold_value)
    end
    if hp_value >= 0 then
        set_or_add_int_var(ent, "hp_value", hp_value)
    end

    local life = EntityGetFirstComponentIncludingDisabled(ent, "LifetimeComponent")
    if rem_lifetime == nil or rem_lifetime < 0 then
        if life ~= nil then
            EntityRemoveComponent(ent, life)
        end
    elseif life ~= nil then
        local now = GameGetFrameNum()
        ComponentSetValue2(life, "lifetime", rem_lifetime)
        ComponentSetValue2(life, "creation_frame", now)
        ComponentSetValue2(life, "kill_frame", now + rem_lifetime)
    end

    EntityAddComponent2(ent, "VariableStorageComponent", {
        name = "ew_gold_id",
        value_string = gold_id,
    })
    active_nuggets[gold_id] = ent
end

util.add_cross_call("ew_gold_nugget_spawned", function(ent)
    if ent ~= nil and ent ~= 0 and not pending_out_seen[ent] then
        pending_out_seen[ent] = true
        pending_out[#pending_out + 1] = ent
    end
end)

util.add_cross_call("ew_gold_pickup_begin", function(gold_id)
    if gold_id == nil or gold_id == "" then
        return true
    end
    if claimed[gold_id] then
        return false
    end
    mark_claimed(gold_id)
    active_nuggets[gold_id] = nil
    if deferred_spawns[gold_id] ~= nil then
        deferred_spawns[gold_id] = nil
        deferred_count = math.max(0, deferred_count - 1)
    end
    return true
end)

util.add_cross_call("ew_gold_pickup_done", function(gold_id, earned)
    if gold_id == nil or gold_id == "" then
        return
    end
    local_pickups[gold_id] = {
        earned = earned or 0,
        frame = GameGetFrameNum(),
    }
    rpc.gold_picked(gold_id)
end)

rpc.opts_reliable()
function rpc.spawn_gold_batch(batch)
    if batch == nil or #batch == 0 then
        return
    end
    local owner = tostring(ctx.rpc_peer_id)
    local cx, cy = GameGetCameraPos()
    local frame = GameGetFrameNum()
    for _, d in ipairs(batch) do
        local gold_id = owner .. ":" .. tostring(d[1])
        if claimed[gold_id] == nil and active_nuggets[gold_id] == nil then
            local dx = d[3] - cx
            local dy = d[4] - cy
            local lifetime = d[9]
            if dx * dx + dy * dy <= SPAWN_DIST_SQ then
                spawn_remote_nugget(gold_id, d, lifetime)
            elseif deferred_count < MAX_DEFERRED and deferred_spawns[gold_id] == nil then
                deferred_spawns[gold_id] = {
                    data = d,
                    expire_frame = lifetime >= 0 and (frame + lifetime) or nil,
                }
                deferred_count = deferred_count + 1
            end
        end
    end
end

rpc.opts_reliable()
function rpc.gold_picked(gold_id)
    if gold_id == nil then
        return
    end
    mark_claimed(gold_id)
    if deferred_spawns[gold_id] ~= nil then
        deferred_spawns[gold_id] = nil
        deferred_count = math.max(0, deferred_count - 1)
    end

    local ent = active_nuggets[gold_id]
    if ent ~= nil then
        active_nuggets[gold_id] = nil
        if EntityGetIsAlive(ent) then
            EntityKill(ent)
        end
    end

    -- Simultaneous pickup race: deterministic tie-breaker by peer ID.
    local mine = local_pickups[gold_id]
    if mine ~= nil then
        if tostring(ctx.rpc_peer_id) < tostring(ctx.my_id) then
            local earned = mine.earned
            if earned > 0 and ctx.my_player ~= nil and ctx.my_player.entity ~= nil then
                local wallet = EntityGetFirstComponentIncludingDisabled(ctx.my_player.entity, "WalletComponent")
                if wallet ~= nil then
                    local cur = ComponentGetValue2(wallet, "money") or 0
                    ComponentSetValue2(wallet, "money", math.max(0, cur - earned))
                end
            end
            local_pickups[gold_id] = nil
        end
    end
end

function module.on_world_update()
    local frame = GameGetFrameNum()

    if #pending_out > 0 then
        local queued = pending_out
        pending_out = {}
        pending_out_seen = {}
        local batch = {}
        local my_id = tostring(ctx.my_id)
        for i = 1, #queued do
            local ent = queued[i]
            if EntityGetIsAlive(ent) and get_var_comp(ent, "ew_gold_id") == nil then
                local filename = EntityGetFilename(ent)
                if filename == nil or filename == "" then
                    filename = "data/entities/items/pickup/goldnugget_10.xml"
                end
                local x, y = EntityGetTransform(ent)
                local vx, vy = 0, 0
                local vel = EntityGetFirstComponentIncludingDisabled(ent, "VelocityComponent")
                if vel ~= nil then
                    vx, vy = ComponentGetValue2(vel, "mVelocity")
                end
                local gold_comp = get_var_comp(ent, "gold_value")
                local gold_value = gold_comp ~= nil and (ComponentGetValue2(gold_comp, "value_int") or -1) or -1
                local hp_comp = get_var_comp(ent, "hp_value")
                local hp_value = hp_comp ~= nil and (ComponentGetValue2(hp_comp, "value_int") or -1) or -1
                local life = EntityGetFirstComponentIncludingDisabled(ent, "LifetimeComponent")
                local lifetime = -1
                if life ~= nil then
                    local kill_frame = ComponentGetValue2(life, "kill_frame") or -1
                    if kill_frame > frame then
                        lifetime = kill_frame - frame
                    else
                        local total = ComponentGetValue2(life, "lifetime") or -1
                        if total >= 0 then
                            lifetime = math.max(1, total)
                        end
                    end
                end

                local seq = next_seq
                next_seq = next_seq + 1
                local gold_id = my_id .. ":" .. tostring(seq)
                EntityAddComponent2(ent, "VariableStorageComponent", {
                    name = "ew_gold_id",
                    value_string = gold_id,
                })
                active_nuggets[gold_id] = ent
                batch[#batch + 1] = { seq, filename, x, y, vx, vy, gold_value, hp_value, lifetime }
            end
        end
        if #batch > 0 then
            rpc.spawn_gold_batch(batch)
        end
    end

    if deferred_count > 0 and frame % 10 == 3 then
        local cx, cy = GameGetCameraPos()
        for gold_id, entry in pairs(deferred_spawns) do
            if claimed[gold_id] ~= nil or (entry.expire_frame ~= nil and frame > entry.expire_frame) then
                deferred_spawns[gold_id] = nil
                deferred_count = math.max(0, deferred_count - 1)
            else
                local d = entry.data
                local dx = d[3] - cx
                local dy = d[4] - cy
                if dx * dx + dy * dy <= SPAWN_DIST_SQ then
                    local rem = entry.expire_frame ~= nil and math.max(1, entry.expire_frame - frame) or -1
                    deferred_spawns[gold_id] = nil
                    deferred_count = math.max(0, deferred_count - 1)
                    spawn_remote_nugget(gold_id, d, rem)
                end
            end
        end
    end

    if frame % 300 == 19 then
        for gold_id, ent in pairs(active_nuggets) do
            if not EntityGetIsAlive(ent) then
                active_nuggets[gold_id] = nil
            end
        end
        for gold_id, info in pairs(local_pickups) do
            if frame - info.frame > RACE_TTL_FRAMES then
                local_pickups[gold_id] = nil
            end
        end
    end
end

return module

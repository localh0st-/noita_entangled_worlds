local bitser = dofile_once("mods/quant.ew/files/lib/bitser.lua")
local base64 = dofile_once("mods/quant.ew/files/resource/base64.lua")
local perk_fns = dofile_once("mods/quant.ew/files/core/perk_fns.lua")

local module = {}

local AUTOSAVE_INTERVAL_FRAMES = 60 * 20
local MIN_SAVE_GAP_FRAMES = 60 * 5

local restore_checked = false
local autosave_seq = 0
local last_save_frame = 0
local last_perk_sig = ""

local function current_seed_str()
    return tostring(StatsGetValue("world_seed") or "")
end

local function perk_signature(perks)
    local parts = {}
    for id, count in pairs(perks) do
        if count > 0 then
            parts[#parts + 1] = id .. ":" .. tostring(count)
        end
    end
    table.sort(parts)
    return table.concat(parts, ",")
end

local function clear_local_inventory(ent)
    for _, child in ipairs(EntityGetAllChildren(ent) or {}) do
        local name = EntityGetName(child)
        if name == "inventory_quick" or name == "inventory_full" then
            for _, item in ipairs(EntityGetAllChildren(child) or {}) do
                EntityKill(item)
            end
        end
    end
end

local function try_restore_backup()
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
        return false
    end
    restore_checked = true
    autosave_seq = tonumber(GlobalsGetValue("ew_autosave_seq", "0")) or 0

    local raw = ctx.proxy_opt.player_backup
    if raw == nil or raw == "" then
        return false
    end
    if EntityHasTag(ent, "ew_notplayer") or EntityHasTag(ent, "heart_statue") then
        return false
    end

    local ok, snap = pcall(function()
        return bitser.loads(base64.decode(raw))
    end)
    if not ok or type(snap) ~= "table" then
        return false
    end

    if snap.seed ~= current_seed_str() or snap.world_num ~= ctx.proxy_opt.world_num then
        return false
    end
    if type(snap.seq) ~= "number" or snap.seq <= autosave_seq then
        return false
    end

    autosave_seq = snap.seq
    GlobalsSetValue("ew_autosave_seq", tostring(autosave_seq))

    if snap.x ~= nil and snap.y ~= nil then
        EntitySetTransform(ent, snap.x, snap.y)
    end

    if snap.items ~= nil then
        clear_local_inventory(ent)
        inventory_helper.set_item_data(snap.items, ctx.my_player, true, false)
    end

    if type(snap.perks) == "table" then
        dofile_once("data/scripts/perks/perk.lua")
        local existing = perk_fns.get_my_perks()
        local px, py = EntityGetTransform(ent)
        for perk_id, count in pairs(snap.perks) do
            local have = existing[perk_id] or 0
            if count > have and px ~= nil then
                for _ = 1, count - have do
                    local perk_ent = perk_spawn(px, py - 8, perk_id)
                    if perk_ent ~= nil and perk_ent ~= 0 then
                        perk_pickup(perk_ent, ent, nil, true, false)
                    end
                end
            end
        end
    end

    if snap.hp ~= nil and snap.max_hp ~= nil and snap.max_hp > 0 then
        util.set_ent_health(ent, { math.max(snap.hp, math.min(2 / 5, snap.max_hp)), snap.max_hp })
    end

    if not ctx.proxy_opt.share_gold and snap.money ~= nil then
        local wallet = EntityGetFirstComponentIncludingDisabled(ent, "WalletComponent")
        if wallet ~= nil then
            ComponentSetValue2(wallet, "money", snap.money)
        end
    end

    local inv_state, spells = player_fns.serialize_items(ctx.my_player)
    if inv_state ~= nil then
        net.send_player_inventory(inv_state, spells)
    end
    local perks = perk_fns.get_my_perks()
    if perks ~= nil then
        net.send_player_perks(perks)
        last_perk_sig = perk_signature(perks)
    end

    GamePrint("Recovered character from autosave (#" .. tostring(snap.seq) .. ")")
    return true
end

local function write_backup(frame)
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
        return
    end
    if
        ctx.run_ended
        or ctx.my_player.currently_polymorphed
        or EntityHasTag(ent, "ew_notplayer")
        or EntityHasTag(ent, "heart_statue")
    then
        return
    end
    local hp, max_hp, has_hp = util.get_ent_health(ent)
    if not has_hp or hp <= 0 then
        return
    end
    local x, y = EntityGetTransform(ent)
    if x == nil then
        return
    end
    local wallet = EntityGetFirstComponentIncludingDisabled(ent, "WalletComponent")
    local money = wallet ~= nil and (ComponentGetValue2(wallet, "money") or 0) or 0
    local items = inventory_helper.get_item_data(ctx.my_player)
    local perks = perk_fns.get_my_perks() or {}
    last_perk_sig = perk_signature(perks)

    autosave_seq = math.max(autosave_seq, tonumber(GlobalsGetValue("ew_autosave_seq", "0")) or 0) + 1
    GlobalsSetValue("ew_autosave_seq", tostring(autosave_seq))
    last_save_frame = frame

    local snap = {
        seed = current_seed_str(),
        world_num = ctx.proxy_opt.world_num,
        seq = autosave_seq,
        x = x,
        y = y,
        hp = hp,
        max_hp = max_hp,
        money = money,
        items = items,
        perks = perks,
    }
    local ok, encoded = pcall(function()
        return string.gsub(base64.encode(bitser.dumps(snap)), "%s+", "")
    end)
    if ok and encoded ~= nil and encoded ~= "" then
        net.proxy_send("player_backup", encoded)
    end
end

function module.on_world_update()
    local frame = GameGetFrameNum()
    if not restore_checked then
        if frame >= 15 then
            try_restore_backup()
            last_save_frame = frame
        end
        return
    end
    if ctx.run_ended then
        return
    end
    local ent = ctx.my_player and ctx.my_player.entity
    if ctx.proxy_opt.perma_death and ent ~= nil and EntityHasTag(ent, "ew_notplayer") then
        net.proxy_send("clear_player_backup", "1")
        return
    end
    local due_periodic = (frame - last_save_frame) >= AUTOSAVE_INTERVAL_FRAMES
    local due_change = false
    if not due_periodic and (frame - last_save_frame) >= MIN_SAVE_GAP_FRAMES and frame % 60 == 43 then
        local perks = perk_fns.get_my_perks() or {}
        if perk_signature(perks) ~= last_perk_sig then
            due_change = true
        end
    end
    if due_periodic or due_change then
        write_backup(frame)
    end
end

return module

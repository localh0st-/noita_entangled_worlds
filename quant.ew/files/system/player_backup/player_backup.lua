local bitser = dofile_once("mods/quant.ew/files/lib/bitser.lua")
local base64 = dofile_once("mods/quant.ew/files/resource/base64.lua")
local perk_fns = dofile_once("mods/quant.ew/files/core/perk_fns.lua")

local rpc = net.new_rpc_namespace()
local module = {}

local AUTOSAVE_INTERVAL_FRAMES = 60 * 20
local MIN_SAVE_GAP_FRAMES = 60 * 5
local HM_WARP_COOLDOWN_FRAMES = 60 * 5

local restore_checked = false
local late_join_checked = false
local restored_on_start = false
local hm_loaded_from_globals = false
local last_hm_pos = nil
local last_hm_warp_frame = -HM_WARP_COOLDOWN_FRAMES
local autosave_seq = 0
local last_save_frame = 0
local last_perk_sig = ""

local function is_in_holy_mountain(x, y)
    if x == nil or y == nil then
        return false
    end
    local biome = BiomeMapGetName(x, y) or ""
    return string.find(biome, "holymountain", 1, true) ~= nil
end

local function record_hm_local(x, y)
    if x == nil or y == nil or y <= 800 then
        return
    end
    last_hm_pos = { x = x, y = y }
    GlobalsSetValue("ew_last_hm_x", tostring(x))
    GlobalsSetValue("ew_last_hm_y", tostring(y))
end

rpc.opts_reliable()
rpc.opts_everywhere()
function rpc.record_hm_visit(x, y)
    record_hm_local(x, y)
end

rpc.opts_reliable()
function rpc.sync_last_hm(x, y)
    if last_hm_pos == nil then
        record_hm_local(x, y)
    end
end

function module.on_client_spawned(peer_id)
    if not ctx.is_host and peer_id ~= ctx.host_id then
        return
    end
    if last_hm_pos ~= nil then
        rpc.sync_last_hm(last_hm_pos.x, last_hm_pos.y)
    end
end

local function warp_local_to_coords(tx, ty, label)
    if not ctx.proxy_opt.allow_hm_warp or ctx.run_ended then
        return false
    end
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
        return false
    end
    if
        ctx.my_player.currently_polymorphed
        or EntityHasTag(ent, "ew_notplayer")
        or EntityHasTag(ent, "heart_statue")
    then
        return false
    end
    EntitySetTransform(ent, tx, ty - 4)
    local eff = GetGameEffectLoadTo(ent, "PROTECTION_ALL", true)
    if eff ~= nil then
        ComponentSetValue2(eff, "frames", 180)
    end
    last_hm_warp_frame = GameGetFrameNum()
    GamePrint(label)
    return true
end

local function warp_local_to_peer(peer_id, reason_prefix)
    if not ctx.proxy_opt.allow_hm_warp or ctx.run_ended then
        return false
    end
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
        return false
    end
    if
        ctx.my_player.currently_polymorphed
        or EntityHasTag(ent, "ew_notplayer")
        or EntityHasTag(ent, "heart_statue")
    then
        return false
    end
    local target = ctx.players[peer_id]
    if target == nil or target.entity == nil or not EntityGetIsAlive(target.entity) then
        GamePrint("Cannot warp: teammate not found")
        return false
    end
    if EntityHasTag(target.entity, "ew_notplayer") or EntityHasTag(target.entity, "heart_statue") then
        GamePrint("Cannot warp: teammate is not alive")
        return false
    end
    local tx, ty = EntityGetTransform(target.entity)
    if not is_in_holy_mountain(tx, ty) then
        GamePrint("Cannot warp: " .. target.name .. " is not in a Holy Mountain")
        return false
    end
    return warp_local_to_coords(tx, ty, (reason_prefix or "Warped to ") .. target.name .. " in Holy Mountain")
end

local function find_teammate_in_hm()
    for peer_id, data in pairs(ctx.players) do
        if peer_id ~= ctx.my_id and data.entity ~= nil and EntityGetIsAlive(data.entity) then
            if
                not EntityHasTag(data.entity, "ew_notplayer")
                and not EntityHasTag(data.entity, "heart_statue")
            then
                local tx, ty = EntityGetTransform(data.entity)
                if ty ~= nil and ty > 800 and is_in_holy_mountain(tx, ty) then
                    return peer_id, tx, ty
                end
            end
        end
    end
    return nil, nil, nil
end

function module.can_warp_to_hm()
    if not ctx.proxy_opt.allow_hm_warp or ctx.run_ended then
        return false
    end
    if GameGetFrameNum() - last_hm_warp_frame < HM_WARP_COOLDOWN_FRAMES then
        return false
    end
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
        return false
    end
    if
        ctx.my_player.currently_polymorphed
        or EntityHasTag(ent, "ew_notplayer")
        or EntityHasTag(ent, "heart_statue")
    then
        return false
    end
    local mx, my = EntityGetTransform(ent)
    if mx == nil or my == nil then
        return false
    end
    local peer_id, tx, ty = find_teammate_in_hm()
    if peer_id ~= nil then
        return math.abs(mx - tx) > 250 or math.abs(my - ty) > 150
    end
    if last_hm_pos ~= nil then
        return math.abs(mx - last_hm_pos.x) > 400 or math.abs(my - last_hm_pos.y) > 200
    end
    return false
end

function module.warp_to_recent_hm(reason_prefix)
    local peer_id = find_teammate_in_hm()
    if peer_id ~= nil then
        return warp_local_to_peer(peer_id, reason_prefix or "Warped to ")
    end
    if last_hm_pos ~= nil then
        return warp_local_to_coords(
            last_hm_pos.x,
            last_hm_pos.y,
            (reason_prefix or "Warped to ") .. "most recent Holy Mountain"
        )
    end
    return false
end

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

local function backup_matches_run(snap)
    local cur_proxy_seed = tostring(ctx.proxy_opt.proxy_seed or "")
    local cur_seed = current_seed_str()
    local seed_ok = false
    if snap.proxy_seed ~= nil and snap.proxy_seed ~= "" and cur_proxy_seed ~= "" then
        seed_ok = snap.proxy_seed == cur_proxy_seed
    elseif snap.seed ~= nil and snap.seed ~= "" and cur_seed ~= "" then
        seed_ok = snap.seed == cur_seed
    end
    if not seed_ok then
        return false, "seed mismatch"
    end
    if ctx.proxy_opt.use_constant_seed == true and snap.world_num ~= ctx.proxy_opt.world_num then
        return false, "world_num mismatch"
    end
    return true, nil
end

local function restore_from_raw(raw, force)
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
        return false
    end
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
        print("Crash backup: failed to decode snapshot")
        return false
    end

    local matches, reason = backup_matches_run(snap)
    if not matches then
        print("Crash backup: skipped (" .. tostring(reason) .. ")")
        if force then
            GamePrint("Crash backup belongs to a different seed/world")
        end
        return false
    end

    local _, cur_y = EntityGetTransform(ent)
    local at_fresh_spawn = cur_y ~= nil and cur_y < 100 and snap.y ~= nil and snap.y > 300
    if not force then
        if type(snap.seq) ~= "number" or snap.seq <= 0 then
            print("Crash backup: skipped (invalid seq)")
            return false
        end
        if snap.seq < autosave_seq then
            print(
                "Crash backup: skipped (save seq "
                    .. tostring(autosave_seq)
                    .. " > backup seq "
                    .. tostring(snap.seq)
                    .. ")"
            )
            return false
        end
        if snap.seq == autosave_seq and not at_fresh_spawn then
            print("Crash backup: save already up to date (#" .. tostring(autosave_seq) .. ")")
            return false
        end
    end

    autosave_seq = math.max(autosave_seq, tonumber(snap.seq) or 0)
    GlobalsSetValue("ew_autosave_seq", tostring(autosave_seq))

    if snap.x ~= nil and snap.y ~= nil then
        EntitySetTransform(ent, snap.x, snap.y)
        local eff = GetGameEffectLoadTo(ent, "PROTECTION_ALL", true)
        if eff ~= nil then
            ComponentSetValue2(eff, "frames", 180)
        end
    end

    if snap.items ~= nil then
        clear_local_inventory(ent)
        if snap.spells ~= nil then
            inventory_helper.set_item_data({ snap.items, snap.spells }, ctx.my_player, true, true)
        else
            inventory_helper.set_item_data(snap.items, ctx.my_player, true, false)
        end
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

local function try_restore_backup()
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
        return false
    end
    restore_checked = true
    autosave_seq = tonumber(GlobalsGetValue("ew_autosave_seq", "0")) or 0
    local restored = restore_from_raw(ctx.proxy_opt.player_backup, false)
    if restored then
        restored_on_start = true
    end
    return restored
end

net.net_handling.proxy.force_restore_backup = function(_, value)
    restore_from_raw(value, true)
end

net.net_handling.proxy.warp_to_peer = function(_, peer_id)
    warp_local_to_peer(peer_id, "Warped to ")
end

local function write_backup(frame)
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
        return
    end
    if
        ctx.run_ended
        or net.disconnected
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
    local items, spells = inventory_helper.get_item_data(ctx.my_player)
    local perks = perk_fns.get_my_perks() or {}
    last_perk_sig = perk_signature(perks)

    autosave_seq = math.max(autosave_seq, tonumber(GlobalsGetValue("ew_autosave_seq", "0")) or 0) + 1
    GlobalsSetValue("ew_autosave_seq", tostring(autosave_seq))
    last_save_frame = frame

    local snap = {
        seed = current_seed_str(),
        proxy_seed = tostring(ctx.proxy_opt.proxy_seed or ""),
        world_num = ctx.proxy_opt.world_num,
        seq = autosave_seq,
        x = x,
        y = y,
        hp = hp,
        max_hp = max_hp,
        money = money,
        items = items,
        spells = spells,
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
            local ent = ctx.my_player and ctx.my_player.entity
            local seed_ready = (ctx.proxy_opt.proxy_seed ~= nil and ctx.proxy_opt.proxy_seed ~= "")
                or (current_seed_str() ~= "" and current_seed_str() ~= "0")
            if (ent ~= nil and EntityGetIsAlive(ent) and seed_ready) or frame >= 120 then
                try_restore_backup()
                last_save_frame = frame
            end
        end
        return
    end
    if ctx.run_ended then
        return
    end
    if not hm_loaded_from_globals then
        hm_loaded_from_globals = true
        local gx = tonumber(GlobalsGetValue("ew_last_hm_x", ""))
        local gy = tonumber(GlobalsGetValue("ew_last_hm_y", ""))
        if gx ~= nil and gy ~= nil and gy > 800 and last_hm_pos == nil then
            last_hm_pos = { x = gx, y = gy }
        end
    end
    if frame % 30 == 12 then
        local ent = ctx.my_player and ctx.my_player.entity
        if
            ent ~= nil
            and EntityGetIsAlive(ent)
            and not ctx.my_player.currently_polymorphed
            and not EntityHasTag(ent, "ew_notplayer")
            and not EntityHasTag(ent, "heart_statue")
        then
            local px, py = EntityGetTransform(ent)
            if py ~= nil and py > 800 and is_in_holy_mountain(px, py) then
                if
                    last_hm_pos == nil
                    or math.abs(px - last_hm_pos.x) > 600
                    or math.abs(py - last_hm_pos.y) > 250
                then
                    rpc.record_hm_visit(math.floor(px), math.floor(py))
                end
            end
        end
    end
    if not late_join_checked and frame >= 90 and frame % 30 == 0 then
        if not ctx.proxy_opt.allow_hm_warp or restored_on_start or autosave_seq ~= 0 then
            late_join_checked = true
        else
            local ent = ctx.my_player and ctx.my_player.entity
            if ent ~= nil and EntityGetIsAlive(ent) then
                local _, my = EntityGetTransform(ent)
                if my ~= nil and my >= 100 then
                    late_join_checked = true
                elseif my ~= nil then
                    if module.warp_to_recent_hm("Late-join warped to ") then
                        late_join_checked = true
                    elseif frame >= 420 then
                        late_join_checked = true
                    end
                end
            elseif frame >= 420 then
                late_join_checked = true
            end
        end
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

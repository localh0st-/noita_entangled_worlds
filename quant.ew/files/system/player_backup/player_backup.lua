local bitser = dofile_once("mods/quant.ew/files/lib/bitser.lua")
local base64 = dofile_once("mods/quant.ew/files/resource/base64.lua")
local perk_fns = dofile_once("mods/quant.ew/files/core/perk_fns.lua")

local rpc = net.new_rpc_namespace()
local module = {}

local AUTOSAVE_INTERVAL_FRAMES = 60 * 20
local MIN_SAVE_GAP_FRAMES = 60 * 5
local HM_WARP_COOLDOWN_FRAMES = 60 * 5
local TELEPORT_SETTLE_FRAMES = 12
local TELEPORT_MAX_FRAMES = 150

local restore_checked = false
local late_join_hint_shown = false
local restored_on_start = false
local hm_loaded_from_globals = false
local has_left_spawn = false
local used_late_join_hm_warp = false
local spawn_flags_loaded = false
local last_hm_pos = nil
local last_hm_warp_frame = -HM_WARP_COOLDOWN_FRAMES
local active_teleport = nil
local autosave_seq = 0
local last_save_frame = 0
local last_perk_sig = ""
local last_inv_sig = ""
local was_in_hm = false
local hm_entry_save_pending = false
local pending_dead_restore = false
local reported_world_seed = nil

local function is_local_player_dead(ent)
    if GameHasFlagRun("ew_flag_notplayer_active") then
        return true
    end
    if ent ~= nil and EntityGetIsAlive(ent) then
        if EntityHasTag(ent, "ew_notplayer") or EntityHasTag(ent, "heart_statue") then
            return true
        end
        local hp, _, has_hp = util.get_ent_health(ent)
        if has_hp and hp <= 0 then
            return true
        end
    end
    return false
end

local function set_player_controls_enabled(ent, enabled)
    if ent == nil or not EntityGetIsAlive(ent) then
        return
    end
    local controls = EntityGetFirstComponentIncludingDisabled(ent, "ControlsComponent")
    if controls ~= nil then
        ComponentSetValue2(controls, "enabled", enabled)
    end
end

local function finish_dead_restore(ent, prot_eff)
    if prot_eff ~= nil and EntityGetIsAlive(prot_eff) then
        EntityKill(prot_eff)
    end
    set_player_controls_enabled(ent, not ctx.is_texting)
    pending_dead_restore = false
    if ctx.cap.health ~= nil and ctx.cap.health.enter_dead_state ~= nil then
        ctx.cap.health.enter_dead_state()
    end
end

local function is_in_holy_mountain(x, y)
    if x == nil or y == nil then
        return false
    end
    local biome = BiomeMapGetName(x, y) or ""
    return string.find(biome, "holymountain", 1, true) ~= nil
end

local function canonical_hm_pos(x, y)
    if x == nil or y == nil then
        return nil, nil
    end
    local map_w = BiomeMapGetSize()
    local world_w = (map_w and map_w > 0 and map_w or 70) * 512
    local pw = math.floor((x + world_w * 0.5) / world_w)
    local pw_offset = pw * world_w
    local local_x = x - pw_offset

    local mode = (np ~= nil and np.GetGameModeNr ~= nil) and np.GetGameModeNr() or 0
    local ng_plus = tonumber(SessionNumbersGetValue("NEW_GAME_PLUS_COUNT")) or 0
    local hm_tops
    if mode == 2 then
        hm_tops = { 1198, 3758, 6318, 10414 }
    elseif ng_plus > 0 then
        hm_tops = { 1198, 2734, 6318, 10414 }
    else
        hm_tops = { 1198, 2734, 4782, 6318, 8366, 10414 }
    end

    if local_x >= -1024 and local_x <= 512 then
        for _, y1 in ipairs(hm_tops) do
            if y >= y1 and y <= y1 + 360 then
                return pw_offset - 678, y1 + 149
            end
        end
    end

    -- Final Holy Mountain (Temple of the Art -> Laboratory)
    if local_x >= 1536 and local_x <= 2726 and y >= 12798 and y <= 13312 then
        return pw_offset + 1914, 13119
    end

    return nil, nil
end

local function set_player_camera(ent, x, y)
    if EntityHasTag(ent, "polymorphed_cessation") then
        return
    end
    local cam = EntityGetFirstComponentIncludingDisabled(ent, "PlatformShooterPlayerComponent")
    if cam ~= nil then
        ComponentSetValue2(cam, "mDesiredCameraPos", x, y)
    end
end

local function set_player_velocity(ent, vx, vy)
    local char_data = EntityGetFirstComponentIncludingDisabled(ent, "CharacterDataComponent")
    if char_data ~= nil then
        ComponentSetValue2(char_data, "mVelocity", vx, vy)
    end
end

local function start_safe_teleport(ent, tx, ty, enter_dead_after)
    if ent == nil or not EntityGetIsAlive(ent) or tx == nil or ty == nil then
        return
    end
    set_player_camera(ent, tx, ty)
    EntitySetTransform(ent, tx, ty)
    set_player_velocity(ent, 0, 0)
    local eff = GetGameEffectLoadTo(ent, "PROTECTION_ALL", true)
    if eff ~= nil then
        ComponentSetValue2(eff, "frames", 240)
    end
    if enter_dead_after then
        pending_dead_restore = true
        set_player_controls_enabled(ent, false)
    end
    active_teleport = {
        x = tx,
        y = ty,
        start_frame = GameGetFrameNum(),
        loaded_frames = 0,
        enter_dead_after = enter_dead_after == true,
        prot_eff = eff,
    }
end

local function step_active_teleport(frame)
    if active_teleport == nil then
        return
    end
    local ent = ctx.my_player and ctx.my_player.entity
    if
        ent == nil
        or not EntityGetIsAlive(ent)
        or ctx.my_player.currently_polymorphed
        or EntityHasTag(ent, "ew_notplayer")
        or EntityHasTag(ent, "heart_statue")
    then
        if active_teleport.enter_dead_after then
            set_player_controls_enabled(ent, not ctx.is_texting)
            pending_dead_restore = false
        end
        active_teleport = nil
        return
    end

    local tp = active_teleport
    local loaded = DoesWorldExistAt(tp.x - 32, tp.y - 32, tp.x + 32, tp.y + 32)
    if loaded then
        tp.loaded_frames = tp.loaded_frames + 1
    else
        tp.loaded_frames = 0
    end

    if tp.loaded_frames >= TELEPORT_SETTLE_FRAMES or (frame - tp.start_frame) >= TELEPORT_MAX_FRAMES then
        local fx, fy = tp.x, tp.y
        if loaded and FindFreePositionForBody ~= nil then
            local cand_x, cand_y = FindFreePositionForBody(tp.x, tp.y, 0, 0, 12)
            if
                cand_x ~= nil
                and cand_y ~= nil
                and math.abs(cand_x - tp.x) <= 96
                and math.abs(cand_y - tp.y) <= 96
            then
                fx, fy = cand_x, cand_y
            end
        end
        EntitySetTransform(ent, fx, fy)
        set_player_camera(ent, fx, fy)
        set_player_velocity(ent, 0, tp.enter_dead_after and 0 or -40)
        active_teleport = nil
        if tp.enter_dead_after then
            finish_dead_restore(ent, tp.prot_eff)
        end
    else
        EntitySetTransform(ent, tp.x, tp.y)
        set_player_camera(ent, tp.x, tp.y)
        set_player_velocity(ent, 0, 0)
    end
end

local function load_spawn_flags()
    if spawn_flags_loaded then
        return
    end
    spawn_flags_loaded = true
    if GlobalsGetValue("ew_has_left_spawn", "0") == "1" then
        has_left_spawn = true
    end
    if GlobalsGetValue("ew_late_join_warped", "0") == "1" then
        used_late_join_hm_warp = true
        has_left_spawn = true
    end
end

local function mark_left_spawn()
    if not has_left_spawn then
        has_left_spawn = true
        GlobalsSetValue("ew_has_left_spawn", "1")
    end
end

local function mark_late_join_warped()
    used_late_join_hm_warp = true
    GlobalsSetValue("ew_late_join_warped", "1")
    mark_left_spawn()
end

local function is_eligible_new_joiner()
    load_spawn_flags()
    if not ctx.proxy_opt.allow_hm_warp or ctx.run_ended then
        return false
    end
    if restored_on_start or used_late_join_hm_warp or has_left_spawn then
        return false
    end
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
        return false
    end
    if
        ctx.my_player.currently_polymorphed
        or pending_dead_restore
        or is_local_player_dead(ent)
    then
        return false
    end
    local mx, my = EntityGetTransform(ent)
    if mx == nil or my == nil then
        return false
    end
    if my >= 250 or math.abs(mx - 227) > 900 then
        return false
    end
    return true
end

local function record_hm_local(x, y)
    if x == nil or y == nil or y <= 800 then
        return
    end
    local cx, cy = canonical_hm_pos(x, y)
    if cx ~= nil and cy ~= nil then
        x, y = cx, cy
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
    if not is_eligible_new_joiner() then
        return false
    end
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
        return false
    end
    local cx, cy = canonical_hm_pos(tx, ty)
    if cx ~= nil and cy ~= nil then
        tx, ty = cx, cy
    end
    start_safe_teleport(ent, tx, ty)
    last_hm_warp_frame = GameGetFrameNum()
    mark_late_join_warped()
    GamePrint(label)
    return true
end

local function warp_local_to_peer(peer_id, reason_prefix)
    if not is_eligible_new_joiner() then
        GamePrint("Holy Mountain warp is only available for fresh joiners at spawn")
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
    local cx, cy = canonical_hm_pos(tx, ty)
    if cx == nil and not is_in_holy_mountain(tx, ty) then
        GamePrint("Cannot warp: " .. target.name .. " is not in a Holy Mountain")
        return false
    end
    return warp_local_to_coords(
        cx or tx,
        cy or ty,
        (reason_prefix or "Warped to ") .. target.name .. " in Holy Mountain"
    )
end

local function find_teammate_in_hm()
    for peer_id, data in pairs(ctx.players) do
        if peer_id ~= ctx.my_id and data.entity ~= nil and EntityGetIsAlive(data.entity) then
            if
                not EntityHasTag(data.entity, "ew_notplayer")
                and not EntityHasTag(data.entity, "heart_statue")
            then
                local tx, ty = EntityGetTransform(data.entity)
                if ty ~= nil and ty > 800 then
                    local cx, cy = canonical_hm_pos(tx, ty)
                    if cx ~= nil then
                        return peer_id, cx, cy
                    elseif is_in_holy_mountain(tx, ty) then
                        return peer_id, tx, ty
                    end
                end
            end
        end
    end
    return nil, nil, nil
end

function module.can_warp_to_hm()
    if GameGetFrameNum() - last_hm_warp_frame < HM_WARP_COOLDOWN_FRAMES then
        return false
    end
    if not is_eligible_new_joiner() then
        return false
    end
    local peer_id = find_teammate_in_hm()
    if peer_id ~= nil then
        return true
    end
    return last_hm_pos ~= nil
end

function module.warp_to_recent_hm(reason_prefix)
    if not is_eligible_new_joiner() then
        return false
    end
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

local function inventory_signature(ent)
    if ent == nil or not EntityGetIsAlive(ent) then
        return ""
    end
    local parts = {}
    for _, child in ipairs(EntityGetAllChildren(ent) or {}) do
        local name = EntityGetName(child)
        if name == "inventory_quick" or name == "inventory_full" then
            local prefix = name == "inventory_quick" and "q:" or "f:"
            for _, item in ipairs(EntityGetAllChildren(child) or {}) do
                local sub = {}
                for _, spell in ipairs(EntityGetAllChildren(item) or {}) do
                    sub[#sub + 1] = tostring(spell)
                end
                table.sort(sub)
                local slot = ""
                local ic = EntityGetFirstComponentIncludingDisabled(item, "ItemComponent")
                if ic ~= nil then
                    local sx, sy = ComponentGetValue2(ic, "inventory_slot")
                    slot = "@" .. tostring(sx or 0) .. "," .. tostring(sy or 0)
                end
                parts[#parts + 1] = prefix .. tostring(item) .. slot .. "[" .. table.concat(sub, ".") .. "]"
            end
        end
    end
    table.sort(parts)
    return table.concat(parts, ";")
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
    if
        snap.proxy_seed ~= nil
        and snap.proxy_seed ~= ""
        and cur_proxy_seed ~= ""
        and snap.proxy_seed == cur_proxy_seed
    then
        seed_ok = true
    elseif snap.seed ~= nil and snap.seed ~= "" and cur_seed ~= "" and snap.seed == cur_seed then
        seed_ok = true
    elseif
        snap.seed ~= nil
        and snap.seed ~= ""
        and cur_proxy_seed ~= ""
        and snap.seed == cur_proxy_seed
    then
        seed_ok = true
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
    if is_local_player_dead(ent) or pending_dead_restore then
        if force then
            GamePrint("Cannot restore backup while dead")
        end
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

    local restore_dead = snap.is_dead == true
    autosave_seq = math.max(autosave_seq, tonumber(snap.seq) or 0)
    GlobalsSetValue("ew_autosave_seq", tostring(autosave_seq))
    mark_left_spawn()

    if restore_dead and ctx.proxy_opt.perma_death then
        if snap.x ~= nil and snap.y ~= nil then
            start_safe_teleport(ent, snap.x, snap.y, true)
        else
            finish_dead_restore(ent, nil)
        end
        GamePrint("Restored dead state from backup (#" .. tostring(snap.seq) .. ")")
        return true
    end

    if snap.x ~= nil and snap.y ~= nil then
        start_safe_teleport(ent, snap.x, snap.y, restore_dead)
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

    if restore_dead then
        if snap.x == nil or snap.y == nil then
            finish_dead_restore(ent, nil)
        end
        GamePrint("Restored dead state from backup (#" .. tostring(snap.seq) .. ")")
    else
        GamePrint("Recovered character from autosave (#" .. tostring(snap.seq) .. ")")
    end
    return true
end

local function try_restore_backup()
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
        return false
    end
    restore_checked = true
    load_spawn_flags()
    autosave_seq = tonumber(GlobalsGetValue("ew_autosave_seq", "0")) or 0
    if autosave_seq > 0 then
        mark_left_spawn()
    end
    local restored = restore_from_raw(ctx.proxy_opt.player_backup, false)
    if restored then
        restored_on_start = true
        mark_left_spawn()
    end
    return restored
end

net.net_handling.proxy.force_restore_backup = function(_, value)
    restore_from_raw(value, true)
end

net.net_handling.proxy.warp_to_peer = function(_, peer_id)
    warp_local_to_peer(peer_id, "Warped to ")
end

local function send_snapshot(snap)
    local ok, encoded = pcall(function()
        return string.gsub(base64.encode(bitser.dumps(snap)), "%s+", "")
    end)
    if ok and encoded ~= nil and encoded ~= "" then
        ctx.proxy_opt.player_backup = encoded
        net.proxy_send("player_backup", encoded)
        net.proxy_send(
            "player_backup_meta",
            tostring(snap.seq or autosave_seq)
                .. " "
                .. tostring(snap.proxy_seed ~= "" and snap.proxy_seed or "0")
                .. " "
                .. tostring(snap.world_num or 0)
        )
        return true
    end
    return false
end

local function write_backup(frame)
    local ent = ctx.my_player and ctx.my_player.entity
    if ent == nil or not EntityGetIsAlive(ent) then
        return
    end
    if
        ctx.run_ended
        or net.disconnected
        or pending_dead_restore
        or ctx.my_player.currently_polymorphed
        or is_local_player_dead(ent)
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
    last_inv_sig = inventory_signature(ent)
    hm_entry_save_pending = false

    autosave_seq = math.max(autosave_seq, tonumber(GlobalsGetValue("ew_autosave_seq", "0")) or 0) + 1
    GlobalsSetValue("ew_autosave_seq", tostring(autosave_seq))
    last_save_frame = frame

    local snap = {
        seed = current_seed_str(),
        proxy_seed = tostring(ctx.proxy_opt.proxy_seed or ""),
        world_num = ctx.proxy_opt.world_num,
        seq = autosave_seq,
        is_dead = false,
        x = x,
        y = y,
        hp = hp,
        max_hp = max_hp,
        money = money,
        items = items,
        spells = spells,
        perks = perks,
    }
    send_snapshot(snap)
end

local function mark_existing_backup_dead()
    if ctx.run_ended or net.disconnected then
        return
    end
    local raw = ctx.proxy_opt.player_backup
    if raw == nil or raw == "" then
        return
    end
    local ok, snap = pcall(function()
        return bitser.loads(base64.decode(raw))
    end)
    if not ok or type(snap) ~= "table" or snap.is_dead == true then
        return
    end
    if not backup_matches_run(snap) then
        return
    end
    autosave_seq = math.max(
        autosave_seq,
        tonumber(GlobalsGetValue("ew_autosave_seq", "0")) or 0,
        tonumber(snap.seq) or 0
    ) + 1
    GlobalsSetValue("ew_autosave_seq", tostring(autosave_seq))
    snap.seq = autosave_seq
    snap.is_dead = true
    local ent = ctx.my_player and ctx.my_player.entity
    if ent ~= nil and EntityGetIsAlive(ent) then
        local x, y = EntityGetTransform(ent)
        if x ~= nil and y ~= nil then
            snap.x = x
            snap.y = y
        end
    end
    send_snapshot(snap)
end

local function save_on_death()
    if ctx.run_ended or net.disconnected then
        return
    end
    local frame = GameGetFrameNum()
    local ent = ctx.my_player and ctx.my_player.entity
    local x, y = nil, nil
    if ent ~= nil and EntityGetIsAlive(ent) then
        x, y = EntityGetTransform(ent)
    end

    autosave_seq = math.max(autosave_seq, tonumber(GlobalsGetValue("ew_autosave_seq", "0")) or 0) + 1
    GlobalsSetValue("ew_autosave_seq", tostring(autosave_seq))
    last_save_frame = frame

    if
        ent ~= nil
        and EntityGetIsAlive(ent)
        and not ctx.my_player.currently_polymorphed
        and not EntityHasTag(ent, "ew_notplayer")
        and not EntityHasTag(ent, "heart_statue")
        and x ~= nil
    then
        local hp, max_hp = util.get_ent_health(ent)
        local wallet = EntityGetFirstComponentIncludingDisabled(ent, "WalletComponent")
        local money = wallet ~= nil and (ComponentGetValue2(wallet, "money") or 0) or 0
        local items, spells = inventory_helper.get_item_data(ctx.my_player)
        local perks = perk_fns.get_my_perks() or {}
        last_perk_sig = perk_signature(perks)
        last_inv_sig = inventory_signature(ent)
        hm_entry_save_pending = false

        local snap = {
            seed = current_seed_str(),
            proxy_seed = tostring(ctx.proxy_opt.proxy_seed or ""),
            world_num = ctx.proxy_opt.world_num,
            seq = autosave_seq,
            is_dead = true,
            x = x,
            y = y,
            hp = math.max(hp or 0, 0),
            max_hp = max_hp,
            money = money,
            items = items,
            spells = spells,
            perks = perks,
        }
        send_snapshot(snap)
        return
    end

    local snap = nil
    local raw = ctx.proxy_opt.player_backup
    if raw ~= nil and raw ~= "" then
        local ok, prev = pcall(function()
            return bitser.loads(base64.decode(raw))
        end)
        if ok and type(prev) == "table" and backup_matches_run(prev) then
            snap = prev
        end
    end
    if snap == nil then
        snap = {
            seed = current_seed_str(),
            proxy_seed = tostring(ctx.proxy_opt.proxy_seed or ""),
            world_num = ctx.proxy_opt.world_num,
        }
    end
    snap.seq = autosave_seq
    snap.is_dead = true
    if x ~= nil and y ~= nil then
        snap.x = x
        snap.y = y
    end
    send_snapshot(snap)
end

local function save_on_revive()
    write_backup(GameGetFrameNum())
end

ctx.cap.player_backup = {
    save_on_death = save_on_death,
    save_on_revive = save_on_revive,
}

function module.on_world_update()
    local frame = GameGetFrameNum()
    step_active_teleport(frame)
    if ctx.is_host then
        local raw_seed = current_seed_str()
        local num_seed = tonumber(raw_seed)
        if num_seed ~= nil and num_seed > 0 and reported_world_seed ~= raw_seed then
            reported_world_seed = raw_seed
            if tostring(ctx.proxy_opt.proxy_seed or "") ~= raw_seed then
                ctx.proxy_opt.proxy_seed = raw_seed
                net.proxy_send("actual_world_seed", raw_seed)
            end
        end
    end
    local ent = ctx.my_player and ctx.my_player.entity
    if not restore_checked then
        if frame >= 15 then
            if is_local_player_dead(ent) then
                restore_checked = true
                load_spawn_flags()
                mark_left_spawn()
                autosave_seq = tonumber(GlobalsGetValue("ew_autosave_seq", "0")) or 0
                mark_existing_backup_dead()
                last_save_frame = frame
                return
            end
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
    load_spawn_flags()
    if not hm_loaded_from_globals then
        hm_loaded_from_globals = true
        local gx = tonumber(GlobalsGetValue("ew_last_hm_x", ""))
        local gy = tonumber(GlobalsGetValue("ew_last_hm_y", ""))
        if gx ~= nil and gy ~= nil and gy > 800 and last_hm_pos == nil then
            record_hm_local(gx, gy)
        end
    end
    if frame % 30 == 12 then
        if
            ent ~= nil
            and EntityGetIsAlive(ent)
            and not ctx.my_player.currently_polymorphed
            and not pending_dead_restore
            and not is_local_player_dead(ent)
        then
            local px, py = EntityGetTransform(ent)
            if px ~= nil and py ~= nil then
                if not has_left_spawn and (py >= 400 or math.abs(px - 227) > 900) then
                    mark_left_spawn()
                end
                local in_hm_now = false
                if py > 800 then
                    local cx, cy = canonical_hm_pos(px, py)
                    local rec_x, rec_y
                    if cx ~= nil and cy ~= nil then
                        rec_x, rec_y = cx, cy
                        in_hm_now = true
                    elseif
                        is_in_holy_mountain(px, py)
                        and not RaytraceSurfaces(px - 6, py - 6, px + 6, py + 6)
                    then
                        rec_x, rec_y = math.floor(px), math.floor(py)
                        in_hm_now = true
                    end
                    if
                        rec_x ~= nil
                        and (
                            last_hm_pos == nil
                            or math.abs(rec_x - last_hm_pos.x) > 600
                            or math.abs(rec_y - last_hm_pos.y) > 250
                        )
                    then
                        rpc.record_hm_visit(rec_x, rec_y)
                    end
                end
                if in_hm_now and not was_in_hm then
                    hm_entry_save_pending = true
                end
                was_in_hm = in_hm_now
            end
        end
    end
    if not late_join_hint_shown and frame >= 60 and frame % 30 == 0 then
        if module.can_warp_to_hm() then
            late_join_hint_shown = true
            GamePrint("Click [Warp to HM] (bottom-right) to warp to the team's Holy Mountain")
        end
    end
    if active_teleport ~= nil or pending_dead_restore then
        return
    end
    if is_local_player_dead(ent) then
        return
    end
    local due_periodic = (frame - last_save_frame) >= AUTOSAVE_INTERVAL_FRAMES
    local due_change = false
    if not due_periodic and (frame - last_save_frame) >= MIN_SAVE_GAP_FRAMES then
        if hm_entry_save_pending then
            due_change = true
        elseif frame % 60 == 43 then
            local perks = perk_fns.get_my_perks() or {}
            if perk_signature(perks) ~= last_perk_sig then
                due_change = true
            elseif ent ~= nil and inventory_signature(ent) ~= last_inv_sig then
                due_change = true
            end
        end
    end
    if due_periodic or due_change then
        write_backup(frame)
    end
end

return module

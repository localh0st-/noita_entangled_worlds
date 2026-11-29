local world_ffi = require("noitapatcher.nsew.world_ffi")
local world = dofile_once("mods/quant.ew/files/system/world_sync/world.lua")
local rect = require("noitapatcher.nsew.rect")
local ffi = require("ffi")

-- local rpc = net.new_rpc_namespace()

--local rect_optimiser = rect.Optimiser_new()
local encoded_area = world.EncodedArea()

local world_sync = {}

-- The inbound decode used to be a per-pixel Lua/FFI loop (world.decode), which
-- is the most expensive thing on the receive path. The native implementation
-- calls the same NoitaPatcher-resolved game functions.
--
-- On by default. The setting is the way to turn it back off without shipping a
-- new build; it is read once here, so a change applies on the next game start.
-- It replaced quant.ew.rust_world_decode, which defaulted to off - a new id so
-- that value, saved by anyone who ever loaded that build, is not carried over.
local use_rust_decode = ModSettingGet("quant.ew.native_world_decode")
if use_rust_decode == nil then
    use_rust_decode = true
end
local rust_decode_ready = false

-- Number of native decode failures tolerated before giving up on it for the
-- session. A failure means the blob was rejected or the decode raised, so the
-- packet is dropped either way; falling back on the very first one would let a
-- single malformed packet silently move every later chunk onto the slow path.
local RUST_DECODE_MAX_FAILURES = 3
local rust_decode_failures = 0
local last_decoded_pixels = 0

local KEY_WORLD_FRAME = 0
local KEY_WORLD_END = 1

local CHUNK_SIZE = 128

local HOT_COOLDOWN_FRAMES = 30
local INBOUND_SUPPRESS_FRAMES = 60
local MAX_HOT_CHUNKS_PER_TICK = 4
-- Cap inbound chunk decodes per frame so intense explosion/fire scenes cannot
-- snowball into a multi-second-per-frame backlog on clients. Incoming updates
-- for the same chunk coalesce in `pending_decode` before decoding.
local DECODE_BUDGET_SECS = 0.004

local iter_fast = 0

local iter_slow = 0

local iter_slow_2 = 0

local hot_cursor = 0

--[[local function do_benchmark()
    local world_ffi = require("noitapatcher.nsew.world_ffi")
    local grid_world = world_ffi.get_grid_world()
    local chunk_map = grid_world.vtable.get_chunk_map(grid_world)
    local start = GameGetRealWorldTimeSinceStarted()
    local iters = 10000
    for i=1, iters do
        world.encode_area(chunk_map, 0, 0, 128, 128, encode_area)
        -- world_ffi.get_cell(chunk_map, 0, 0)
    end
    local end_time = GameGetRealWorldTimeSinceStarted()
    local elapsed = (end_time - start) * 1000 * 1000 * 1000 / (iters * 128 * 128)
    print("Benchmark:", elapsed, "ns/pixel")
end]]

function world_sync.on_world_initialized()
    local c = 0
    while true do
        local name = CellFactory_GetName(c)
        if name == "unknown" then
            break
        end
        c = c + 1
    end
    c = c - 1
    print("Last material id: " .. c)
    world.last_material_id = c

    -- Hand the world functions NoitaPatcher resolved to ewext, so the inbound
    -- decode can run natively. If anything here fails we simply keep using the
    -- Lua decode below.
    if use_rust_decode then
        local ok, err = pcall(function()
            ewext.init_world_decode(
                tonumber(ffi.cast("intptr_t", world_ffi.get_cell)),
                tonumber(ffi.cast("intptr_t", world_ffi.chunk_loaded)),
                tonumber(ffi.cast("intptr_t", world_ffi.remove_cell)),
                tonumber(ffi.cast("intptr_t", world_ffi.construct_cell)),
                c
            )
        end)
        if ok then
            rust_decode_ready = true
            print("World decode: native")
        else
            rust_decode_ready = false
            print("World decode: falling back to Lua (" .. tostring(err) .. ")")
        end
    else
        print("World decode: Lua (disabled by setting)")
    end
    -- do_benchmark()
end

local announced_chunks = {}
local pending_resync = {}
local awaiting_resync = {}
local last_encoded_blob = {}
local hot_chunks = {}
local last_inbound_frame = {}
local pending_decode = {}
local pending_decode_count = 0
local next_decode_seq = 0
local pending_world_acks = {}
local decode_chunks_window = 0
local decode_chunks_per_sec = 0
local decode_window_start = 0
local last_decode_ms = 0
local last_world_num = nil
local drain_pending_decodes

local function compare_decode_candidates(a, b)
    if a.blocks_ack ~= b.blocks_ack then
        return a.blocks_ack
    end
    if a.dist2 ~= b.dist2 then
        return a.dist2 < b.dist2
    end
    return a.seq < b.seq
end

local function compare_hot_candidates(a, b)
    if a.ring ~= b.ring then
        return a.ring < b.ring
    end
    if a.cx ~= b.cx then
        return a.cx < b.cx
    end
    return a.cy < b.cy
end

local function mark_chunk_inbound_applied(key)
    if key ~= nil then
        last_inbound_frame[key] = GameGetFrameNum()
        hot_chunks[key] = nil
        last_encoded_blob[key] = nil
    end
end

local function chunk_key(cx, cy)
    return cx .. ":" .. cy
end

local function is_resync_blocked(key, frame)
    if pending_decode[key] ~= nil or pending_resync[key] ~= nil then
        return true
    end
    local wait_frame = awaiting_resync[key]
    if wait_frame ~= nil then
        if frame - wait_frame < 60 then
            return true
        end
        awaiting_resync[key] = nil
    end
    return false
end

-- When host_world_priority is enabled: Host Rings 0..2 use priority 0..2,
-- Client Rings 0..2 use priority 4..6, and offscreen Ring 3 uses 8 (host)
-- or 9 (client). When disabled, all peers use 0..2 and Ring 3 uses 3.
local function get_base_priority()
    local host_priority = ctx.proxy_opt.host_world_priority ~= false
    return (host_priority and not ctx.is_host) and 4 or 0
end

local function get_outer_priority()
    local host_priority = ctx.proxy_opt.host_world_priority ~= false
    return host_priority and (ctx.is_host and 8 or 9) or 3
end

local function should_keep_chunk(chx, chy, x, y, cx, cy, is_notplayer)
    local near_cam = chx <= cx + 2 and chx >= cx - 2 and chy <= cy + 2 and chy >= cy - 2
    if math.abs(x - cx) > 2 or math.abs(y - cy) > 2 or is_notplayer then
        local near_player = chx <= x + 2 and chx >= x - 2 and chy <= y + 2 and chy >= y - 2
        return near_player or near_cam
    end
    local near_player = chx <= x + 3 and chx >= x - 3 and chy <= y + 3 and chy >= y - 3
    return near_player or near_cam
end

local function send_chunks(cx, cy, sent_this_frame)
    local key = chunk_key(cx, cy)
    local frame = GameGetFrameNum()
    if is_resync_blocked(key, frame) then
        return false
    end
    local chx, chy = cx * CHUNK_SIZE, cy * CHUNK_SIZE
    local crect = rect.Rectangle(chx, chy, chx + CHUNK_SIZE, chy + CHUNK_SIZE)
    -- DoesWorldExistAt uses inclusive bounds whereas encode_area uses half-open
    -- [left, right), so subtract 1 on right/bottom to avoid waiting for the next
    -- 512x512 Noita chunk on every 4th 128x128 chunk boundary.
    if DoesWorldExistAt(crect.left, crect.top, crect.right - 1, crect.bottom - 1) then
        local area = world.encode_area(crect.left, crect.top, crect.right, crect.bottom, encoded_area)
        if area ~= nil then
            --if ctx.proxy_opt.debug then
            --     GameCreateSpriteForXFrames("mods/quant.ew/files/resource/debug/box_128x128.png", crect.left+64, crect.top + 64, true, 0, 0, 11, true)
            --end
            local str = ffi.string(area, world.encoded_size(area))
            local prev_blob = last_encoded_blob[key]
            last_encoded_blob[key] = str
            if prev_blob ~= nil and prev_blob ~= str then
                if frame - (last_inbound_frame[key] or -999999) >= INBOUND_SUPPRESS_FRAMES then
                    local entry = hot_chunks[key]
                    if entry ~= nil then
                        entry.until_frame = frame + HOT_COOLDOWN_FRAMES
                    else
                        hot_chunks[key] = { cx = cx, cy = cy, until_frame = frame + HOT_COOLDOWN_FRAMES }
                    end
                end
            end
            net.proxy_bin_send(KEY_WORLD_FRAME, str)
            announced_chunks[key] = { cx, cy }
            if sent_this_frame ~= nil then
                sent_this_frame[key] = true
            end
            return true
        end
    end
    return false
end
local int = 4 -- ctx.proxy_opt.world_sync_interval
local last_pos_sent = nil

local function get_all_chunks(ocx, ocy, pos_data, priority, give_0)
    local frame = GameGetFrameNum()
    local fast_int = math.max(1, math.floor(int / 2))
    local odd_phase = fast_int > 1 and 1 or 0
    local sent_pos = false
    local function next_pos_data()
        if not sent_pos then
            sent_pos = true
            return pos_data
        end
        return tostring(ctx.proxy_opt.world_num)
    end
    local can_push_extra = priority < 16 and not GameHasFlagRun("ending_game_completed")
    local is_fast_tick = frame % fast_int == 0
    local run_hot_lane = can_push_extra and is_fast_tick
    local sent_this_frame = run_hot_lane and {} or nil

    -- Ring 0 (center chunk): every `fast_int` frames (2 frames / 30 Hz at default int=4).
    -- Ring 1 (8 onscreen chunks around player): 4 chunks per `fast_int` frames
    -- (full ring every 4 frames / 15 Hz at default int=4, 4x faster than before).
    if is_fast_tick then
        send_chunks(ocx, ocy, sent_this_frame)
        local pri = priority
        if give_0 and priority >= 16 then
            pri = get_base_priority()
        end
        net.proxy_bin_send(KEY_WORLD_END, string.char(pri) .. next_pos_data())

        if iter_fast == 0 then
            send_chunks(ocx + 1, ocy, sent_this_frame)
            send_chunks(ocx + 1, ocy + 1, sent_this_frame)
            send_chunks(ocx, ocy + 1, sent_this_frame)
            send_chunks(ocx - 1, ocy + 1, sent_this_frame)
        else
            send_chunks(ocx - 1, ocy, sent_this_frame)
            send_chunks(ocx - 1, ocy - 1, sent_this_frame)
            send_chunks(ocx, ocy - 1, sent_this_frame)
            send_chunks(ocx + 1, ocy - 1, sent_this_frame)
        end
        net.proxy_bin_send(KEY_WORLD_END, string.char(math.min(priority + 1, 16)) .. next_pos_data())
        iter_fast = (iter_fast + 1) % 2
    end
    -- Ring 2 (16 outer onscreen chunks): 4 chunks per `fast_int` frames on the
    -- alternating phase (full ring every 8 frames / 7.5 Hz at default int=4,
    -- 4x faster than before).
    if frame % fast_int == odd_phase then
        if iter_slow == 0 then
            send_chunks(ocx + 2, ocy - 1, sent_this_frame)
            send_chunks(ocx + 2, ocy, sent_this_frame)
            send_chunks(ocx + 2, ocy + 1, sent_this_frame)
            send_chunks(ocx + 2, ocy + 2, sent_this_frame)
        elseif iter_slow == 1 then
            send_chunks(ocx + 1, ocy + 2, sent_this_frame)
            send_chunks(ocx, ocy + 2, sent_this_frame)
            send_chunks(ocx - 1, ocy + 2, sent_this_frame)
            send_chunks(ocx - 2, ocy + 2, sent_this_frame)
        elseif iter_slow == 2 then
            send_chunks(ocx - 2, ocy + 1, sent_this_frame)
            send_chunks(ocx - 2, ocy, sent_this_frame)
            send_chunks(ocx - 2, ocy - 1, sent_this_frame)
            send_chunks(ocx - 2, ocy - 2, sent_this_frame)
        else
            send_chunks(ocx - 1, ocy - 2, sent_this_frame)
            send_chunks(ocx, ocy - 2, sent_this_frame)
            send_chunks(ocx + 1, ocy - 2, sent_this_frame)
            send_chunks(ocx + 2, ocy - 2, sent_this_frame)
        end
        net.proxy_bin_send(KEY_WORLD_END, string.char(math.min(priority + 2, 16)) .. next_pos_data())
        iter_slow = (iter_slow + 1) % 4
    end
    -- Ring 3 (24 offscreen chunks): 4 chunks every `int` frames (full ring
    -- every 24 frames / 2.5 Hz at default int=4). Always yields to any peer
    -- that has the chunk onscreen.
    local ring3_phase = math.min(3, int - 1)
    if can_push_extra and frame % int == ring3_phase then
        if iter_slow_2 == 0 then
            send_chunks(ocx + 3, ocy, sent_this_frame)
            send_chunks(ocx + 3, ocy + 1, sent_this_frame)
            send_chunks(ocx + 3, ocy + 2, sent_this_frame)
            send_chunks(ocx + 3, ocy + 3, sent_this_frame)
        elseif iter_slow_2 == 1 then
            send_chunks(ocx + 2, ocy + 3, sent_this_frame)
            send_chunks(ocx + 1, ocy + 3, sent_this_frame)
            send_chunks(ocx, ocy + 3, sent_this_frame)
            send_chunks(ocx - 1, ocy + 3, sent_this_frame)
        elseif iter_slow_2 == 2 then
            send_chunks(ocx - 2, ocy + 3, sent_this_frame)
            send_chunks(ocx - 3, ocy + 3, sent_this_frame)
            send_chunks(ocx - 3, ocy + 2, sent_this_frame)
            send_chunks(ocx - 3, ocy + 1, sent_this_frame)
        elseif iter_slow_2 == 3 then
            send_chunks(ocx - 3, ocy, sent_this_frame)
            send_chunks(ocx - 3, ocy - 1, sent_this_frame)
            send_chunks(ocx - 3, ocy - 2, sent_this_frame)
            send_chunks(ocx - 3, ocy - 3, sent_this_frame)
        elseif iter_slow_2 == 4 then
            send_chunks(ocx - 2, ocy - 3, sent_this_frame)
            send_chunks(ocx - 1, ocy - 3, sent_this_frame)
            send_chunks(ocx, ocy - 3, sent_this_frame)
            send_chunks(ocx + 1, ocy - 3, sent_this_frame)
        else
            send_chunks(ocx + 2, ocy - 3, sent_this_frame)
            send_chunks(ocx + 3, ocy - 3, sent_this_frame)
            send_chunks(ocx + 3, ocy - 2, sent_this_frame)
            send_chunks(ocx + 3, ocy - 1, sent_this_frame)
        end
        net.proxy_bin_send(KEY_WORLD_END, string.char(get_outer_priority()) .. next_pos_data())
        iter_slow_2 = (iter_slow_2 + 1) % 6
    end
    -- Activity-driven hot fast-lane: re-sync recently modified Ring 1 and Ring 2
    -- chunks at Ring 0 cadence (`fast_int`), capped and round-robined so heavy
    -- floods/fires stay smooth without blowing up CPU or starving other chunks.
    if run_hot_lane then
        local candidates = {}
        for key, info in pairs(hot_chunks) do
            if info.until_frame < frame then
                hot_chunks[key] = nil
            elseif not sent_this_frame[key] and not is_resync_blocked(key, frame) then
                local ring = math.max(math.abs(info.cx - ocx), math.abs(info.cy - ocy))
                if ring == 1 or ring == 2 then
                    candidates[#candidates + 1] = {
                        cx = info.cx,
                        cy = info.cy,
                        ring = ring,
                    }
                end
            end
        end
        local count = #candidates
        if count > 0 then
            table.sort(candidates, compare_hot_candidates)
            local hot_cap = tonumber(ctx.proxy_opt.world_sync_hot_cap) or MAX_HOT_CHUNKS_PER_TICK
            local take = math.min(count, math.max(1, math.floor(hot_cap)))
            local start = hot_cursor % count
            local hot_by_ring = { {}, {} }
            for i = 0, take - 1 do
                local cand = candidates[((start + i) % count) + 1]
                local bucket = hot_by_ring[cand.ring]
                bucket[#bucket + 1] = cand
            end
            hot_cursor = (start + take) % count
            for ring = 1, 2 do
                local bucket = hot_by_ring[ring]
                if #bucket > 0 then
                    local sent_any = false
                    for i = 1, #bucket do
                        if send_chunks(bucket[i].cx, bucket[i].cy, sent_this_frame) then
                            sent_any = true
                        end
                    end
                    if sent_any then
                        net.proxy_bin_send(KEY_WORLD_END, string.char(math.min(priority + ring, 16)) .. next_pos_data())
                    end
                end
            end
        end
    end
    return sent_pos
end

local function discover_new_chunks(ocx, ocy, cx, cy, is_notplayer, base_pri, pos_data)
    local seen = {}
    local newly_ready = {}
    local function consider(tx, ty)
        local key = chunk_key(tx, ty)
        if seen[key] or announced_chunks[key] ~= nil or pending_resync[key] ~= nil then
            return
        end
        seen[key] = true
        local chx, chy = tx * CHUNK_SIZE, ty * CHUNK_SIZE
        if DoesWorldExistAt(chx, chy, chx + CHUNK_SIZE - 1, chy + CHUNK_SIZE - 1) then
            local dx, dy = tx - cx, ty - cy
            table.insert(newly_ready, { tx, ty, dx * dx + dy * dy })
        end
    end

    local pr = (math.abs(cx - ocx) > 2 or math.abs(cy - ocy) > 2 or is_notplayer) and 2 or 3
    for dx = -pr, pr do
        for dy = -pr, pr do
            consider(ocx + dx, ocy + dy)
        end
    end
    for dx = -2, 2 do
        for dy = -2, 2 do
            consider(cx + dx, cy + dy)
        end
    end

    if #newly_ready == 0 then
        return false
    end
    table.sort(newly_ready, function(a, b)
        return a[3] < b[3]
    end)

    local sent_any = false
    local limit = math.min(#newly_ready, 6)
    for i = 1, limit do
        if send_chunks(newly_ready[i][1], newly_ready[i][2]) then
            sent_any = true
        end
    end
    if sent_any then
        local discover_pri = base_pri >= 16 and 16 or get_outer_priority()
        net.proxy_bin_send(KEY_WORLD_END, string.char(discover_pri) .. pos_data)
    end
    return sent_any
end

function world_sync.on_world_update()
    if ctx.run_ended then
        return
    end
    local frame = GameGetFrameNum()
    if frame % 30 == 0 then
        local override_int = tonumber(ctx.proxy_opt.world_sync_interval)
        local raw_int = (override_int ~= nil and override_int > 0) and override_int
            or tonumber(ModSettingGet("quant.ew.world_sync"))
            or 4
        int = math.max(1, math.floor(raw_int + 0.5))
    end
    local world_num = ctx.proxy_opt.world_num
    if last_world_num ~= world_num then
        last_world_num = world_num
        announced_chunks = {}
        pending_resync = {}
        awaiting_resync = {}
        last_encoded_blob = {}
        hot_chunks = {}
        last_inbound_frame = {}
        pending_decode = {}
        pending_decode_count = 0
        pending_world_acks = {}
        hot_cursor = 0
        last_pos_sent = nil
    end
    local cx, cy = GameGetCameraPos()
    cx, cy = math.floor(cx / CHUNK_SIZE), math.floor(cy / CHUNK_SIZE)
    local player_data = ctx.my_player
    if not EntityGetIsAlive(player_data.entity) then
        drain_pending_decodes(cx, cy, cx, cy, false, false)
        return
    end
    local px, py = EntityGetTransform(player_data.entity)
    -- Original Chunk x/y
    local ocx, ocy = math.floor(px / CHUNK_SIZE), math.floor(py / CHUNK_SIZE)
    local is_notplayer = EntityHasTag(ctx.my_player.entity, "ew_notplayer") or GameHasFlagRun("ending_game_completed")
    drain_pending_decodes(cx, cy, ocx, ocy, is_notplayer, true)
    local n = is_notplayer and 1 or 0

    -- Prune chunks that left the active window so re-entering them triggers
    -- immediate discovery again.
    for key, coord in pairs(announced_chunks) do
        if not should_keep_chunk(coord[1], coord[2], ocx, ocy, cx, cy, is_notplayer) then
            announced_chunks[key] = nil
            last_encoded_blob[key] = nil
            hot_chunks[key] = nil
            last_inbound_frame[key] = nil
        end
    end
    for key, info in pairs(hot_chunks) do
        if info.until_frame < frame or not should_keep_chunk(info.cx, info.cy, ocx, ocy, cx, cy, is_notplayer) then
            hot_chunks[key] = nil
        end
    end
    for key, in_frame in pairs(last_inbound_frame) do
        if frame - in_frame >= INBOUND_SUPPRESS_FRAMES then
            last_inbound_frame[key] = nil
        end
    end

    -- Request full resyncs for any inbound chunks that arrived while their
    -- 512x512 Noita chunk was not yet loaded locally.
    for key, coord in pairs(pending_resync) do
        local rcx, rcy = coord[1], coord[2]
        if not should_keep_chunk(rcx, rcy, ocx, ocy, cx, cy, is_notplayer) then
            pending_resync[key] = nil
        else
            local chx, chy = rcx * CHUNK_SIZE, rcy * CHUNK_SIZE
            if DoesWorldExistAt(chx, chy, chx + CHUNK_SIZE - 1, chy + CHUNK_SIZE - 1) then
                pending_resync[key] = nil
                awaiting_resync[key] = frame
                net.proxy_send("resync_chunk", rcx .. " " .. rcy)
            end
        end
    end

    local full_pos = ocx .. ":" .. ocy .. ":" .. cx .. ":" .. cy .. ":" .. n .. ":" .. world_num
    local pos_changed = full_pos ~= last_pos_sent
    local pos_data
    if pos_changed or frame % (int * 4) == 0 then
        pos_data = full_pos
    else
        pos_data = tostring(world_num)
    end
    local sent_pos
    local base_pri = get_base_priority()
    local is_far_spectating = (math.abs(cx - ocx) > 2 or math.abs(cy - ocy) > 2)
        and ctx.spectating_over_peer_id ~= nil
        and ctx.spectating_over_peer_id ~= ctx.my_id
    if is_far_spectating then
        base_pri = 16
        if frame % 3 ~= 2 then
            sent_pos = get_all_chunks(cx, cy, pos_data, 16, false)
        else
            sent_pos = get_all_chunks(ocx, ocy, pos_data, 16, not is_notplayer)
        end
    else
        if EntityHasTag(ctx.my_player.entity, "ew_notplayer") then
            base_pri = 16
        end
        sent_pos = get_all_chunks(ocx, ocy, pos_data, base_pri, false)
    end

    -- Immediately announce newly loaded chunks in the active player + camera
    -- window instead of waiting up to 1s+ for Ring 2 / Ring 3 round-robin.
    local discover_pos = sent_pos and tostring(world_num) or pos_data
    if discover_new_chunks(ocx, ocy, cx, cy, is_notplayer, base_pri, discover_pos) then
        sent_pos = true
    end

    if pos_changed then
        if not sent_pos then
            -- Immediately notify the proxy of chunk/camera movement even on an
            -- off-cadence frame so should_kill does not unload new chunks.
            net.proxy_bin_send(KEY_WORLD_END, string.char(base_pri) .. full_pos)
        end
        last_pos_sent = full_pos
    end
end

local PixelRun_const_ptr = ffi.typeof("struct PixelRun const*")
local EncodedAreaHeader_const_ptr = ffi.typeof("struct EncodedAreaHeader const*")
local ENCODED_HEADER_SIZE = ffi.sizeof(world.EncodedAreaHeader)

local function apply_world_data(datum)
    local applied_key = nil
    if #datum >= ENCODED_HEADER_SIZE then
        local header = ffi.cast(EncodedAreaHeader_const_ptr, ffi.cast("char const*", datum))
        local x, y, w, h = header.x, header.y, header.width, header.height
        local rcx, rcy = math.floor(x / CHUNK_SIZE), math.floor(y / CHUNK_SIZE)
        local key = chunk_key(rcx, rcy)
        if not DoesWorldExistAt(x, y, x + w, y + h) then
            -- Defer instead of silently dropping all pixels into an unloaded
            -- 512x512 chunk; on_world_update will request a full resend once
            -- Noita finishes streaming this chunk in.
            pending_resync[key] = { rcx, rcy }
            return
        end
        pending_resync[key] = nil
        awaiting_resync[key] = nil
        applied_key = key
    end

    if rust_decode_ready then
        -- `datum` is a Lua string and stays alive across this call, so passing
        -- its address is safe.
        local ptr = tonumber(ffi.cast("intptr_t", ffi.cast("const char*", datum)))
        local ok, res = pcall(ewext.decode_area, ptr, #datum)
        if ok then
            last_decoded_pixels = res or 0
            mark_chunk_inbound_applied(applied_key)
            return
        end
        -- Drop this packet rather than retrying it in Lua. decode_area's error
        -- is usually its header/run-count validation rejecting the blob, and
        -- world.decode does no such validation - handing it a buffer the
        -- validator refused is how a bad packet gets to walk off the end of it.
        rust_decode_failures = rust_decode_failures + 1
        print(
            "Native world decode failed ("
                .. rust_decode_failures
                .. "/"
                .. RUST_DECODE_MAX_FAILURES
                .. "), dropping packet: "
                .. tostring(res)
        )
        if rust_decode_failures >= RUST_DECODE_MAX_FAILURES then
            rust_decode_ready = false
            print("Native world decode failed too often, reverting to Lua for the rest of the session")
        end
        return
    end
    local grid_world = world_ffi.get_grid_world()
    local header = ffi.cast(EncodedAreaHeader_const_ptr, ffi.cast("char const*", datum))
    local runs = ffi.cast(PixelRun_const_ptr, ffi.cast("const char*", datum) + ENCODED_HEADER_SIZE)
    world.decode(grid_world, header, runs)
    mark_chunk_inbound_applied(applied_key)
end

local function flush_ready_world_acks()
    if #pending_world_acks == 0 then
        return
    end
    local min_pending_seq = nil
    if pending_decode_count > 0 then
        for _, entry in pairs(pending_decode) do
            if min_pending_seq == nil or entry.seq < min_pending_seq then
                min_pending_seq = entry.seq
            end
        end
    end
    local remaining = {}
    for i = 1, #pending_world_acks do
        local ack = pending_world_acks[i]
        if min_pending_seq == nil or ack.wait_seq < min_pending_seq then
            net.proxy_send("world_ack", ack.epoch)
        else
            remaining[#remaining + 1] = ack
        end
    end
    pending_world_acks = remaining
end

drain_pending_decodes = function(cx, cy, ocx, ocy, is_notplayer, prune_window)
    if pending_decode_count == 0 then
        flush_ready_world_acks()
        return
    end
    local ack_limit_seq = #pending_world_acks > 0 and pending_world_acks[1].wait_seq or nil
    local queue = {}
    for key, entry in pairs(pending_decode) do
        if prune_window and not should_keep_chunk(entry.cx, entry.cy, ocx, ocy, cx, cy, is_notplayer) then
            pending_decode[key] = nil
            pending_decode_count = pending_decode_count - 1
        else
            local dx = entry.cx - cx
            local dy = entry.cy - cy
            entry.dist2 = dx * dx + dy * dy
            entry.blocks_ack = ack_limit_seq ~= nil and entry.seq <= ack_limit_seq
            queue[#queue + 1] = entry
        end
    end
    if #queue > 1 then
        table.sort(queue, compare_decode_candidates)
    end
    local budget_ms = tonumber(ctx.proxy_opt.world_sync_decode_budget_ms)
    local budget_secs = (budget_ms ~= nil and budget_ms > 0) and (budget_ms / 1000.0) or DECODE_BUDGET_SECS
    local decode_start = GameGetRealWorldTimeSinceStarted()
    local decoded_now = 0
    for i = 1, #queue do
        if i > 1 and (GameGetRealWorldTimeSinceStarted() - decode_start) >= budget_secs then
            break
        end
        local entry = queue[i]
        pending_decode[entry.key] = nil
        pending_decode_count = pending_decode_count - 1
        apply_world_data(entry.datum)
        decoded_now = decoded_now + 1
    end
    local decode_end = GameGetRealWorldTimeSinceStarted()
    last_decode_ms = (decode_end - decode_start) * 1000.0
    decode_chunks_window = decode_chunks_window + decoded_now
    if decode_window_start == 0 then
        decode_window_start = decode_end
    elseif decode_end - decode_window_start >= 1.0 then
        decode_chunks_per_sec = math.floor(decode_chunks_window / (decode_end - decode_window_start) + 0.5)
        decode_chunks_window = 0
        decode_window_start = decode_end
    end
    flush_ready_world_acks()
end

function world_sync.handle_world_data(datum)
    if #datum >= ENCODED_HEADER_SIZE then
        local header = ffi.cast(EncodedAreaHeader_const_ptr, ffi.cast("char const*", datum))
        local rcx, rcy = math.floor(header.x / CHUNK_SIZE), math.floor(header.y / CHUNK_SIZE)
        local key = chunk_key(rcx, rcy)
        next_decode_seq = next_decode_seq + 1
        local existing = pending_decode[key]
        if existing ~= nil then
            -- Coalesce in-place: keep the earliest undecoded seq so any pending
            -- world_ack still waits until this chunk's latest snapshot is applied.
            existing.datum = datum
        else
            pending_decode[key] = {
                key = key,
                cx = rcx,
                cy = rcy,
                datum = datum,
                seq = next_decode_seq,
            }
            pending_decode_count = pending_decode_count + 1
        end
        return
    end
    apply_world_data(datum)
end

-- Pixels the last native decode actually wrote, and how many blobs it has
-- rejected so far. Exposed for debugging rather than logged: a chunk arrives
-- many times a second, so printing per decode would be unreadable and would
-- itself cost more than the decode.
function world_sync.native_decode_stats()
    return last_decoded_pixels, rust_decode_failures, rust_decode_ready
end

function world_sync.decode_diagnostics()
    local now = GameGetRealWorldTimeSinceStarted()
    if decode_window_start ~= 0 and now - decode_window_start >= 1.5 then
        decode_chunks_per_sec = 0
        decode_chunks_window = 0
        decode_window_start = now
        last_decode_ms = 0
    end
    local budget_ms = tonumber(ctx.proxy_opt.world_sync_decode_budget_ms) or (DECODE_BUDGET_SECS * 1000.0)
    return pending_decode_count, decode_chunks_per_sec, last_decode_ms, rust_decode_ready, budget_ms
end

net.net_handling.proxy[0] = function(_, value)
    world_sync.handle_world_data(value)
end

net.net_handling.proxy.world_ack = function(_, value)
    if pending_decode_count == 0 then
        net.proxy_send("world_ack", value)
    else
        pending_world_acks[#pending_world_acks + 1] = {
            epoch = value,
            wait_seq = next_decode_seq,
        }
    end
end

return world_sync

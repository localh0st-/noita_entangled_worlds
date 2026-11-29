local rpc = net.new_rpc_namespace()

local gui = GuiCreate()

local module = {}

local pings = {}

local in_camera_ref

-- "Borrowed" from MK VIII QF 2-puntaa NAVAL-ASE in Noita discord server.
-- https://discord.com/channels/453998283174576133/632303734877192192/1178002118368559175
local function world2gui(x, y)
    in_camera_ref = in_camera_ref or false

    local w, h = GuiGetScreenDimensions(gui)

    local vres_scaling_factor = w
        / (MagicNumbersGetValue("VIRTUAL_RESOLUTION_X") + MagicNumbersGetValue("VIRTUAL_RESOLUTION_OFFSET_X"))
    local cam_x, cam_y = GameGetCameraPos()
    x, y = w / 2 + vres_scaling_factor * (x - cam_x), h / 2 + vres_scaling_factor * (y - cam_y)

    return x, y, vres_scaling_factor
end

function module.on_world_update()
    GuiStartFrame(gui)

    GuiZSet(gui, 11)

    local ccx, ccy = GameGetCameraPos()
    local csx, csy, tcw, tch = GameGetCameraBounds()

    local cw = tcw - 10
    local ch = tch - 10
    local half_cw = cw / 2
    local half_ch = ch / 2

    local gui_id = 2

    local rebind = tonumber(ModSettingGet("quant.ew.rebind_ping") or 42)
    if
        (not EntityHasTag(ctx.my_player.entity, "polymorphed") or EntityHasTag(ctx.my_player.entity, "ew_notplayer"))
        and (
            ((rebind == 42 and InputIsMouseButtonJustDown(3)) or (rebind ~= 42 and InputIsKeyJustDown(rebind)))
            or (not (ModSettingGet("quant.ew.no_gamepad") or false) and InputIsJoystickButtonJustDown(0, 18))
        )
    then
        local x, y
        if GameGetIsGamepadConnected() then
            local tx, ty
            if ctx.spectating_over_peer_id == nil or ctx.spectating_over_peer_id == ctx.my_id then
                tx, ty = EntityGetTransform(ctx.my_player.entity)
            else
                tx, ty = EntityGetTransform(ctx.players[ctx.spectating_over_peer_id].entity)
            end
            x, y = InputGetJoystickAnalogStick(0, 1)
            x, y = x * 60 + tx, y * 60 + ty
        else
            x, y = DEBUG_GetMouseWorld()
        end
        local kind = "ping"
        -- SDL2 scancodes: LSHIFT=225, RSHIFT=229, LCTRL=224, RCTRL=228
        if InputIsKeyDown(225) or InputIsKeyDown(229) then
            kind = "danger"
        elseif InputIsKeyDown(224) or InputIsKeyDown(228) then
            kind = "loot"
        end
        rpc.send_ping(x, y, kind)
    end

    local i = 1
    --ternary operators ahead
    local lifetime = (tonumber(ModSettingGet("quant.ew.ping_life") or 6) or 6) * 60
    local custom_scale = tonumber(ModSettingGet("quant.ew.ping_size") or 0) or 0
    local screen_w, screen_h = GuiGetScreenDimensions(gui)
    while i <= #pings do
        local pos = pings[i]
        local frame = pos[3]
        local peer_id = pos[4]
        local kind = pos[5] or "ping"
        local alpha = math.sqrt(1 - (GameGetFrameNum() - frame) / lifetime)
        if frame + lifetime < GameGetFrameNum() then
            table.remove(pings, i)
        else
            local px = pos[1]
            local py = pos[2]
            local player_dir_x = px - ccx
            local player_dir_y = py - ccy
            local dist_sq = player_dir_x * player_dir_x + player_dir_y * player_dir_y
            local dist_m = math.floor(math.sqrt(dist_sq) / 10 + 0.5)

            local outside = false

            -- Contain the arrow in screen rect.
            if player_dir_x > half_cw then
                player_dir_y = player_dir_y / (player_dir_x / half_cw)
                player_dir_x = half_cw
                outside = true
            end
            if player_dir_x < -half_cw then
                player_dir_y = player_dir_y / (player_dir_x / -half_cw)
                player_dir_x = -half_cw
                outside = true
            end
            if player_dir_y > half_ch then
                player_dir_x = player_dir_x / (player_dir_y / half_ch)
                player_dir_y = half_ch
                outside = true
            end
            if player_dir_y < -half_ch then
                player_dir_x = player_dir_x / (player_dir_y / -half_ch)
                player_dir_y = -half_ch
                outside = true
            end

            local img_path = "mods/quant.ew/files/system/player/tmp/" .. peer_id .. "_ping.png"
            local label_x, label_y
            if outside then
                local scale = math.max(1 / 6, 0.75 - math.atan((math.sqrt(dist_sq) - tch) / 1280) / math.pi)
                    + custom_scale
                local x, y = world2gui(ccx + player_dir_x, ccy + player_dir_y)
                GuiImage(
                    gui,
                    gui_id,
                    x,
                    y,
                    img_path,
                    alpha,
                    scale,
                    0,
                    math.atan2(player_dir_y, player_dir_x) + math.pi / 2
                )
                label_x, label_y = x, y + 6
            else
                local x, y = world2gui(pos[1], pos[2])
                x = x + (0.75 + custom_scale) * 7
                y = y + (0.75 + custom_scale) * 2
                GuiImage(gui, gui_id, x, y, img_path, alpha, 0.75 + custom_scale, 0, math.pi)
                label_x, label_y = x - 10, y + 6
            end
            gui_id = gui_id + 1

            local pdata = ctx.players[peer_id]
            local pname = (pdata ~= nil and pdata.name ~= nil and pdata.name ~= "") and pdata.name or ""
            local prefix = ""
            local r, g, b = 1, 1, 1
            if kind == "danger" then
                prefix = "[!] "
                r, g, b = 1, 0.35, 0.35
            elseif kind == "loot" then
                prefix = "[$] "
                r, g, b = 1, 0.85, 0.3
            end
            local label = prefix .. (pname ~= "" and (pname .. " (" .. dist_m .. "m)") or (dist_m .. "m"))
            local tw, th = GuiGetTextDimensions(gui, label)
            local tx = math.max(4, math.min(screen_w - tw - 4, label_x - tw / 2))
            local ty = math.max(4, math.min(screen_h - th - 4, label_y))
            GuiColorSetForNextWidget(gui, r, g, b, alpha)
            GuiText(gui, tx, ty, label)
            gui_id = gui_id + 1

            i = i + 1
        end
    end
end

rpc.opts_everywhere()
function rpc.send_ping(x, y, kind)
    table.insert(pings, { x, y, GameGetFrameNum(), ctx.rpc_peer_id, kind or "ping" })
end

return module

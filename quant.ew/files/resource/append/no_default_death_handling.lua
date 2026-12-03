local _ew_orig_on_player_died = OnPlayerDied

function OnPlayerDied(player_entity)
    if GlobalsGetValue("ew_active_session", "0") ~= "1" then
        if _ew_orig_on_player_died ~= nil then
            return _ew_orig_on_player_died(player_entity)
        end
        return
    end
    print("Default death handling prevented")
end

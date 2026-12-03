local _ew_orig_kick = kick

function kick(entity_who_kicked)
    local entity_id = GetUpdatedEntityID()
    local util = dofile_once("mods/quant.ew/files/resource/util_min.lua")
    if util.do_i_own(entity_id) then
        if _ew_orig_kick ~= nil then
            _ew_orig_kick(entity_who_kicked)
        end
    else
        CrossCall("ew_die_kicked", entity_id, entity_who_kicked)
    end
end

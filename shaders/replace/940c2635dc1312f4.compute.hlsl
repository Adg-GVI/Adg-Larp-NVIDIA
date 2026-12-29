// 940c2635dc1312f4, compute: CS_FinalGather_1_1_1_0, as 2dc364df5d3278b8 with the light that comes through thin things (leaves,
// cloth, skin), without a draw of its own for each pixel (C3LIGHT; docs/topics/bounced-light.md "The gather's draws").
// GPL-3.0-or-later: after Tequila's readable version (Ememas07). The switches and the whole text are in final_gather.hlsli.
#define GATHER_THIN 1
#include "final_gather.hlsli"

// 2dc364df5d3278b8, compute: CS_FinalGather_0_1_1_0, each pixel's bounced light and shine from the probes round it, without a
// draw of its own for each pixel (C3LIGHT; docs/topics/bounced-light.md "The gather's draws").
// GPL-3.0-or-later: after Tequila's readable version (Ememas07). The switches and the whole text are in final_gather.hlsli.
#define GATHER_THIN 0
#include "final_gather.hlsli"

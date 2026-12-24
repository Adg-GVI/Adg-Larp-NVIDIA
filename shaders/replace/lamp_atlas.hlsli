// The byte of the lamps' shadow atlas above Low (rt_local_shadows Medium, High, Ultra), in one place for every
// replacement that writes or reads it: the five traces and the two Poisson denoisers, here and in ../replace-nort.
// The two translated writers (eb9a057a81d18c42, e6ac855a4cddb16d) make the same byte by their rules in
// crates/larp-shader/src/emit/by_hash/code.rs. docs/topics/lamp-shadows.md "The atlas's byte".
//
// The title's own byte there is min(history, 3) << 6 | round(63 sqrt(v)), and every program of its tiled lighting
// (240 of them, TL_PS_*) reads the atlas as byte / 255, a plain visibility, whatever the level: a shadowed pixel with
// a settled history (0xc0) is then lit at 75 %, a lit one with a new history (0x3f) at 25 %. Here the visibility is
// in the upper six bits, linear as at Low and as a tile's flat value is, and the history in the lower two, counted
// down: a settled shadow is 0 exactly, as the flat dark tile beside it is (counted up it was 3/255, and the tiles
// of a shadow's edge showed as faint squares: run c3lamp1), and only a new pixel reads 3/255 too light.
uint lamp_atlas_byte(float visibility, uint history)
{
    return (uint(mad(63.0f, saturate(visibility), 0.5f)) << 2u) | (3u - min(history, 3u));
}
float lamp_atlas_visibility(uint b)
{
    return float((b >> 2u) & 63u) * (1.0f / 63.0f);
}
uint lamp_atlas_history(uint b)
{
    return 3u - (b & 3u);
}

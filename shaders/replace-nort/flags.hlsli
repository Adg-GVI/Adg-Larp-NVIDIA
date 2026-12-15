// flags.hlsli: the run's switch of this round's fixes (CGBJ C3NORT fx78, README "The fixes' switch",
// docs/topics/ray-tracing-off.md "The fixes' switch", "Counters"). One 32-bit word the host chooses (LARP_NORT_FLAGS: a
// mask; alternate:<s>:<mask>, the mask in odd windows of <s> seconds from the world's first frame and 0 in the even
// ones; cycle:<s>:<m0>,<m1>,.. (1-8 masks), window k of <s> seconds takes mask k mod n; 0 before the world's first
// frame), written by larp into the counters' buffer (u252 space1) at NORT_FLAGS_AT behind a submission when it changes
// (shader_replace.rs `NORT_FLAGS_AT`, a test holds the two equal): the same word for every replacement that reads it.
//
// A fix sits behind its bit: `if (nort_flag(<bit>)) { the fix } else { the old path }`, true = the fix. Bits:
//   0 room06bb   06bb closes a missed ray in the camera's room unless its surface lies beyond an opening or the ray
//                leaves through one (ray_out)
//   1 pane06bb   06bb takes a sample as a pane over the depth buffer by its own pixel where no pixel of the 3 x 3
//                holds its depth (an edge's sample refused)
//   2 seed34fb   34fb's seed and nort_now off for a young or no-history pixel
//   3 skyshare06bb 06bb, with bit 0: a missed ray that leaves through an opening keeps the sky's light by its elevation
//                (openings.hlsli nort_sky_share: none up to 9.2 degrees, all from 19.9), the rest the room's (r91, the
//                squares in the picture frame's glass: none in c3nortroom91; ray_low). In the default since r95. r91 took the
//                bit from round 78's him_b48d (retired: his pixels have an instance and a room; refused until r90)
//   4 flatfill   b48d, a pin and never a default (r96): by night a cell of the rooms answers a ray with its room's mean light
//                (roomcells.hlsli rc_fill_light), the most any change to the cells can do to the glow beside a lamp;
//                fills_capped. (fx78's edges559d had the bit: its settled_mixed counted 0 in every run; removed)
//   5 doorsees06bb 06bb, with bit 0: a reflected ray that leaves through an opening asks the camera's picture what stands in
//                it there (openings.hlsli nort_look): a drawn blind or a door's stile closes it (the picture's light of it,
//                else the room's; ray_shut), glass lets it out as before (r97: the title's portal is the whole door, so the
//                floor's reflection showed it as one sheet of sky). In the default since r98.
//                (fx78's casc0873 had the bit: it changed neither fault it was a suspect for; removed)
//   6 trail34fb  34fb's young pixel takes no seed (no neighbours' history); nort_now and the title's 1/N stay
//   7 daycells   b48d (and 3592's bit 14): a cell of the rooms that got no light yet while the outside was RC_DAY_SEEN or
//                more (roomcells.hlsli RC_LIT_BY_DAY) has no part of the day, so by day it gives the room's light in place
//                of its own (rc_fill_light, icr_light) and does not count in the room's mean (r94: rooms learnt at night
//                stay dark at noon; fills_unlearnt). r97, with bit 11: with the camera inside a cell answers by day only once
//                it got light with the room's daylight settled (RC_LIT_INSIDE, rc_settle: 480 frames from coming in or the
//                day gate's opening: a day load's first seconds are 50 times too bright and stayed in the cells out of
//                view), and the openings' light goes into the cells by place (rc_window; win_luma_x1024). Off in the
//                default until a run shows it act. (fill80's nofillb48d had the bit: retired in r87)
//   8 paneroom   06bb, with bit 0: a ray the room closes in, of a surface over the depth buffer (a pane, water), takes the
//                camera's room's cells' mean (roomcells.hlsli rc_mean), one light for the whole pane, not the bounce light
//                beside it (gi_beside: 16 to 64 px off, the door's own frame where it lands on it: the ghosts in the
//                sliding door's glass at night; r94; pane_closed, pane_cells). r96: only a standing one; a lying one (a glass
//                table, water: gi_faces_up) keeps the light beside it where that is known (pane_kept), else takes GI_WALL of
//                the cells' mean. In the default since r98. (fill80's nobeyondb48d had the bit)
//   9 roomb58e   b58e counts an irradiance-cache entry's rays that meet the camera's room's cells and efc24eb5 (the title's
//                InsideGeometryCheck) tags the entry with that room where more than 31 of 64 did (icroom.hlsli)
//   10 placedgate b957 (bit 11's day gate), with bit 11: the camera's fill light (the record's +24 bit 1, the one light
//                that follows the camera and so has its room in every room) goes into no gate; only the title's placed
//                lights of the room do (r88: in c3nort88room-nort the bathroom's gate passed on exactly one light a
//                pass, L0 about 303, and took its day rays). r88 took the bit from r86's roomlightb58e (b58e's IC rays
//                given the room's cell's light, a53a7977fe762268's light form: neutral at the table in c3nort88room;
//                removed with a53a's replacement). Bits 10-12 were r85's young34fb, fewefc2, roomhitb58e: removed
//   11 nodayb48d b48d, the camera in a room whose cache lights bring the day in (r87's day gate: the brightest L0 of
//                its lights in CS_LightMixer_SampleIrradianceCache b957ea3d24638c72, roomcells.hlsli nort_daygate): no
//                day ray (no lookup beyond an opening, no second try at the pixel); the ray a day ray would be takes
//                the room's fill along it, or its hit (r86, the far side's light). Below the gate the day rays stay
//   12 seenday   b48d, with bits 10 and 11, the camera in a room (roomcells.hlsli rc_seenday; r95): the light the camera's
//                picture shows through the room's openings stands for the outside's. In a room without a placed light (the
//                bathroom) its day rays of the second try take it (day_own); in one whose window lights pass bit 11's gate
//                the rays from the back of a thin surface in an opening (the deck door's blind) do (thin_rays). A room whose
//                lights lie below the gate: neither. Off in the default: with 5, 7, 8 and 15 on it brings his trail back (c3nort98walkc); with bit 10 or not at all.
//                (r90's oldprobe, r85-r89's put of bit 13's regions for the pin run, and r88's ownopening had the bit)
//   13 roomprimary 3592 gives each primary probe the camera's room unless the camera's segment to it leaves through
//                an opening, and fb351395fc26d2d8 (the title's CS_Primary_InsideGeometryCheck) tags an entry its
//                count leaves untagged with it (iproom.hlsli; r85, the mirror; r90: put by this frame's entry, as fb35 takes)
//   14 closedprimary 3592, with bit 13: a probe of the camera's room is a closed room but for its interior's
//                openings: each ray that does not go out through one before its end (the room's cell it meets, else its
//                cascade hit) takes the room's light (the met cell's, else the room's mean) as the title's light form,
//                which CS_Primary_Shade 2fe078146e7045ff gives it in place of the sky (iproom.hlsli ipr_goes_out; r87,
//                the mirror's door). r86's young06bb (06bb's young pixels, the doorway's trail) is removed: no effect
//   15 lampcap   b48d (r96, a fix candidate): by night a cell answers a ray with RC_CAP (4) times its room's mean luma at
//                most, its colour kept (rc_fill_light; fills_capped): the 1 m cells beside a lamp hold its shade's light.
//                With bit 4 that one decides. In the default since r98. (r94's panewall, GI_WALL of
//                bit 8's mean, had the bit: bit 8 has it for a lying pane now; r88's stilldome before it)
//   16-31 refused by larp.
// larp's default word (LARP_NORT_FLAGS unset) is 0xeba9: all but 1, 2, 4, 6, 10 and 12 (shader_replace.rs
// NORT_FLAGS_DEFAULT; docs/topics/ray-tracing-off.md "The fixes' switch"). LARP_NORT_FLAGS=0x0 gives the old path.
//
// The word lies in the counters' buffer, which larp binds only to a file whose .inputs has a `counts` line (the build
// then defines LARP_COUNTS). Without it nort_flags() is 0: every fix off, the old path. A file with a fix therefore has a
// counts line (its fix's counter needs one anyway).
//
// Which declaration of the buffer this file reads (u252 space1 may be declared once per program: dxc refuses two
// resources at one register):
//   - NORT_FLAGS_BUFFER defined before the include: that name (the file declares it itself, before the include);
//   - else roommap.hlsli included before this file (gi.hlsli includes it): its `gi_counts`;
//   - else `larp_counts`, declared here unless NORT_LARP_COUNTS_DECLARED says it is (the guard 559d and
//     lightshadows.hlsli use: their own guarded declaration after this include is then skipped).
// So: include this file AFTER gi.hlsli / roommap.hlsli where a file has them, and a file that declares u252 itself
// without that guard (191e, 3499 `nort_counts`, 3592, b58e, efc2, f607, fb35) defines NORT_FLAGS_BUFFER as its name first.

#ifndef NORT_FLAGS_HLSLI
#define NORT_FLAGS_HLSLI

#define NORT_FLAGS_AT 0x4b1c0u   // past the day rays' table (roomcells.hlsli RC_DAY_AT + its bytes): the state's last 16

#define NORT_FLAG_ROOM06BB 0u
#define NORT_FLAG_PANE06BB 1u
#define NORT_FLAG_SEED34FB 2u
#define NORT_FLAG_SKYSHARE06BB 3u
#define NORT_FLAG_FLATFILL 4u
#define NORT_FLAG_DOORSEES06BB 5u
#define NORT_FLAG_TRAIL34FB 6u
#define NORT_FLAG_DAYCELLS 7u
#define NORT_FLAG_PANEROOM 8u
#define NORT_FLAG_ROOMB58E 9u
#define NORT_FLAG_PLACEDGATE 10u
#define NORT_FLAG_NODAYB48D 11u
#define NORT_FLAG_SEENDAY 12u
#define NORT_FLAG_ROOMPRIMARY 13u
#define NORT_FLAG_CLOSEDPRIMARY 14u
#define NORT_FLAG_LAMPCAP 15u

#ifdef LARP_COUNTS
#if defined(NORT_FLAGS_BUFFER)
// The including file's own declaration.
#elif defined(ROOMMAP_W)
#define NORT_FLAGS_BUFFER gi_counts
#else
#ifndef NORT_LARP_COUNTS_DECLARED
#define NORT_LARP_COUNTS_DECLARED
globallycoherent RWByteAddressBuffer larp_counts : register(u252, space1);
#endif
#define NORT_FLAGS_BUFFER larp_counts
#endif

// The word, the same in every lane (the wave's first active lane's read: it is one word for the whole dispatch).
uint nort_flags()
{
    return WaveReadLaneFirst(NORT_FLAGS_BUFFER.Load(NORT_FLAGS_AT));
}
#else
uint nort_flags()
{
    return 0u;
}
#endif

// Whether the fix of bit `bit` is on.
bool nort_flag(uint bit)
{
    return ((nort_flags() >> bit) & 1u) != 0u;
}

#endif

//! Low benchmark camera routes, one per teleport spot (`spots.rs`): the camera starts just above
//! Jason's head at the spot and flies a fixed line of waypoints along something worth drawing near
//! it, a few metres over the road or the sand (docs/topics/trainer.md, "Free camera and teleports").
//!
//! Every point is fixed in code, so a run flies the same line every time (`bench.rs` compares runs).
//! The points come from the game's own data, read with vicerpf from `levels.rpf`:
//! - **roads**: `levels/americas/road_nodes.rpf` > `nodes<N>.zmt`, the vehicle path network. Each
//!   file holds an array of 0x34-byte nodes (x, y, z as f32; the node's id; at +0x20 a hash that is
//!   the same on all of one street's nodes, across files: taken as its name) and an array of
//!   0x20-byte links between them (lane width, lane counts). A route follows one street's nodes
//!   (its hash, given in `source`) from the node nearest the spot: the
//!   camera's x, y lie on the lane nodes (or the street's centre where a street is one lane each
//!   way), its z is the nodes' z plus 4 m, under traffic lights, sign gantries and bridges built for
//!   trucks (the benchmark clears traffic, so nothing else is on the road). Where another road or a
//!   rail crosses within 12 m above, the camera keeps 3.5 m under that deck's node. No point is
//!   lower than the spot's own z (the tests' floor), so over a road below it the camera is higher.
//!   Straight segments are the nodes' line simplified to within 2.5 m (sideways) and 0.7 m (height).
//! - **the runway**: the same files hold the airport's plane paths: 25 m wide links on one
//!   east-west line at y -257.9 (the runway) and 10 m ones at y -160 (the taxiway beside it).
//! - **the beach**: `common.rpf` > `data/levels/americas/water/shorewaveplacementdata.xml`, the
//!   control points the game places its shore waves at along the waterline, each with the waves'
//!   direction (towards the land).
//!
//! The first point of every route is exactly the spot's (x, y, z + 1) (the spot's z is the player's
//! root, about 1 m over the ground). The run logs each route's clearance over the game's height map
//! and the camera's bumps (the map stopping it), and points are corrected from those.

/// A low camera route from a spot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Route {
    /// The spot's slug (`spots::SPOTS`).
    pub slug: &'static str,
    /// What the camera follows.
    pub what: &'static str,
    /// Camera waypoints: world x (east), y (north), z (absolute, metres); the flight is a straight
    /// line between consecutive points.
    pub points: &'static [[f32; 3]],
    /// Radians added to the look-ahead yaw (+ turns left, counter-clockwise, as `zrox::forward`).
    pub look_side: f32,
    /// Where the points come from, and how sure they are.
    pub source: &'static str,
}

/// The routes, in the order of `spots::SPOTS`.
pub const ROUTES: [Route; 10] = [
    Route {
        slug: "downtown",
        what: "up the avenue north-north-east between the towers, under the elevated rail",
        // Street c47682ae from the spot 880 m north-north-east; the elevated rail (nodes at z 11.9)
        // crosses over it at (-1176, -1538). The tall buildings (rooftop props 100-180 m up in
        // `downtown_north/dn_metadata.rpf`) stand 40-120 m either side from y -1480 on.
        points: &[
            [-1351.9, -1888.5, 3.8 + 1.0],
            [-1340.2, -1880.9, 6.9],
            [-1330.6, -1874.8, 7.0],
            [-1322.4, -1857.0, 7.0],
            [-1308.6, -1809.3, 6.9],
            [-1288.7, -1788.6, 7.0],
            [-1271.6, -1738.4, 7.1],
            [-1233.8, -1654.8, 7.0],
            [-1196.1, -1571.2, 7.2],
            [-1189.9, -1565.8, 7.0],
            [-1174.5, -1533.8, 6.4],
            [-1162.0, -1519.6, 6.4],
            [-1160.8, -1509.5, 6.4],
            [-1166.2, -1499.5, 6.4],
            [-1165.2, -1480.3, 6.4],
            [-1142.0, -1416.2, 5.7],
            [-1134.5, -1374.8, 5.6],
            [-1120.0, -1345.9, 6.3],
            [-1073.5, -1217.7, 6.3],
            [-1027.0, -1089.5, 5.9],
        ],
        look_side: 0.0,
        source: "road nodes (road_nodes.rpf), street c47682ae: every segment within 2.1 m of its lane nodes, \
                 4 m over them, 5.5 m under the rail's nodes; the towers beside it from the placements' rooftop props",
    },
    Route {
        slug: "industrial",
        what: "north along the river road, under a bridge, then east past the warehouses and a right turn south",
        // Street c2b08d8e: north beside the river (water path nodes at z 0.3), under the bridge of
        // street 0448e00b (deck nodes 9.5-10.6 m, the camera at 5.6-5.7), then east-north-east and
        // round the corner south.
        points: &[
            [-2455.2, 740.6, 3.6 + 1.0],
            [-2463.8, 753.6, 6.3],
            [-2470.4, 761.0, 6.3],
            [-2471.5, 772.2, 6.3],
            [-2472.2, 837.2, 6.0],
            [-2465.9, 867.0, 5.6],
            [-2454.0, 887.0, 5.6],
            [-2419.4, 922.6, 5.7],
            [-2399.2, 935.9, 6.5],
            [-2357.6, 950.5, 8.2],
            [-2309.2, 965.5, 6.8],
            [-2228.0, 985.8, 8.6],
            [-2108.8, 1015.8, 8.3],
            [-2074.2, 1017.2, 7.7],
            [-2058.8, 1009.5, 7.3],
            [-2044.0, 984.0, 7.0],
            [-2035.2, 941.8, 6.4],
            [-2033.5, 885.1, 6.5],
            [-2016.7, 872.4, 6.8],
        ],
        look_side: 0.0,
        source: "road nodes (road_nodes.rpf), street c2b08d8e: within 1.9 m of its lane nodes, 4 m over them; \
                 3.8 m under the 0448e00b bridge's deck nodes",
    },
    Route {
        slug: "airport",
        what: "south across the taxiway onto the runway, then east down its centre line, the terminal side to the left",
        // The spot is on the apron at y -122; the taxiway's plane path (10 m links) runs at y -160,
        // the runway's (25 m links, z 4.2 falling to 3.6 eastwards) at y -257.9 from x -3477 to -2315.
        points: &[
            [-3017.0, -122.0, 4.8 + 1.0],
            [-3006.0, -160.0, 8.8],
            [-2978.0, -232.0, 9.2],
            [-2945.0, -257.9, 9.1],
            [-2830.0, -257.9, 8.9],
            [-2715.0, -257.9, 8.8],
            [-2600.0, -257.9, 8.7],
            [-2490.0, -257.9, 8.7],
            [-2390.0, -257.9, 8.6],
        ],
        look_side: 0.3,
        source: "plane path nodes in road_nodes.rpf: the runway's centre line (25 m links at y -257.9), 5 m over \
                 its nodes; the 120 m from the apron to the runway crosses open airfield with no nodes",
    },
    Route {
        slug: "suburbs-north",
        what: "down a residential street south-south-west",
        points: &[
            [-869.0, 1427.2, 3.7 + 1.0],
            [-892.6, 1434.5, 6.4],
            [-917.8, 1399.8, 6.5],
            [-922.4, 1378.1, 6.0],
            [-920.2, 1277.1, 6.6],
            [-931.4, 1230.8, 7.3],
            [-934.1, 1202.5, 7.5],
            [-925.5, 1103.2, 6.9],
            [-926.4, 1055.7, 6.3],
            [-941.5, 943.8, 7.2],
            [-965.2, 861.4, 7.2],
            [-971.0, 826.0, 7.1],
        ],
        look_side: 0.0,
        source: "road nodes (road_nodes.rpf), street 87ab214e (one lane each way): within 2.1 m of its nodes, \
                 4 m over them; nothing crosses above",
    },
    Route {
        slug: "suburbs-south",
        what: "north up a residential street, round a corner and north-west under the expressway",
        // Street fe174c5d north to its end, then b99b3442 north-west; the expressway e0c00dc1
        // (deck nodes 12.7-18.6 m) passes over at (-1256, 485), the camera at 5.6.
        points: &[
            [-1067.6, 139.8, 2.9 + 1.0],
            [-1112.8, 251.3, 6.0],
            [-1131.3, 331.7, 6.0],
            [-1151.2, 368.2, 5.9],
            [-1235.4, 446.1, 5.7],
            [-1245.7, 463.7, 5.6],
            [-1268.1, 478.9, 5.6],
            [-1330.8, 567.3, 5.7],
            [-1389.1, 631.7, 6.7],
            [-1468.0, 732.3, 7.1],
            [-1481.5, 755.0, 6.7],
        ],
        look_side: 0.0,
        source: "road nodes (road_nodes.rpf), streets fe174c5d and b99b3442: the streets' centre lines, 4 m over \
                 them, from the spot (on the street since runs benchab1-2: the roadside stop's 32 m to the \
                 street ran into a wall)",
    },
    Route {
        slug: "key-lento",
        what: "out of Jason's street and north-east along the island's residential street",
        // The spot is 26 m from the nearest nodes (driveway/parking nodes, no street name), which
        // lead east to street 0c56e5ff at (-2297, -5554); the street runs north-east to its end.
        points: &[
            [-2368.5, -5512.8, 2.3 + 1.0],
            [-2349.8, -5531.3, 5.8],
            [-2347.2, -5544.4, 5.9],
            [-2329.5, -5547.6, 5.9],
            [-2309.2, -5548.1, 6.1],
            [-2297.4, -5554.5, 6.0],
            [-2284.6, -5538.4, 6.3],
            [-2247.5, -5476.0, 6.6],
            [-2243.4, -5462.5, 6.6],
            [-2223.2, -5435.6, 5.7],
            [-2194.4, -5381.2, 7.0],
            [-2183.5, -5346.0, 6.5],
            [-2177.1, -5303.6, 6.7],
        ],
        look_side: 0.0,
        source: "road nodes (road_nodes.rpf): unnamed driveway nodes, then street 0c56e5ff (one lane each way), \
                 4 m over them; the first 26 m from the spot to the nearest node unverified (yards or fences)",
    },
    Route {
        slug: "hamlet",
        what: "north up the town's main street, climbing towards the highway",
        points: &[
            [-2808.5, -3540.7, 5.9 + 1.0],
            [-2799.4, -3534.5, 8.8],
            [-2789.0, -3426.2, 7.6],
            [-2778.5, -3318.0, 7.3],
            [-2766.8, -3176.5, 9.1],
            [-2761.6, -3102.0, 12.1],
        ],
        look_side: 0.0,
        source: "road nodes (road_nodes.rpf), street 35a4643c (one lane each way): within 1.5 m of its nodes, \
                 4 m over them (the road climbs from 3.2 to 8.1 m)",
    },
    Route {
        slug: "marsh",
        what: "west along the highway's causeway over the marsh",
        // Street f380efb8 from the raised section at the spot (road 15.0 m) west to x -2965 (road
        // 9.0-11.5 m); the camera keeps to the spot's height there, 4-7.4 m over the road.
        points: &[
            [-2384.8, -2935.5, 16.4 + 1.0],
            [-2394.8, -2941.1, 19.0],
            [-2463.9, -2979.2, 16.4],
            [-2498.8, -2995.3, 16.4],
            [-2533.3, -3003.6, 16.4],
            [-2574.2, -2996.3, 16.4],
            [-2677.2, -3008.5, 16.4],
            [-2770.2, -3010.2, 16.4],
            [-2851.2, -3005.4, 16.4],
            [-2964.7, -2992.3, 16.4],
        ],
        look_side: 0.0,
        source: "road nodes (road_nodes.rpf), highway f380efb8: within 2.0 m of its lane nodes; 4-7.4 m over them \
                 (sign gantries are not in the data)",
    },
    Route {
        slug: "stone-hills",
        what: "along the country lane east, then south over a rise and under the highway",
        // The spot's own lane (unnamed nodes) east-south-east, 30 m east on the road it meets,
        // then the road south over a rise (road 8.5 m) and under highway 29fa7db0 (deck nodes 11.9 m
        // at (-2131, 7737), road 3.6-5.5 m there, the camera 7.5-8.4).
        points: &[
            [-2344.0, 8023.2, 5.8 + 1.0],
            [-2341.7, 8014.6, 7.7],
            [-2328.9, 8007.4, 5.8],
            [-2272.9, 7974.1, 7.2],
            [-2201.7, 7950.7, 6.9],
            [-2178.5, 7925.5, 7.1],
            [-2176.5, 7908.4, 8.0],
            [-2147.0, 7904.0, 7.9],
            [-2142.2, 7892.7, 7.9],
            [-2133.8, 7848.7, 10.9],
            [-2123.3, 7829.6, 12.1],
            [-2115.0, 7796.2, 12.4],
            [-2117.4, 7763.1, 10.2],
            [-2144.7, 7719.2, 6.5],
            [-2157.8, 7703.1, 6.1],
            [-2175.1, 7694.3, 6.2],
        ],
        look_side: 0.0,
        source: "road nodes (road_nodes.rpf), unnamed country roads: within 2.0 m of their nodes, 4 m over them; \
                 the underpass's clearance (about 3.5 m under the highway's deck nodes) unverified",
    },
    Route {
        slug: "beach",
        what: "along the shoreline north, sand to the left, the sea to the right",
        // From the sand at the spot to the waterline, then the shore-wave control line of patches
        // 423-424 (x 2216 at y 1592 to x 2143 at y 2107), 8 m towards the land, at 6.5 m.
        points: &[
            [2165.0, 1600.0, 4.8 + 1.0],
            [2190.0, 1622.0, 6.5],
            [2199.0, 1644.5, 6.5],
            [2185.7, 1698.5, 6.5],
            [2183.2, 1758.3, 6.5],
            [2171.0, 1820.9, 6.5],
            [2179.5, 1859.3, 6.5],
            [2172.4, 1914.8, 6.5],
            [2152.9, 1954.2, 6.5],
            [2163.7, 2021.8, 6.5],
            [2141.1, 2075.5, 6.5],
            [2136.5, 2102.8, 6.5],
        ],
        look_side: -0.4,
        source: "shore waves (common.rpf shorewaveplacementdata.xml): within 5-10 m of the control line, taken as \
                 the waterline (the dry sand of run tour1d lies 50 m inland of it); the sand's height there and \
                 any pier or lifeguard tower unverified",
    },
];

/// The route from the spot with this slug.
pub fn route_for(slug: &str) -> Option<&'static Route> {
    ROUTES.iter().find(|r| r.slug == slug)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spots::SPOTS;

    fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
    }

    fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    }

    #[test]
    fn every_spot_has_exactly_one_route_in_the_spots_order() {
        for (s, r) in SPOTS.iter().zip(ROUTES.iter()) {
            assert_eq!(s.slug, r.slug);
        }
        for s in &SPOTS {
            assert_eq!(ROUTES.iter().filter(|r| r.slug == s.slug).count(), 1, "{}", s.slug);
            assert_eq!(route_for(s.slug).map(|r| r.slug), Some(s.slug));
        }
        assert!(route_for("nowhere").is_none());
    }

    #[test]
    fn every_route_starts_just_above_jasons_head() {
        for s in &SPOTS {
            let r = route_for(s.slug).unwrap();
            assert_eq!(r.points[0], [s.x, s.y, s.z + 1.0], "{}", s.slug);
        }
    }

    #[test]
    fn routes_are_low_finite_and_near_their_spot() {
        for s in &SPOTS {
            let r = route_for(s.slug).unwrap();
            assert!(r.points.len() >= 6, "{}", s.slug);
            assert!(r.look_side.is_finite() && r.look_side.abs() < 1.6, "{}", s.slug);
            assert!(!r.what.is_empty() && !r.source.is_empty(), "{}", s.slug);
            for p in r.points {
                assert!(p.iter().all(|v| v.is_finite()), "{}: {p:?}", s.slug);
                assert!(p[2] >= s.z && p[2] <= s.z + 40.0, "{}: {p:?} (spot z {})", s.slug, s.z);
                assert!(dist2(*p, [s.x, s.y, s.z]) <= 1500.0, "{}: {p:?}", s.slug);
            }
        }
    }

    #[test]
    fn routes_have_sensible_steps_and_length() {
        for r in &ROUTES {
            let mut total = 0.0;
            for w in r.points.windows(2) {
                let d = dist3(w[0], w[1]);
                assert!((5.0..=200.0).contains(&d), "{}: {:?} -> {:?} is {d} m", r.slug, w[0], w[1]);
                total += dist2(w[0], w[1]);
            }
            assert!((300.0..=1200.0).contains(&total), "{}: {total} m", r.slug);
        }
    }
}

// The entries of `by_hash::MORE_PASSES`: data only, read by the code there (which says what
// an entry means); not part of the translator's identity (`crate::sources`): each
// program's cache key takes what applies to it (`crate::emit::rules_for`).
//
// Measured at suburbs-south by turns in one run (c4meets1, docs/topics/core3-card.md "Programs with more passes of their own"):
// the card's work 18.651 -> 18.254 ms a frame. Over all programs the same passes gain nothing.
&[
    (0x0709_e835_6abd_9082, MORE),
    (0x2fe0_7814_6e70_45ff, MORE),
    (0x418f_3fdf_020b_9eda, MORE), // 0.156 -> 0.139 ms
    (0x6697_dff1_5287_e544, MORE),
    (0x7188_3e40_620a_567a, MORE), // 0.046 -> 0.030
    (0x7de0_f9db_96dd_d295, MORE),
    (0x87df_9971_1607_dd60, MORE), // 0.169 -> 0.150
    (0xa53a_7977_fe76_2268, MORE),
    (0xb22a_16a1_7897_6e1b, MORE),
    (0xc47e_03e0_e394_6741, MORE),
    (0xe457_6c6e_ca0f_8ce3, MORE),
    (0xf842_5d3c_03df_62a0, MORE), // 0.191 -> 0.051
    (0xfd46_5200_3220_8bed, MORE), // 0.087 -> 0.069
]

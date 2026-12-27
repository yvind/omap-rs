//! OCAD's grid and zone codes for coordinate reference systems with an EPSG
//! code, as Mapper lists them in `ocd_georef_fields.cpp`.
//!
//! A code is the grid number times 1000 plus the zone. UTM (grid 2) and
//! German Gauss-Kruger (grid 8) are handled apart from this table. Mapper's
//! rows for ESRI codes, which are not EPSG codes and do not fit one, are left
//! out.

/// The grid number, first zone and first EPSG code of each run of grids whose
/// zones and codes count up together, and how long it is. The comments name the
/// first of each. A code found twice is written as its first.
pub(super) const GRID_ZONES: [(u16, u16, u16, u16); 151] = [
    (35, 0, 2462, 1),    // Albanian 1987 / Gauss-Kruger zone 4
    (20, 1, 28348, 11),  // GDA94 / MGA zone 48
    (20, 12, 3112, 1),   // GDA94 / Geoscience Australia Lambert
    (20, 16, 7849, 8),   // GDA2020 / MGA zone 49
    (3, 28, 31257, 1),   // MGI / Austria GK M28
    (3, 31, 31258, 1),   // MGI / Austria GK M31
    (3, 34, 31259, 1),   // MGI / Austria GK M34
    (3, 35, 31254, 2),   // MGI / Austria GK West
    (3, 38, 31256, 1),   // MGI / Austria GK East
    (4, 1, 31300, 1),    // Belge 1972 / Belge Lambert 72
    (4, 2, 3447, 1),     // ETRS89 / Belgian Lambert 2005
    (4, 3, 3812, 1),     // ETRS89 / Belgian Lambert 2008
    (52, 4, 22521, 5),   // Corrego Alegre 1970-72 / UTM zone 21S
    (52, 9, 5875, 3),    // SAD69(96) / UTM zone 18S
    (52, 12, 5531, 1),   // SAD69(96) / UTM zone 21S
    (52, 13, 5858, 1),   // SAD69(96) / UTM zone 22S
    (52, 14, 5533, 3),   // SAD69(96) / UTM zone 23S
    (52, 17, 31978, 8),  // SIRGAS 2000 / UTM zone 18S
    (5, 0, 27700, 1),    // OSGB 1936
    (70, 0, 2019, 1),    // NAD27(76) / MTM zone 10
    (31, 7, 3765, 1),    // HTRS96 / Croatia TM
    (46, 1, 5514, 1),    // S-JTSK Krovak East North
    (46, 2, 28403, 1),   // Pulkovo 1942 / Gauss-Kruger zone 3
    (27, 0, 3301, 1),    // Estonian Coordinate System of 1997
    (6, 1, 2391, 4),     // KKJ / Finland zone 1
    (6, 5, 3067, 1),     // TM35FIN, ETRS89 / ETRS-TM35FIN
    (6, 6, 3873, 13),    // ETRS89 / GK19FIN
    (6, 19, 3126, 13),   // ETRS89 / ETRS-GK19FIN
    (6, 32, 3387, 1),    // KKJ / Finland zone 5
    (7, 1, 27591, 1),    // NTF_Paris_Nord_France
    (7, 2, 27581, 1),    // NTF_Paris_France_I
    (7, 3, 27592, 1),    // NTF_Paris_Centre_France
    (7, 4, 27572, 1),    // NTF (Paris) / Lambert zone II
    (7, 5, 27593, 1),    // NTF_Paris_Sud_France
    (7, 6, 27583, 1),    // NTF_Paris_France_III
    (7, 7, 27594, 1),    // NTF_Paris_Corse
    (7, 8, 27584, 1),    // NTF_Paris_France_IV
    (7, 9, 2154, 1),     // RGF93 / Lambert-93
    (7, 10, 3942, 9),    // RGF93 / CC42
    (8, 6, 25831, 3),    // ETRS89 / UTM zone 31N
    (8, 13, 3068, 1),    // DHDN / Soldner Berlin
    (8, 14, 3068, 1),    // DHDN / Soldner Berlin
    (29, 0, 2100, 1),    // GGRS87 / Greek Grid
    (61, 0, 2326, 1),    // Hong Kong 1980 Grid System
    (49, 0, 23700, 1),   // HD72 / EOV
    (38, 4, 3057, 1),    // ISN93 / Lambert 1993
    (17, 1, 2206, 7),    // ED50 / 3-degree Gauss-Kruger zone 9
    (17, 8, 7006, 1),    // Nahrwan 1934 / UTM zone 38N
    (9, 1, 29902, 2),    // TM65 / Irish Grid
    (9, 3, 2157, 1),     // IRENET95 / Irish Transverse Mercator
    (34, 0, 29902, 1),   // TM65 / Irish Grid
    (53, 0, 2039, 1),    // Israel 1993 / Israeli TM Grid
    (16, 1, 4685, 2),    //
    (16, 3, 23031, 4),   // ED50 / UTM zone 31N
    (16, 7, 25832, 2),   // ETRS89 / UTM zone 32N
    (16, 9, 6707, 2),    // RDN2008 / UTM zone 32N (N-E)
    (16, 11, 6875, 2),   // RDN2008 / Italy zone (N-E)
    (57, 0, 2041, 1),    // Abidjan 1987 / UTM zone 30N
    (11, 1, 30161, 19),  // Tokyo / Japan Plane Rectangular CS I
    (11, 20, 2443, 18),  // JGD2000 / Japan Plane Rectangular CS I
    (11, 39, 2461, 1),   // JGD2000 / Japan Plane Rectangular CS XIX
    (68, 0, 21037, 1),   // Arc 1960 / UTM zone 37S
    (28, 0, 3059, 1),    // LKS92 / Latvia TM
    (26, 0, 3346, 1),    // LKS94 / Lithuania TM
    (33, 1, 2169, 1),    // Luxembourg 1930 / Gauss
    (33, 2, 23031, 1),   // ED50 / UTM zone 31N
    (54, 1, 3375, 2),    // GDM2000 / Peninsula RSO
    (41, 1, 28991, 1),   // Amersfoort / RD Old
    (41, 2, 23031, 2),   // ED50 / UTM zone 31N
    (41, 4, 28992, 1),   // Amersfoort / RD New
    (19, 0, 2193, 1),    // NZGD2000 / New Zealand Transverse Mercator 2000
    (24, 0, 4272, 1),    // NZGD49
    (12, 1, 27391, 8),   // NGO 1948 (Oslo) / NGO zone I
    (12, 9, 23031, 6),   // ED50 / UTM zone 31N
    (48, 1, 2180, 1),    // ETRS89 / Poland CS92
    (48, 2, 2176, 4),    // ETRS89 / Poland CS2000 zone 5
    (64, 0, 3785, 1),    //
    (42, 1, 27493, 1),   // Datum 73 / Modified Portuguese Grid
    (42, 2, 23028, 1),   // ED50 / UTM zone 28N
    (69, 0, 2586, 1),    // Pulkovo 1942 / 3-degree Gauss-Kruger CM 33E
    (47, 1, 5514, 1),    // S-JTSK Krovak East North
    (47, 2, 28403, 2),   // Pulkovo_1942_GK_Zone_3
    (15, 1, 3912, 1),    // MGI 1901 / Slovene National Grid
    (15, 2, 3794, 1),    // Slovenia 1996 / Slovene National Grid
    (18, 1, 2046, 10),   // Hartebeesthoek94 / Lo15
    (13, 1, 6124, 1),    // WGS 84 / EPSG Arctic zone 4-12
    (13, 2, 3006, 13),   // SWEREF99 TM
    (14, 1, 21781, 1),   // CH1903 / LV03 -- Swiss CH1903 / LV03
    (14, 2, 2056, 1),    // CH1903+ / LV95 -- Swiss CH1903+ / LV95
    (21, 1, 23032, 2),   // ED50 / UTM zone 32N
    (21, 3, 25832, 2),   // ETRS89 / UTM zone 32N
    (30, 1, 23028, 3),   // ED50 / UTM zone 28N
    (30, 4, 23030, 2),   // ED50 / UTM zone 30N
    (30, 6, 23031, 1),   // ED50 / UTM zone 31N
    (32, 0, 23033, 1),   // ED50 / UTM zone 33N
    (36, 1, 25833, 2),   // ETRS89 / UTM zone 33N
    (37, 1, 25834, 2),   // ETRS89 / UTM zone 34N
    (39, 0, 23033, 1),   // ED50 / UTM zone 33N
    (40, 0, 23032, 1),   // ED50 / UTM zone 32N
    (44, 0, 23033, 1),   // ED50 / UTM zone 33N
    (50, 1, 26929, 2),   // NAD83 / Alabama East
    (50, 4, 26932, 9),   // NAD83 / Alaska zone 2
    (50, 13, 26948, 5),  // NAD83 / Arizona East
    (50, 18, 26941, 6),  // NAD83 / California zone 1
    (50, 24, 26953, 8),  // NAD83 / Colorado North
    (50, 32, 26966, 2),  // NAD83 / Georgia East
    (50, 34, 26961, 5),  // NAD83 / Hawaii zone 1
    (50, 39, 26968, 15), // NAD83 / Idaho East
    (50, 54, 32199, 1),  // NAD83 / Louisiana Offshore
    (50, 55, 26983, 16), // NAD83 / Maine East
    (50, 71, 32100, 1),  // NAD83 / Montana
    (50, 72, 32104, 1),  // NAD83 / Nebraska
    (50, 73, 32107, 24), // NAD83 / Nevada East
    (50, 97, 32133, 26), // NAD83 / South Carolina
    (50, 123, 32161, 1), // NAD83 / Puerto Rico & Virgin Is.
    (66, 13, 2222, 3),   // NAD83 / Arizona East (ft)
    (66, 16, 3433, 2),   // NAD83 / Arkansas North (ftUS)
    (66, 18, 2225, 16),  // NAD83 / California zone 1 (ftUS)
    (66, 36, 3759, 1),   // NAD83 / Hawaii zone 3 (ftUS)
    (66, 39, 2241, 3),   // NAD83 / Idaho East (ftUS)
    (66, 42, 3435, 2),   // NAD83 / Illinois East (ftUS)
    (66, 44, 2244, 2),   // NAD83 / Indiana East (ftUS) (deprecated record)
    (66, 46, 3417, 4),   // NAD83 / Iowa North (ftUS)
    (66, 50, 2246, 2),   // NAD83 / Kentucky North (ftUS)
    (66, 52, 3451, 3),   // NAD83 / Louisiana North (ftUS)
    (66, 55, 26847, 2),  // NAD83 / Maine East (ftUS)
    (66, 57, 2248, 6),   // NAD83 / Maryland (ftUS)
    (66, 63, 26849, 3),  // NAD83 / Minnesota North (ftUS)
    (66, 66, 2254, 2),   // NAD83 / Mississippi East (ftUS)
    (66, 71, 2256, 1),   // NAD83 / Montana (ft)
    (66, 72, 26852, 1),  // NAD83 / Nebraska (ftUS)
    (66, 73, 3421, 3),   // NAD83 / Nevada East (ftUS)
    (66, 76, 3437, 1),   // NAD83 / New Hampshire (ftUS)
    (66, 77, 3424, 1),   // NAD83 / New Jersey (ftUS)
    (66, 78, 2257, 10),  // NAD83 / New Mexico East (ftUS)
    (66, 88, 3734, 2),   // NAD83 / Ohio North (ftUS)
    (66, 90, 2267, 6),   // NAD83 / Oklahoma North (ftUS)
    (66, 96, 3438, 1),   // NAD83 / Rhode Island (ftUS)
    (66, 97, 2273, 1),   // NAD83 / South Carolina (ft)
    (66, 98, 3454, 2),   // NAD83 / South Dakota North (ftUS) (deprecated record)
    (66, 100, 2274, 6),  // NAD83 / Tennessee (ftUS)
    (66, 106, 3560, 1),  // NAD83 / Utah North (ftUS)
    (66, 107, 3566, 2),  // NAD83 / Utah Central (ftUS)
    (66, 110, 2283, 4),  // NAD83 / Virginia North (ftUS)
    (66, 114, 26853, 2), // NAD83 / West Virginia North (ftUS)
    (66, 116, 2287, 3),  // NAD83 / Wisconsin North (ftUS)
    (66, 119, 3736, 4),  // NAD83 / Wyoming East (ftUS)
    (63, 1, 25828, 11),  // ETRS89 / UTM zone 28N
    (62, 1, 26901, 2),   // NAD83 / UTM zone 1N
    (62, 4, 26903, 21),  // NAD83 / UTM zone 3N
    (65, 0, 3857, 1),    // WGS 84 / Pseudo-Mercator
];

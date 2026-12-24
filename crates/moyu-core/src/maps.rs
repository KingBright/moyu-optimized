use crate::species::clamp;
use serde::{Deserialize, Serialize};
use std::f64::consts::{SQRT_2, TAU};

pub const MAP_GUIDE_W: f64 = 2048.0;
pub const MAP_GUIDE_H: f64 = 1152.0;
pub const DESIGN_W: f64 = 2560.0;
pub const DESIGN_H: f64 = 1440.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub const ALL: [Season; 4] = [Season::Spring, Season::Summer, Season::Autumn, Season::Winter];

    pub fn name_zh(self) -> &'static str {
        match self {
            Season::Spring => "春",
            Season::Summer => "夏",
            Season::Autumn => "秋",
            Season::Winter => "冬",
        }
    }

    pub fn title_zh(self) -> &'static str {
        match self {
            Season::Spring => "春暖花开",
            Season::Summer => "绿荫盛夏",
            Season::Autumn => "枫染清池",
            Season::Winter => "白雪映池",
        }
    }

    pub fn image_filename(self) -> &'static str {
        match self {
            Season::Spring => "pond-runtime.png",
            Season::Summer => "pond-summer-runtime.png",
            Season::Autumn => "pond-autumn-runtime.png",
            Season::Winter => "pond-winter-runtime.png",
        }
    }

    pub fn thumb_filename(self) -> &'static str {
        match self {
            Season::Spring => "pond-spring-thumb.jpg",
            Season::Summer => "pond-summer-thumb.jpg",
            Season::Autumn => "pond-autumn-thumb.jpg",
            Season::Winter => "pond-winter-thumb.jpg",
        }
    }

    pub fn default_weather(self) -> Weather {
        match self {
            Season::Winter => Weather::Snow,
            _ => Weather::Sunny,
        }
    }

    pub fn from_month(month_zero_based: u32, southern_hemisphere: bool) -> Self {
        let local = if southern_hemisphere {
            (month_zero_based + 6) % 12
        } else {
            month_zero_based % 12
        };
        match local {
            2..=4 => Season::Spring,
            5..=7 => Season::Summer,
            8..=10 => Season::Autumn,
            _ => Season::Winter,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weather {
    Sunny,
    Cloudy,
    Rain,
    Snow,
}

impl Weather {
    pub const ALL: [Weather; 4] = [Weather::Sunny, Weather::Cloudy, Weather::Rain, Weather::Snow];

    pub fn from_wmo_code(code: i32) -> Self {
        if matches!(code, 71 | 73 | 75 | 77 | 85 | 86) {
            Weather::Snow
        } else if code >= 51 {
            Weather::Rain
        } else if code >= 2 {
            Weather::Cloudy
        } else {
            Weather::Sunny
        }
    }
}

const SPRING_WATER_GUIDE: &[[f64; 2]] = &[
    [0.0, 478.0], [50.0, 478.0], [100.0, 475.0], [150.0, 464.0], [192.0, 445.0], [218.0, 418.0],
    [231.0, 389.0], [234.0, 363.0], [228.0, 335.0], [216.0, 305.0], [224.0, 275.0],
    [283.0, 321.0], [329.0, 337.0], [405.0, 348.0], [459.0, 331.0], [509.0, 294.0], [535.0, 231.0], [569.0, 205.0],
    [620.0, 177.0], [686.0, 181.0], [741.0, 160.0], [794.0, 166.0], [848.0, 189.0], [898.0, 192.0], [944.0, 216.0],
    [988.0, 221.0], [1022.0, 244.0], [1021.0, 290.0], [1046.0, 323.0], [1094.0, 341.0],
    [1162.0, 339.0], [1183.0, 338.0], [1198.0, 335.0], [1215.0, 326.0], [1227.0, 316.0], [1256.0, 268.0], [1271.0, 230.0],
    [1296.0, 233.0], [1324.0, 230.0], [1343.0, 223.0], [1369.0, 203.0], [1380.0, 186.0], [1384.0, 175.0], [1384.0, 155.0],
    [1379.0, 139.0], [1378.0, 119.0], [1375.0, 80.0], [1350.0, 0.0],
    [2048.0, 0.0], [2048.0, 655.0], [1975.0, 661.0], [1900.0, 662.0], [1820.0, 695.0], [1770.0, 721.0],
    [1705.0, 730.0], [1644.0, 724.0],
    [1608.0, 732.0], [1574.0, 750.0], [1565.0, 759.0], [1552.0, 777.0], [1543.0, 798.0], [1542.0, 829.0],
    [1551.0, 845.0], [1545.0, 845.0], [1524.0, 843.0], [1477.0, 846.0], [1405.0, 864.0], [1369.0, 879.0],
    [1309.0, 895.0], [1298.0, 901.0], [1277.0, 921.0], [1261.0, 944.0], [1257.0, 962.0], [1259.0, 1005.0],
    [1264.0, 1031.0], [1272.0, 1056.0], [1280.0, 1068.0], [1230.0, 1046.0],
    [1140.0, 1045.0], [1100.0, 1052.0], [1082.0, 1060.0], [1066.0, 1078.0], [1052.0, 1113.0], [1048.0, 1138.0],
    [1046.0, 1152.0], [681.0, 1152.0],
    [630.0, 1137.0], [623.0, 1135.0], [605.0, 1120.0], [590.0, 1113.0], [497.0, 1077.0], [443.0, 1046.0],
    [409.0, 1036.0], [380.0, 1021.0], [302.0, 997.0],
    [279.0, 968.0], [273.0, 938.0], [227.0, 921.0],
    [203.0, 895.0], [152.0, 887.0], [115.0, 861.0], [82.0, 832.0], [67.0, 804.0], [33.0, 770.0], [0.0, 749.0],
];

const SUMMER_WATER_GUIDE: &[[f64; 2]] = &[
    [0.0, 498.0], [52.0, 501.0], [104.0, 498.0], [150.0, 483.0], [186.0, 460.0], [210.0, 432.0],
    [222.0, 402.0], [220.0, 376.0], [211.0, 350.0], [216.0, 336.0],
    [260.0, 356.0], [347.0, 371.0], [417.0, 362.0], [467.0, 336.0], [500.0, 287.0], [509.0, 241.0], [532.0, 226.0],
    [583.0, 213.0], [635.0, 233.0], [685.0, 224.0], [723.0, 181.0], [770.0, 180.0], [807.0, 168.0], [850.0, 174.0],
    [881.0, 197.0], [934.0, 213.0], [978.0, 218.0], [1014.0, 252.0], [1011.0, 278.0], [1026.0, 316.0], [1080.0, 342.0],
    [1157.0, 350.0], [1223.0, 340.0], [1270.0, 310.0], [1297.0, 246.0], [1327.0, 195.0], [1359.0, 163.0], [1384.0, 103.0], [1370.0, 0.0],
    [2048.0, 0.0], [2048.0, 620.0], [1991.0, 612.0], [1943.0, 642.0], [1890.0, 687.0], [1830.0, 748.0], [1790.0, 812.0],
    [1728.0, 829.0], [1670.0, 825.0], [1618.0, 817.0], [1580.0, 820.0], [1534.0, 813.0], [1485.0, 812.0],
    [1440.0, 822.0], [1400.0, 838.0], [1365.0, 860.0], [1335.0, 884.0], [1310.0, 912.0], [1290.0, 943.0],
    [1277.0, 973.0], [1270.0, 1005.0], [1270.0, 1041.0], [1274.0, 1076.0], [1288.0, 1110.0],
    [1234.0, 1128.0], [1198.0, 1152.0],
    [1170.0, 1116.0], [1141.0, 1091.0], [1110.0, 1079.0], [1078.0, 1073.0], [1048.0, 1078.0],
    [1020.0, 1092.0], [1000.0, 1118.0], [985.0, 1152.0],
    [488.0, 1152.0], [479.0, 1110.0], [449.0, 1090.0], [443.0, 1060.0], [411.0, 1050.0], [390.0, 1020.0],
    [360.0, 1004.0], [351.0, 978.0], [330.0, 945.0], [279.0, 929.0], [238.0, 899.0], [210.0, 893.0], [183.0, 867.0],
    [148.0, 846.0], [100.0, 821.0], [71.0, 790.0], [38.0, 765.0], [0.0, 743.0],
];

const SUMMER_ROCK_0: &[[f64; 2]] = &[
    [1550.0, 684.0], [1570.0, 654.0], [1605.0, 630.0], [1644.0, 624.0], [1680.0, 627.0],
    [1717.0, 640.0], [1750.0, 662.0], [1770.0, 692.0], [1783.0, 728.0], [1778.0, 760.0],
    [1758.0, 783.0], [1728.0, 801.0], [1695.0, 808.0], [1658.0, 803.0], [1623.0, 789.0],
    [1590.0, 768.0], [1567.0, 740.0], [1552.0, 709.0],
];

const AUTUMN_WATER_GUIDE: &[[f64; 2]] = &[
    [0.0, 421.0], [52.0, 427.0], [108.0, 435.0], [158.0, 432.0], [202.0, 421.0], [237.0, 403.0],
    [259.0, 378.0], [271.0, 349.0], [271.0, 323.0], [256.0, 300.0], [240.0, 287.0],
    [274.0, 303.0], [340.0, 315.0], [421.0, 316.0], [470.0, 291.0], [513.0, 246.0], [540.0, 197.0], [601.0, 169.0],
    [665.0, 166.0], [715.0, 150.0], [757.0, 154.0], [813.0, 162.0], [844.0, 182.0], [909.0, 224.0], [948.0, 223.0],
    [980.0, 238.0], [1019.0, 242.0], [1042.0, 265.0], [1060.0, 307.0], [1105.0, 326.0], [1188.0, 338.0],
    [1245.0, 319.0], [1287.0, 284.0], [1310.0, 235.0], [1335.0, 183.0], [1368.0, 147.0], [1385.0, 90.0], [1371.0, 0.0],
    [2048.0, 0.0], [2048.0, 640.0], [1980.0, 640.0], [1935.0, 662.0], [1885.0, 685.0], [1845.0, 728.0],
    [1815.0, 756.0], [1782.0, 768.0], [1740.0, 823.0], [1690.0, 830.0], [1655.0, 833.0], [1610.0, 851.0],
    [1590.0, 886.0], [1552.0, 914.0], [1516.0, 921.0], [1479.0, 919.0], [1440.0, 910.0], [1404.0, 911.0],
    [1368.0, 925.0], [1335.0, 942.0], [1302.0, 963.0], [1270.0, 982.0], [1237.0, 1003.0], [1207.0, 1025.0],
    [1184.0, 1047.0], [1169.0, 1070.0], [1146.0, 1077.0], [1125.0, 1073.0], [1095.0, 1086.0],
    [1072.0, 1107.0], [1052.0, 1152.0], [493.0, 1152.0], [478.0, 1110.0], [453.0, 1075.0], [421.0, 1054.0],
    [398.0, 1034.0], [370.0, 1020.0], [350.0, 985.0], [316.0, 962.0], [280.0, 945.0], [251.0, 913.0], [200.0, 906.0],
    [162.0, 882.0], [113.0, 858.0], [80.0, 817.0], [41.0, 784.0], [0.0, 765.0],
];

const AUTUMN_ROCK_0: &[[f64; 2]] = &[
    [1433.0, 726.0], [1452.0, 701.0], [1484.0, 681.0], [1521.0, 671.0], [1556.0, 675.0],
    [1590.0, 691.0], [1620.0, 718.0], [1640.0, 752.0], [1650.0, 790.0], [1644.0, 820.0],
    [1624.0, 842.0], [1596.0, 850.0], [1565.0, 846.0], [1532.0, 834.0], [1500.0, 813.0],
    [1471.0, 788.0], [1448.0, 761.0], [1435.0, 742.0],
];

const WINTER_WATER_GUIDE: &[[f64; 2]] = &[
    [0.0, 401.0], [52.0, 409.0], [103.0, 407.0], [148.0, 395.0], [181.0, 377.0], [207.0, 353.0],
    [220.0, 328.0], [220.0, 303.0], [221.0, 279.0],
    [268.0, 305.0], [337.0, 320.0], [415.0, 326.0], [470.0, 305.0], [507.0, 265.0], [535.0, 211.0], [574.0, 185.0],
    [626.0, 168.0], [680.0, 172.0], [727.0, 153.0], [786.0, 160.0], [830.0, 173.0], [885.0, 202.0], [941.0, 221.0],
    [980.0, 221.0], [1020.0, 244.0], [1026.0, 284.0], [1050.0, 316.0], [1104.0, 339.0], [1176.0, 346.0],
    [1238.0, 329.0], [1284.0, 292.0], [1310.0, 237.0], [1331.0, 195.0], [1362.0, 148.0], [1375.0, 84.0], [1355.0, 0.0],
    [2048.0, 0.0], [2048.0, 588.0], [1990.0, 595.0], [1944.0, 622.0], [1908.0, 647.0], [1890.0, 689.0],
    [1845.0, 723.0], [1815.0, 765.0], [1771.0, 801.0], [1740.0, 848.0], [1675.0, 868.0], [1604.0, 881.0],
    [1548.0, 872.0], [1510.0, 874.0], [1470.0, 868.0], [1432.0, 856.0], [1394.0, 846.0], [1356.0, 841.0],
    [1322.0, 848.0], [1290.0, 862.0], [1265.0, 882.0], [1245.0, 908.0], [1230.0, 937.0], [1225.0, 969.0],
    [1230.0, 999.0], [1245.0, 1027.0], [1260.0, 1051.0], [1270.0, 1081.0],
    [1250.0, 1107.0], [1228.0, 1125.0], [1209.0, 1090.0], [1187.0, 1059.0], [1157.0, 1030.0],
    [1127.0, 1017.0], [1095.0, 1023.0], [1067.0, 1042.0], [1040.0, 1071.0], [1018.0, 1105.0], [1000.0, 1152.0],
    [488.0, 1152.0], [478.0, 1111.0], [450.0, 1075.0],
    [420.0, 1037.0], [376.0, 1012.0], [355.0, 972.0], [318.0, 954.0], [291.0, 926.0], [258.0, 912.0], [230.0, 877.0],
    [187.0, 868.0], [159.0, 847.0], [127.0, 819.0], [88.0, 788.0], [48.0, 769.0], [0.0, 758.0],
];

const WINTER_ROCK_0: &[[f64; 2]] = &[
    [1422.0, 655.0], [1440.0, 630.0], [1470.0, 612.0], [1505.0, 605.0], [1542.0, 608.0],
    [1576.0, 622.0], [1610.0, 646.0], [1633.0, 677.0], [1647.0, 711.0], [1640.0, 743.0],
    [1618.0, 766.0], [1587.0, 781.0], [1552.0, 786.0], [1517.0, 780.0], [1484.0, 765.0],
    [1457.0, 745.0], [1435.0, 719.0], [1420.0, 687.0],
];

const WINTER_ROCK_1: &[[f64; 2]] = &[
    [1634.0, 720.0], [1660.0, 701.0], [1688.0, 702.0], [1716.0, 715.0], [1737.0, 736.0],
    [1751.0, 765.0], [1758.0, 796.0], [1751.0, 826.0], [1733.0, 850.0], [1708.0, 864.0],
    [1681.0, 868.0], [1654.0, 855.0], [1631.0, 834.0], [1616.0, 807.0], [1610.0, 776.0], [1618.0, 746.0],
];

#[derive(Debug, Clone)]
pub struct PondMap {
    pub width: f64,
    pub height: f64,
    pub water: Vec<[f64; 2]>,
    pub rocks: Vec<Vec<[f64; 2]>>,
}

fn to_uv(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    points
        .iter()
        .map(|&[x, y]| [x / MAP_GUIDE_W, y / MAP_GUIDE_H])
        .collect()
}

pub fn pond_map(season: Season) -> PondMap {
    match season {
        Season::Spring => PondMap {
            width: DESIGN_W,
            height: DESIGN_H,
            water: to_uv(SPRING_WATER_GUIDE),
            rocks: Vec::new(),
        },
        Season::Summer => PondMap {
            width: DESIGN_W,
            height: DESIGN_H,
            water: to_uv(SUMMER_WATER_GUIDE),
            rocks: vec![to_uv(SUMMER_ROCK_0)],
        },
        Season::Autumn => PondMap {
            width: DESIGN_W,
            height: DESIGN_H,
            water: to_uv(AUTUMN_WATER_GUIDE),
            rocks: vec![to_uv(AUTUMN_ROCK_0)],
        },
        Season::Winter => PondMap {
            width: DESIGN_W,
            height: DESIGN_H,
            water: to_uv(WINTER_WATER_GUIDE),
            rocks: vec![to_uv(WINTER_ROCK_0), to_uv(WINTER_ROCK_1)],
        },
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct EdgeSample {
    pub distance: f64,
    pub nx: f64,
    pub ny: f64,
}

#[derive(Debug, Clone)]
struct EdgeGroup {
    start: usize,
    end: usize,
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
    first_y: f64,
    last_y: f64,
}

fn build_edge_groups(points: &[[f64; 2]]) -> Vec<EdgeGroup> {
    let mut groups = Vec::new();
    let len = points.len();
    let mut start = 0;
    while start < len {
        let end = (start + 8).min(len);
        let first = points[(start + len - 1) % len];
        let mut min_x = first[0];
        let mut max_x = min_x;
        let mut min_y = first[1];
        let mut max_y = min_y;
        for &[x, y] in &points[start..end] {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        groups.push(EdgeGroup {
            start,
            end,
            min_x,
            max_x,
            min_y,
            max_y,
            first_y: first[1],
            last_y: points[end - 1][1],
        });
        start += 8;
    }
    groups
}

fn polygon_sample(points: &[[f64; 2]], groups: &[EdgeGroup], x: f64, y: f64) -> EdgeSample {
    let mut inside = false;
    let mut best = f64::INFINITY;
    let mut qx = 0.0;
    let mut qy = 0.0;
    let mut ex = 0.0;
    let mut ey = 0.0;
    let len = points.len();

    for g in groups {
        let gap_x = (g.min_x - x).max(0.0).max(x - g.max_x);
        let gap_y = (g.min_y - y).max(0.0).max(y - g.max_y);
        if gap_x * gap_x + gap_y * gap_y > best {
            if y < g.min_y || y >= g.max_y || x >= g.max_x {
                continue;
            }
            if x < g.min_x {
                if (g.first_y > y) != (g.last_y > y) {
                    inside = !inside;
                }
                continue;
            }
        }
        let mut j = if g.start > 0 { g.start - 1 } else { len - 1 };
        for i in g.start..g.end {
            let [ax, ay] = points[j];
            let [bx, by] = points[i];
            let dx = bx - ax;
            let dy = by - ay;
            if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
                inside = !inside;
            }
            let denom = dx * dx + dy * dy;
            let t = clamp(
                ((x - ax) * dx + (y - ay) * dy) / if denom == 0.0 { 1.0 } else { denom },
                0.0,
                1.0,
            );
            let px = ax + t * dx;
            let py = ay + t * dy;
            let d = (x - px) * (x - px) + (y - py) * (y - py);
            if d < best {
                best = d;
                qx = px;
                qy = py;
                ex = dx;
                ey = dy;
            }
            j = i;
        }
    }

    let d = best.sqrt();
    let sign = if inside { 1.0 } else { -1.0 };
    if d > 1e-7 {
        return EdgeSample {
            distance: d * sign,
            nx: (x - qx) / d * sign,
            ny: (y - qy) / d * sign,
        };
    }

    let elen = ex.hypot(ey);
    let elen = if elen == 0.0 { 1.0 } else { elen };
    let nx = -ey / elen;
    let ny = ex / elen;
    let mut side = false;
    let px = x + nx * 0.1;
    let py = y + ny * 0.1;
    let mut j = len - 1;
    for i in 0..len {
        let [ax, ay] = points[j];
        let [bx, by] = points[i];
        if (ay > py) != (by > py) && px < (bx - ax) * (py - ay) / (by - ay) + ax {
            side = !side;
        }
        j = i;
    }
    let side_sign = if side { 1.0 } else { -1.0 };
    EdgeSample {
        distance: 0.0,
        nx: nx * side_sign,
        ny: ny * side_sign,
    }
}

#[derive(Debug, Clone)]
struct RockBound {
    groups: Vec<EdgeGroup>,
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
}

#[derive(Debug, Clone)]
pub struct PondHabitat {
    pub width: f64,
    pub height: f64,
    water: Vec<[f64; 2]>,
    rocks: Vec<Vec<[f64; 2]>>,
    water_groups: Vec<EdgeGroup>,
    rock_bounds: Vec<RockBound>,
    cell_size: f64,
    inv_cell_size: f64,
    cols: usize,
    rows: usize,
    cell_radius: f64,
    cell_distances: Vec<f64>,
    grid_width: f64,
    grid_height: f64,
}

impl PondHabitat {
    pub fn new<F>(width: f64, height: f64, mut image_to_screen: F, map: &PondMap) -> Self
    where
        F: FnMut(f64, f64) -> [f64; 2],
    {
        let water: Vec<[f64; 2]> = map
            .water
            .iter()
            .map(|&[u, v]| image_to_screen(u * map.width, v * map.height))
            .collect();
        let rocks: Vec<Vec<[f64; 2]>> = map
            .rocks
            .iter()
            .map(|poly| {
                poly.iter()
                    .map(|&[u, v]| image_to_screen(u * map.width, v * map.height))
                    .collect()
            })
            .collect();

        let water_groups = build_edge_groups(&water);
        let rock_bounds = rocks
            .iter()
            .map(|poly| {
                let groups = build_edge_groups(poly);
                let min_x = groups.iter().map(|g| g.min_x).fold(f64::INFINITY, f64::min);
                let max_x = groups.iter().map(|g| g.max_x).fold(f64::NEG_INFINITY, f64::max);
                let min_y = groups.iter().map(|g| g.min_y).fold(f64::INFINITY, f64::min);
                let max_y = groups.iter().map(|g| g.max_y).fold(f64::NEG_INFINITY, f64::max);
                RockBound {
                    groups,
                    min_x,
                    max_x,
                    min_y,
                    max_y,
                }
            })
            .collect();

        let cell_size = (width.max(height) / 256.0).ceil().max(6.0);
        let cols = (width / cell_size).ceil().max(1.0) as usize;
        let rows = (height / cell_size).ceil().max(1.0) as usize;

        Self {
            width,
            height,
            water,
            rocks,
            water_groups,
            rock_bounds,
            cell_size,
            inv_cell_size: 1.0 / cell_size,
            cols,
            rows,
            cell_radius: cell_size * (SQRT_2 * 0.5) + 1e-6,
            cell_distances: vec![f64::NAN; cols * rows],
            grid_width: width,
            grid_height: height,
        }
    }

    pub fn sample(&self, x: f64, y: f64) -> EdgeSample {
        let mut out = polygon_sample(&self.water, &self.water_groups, x, y);
        for (i, r) in self.rock_bounds.iter().enumerate() {
            let gap_x = (r.min_x - x).max(0.0).max(x - r.max_x);
            let gap_y = (r.min_y - y).max(0.0).max(y - r.max_y);
            if (gap_x > 0.0 || gap_y > 0.0)
                && (out.distance <= 0.0 || gap_x * gap_x + gap_y * gap_y > out.distance * out.distance)
            {
                continue;
            }
            let p = polygon_sample(&self.rocks[i], &r.groups, x, y);
            if -p.distance < out.distance {
                out.distance = -p.distance;
                out.nx = -p.nx;
                out.ny = -p.ny;
            }
        }
        if x < out.distance {
            out.distance = x;
            out.nx = 1.0;
            out.ny = 0.0;
        }
        if self.width - x < out.distance {
            out.distance = self.width - x;
            out.nx = -1.0;
            out.ny = 0.0;
        }
        if y < out.distance {
            out.distance = y;
            out.nx = 0.0;
            out.ny = 1.0;
        }
        if self.height - y < out.distance {
            out.distance = self.height - y;
            out.nx = 0.0;
            out.ny = -1.0;
        }
        out
    }

    pub fn contains(&mut self, x: f64, y: f64, margin: f64) -> bool {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        let limit = margin - 1e-6;
        if x >= 0.0
            && y >= 0.0
            && x < self.grid_width
            && y < self.grid_height
            && (self.width - self.grid_width).abs() < 1e-9
            && (self.height - self.grid_height).abs() < 1e-9
        {
            let col = (x * self.inv_cell_size).floor() as usize;
            let row = (y * self.inv_cell_size).floor() as usize;
            if col < self.cols && row < self.rows {
                let index = row * self.cols + col;
                let mut centre = self.cell_distances[index];
                if centre.is_nan() {
                    centre = self
                        .sample((col as f64 + 0.5) * self.cell_size, (row as f64 + 0.5) * self.cell_size)
                        .distance;
                    self.cell_distances[index] = centre;
                }
                if centre - self.cell_radius >= limit {
                    return true;
                }
                if centre + self.cell_radius < limit {
                    return false;
                }
                let dx = x - (col as f64 + 0.5) * self.cell_size;
                let dy = y - (row as f64 + 0.5) * self.cell_size;
                let slack = (centre - limit).abs() - 1e-6;
                if slack > 0.0 && slack * slack > dx * dx + dy * dy {
                    return centre >= limit;
                }
            }
        }
        self.sample(x, y).distance >= limit
    }

    pub fn contains_readonly(&self, x: f64, y: f64, margin: f64) -> bool {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        let limit = margin - 1e-6;
        if x >= 0.0 && y >= 0.0 && x < self.grid_width && y < self.grid_height {
            let col = (x * self.inv_cell_size).floor() as usize;
            let row = (y * self.inv_cell_size).floor() as usize;
            if col < self.cols && row < self.rows {
                let centre = self.cell_distances[row * self.cols + col];
                if !centre.is_nan() {
                    if centre - self.cell_radius >= limit {
                        return true;
                    }
                    if centre + self.cell_radius < limit {
                        return false;
                    }
                    let dx = x - (col as f64 + 0.5) * self.cell_size;
                    let dy = y - (row as f64 + 0.5) * self.cell_size;
                    let slack = (centre - limit).abs() - 1e-6;
                    if slack > 0.0 && slack * slack > dx * dx + dy * dy {
                        return centre >= limit;
                    }
                }
            }
        }
        self.sample(x, y).distance >= limit
    }

    pub fn project(&mut self, mut x: f64, mut y: f64, margin: f64) -> Option<[f64; 2]> {
        let ox = x;
        let oy = y;
        for _ in 0..40 {
            let p = self.sample(x, y);
            if p.distance >= margin {
                return Some([x, y]);
            }
            let push = margin - p.distance + 0.5;
            x += p.nx * push;
            y += p.ny * push;
        }
        let mut best = None;
        let mut dist = f64::INFINITY;
        let step = (self.width.min(self.height) / 24.0).max(12.0);
        let mut py = margin;
        while py < self.height - margin {
            let mut px = margin;
            while px < self.width - margin {
                let d = (px - ox) * (px - ox) + (py - oy) * (py - oy);
                if d < dist && self.contains(px, py, margin) {
                    best = Some([px, py]);
                    dist = d;
                }
                px += step;
            }
            py += step;
        }
        best
    }

    pub fn feeding_target(&mut self, x: f64, y: f64, margin: f64) -> Option<[f64; 2]> {
        let target = self.project(x, y, margin)?;
        let d = (target[0] - x).hypot(target[1] - y);
        let steps = (d / 4.0).ceil().max(1.0) as usize;
        let mut clear = true;
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            if !self.contains(x + (target[0] - x) * t, y + (target[1] - y) * t, 4.0) {
                clear = false;
                break;
            }
        }
        if clear {
            return Some(target);
        }

        let mut best = None;
        let mut waypoint = None;
        let mut room = self.sample(x, y).distance + 1.0;
        let mut reach = self.width.hypot(self.height);
        for i in 0..64 {
            let a = (i as f64) * TAU / 64.0;
            let dx = a.cos();
            let dy = a.sin();
            let mut r = 4.0;
            while r < reach {
                let px = x + dx * r;
                let py = y + dy * r;
                let p = self.sample(px, py);
                if p.distance < 4.0 {
                    break;
                }
                if p.distance > room {
                    room = p.distance;
                    waypoint = Some([px, py]);
                }
                if p.distance >= margin {
                    best = Some([px, py]);
                    reach = r;
                    break;
                }
                r += 4.0;
            }
        }
        best.or(waypoint)
    }
}

/// Fit the `bed_w × bed_h` painting into `w × h` screen like CSS `cover`, turning 90° clockwise on portrait screens.
#[derive(Debug, Clone, Copy)]
pub struct BedFit {
    pub u: [f64; 3],
    pub v: [f64; 3],
    pub turn: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DisplayMode {
    Auto,
    Dual,
    Portrait,
}

pub fn fit_bed(
    bed_w: f64,
    bed_h: f64,
    w: f64,
    h: f64,
    allow_turn: bool,
    display_mode: DisplayMode,
) -> BedFit {
    let turn = match display_mode {
        DisplayMode::Portrait => 1,
        DisplayMode::Dual => 0,
        DisplayMode::Auto => {
            if allow_turn && h > w * 1.15 {
                1
            } else {
                0
            }
        }
    };
    let ia = if turn != 0 { bed_h / bed_w } else { bed_w / bed_h };
    let sa = w / h.max(1.0);
    let r = if sa > ia {
        [0.0, (1.0 - ia / sa) * 0.5, 1.0, ia / sa]
    } else {
        [(1.0 - sa / ia) * 0.5, 0.0, sa / ia, 1.0]
    };
    if turn != 0 {
        BedFit {
            u: [0.0, r[3], r[1]],
            v: [-r[2], 0.0, 1.0 - r[0]],
            turn,
        }
    } else {
        BedFit {
            u: [r[2], 0.0, r[0]],
            v: [0.0, r[3], r[1]],
            turn,
        }
    }
}

pub fn bed_to_screen(bed: &BedFit, iu: f64, iv: f64, w: f64, h: f64) -> [f64; 2] {
    let [a, b, c] = bed.u;
    let [d, e, f] = bed.v;
    let det = a * e - b * d;
    let x = iu - c;
    let y = iv - f;
    [(e * x - b * y) / det * w, (a * y - d * x) / det * h]
}

pub fn design_to_screen(bed: &BedFit, dx: f64, dy: f64, w: f64, h: f64) -> [f64; 2] {
    bed_to_screen(bed, dx / DESIGN_W, dy / DESIGN_H, w, h)
}

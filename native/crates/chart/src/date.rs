//! Serial dates (1900 system with the fictional 29 February 1900) and the Umm al-Qura calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ymd {
    pub y: i32,
    pub m: u32,
    pub d: u32,
    /// 0 is Sunday.
    pub dow: u32,
}
/// Days from 1970-01-01 in the proleptic Gregorian calendar.
pub fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - (m <= 2) as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m as i64 + 9) % 12) + 2) / 5 + d as i64 - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}
pub fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + (m <= 2) as i64;
    (y as i32, m, (doy - (153 * mp + 2) / 5 + 1) as u32)
}
/// Days from 1970-01-01 to 1899-12-30.
const EPOCH: i64 = -25569;
fn unix_days(serial: f64) -> i64 {
    let s = serial.floor().clamp(-1e7, 1e8) as i64;
    EPOCH + if s < 60 { s + 1 } else { s }
}
pub fn ymd(serial: f64) -> Ymd {
    if serial.floor() == 60. {
        return Ymd {
            y: 1900,
            m: 2,
            d: 29,
            dow: 3,
        };
    }
    let z = unix_days(serial);
    let (y, m, d) = civil_from_days(z);
    Ymd {
        y,
        m,
        d,
        dow: (z + 4).rem_euclid(7) as u32,
    }
}
/// Months and days outside their usual range carry over, as in the DATE function.
pub fn serial(y: i64, m: i64, d: i64) -> f64 {
    let y = (y + (m - 1).div_euclid(12)).clamp(-100_000, 100_000);
    let m = (m - 1).rem_euclid(12) + 1;
    let n = days_from_civil(y as i32, m as u32, 1) - EPOCH + d.clamp(-100_000_000, 100_000_000) - 1;
    (if n < 61 { n - 1 } else { n }) as f64
}
pub fn month_days(y: i32, m: u32) -> u32 {
    let (a, b) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    (days_from_civil(a, b, 1) - days_from_civil(y, m, 1)) as u32
}
/// 1300-01-01 AH.
const HIJRI_START: i64 = -31826;
/// One entry per year from 1300 to 1600 AH. Bit m-1 is set when month m has 30 days.
#[rustfmt::skip]
const HIJRI: [u16; 301] = [
    1365, 683, 2359, 694, 1398, 876, 2901, 2730, 2390, 1182, 2397, 698, 1461, 938, 2891, 2710,
    1326, 685, 1389, 2906, 1874, 3877, 3722, 3350, 2646, 2741, 1716, 3497, 2962, 2853, 1611, 2715,
    858, 1753, 1492, 3493, 3402, 2709, 1334, 2421, 756, 1769, 1748, 1705, 1333, 605, 1213, 2490,
    948, 2921, 2858, 2645, 1197, 2653, 730, 1753, 3754, 3732, 3370, 3158, 1198, 2669, 1386, 3413,
    3402, 2707, 1323, 2651, 1338, 1717, 3753, 3410, 3369, 2645, 1197, 1389, 2794, 1764, 3793, 3490,
    2730, 2394, 730, 1465, 2994, 1892, 1737, 1365, 683, 1243, 2746, 1460, 3497, 3410, 2725, 2349,
    621, 2285, 730, 2773, 2725, 2635, 1175, 2359, 694, 2421, 3433, 3410, 3221, 2347, 603, 1243,
    2517, 1490, 3493, 3402, 2709, 1357, 2733, 938, 3026, 3012, 2953, 2709, 1325, 1453, 2922, 1748,
    3529, 3474, 2726, 2390, 686, 1389, 874, 2901, 2730, 2381, 1181, 2397, 698, 1461, 1450, 3413,
    2714, 2350, 622, 1373, 2778, 1748, 1701, 2855, 2637, 1197, 1389, 2906, 1876, 3913, 3730, 3366,
    2646, 854, 1717, 2986, 2962, 2853, 1675, 2715, 1370, 2778, 1460, 3497, 2898, 2714, 1334, 630,
    1397, 2802, 1748, 1705, 1365, 685, 1213, 2490, 1396, 2921, 2898, 2709, 1325, 2653, 1242, 2777,
    1714, 3733, 3626, 3222, 2350, 2733, 1386, 3429, 3402, 3349, 1579, 3163, 1338, 1717, 3506, 3428,
    3369, 2645, 1197, 2413, 2794, 1768, 3793, 3492, 3402, 2666, 730, 1465, 2930, 2920, 1745, 1621,
    1195, 2395, 698, 1461, 3497, 3410, 3238, 2382, 1134, 2397, 1242, 2773, 2730, 2637, 1179, 2359,
    1206, 2421, 3434, 3410, 2725, 2379, 683, 1371, 2777, 1490, 3525, 3474, 2853, 1365, 2741, 1460,
    2985, 1954, 1861, 1427, 2731, 1238, 2518, 1490, 2981, 2890, 2709, 1197, 349, 733, 2522, 1460,
    1449, 1325, 603, 2231, 374, 1389, 2922, 2762, 2710, 1323, 347, 699, 1462, 3498, 2964, 3398,
    2701, 1325, 2717, 1370, 1877, 1865, 3859, 3658, 2710, 1366, 1717, 2986, 2964,
];
pub fn hijri(serial: f64) -> Ymd {
    let z = unix_days(serial);
    let dow = (z + 4).rem_euclid(7) as u32;
    let mut left = z - HIJRI_START;
    if left >= 0 {
        for (i, b) in HIJRI.iter().enumerate() {
            let len = 348 + b.count_ones() as i64;
            if left >= len {
                left -= len;
                continue;
            }
            for m in 0..12 {
                let n = 29 + (b >> m & 1) as i64;
                if left < n {
                    return Ymd {
                        y: 1300 + i as i32,
                        m: m + 1,
                        d: left as u32 + 1,
                        dow,
                    };
                }
                left -= n
            }
        }
    }
    // Arithmetic calendar outside the published tables.
    let n = z + 492148;
    let cycle = n.div_euclid(10631);
    let mut r = n.rem_euclid(10631);
    let mut y = cycle * 30 + 1;
    loop {
        let len = 354 + ((11 * y + 14).rem_euclid(30) < 11) as i64;
        if r < len {
            break;
        }
        r -= len;
        y += 1
    }
    let mut m = 1;
    while m < 12 && r >= 29 + (m % 2) {
        r -= 29 + (m % 2);
        m += 1
    }
    Ymd {
        y: y as i32,
        m: m as u32,
        d: r as u32 + 1,
        dow,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn serials() {
        assert_eq!(serial(2026, 12, 22), 46378.);
        assert_eq!(serial(1900, 1, 1), 1.);
        assert_eq!(serial(1900, 3, 1), 61.);
        assert_eq!(serial(2024, 14, 1), serial(2025, 2, 1));
        for n in [1., 59., 61., 36526., 46378., 73050., 2958465.] {
            let q = ymd(n);
            assert_eq!(serial(q.y as i64, q.m as i64, q.d as i64), n)
        }
        assert_eq!(ymd(46378.).dow, 2);
        let h = hijri(46378.);
        assert_eq!((h.y, h.m, h.d), (1448, 7, 13));
        let h = hijri(-800_000.);
        assert!((1..=12).contains(&h.m) && (1..=30).contains(&h.d));
    }
}

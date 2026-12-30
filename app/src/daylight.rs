//! The light over the house by the clock, and the season by the calendar.
//! Only the scene follows them: text panels stay on the two tested palettes
//! (Day and Evening), so contrast never depends on the hour.

use std::cell::Cell;

/// The light at one moment: how far into night (0 day, 1 night, as the
/// scene's evening amount) and how warm and low the sun is (0 none, 1 the
/// full golden hour).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    pub night: f32,
    pub warm: f32,
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn bump(centre: f32, half: f32, x: f32) -> f32 {
    let d = ((x - centre) / half).abs();
    if d >= 1.0 { 0.0 } else { 0.5 + 0.5 * (d * std::f32::consts::PI).cos() }
}

/// The sky at this many minutes past midnight: dawn 05:30–07:30, full day,
/// golden hour about 18:00–19:30, dusk to 21:00, then night.
pub fn sky_at(min: f32) -> Sky {
    let h = min.rem_euclid(1440.0) / 60.0;
    let night = 1.0 - smooth(5.5, 7.5, h) + smooth(18.5, 21.0, h);
    let night = night.clamp(0.0, 1.0);
    // a soft warm morning, a full golden hour before sunset
    let warm = (0.45 * bump(7.0, 1.2, h)).max(bump(18.75, 1.4, h));
    Sky { night, warm }
}

/// The name of the time of day, for pictures and the scene's description.
pub fn part_of_day(min: f32) -> &'static str {
    let h = min.rem_euclid(1440.0) / 60.0;
    match h {
        h if h < 5.5 => "night",
        h if h < 10.0 => "morning",
        h if h < 16.5 => "midday",
        h if h < 19.5 => "golden hour",
        h if h < 21.5 => "dusk",
        _ => "night",
    }
}

thread_local! {
    /// Pictures and tests: a set time (minutes past midnight) and month.
    static CLOCK: Cell<Option<f32>> = const { Cell::new(None) };
    static MONTH: Cell<Option<u32>> = const { Cell::new(None) };
}

pub fn set_clock(min: Option<f32>) {
    CLOCK.with(|c| c.set(min));
}

pub fn set_month(m: Option<u32>) {
    MONTH.with(|c| c.set(m));
}

/// Minutes past midnight now, on the Mac's clock.
pub fn minutes_now() -> f32 {
    if let Some(m) = CLOCK.with(|c| c.get()) {
        return m;
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let t = crate::routines::local(secs);
    t.hour as f32 * 60.0 + t.min as f32 + t.sec as f32 / 60.0
}

/// The month now, 1 (January) to 12.
pub fn month_now() -> u32 {
    if let Some(m) = MONTH.with(|c| c.get()) {
        return m;
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    crate::routines::local(secs).mon as u32 + 1
}

/// What the season adds to the house.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Season {
    /// Snow on the roof and the garden, and slow flakes.
    pub snow: bool,
    /// A string of lights along the roof.
    pub lights: bool,
    /// Blossom on the bushes and flowers in the grass (March to May).
    pub blossom: bool,
    /// Long bright days, sunflowers by the walls (June to August).
    pub summer: bool,
    /// Leaves turned and fallen, a lower golden light (September to November).
    pub autumn: bool,
}

/// Winter is December to February; the lights are for December.
pub fn season_of(month: u32) -> Season {
    Season {
        snow: matches!(month, 12 | 1 | 2),
        lights: month == 12,
        blossom: matches!(month, 3..=5),
        summer: matches!(month, 6..=8),
        autumn: matches!(month, 9..=11),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_month_has_exactly_one_season() {
        for m in 1..=12 {
            let s = season_of(m);
            assert_eq!([s.snow, s.blossom, s.summer, s.autumn].iter().filter(|b| **b).count(), 1, "month {m}");
        }
    }

    #[test]
    fn the_sky_goes_round_the_day_without_jumps() {
        assert_eq!(sky_at(12.0 * 60.0).night, 0.0);
        assert_eq!(sky_at(2.0 * 60.0).night, 1.0);
        assert_eq!(sky_at(23.0 * 60.0).night, 1.0);
        assert!(sky_at(18.75 * 60.0).warm > 0.95, "golden hour");
        assert!(sky_at(12.0 * 60.0).warm < 0.01 && sky_at(2.0 * 60.0).warm < 0.01);
        assert!(sky_at(7.0 * 60.0).warm > 0.3, "a warm morning");
        // no step bigger than a little each minute
        let mut last = sky_at(0.0);
        for m in 1..1440 {
            let s = sky_at(m as f32);
            assert!((s.night - last.night).abs() < 0.02 && (s.warm - last.warm).abs() < 0.03, "a jump at {m}");
            last = s;
        }
        assert_eq!(part_of_day(8.0 * 60.0), "morning");
        assert_eq!(part_of_day(18.5 * 60.0), "golden hour");
        assert_eq!(part_of_day(20.5 * 60.0), "dusk");
    }

    #[test]
    fn winter_brings_snow_and_december_the_lights() {
        assert_eq!(season_of(12), Season { snow: true, lights: true, ..Default::default() });
        assert_eq!(season_of(1), Season { snow: true, lights: false, ..Default::default() });
        assert_eq!(season_of(2), Season { snow: true, lights: false, ..Default::default() });
        for m in 3..=11 {
            let s = season_of(m);
            assert!(!s.snow && !s.lights, "month {m}");
        }
        assert!(season_of(4).blossom && season_of(7).summer && season_of(10).autumn);
    }
}

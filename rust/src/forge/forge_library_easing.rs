use std::f64::consts::PI;
use std::sync::LazyLock;

use crate::forge::forge_library::{ForgeHandler, ForgeLibrary};
use crate::forge::forge_library_math::Native;

// ease is bezier(0.42, 0, 1, 1): its sample table made once, as bezier-easing makes it (in a Float32Array)
static EASE_SAMPLES: LazyLock<Vec<f32>> = LazyLock::new(|| ForgeLibrary::make_bezier_samples(0.42, 1.0));

/// React Native's Easing (`React.Native.Easing`), native: the functions of
/// Libraries/Animated/Easing.js and the bezier-easing it uses, number for number, each call one instruction as
/// Math's are. The ones that take a parameter (`poly`, `elastic`, `back`) are made in ASL as a function
/// calling the native `...At(t, parameter)`.
impl ForgeLibrary {
    pub(crate) const EASING_PREFIX: &'static str = "React.Native.Easing.";

    /// An Easing extern by its name and signature, as [`ForgeLibrary::find_math`] finds Math's.
    pub(crate) fn find_easing(
        qualified_name: &str,
        arguments: &str,
        returns: char,
        handler: &mut Option<ForgeHandler>,
        table: &mut *mut i64,
    ) -> bool {
        let rest = qualified_name.get(Self::EASING_PREFIX.len()..).unwrap_or("");
        let native: Native = match format!("{}({}){}", rest, arguments, returns).as_str() {
            "step0(d)d" => Self::d1(Self::ease_step0),
            "step1(d)d" => Self::d1(Self::ease_step1),
            "linear(d)d" => Self::d1(Self::ease_linear),
            "ease(d)d" => Self::d1(Self::ease_ease),
            "quad(d)d" => Self::d1(Self::ease_quad),
            "cubic(d)d" => Self::d1(Self::ease_cubic),
            "sin(d)d" => Self::d1(Self::ease_sin),
            "circle(d)d" => Self::d1(Self::ease_circle),
            "exp(d)d" => Self::d1(Self::ease_exp),
            "bounce(d)d" => Self::d1(Self::ease_bounce),
            "polyAt(dd)d" => Self::d2(Self::ease_poly),
            "elasticAt(dd)d" => Self::d2(Self::ease_elastic),
            "backAt(dd)d" => Self::d2(Self::ease_back),
            _ => Native::default(),
        };
        *handler = native.handler;
        *table = native.table;
        handler.is_some()
    }

    pub(crate) fn ease_step0(n: f64) -> f64 {
        if n > 0.0 { 1.0 } else { 0.0 }
    }

    pub(crate) fn ease_step1(n: f64) -> f64 {
        if n >= 1.0 { 1.0 } else { 0.0 }
    }

    pub(crate) fn ease_linear(t: f64) -> f64 {
        t
    }

    pub(crate) fn ease_quad(t: f64) -> f64 {
        t * t
    }

    pub(crate) fn ease_cubic(t: f64) -> f64 {
        t * t * t
    }

    pub(crate) fn ease_sin(t: f64) -> f64 {
        1.0 - ((t * PI) / 2.0).cos()
    }

    pub(crate) fn ease_circle(t: f64) -> f64 {
        1.0 - (1.0 - t * t).sqrt()
    }

    pub(crate) fn ease_exp(t: f64) -> f64 {
        2f64.powf(10.0 * (t - 1.0))
    }

    pub(crate) fn ease_poly(t: f64, n: f64) -> f64 {
        t.powf(n)
    }

    pub(crate) fn ease_back(t: f64, s: f64) -> f64 {
        t * t * ((s + 1.0) * t - s)
    }

    pub(crate) fn ease_elastic(t: f64, bounciness: f64) -> f64 {
        let p = bounciness * PI;
        1.0 - ((t * PI) / 2.0).cos().powf(3.0) * (t * p).cos()
    }

    pub(crate) fn ease_bounce(t: f64) -> f64 {
        if t < 1.0 / 2.75 {
            return 7.5625 * t * t;
        }
        if t < 2.0 / 2.75 {
            let t2 = t - 1.5 / 2.75;
            return 7.5625 * t2 * t2 + 0.75;
        }
        if t < 2.5 / 2.75 {
            let t2 = t - 2.25 / 2.75;
            return 7.5625 * t2 * t2 + 0.9375;
        }
        let t3 = t - 2.625 / 2.75;
        7.5625 * t3 * t3 + 0.984375
    }

    pub(crate) fn ease_ease(x: f64) -> f64 {
        Self::bezier_at(x, 0.42, 0.0, 1.0, 1.0, &EASE_SAMPLES)
    }

    pub(crate) fn make_bezier_samples(x1: f64, x2: f64) -> Vec<f32> {
        let mut samples = vec![0f32; 11];
        for (i, sample) in samples.iter_mut().enumerate() {
            *sample = Self::calc_bezier(i as f64 * 0.1, x1, x2) as f32;
        }
        samples
    }

    fn bezier_a(a1: f64, a2: f64) -> f64 {
        1.0 - 3.0 * a2 + 3.0 * a1
    }

    fn bezier_b(a1: f64, a2: f64) -> f64 {
        3.0 * a2 - 6.0 * a1
    }

    fn bezier_c(a1: f64) -> f64 {
        3.0 * a1
    }

    fn calc_bezier(t: f64, a1: f64, a2: f64) -> f64 {
        ((Self::bezier_a(a1, a2) * t + Self::bezier_b(a1, a2)) * t + Self::bezier_c(a1)) * t
    }

    fn bezier_slope(t: f64, a1: f64, a2: f64) -> f64 {
        3.0 * Self::bezier_a(a1, a2) * t * t + 2.0 * Self::bezier_b(a1, a2) * t + Self::bezier_c(a1)
    }

    pub(crate) fn bezier_at(x: f64, x1: f64, y1: f64, x2: f64, y2: f64, samples: &[f32]) -> f64 {
        if x1 == y1 && x2 == y2 {
            return x;
        }
        if x == 0.0 {
            return 0.0;
        }
        if x == 1.0 {
            return 1.0;
        }

        let mut interval_start = 0.0;
        let mut current = 1usize;
        const LAST: usize = 10;
        while current != LAST && samples[current] as f64 <= x {
            interval_start += 0.1;
            current += 1;
        }
        current -= 1;
        let dist = (x - samples[current] as f64) / (samples[current + 1] as f64 - samples[current] as f64);
        let guess = interval_start + dist * 0.1;
        let slope = Self::bezier_slope(guess, x1, x2);
        let mut t;
        if slope >= 0.001 {
            t = guess;
            for _ in 0..4 {
                let s = Self::bezier_slope(t, x1, x2);
                if s == 0.0 {
                    break;
                }
                t -= (Self::calc_bezier(t, x1, x2) - x) / s;
            }
        } else if slope == 0.0 {
            t = guess;
        } else {
            let (mut a, mut b) = (interval_start, interval_start + 0.1);
            let mut current_x;
            let mut i = 0;
            loop {
                t = a + (b - a) / 2.0;
                current_x = Self::calc_bezier(t, x1, x2) - x;
                if current_x > 0.0 {
                    b = t;
                } else {
                    a = t;
                }
                i += 1;
                if !(current_x.abs() > 0.0000001 && i < 10) {
                    break;
                }
            }
        }
        Self::calc_bezier(t, y1, y2)
    }
}

use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_library::{ForgeHandler, ForgeLibrary};

/// React Native's Animated, the part worth doing natively: a spring's frame (SpringAnimation.onUpdate's
/// physics: the damped oscillator's closed form, under- or critically/over-damped, and whether it has come to
/// rest). The spring's state is a double[] the ASL side keeps (`SpringAnimation` in Animated.asl).
impl ForgeLibrary {
    // The state's words, as Animated.asl's SpringAnimation lays them out
    const SPRING_TO: usize = 0;
    const SPRING_START: usize = 1;
    const SPRING_STIFFNESS: usize = 2;
    const SPRING_DAMPING: usize = 3;
    const SPRING_MASS: usize = 4;
    const SPRING_INITIAL_VELOCITY: usize = 5;
    const SPRING_FRAME_TIME: usize = 6;
    const SPRING_LAST_TIME: usize = 7;
    const SPRING_LAST_POSITION: usize = 8;
    const SPRING_LAST_VELOCITY: usize = 9;
    const SPRING_OVERSHOOT_CLAMPING: usize = 10;
    const SPRING_REST_DISPLACEMENT: usize = 11;
    const SPRING_REST_SPEED: usize = 12;
    const SPRING_POSITION: usize = 13;

    pub(crate) fn animated_named(name: &str) -> Option<ForgeHandler> {
        let handler: ForgeHandler = match name {
            "React.Native.SpringPhysics.step" => Self::spring_step,
            _ => return None,
        };
        Some(handler)
    }

    // step(state: double[], now: double): bool — one frame at `now` (ms); the position in state[13], and whether
    // the spring has come to rest (or overshot, when clamping)
    #[inline(never)]
    unsafe fn spring_step(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = Self::r#ref(f, (*ip).b);
        if array.is_null() || (*array.add(1) as i64) < 14 {
            return Self::no_object(ip, f);
        }

        let s = std::slice::from_raw_parts_mut(array.add(2) as *mut f64, 14);
        let mut now = Self::real(f, (*ip).c);

        const MAX_STEPS: f64 = 64.0;
        if now > s[Self::SPRING_LAST_TIME] + MAX_STEPS {
            now = s[Self::SPRING_LAST_TIME] + MAX_STEPS;
        }

        let delta_time = (now - s[Self::SPRING_LAST_TIME]) / 1000.0;
        s[Self::SPRING_FRAME_TIME] += delta_time;

        let c = s[Self::SPRING_DAMPING];
        let m = s[Self::SPRING_MASS];
        let k = s[Self::SPRING_STIFFNESS];
        let v0 = -s[Self::SPRING_INITIAL_VELOCITY];
        let to_value = s[Self::SPRING_TO];

        let zeta = c / (2.0 * (k * m).sqrt());
        let omega0 = (k / m).sqrt();
        let omega1 = omega0 * (1.0 - zeta * zeta).sqrt();
        let x0 = to_value - s[Self::SPRING_START];

        
        
        let t = s[Self::SPRING_FRAME_TIME];
        let (position, velocity) = if zeta < 1.0 {
            let envelope = (-zeta * omega0 * t).exp();
            (to_value - envelope * ((v0 + zeta * omega0 * x0) / omega1 * (omega1 * t).sin() + x0 * (omega1 * t).cos()), zeta * omega0 * envelope * ((omega1 * t).sin() * (v0 + zeta * omega0 * x0) / omega1 + x0 * (omega1 * t).cos())
                - envelope * ((omega1 * t).cos() * (v0 + zeta * omega0 * x0) - omega1 * x0 * (omega1 * t).sin()))
        } else {
            let envelope = (-omega0 * t).exp();
            (to_value - envelope * (x0 + (v0 + omega0 * x0) * t), envelope * (v0 * (t * omega0 - 1.0) + t * x0 * (omega0 * omega0)))
        };

        s[Self::SPRING_LAST_TIME] = now;
        s[Self::SPRING_LAST_POSITION] = position;
        s[Self::SPRING_LAST_VELOCITY] = velocity;
        s[Self::SPRING_POSITION] = position;

        let mut overshooting = false;
        if s[Self::SPRING_OVERSHOOT_CLAMPING] != 0.0 && k != 0.0 {
            overshooting = if s[Self::SPRING_START] < to_value { position > to_value } else { position < to_value };
        }

        let resting = velocity.abs() <= s[Self::SPRING_REST_SPEED];
        let still = k == 0.0 || (to_value - position).abs() <= s[Self::SPRING_REST_DISPLACEMENT];
        Self::answer_bool(ip, f, overshooting || (resting && still))
    }
}

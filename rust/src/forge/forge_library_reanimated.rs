use std::collections::HashMap;
use std::f64::consts::PI;
use std::rc::Rc;

use serde_json::Value as JsonElement;

use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_library::{to_host, ForgeHandler, ForgeLibrary};
use crate::forge::forge_runtime::{ForgeContext, ForgeGlobal, ForgeStack};

// The C# class's static fields (`ForgeLibrary.Reanimated`'s part of them)
struct ReanimatedStatics {
    shared_by_owner: HashMap<i32, SharedValues>,

    // The host's animations: run on no value of the script's, their callbacks not the engine's to tell
    detached: SharedValues,

    // Curves read once each (by their JSON), evaluated natively for the script: CSS animations' per-keyframe easing
    curves: Vec<Rc<SharedEasing>>,
    curve_ids: HashMap<String, i32>,
}

static STATICS: ForgeGlobal<ReanimatedStatics> = ForgeGlobal::new(|| ReanimatedStatics {
    shared_by_owner: HashMap::new(),
    detached: {
        let mut detached = SharedValues::new();
        detached.quiet = true;
        detached
    },
    curves: Vec::new(),
    curve_ids: HashMap::new(),
});

/// Reanimated's UI thread, native (`Reanimated.Engine` in Reanimated.asl): a script's shared values, and the
/// animations that move them — timing along an easing, spring, decay, and sequence, delay, repeat and clamp around them —
/// stepped here once a frame, so a moving value costs the script nothing until something reads it. An animation comes as
/// the JSON its `withTiming`, `withSpring`... made (once, when it starts); a frame answers which values moved
/// and which animations' callbacks are due. Each script (its owner) has its own values.
impl ForgeLibrary {
    /// One of an owner's shared values, read by the host (0 when there is none).
    pub(crate) fn shared_value_of(owner: i32, id: i32) -> f64 {
        unsafe {
            match (*STATICS.get()).shared_by_owner.get(&owner) {
                Some(values) => values.get(id),
                None => 0.0,
            }
        }
    }

    /// A script is gone: its shared values with it.
    pub(crate) fn forget_shared_values(owner: i32) {
        unsafe {
            (*STATICS.get()).shared_by_owner.remove(&owner);
        }
    }

    // A callback the host ran the animation for (an entering or exiting animation's withCallback): due in the script's
    // next frame, as one of its own animations' would be
    pub(crate) fn shared_callback_for(owner: i32, callback: i32, finished: bool) {
        unsafe {
            let values = (*STATICS.get()).shared_by_owner.entry(owner).or_insert_with(SharedValues::new);
            values.due(callback, finished, 0);
        }
    }

    pub(crate) fn start_detached(json: &str, from: f64, velocity: f64, reduce_motion: bool) -> Option<Box<dyn IReanimatedRun>> {
        let document: JsonElement = serde_json::from_str(json).ok()?;
        let animation = SharedAnimation::read(&document)?;
        let _hold = crate::forge::forge_gate::ForgeGate::enter();
        unsafe {
            let detached = &mut (*STATICS.get()).detached;
            detached.reduce_motion = reduce_motion;
            Some(Box::new(DetachedRun::new(SharedAnimation::start(&animation, detached, 0, from, velocity, None))))
        }
    }

    pub(crate) fn reanimated_named(name: &str) -> Option<ForgeHandler> {
        let handler: ForgeHandler = match name {
            "Reanimated.Engine.make" => Self::shared_make,
            "Reanimated.Engine.free" => Self::shared_free,
            "Reanimated.Engine.get" => Self::shared_get,
            "Reanimated.Engine.velocity" => Self::shared_velocity,
            "Reanimated.Engine.set" => Self::shared_set,
            "Reanimated.Engine.animate" => Self::shared_animate,
            "Reanimated.Engine.stop" => Self::shared_stop,
            "Reanimated.Engine.isAnimating" => Self::shared_is_animating,
            "Reanimated.Engine.step" => Self::shared_step,
            "Reanimated.Engine.busy" => Self::shared_busy,
            "Reanimated.Engine.setReduceMotion" => Self::shared_reduce_motion,
            "Reanimated.Engine.bits" => Self::shared_bits,
            "Reanimated.Engine.number" => Self::shared_bits,
            "Reanimated.Engine.easing" => Self::shared_easing_make,
            "Reanimated.Engine.easeAt" => Self::shared_ease_at,
            _ => return None,
        };
        Some(handler)
    }

    unsafe fn shared(f: *mut u64) -> *mut SharedValues {
        let owner = (*(*f.add(ForgeStack::CONTEXT_WORD) as *mut ForgeContext)).owner;
        (*STATICS.get()).shared_by_owner.entry(owner).or_insert_with(SharedValues::new) as *mut SharedValues
    }

    unsafe fn int_at(f: *mut u64, word: i32) -> i32 {
        Self::word(f, word) as i64 as i32
    }

    // make(value: double): int — a new shared value
    #[inline(never)]
    unsafe fn shared_make(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let made = (*Self::shared(f)).make(Self::real(f, (*ip).b));
        Self::answer_long(ip, f, made as i64)
    }

    // free(id: int) — it is gone (its animation stops, no callback)
    #[inline(never)]
    unsafe fn shared_free(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        (*Self::shared(f)).free(Self::int_at(f, (*ip).b));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn shared_get(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = (*Self::shared(f)).get(Self::int_at(f, (*ip).b));
        Self::answer_double(ip, f, value)
    }

    #[inline(never)]
    unsafe fn shared_velocity(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = (*Self::shared(f)).velocity(Self::int_at(f, (*ip).b));
        Self::answer_double(ip, f, value)
    }

    // set(id: int, value: double) — there at once (an animation moving it stops: its callback hears false)
    #[inline(never)]
    unsafe fn shared_set(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        (*Self::shared(f)).set(Self::int_at(f, (*ip).b), Self::real(f, (*ip).c));
        ip.add(1)
    }

    // animate(id: int, spec: string): bool — starts the animation the JSON says; false when it does not read
    #[inline(never)]
    unsafe fn shared_animate(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let spec = to_host(Self::text_at(f, (*ip).c));
        let started = (*Self::shared(f)).animate(Self::int_at(f, (*ip).b), &spec);
        Self::answer_bool(ip, f, started)
    }

    #[inline(never)]
    unsafe fn shared_stop(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        (*Self::shared(f)).stop(Self::int_at(f, (*ip).b));
        ip.add(1)
    }

    #[inline(never)]
    unsafe fn shared_is_animating(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let animating = (*Self::shared(f)).is_animating(Self::int_at(f, (*ip).b));
        Self::answer_bool(ip, f, animating)
    }

    // step(seconds: double): int[] — a frame: [moved, their ids..., callbacks due, (callback, finished, id) each...], or
    // null when nothing moved and nothing is due
    #[inline(never)]
    unsafe fn shared_step(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let values = Self::shared(f);
        if !(*values).step(Self::real(f, (*ip).b)) {
            return Self::answer(ip, f, 0);
        }

        let report: Vec<i32> = (*values).report().to_vec();
        Self::answer(ip, f, Self::new_ints(f, &report) as u64)
    }

    #[inline(never)]
    unsafe fn shared_busy(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let busy = (*Self::shared(f)).busy();
        Self::answer_bool(ip, f, busy)
    }

    #[inline(never)]
    unsafe fn shared_reduce_motion(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        (*Self::shared(f)).reduce_motion = Self::word(f, (*ip).b) != 0;
        ip.add(1)
    }

    // bits(value: double): long — a double's bits, as a commit carries a number
    #[inline(never)]
    pub(crate) unsafe fn shared_bits(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer(ip, f, Self::word(f, (*ip).b))
    }

    // easing(spec: string): int — a curve's id
    #[inline(never)]
    unsafe fn shared_easing_make(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let spec = to_host(Self::text_at(f, (*ip).b));
        let s = STATICS.get();
        let id = match (*s).curve_ids.get(&spec) {
            Some(&id) => id,
            None => {
                let curve = match serde_json::from_str::<JsonElement>(&spec) {
                    Ok(document) => SharedEasing::read(&document),
                    Err(_) => SharedEasing::read(&JsonElement::Null),
                };
                let id = (*s).curves.len() as i32;
                (*s).curves.push(curve);
                (*s).curve_ids.insert(spec, id);
                id
            }
        };

        Self::answer_long(ip, f, id as i64)
    }

    // easeAt(id: int, t: double): double — the curve at t
    #[inline(never)]
    unsafe fn shared_ease_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let id = Self::int_at(f, (*ip).b);
        let t = Self::real(f, (*ip).c);
        let curves = &(*STATICS.get()).curves;
        let eased = if (id as u32 as usize) < curves.len() { curves[id as usize].at(t) } else { t };
        Self::answer_double(ip, f, eased)
    }
}

/// An animation of the engine's started for the host, stepped by it.
pub(crate) struct DetachedRun {
    run: Box<dyn SharedRun>,
}

impl DetachedRun {
    pub fn new(run: Box<dyn SharedRun>) -> DetachedRun {
        DetachedRun { run }
    }
}

impl IReanimatedRun for DetachedRun {
    fn step(&mut self, seconds: f64, value: &mut f64, velocity: &mut f64) -> bool {
        unsafe { self.run.step(&mut (*STATICS.get()).detached, seconds, value, velocity) }
    }
}

// ---- the values ------------------------------------------------------------------------------------------

pub(crate) struct SharedValues {
    // Ids from 1; a freed id is given again
    _values: Vec<f64>,
    _velocities: Vec<f64>,
    _runs: Vec<Option<Box<dyn SharedRun>>>,
    _alive: Vec<bool>,
    _next: i32,
    _free: Vec<i32>,
    _moving: Vec<i32>,
    _stepping: Vec<i32>,
    _moved: Vec<i32>,
    _marked: Vec<bool>,
    _due: Vec<i32>,
    _report: Vec<i32>,
    _report_length: usize,

    /// The system asks for less motion: animations that follow it end where they are going at once.
    pub reduce_motion: bool,

    // Its callbacks are no one's to tell (the host's animations)
    pub quiet: bool,
}

impl SharedValues {
    /// Whether anything moves, or a callback waits.
    pub fn busy(&self) -> bool {
        !self._moving.is_empty() || !self._due.is_empty()
    }

    pub fn new() -> SharedValues {
        SharedValues {
            _values: vec![0.0; 16],
            _velocities: vec![0.0; 16],
            _runs: (0..16).map(|_| None).collect(),
            _alive: vec![false; 16],
            _next: 1,
            _free: Vec::new(),
            _moving: Vec::new(),
            _stepping: Vec::new(),
            _moved: Vec::new(),
            _marked: vec![false; 16],
            _due: Vec::new(),
            _report: vec![0; 64],
            _report_length: 0,
            reduce_motion: false,
            quiet: false,
        }
    }

    pub fn make(&mut self, value: f64) -> i32 {
        let id = match self._free.pop() {
            Some(id) => id,
            None => {
                let id = self._next;
                self._next += 1;
                id
            }
        };
        if id as usize >= self._values.len() {
            let size = self._values.len() * 2;
            self._values.resize(size, 0.0);
            self._velocities.resize(size, 0.0);
            self._runs.resize_with(size, || None);
            self._alive.resize(size, false);
            self._marked.resize(size, false);
        }

        let at = id as usize;
        self._values[at] = value;
        self._velocities[at] = 0.0;
        self._runs[at] = None;
        self._alive[at] = true;
        id
    }

    pub fn free(&mut self, id: i32) {
        if !self.has(id) {
            return;
        }
        self._runs[id as usize] = None;
        self._moving.retain_first_removed(id);
        self._alive[id as usize] = false;
        self._free.push(id);
    }

    pub fn get(&self, id: i32) -> f64 {
        if self.has(id) { self._values[id as usize] } else { 0.0 }
    }

    pub fn velocity(&self, id: i32) -> f64 {
        if self.has(id) { self._velocities[id as usize] } else { 0.0 }
    }

    pub fn is_animating(&self, id: i32) -> bool {
        self.has(id) && self._runs[id as usize].is_some()
    }

    pub fn set(&mut self, id: i32, value: f64) {
        if !self.has(id) {
            return;
        }
        self.interrupt(id);
        self._values[id as usize] = value;
        self._velocities[id as usize] = 0.0;
    }

    pub fn stop(&mut self, id: i32) {
        if !self.has(id) {
            return;
        }
        self.interrupt(id);
        self._velocities[id as usize] = 0.0;
    }

    pub fn animate(&mut self, id: i32, spec: &str) -> bool {
        if !self.has(id) {
            return false;
        }
        let Ok(document) = serde_json::from_str::<JsonElement>(spec) else {
            return false;
        };
        let Some(animation) = SharedAnimation::read(&document) else {
            return false;
        };

        // From where it is and as fast as it goes: an interrupted animation hands its velocity on
        self.interrupt(id);
        let (from, velocity) = (self._values[id as usize], self._velocities[id as usize]);
        let run = SharedAnimation::start(&animation, self, id, from, velocity, None);
        self._runs[id as usize] = Some(run);
        if !self._moving.contains(&id) {
            self._moving.push(id);
        }
        true
    }

    /// A callback due: (its id, whether the animation finished, the value's id).
    pub fn due(&mut self, callback: i32, finished: bool, id: i32) {
        if callback <= 0 || self.quiet {
            return;
        }
        self._due.push(callback);
        self._due.push(if finished { 1 } else { 0 });
        self._due.push(id);
    }

    /// A frame: every moving value stepped. Whether anything moved or is due.
    pub fn step(&mut self, seconds: f64) -> bool {
        self._moved.clear();
        if !self._moving.is_empty() {
            // A step can end one and (through nothing native) start none; a copy all the same
            self._stepping.clear();
            let moving = self._moving.clone();
            self._stepping.extend_from_slice(&moving);
            let stepping = std::mem::take(&mut self._stepping);
            for &id in &stepping {
                let at = id as usize;
                // Out of its place while it runs (the C# reads it in place: nothing a step does touches the runs)
                let Some(mut run) = self._runs[at].take() else {
                    continue;
                };
                let (mut value, mut velocity) = (self._values[at], self._velocities[at]);
                let finished = run.step(self, seconds, &mut value, &mut velocity);
                if value != self._values[at] && !self._marked[at] {
                    self._marked[at] = true;
                    self._moved.push(id);
                }

                self._values[at] = value;
                self._velocities[at] = if finished { 0.0 } else { velocity };
                if !finished {
                    if self._runs[at].is_none() {
                        self._runs[at] = Some(run);
                    }
                    continue;
                }
                self._moving.retain_first_removed(id);
                run.finished(self);
            }
            self._stepping = stepping;
        }

        for &id in &self._moved {
            self._marked[id as usize] = false;
        }
        !self._moved.is_empty() || !self._due.is_empty()
    }

    /// The frame's report: the values that moved, then the callbacks due (taken).
    pub fn report(&mut self) -> &[i32] {
        let length = 2 + self._moved.len() + self._due.len();
        if self._report.len() < length {
            let size = length.max(self._report.len() * 2);
            self._report = vec![0; size];
        }
        let mut at = 0;
        self._report[at] = self._moved.len() as i32;
        at += 1;
        for &id in &self._moved {
            self._report[at] = id;
            at += 1;
        }
        self._report[at] = (self._due.len() / 3) as i32;
        at += 1;
        for &word in &self._due {
            self._report[at] = word;
            at += 1;
        }
        self._due.clear();
        self._report_length = at;
        &self._report[..self._report_length]
    }

    fn has(&self, id: i32) -> bool {
        id > 0 && id < self._next && self._alive[id as usize]
    }

    // What moved it stops: its callbacks (and those of what it was running) hear false
    fn interrupt(&mut self, id: i32) {
        let Some(mut run) = self._runs[id as usize].take() else {
            return;
        };
        self._moving.retain_first_removed(id);
        run.interrupt(self);
    }
}

// `List<int>.Remove(item)`: the first one taken out
trait RemoveFirst {
    fn retain_first_removed(&mut self, item: i32);
}

impl RemoveFirst for Vec<i32> {
    fn retain_first_removed(&mut self, item: i32) {
        if let Some(at) = self.iter().position(|&x| x == item) {
            self.remove(at);
        }
    }
}

// ---- the animations ----------------------------------------------------------------------------------------

/// An animation as its JSON said: started on a value as often as it is needed.
pub(crate) struct SharedAnimation {
    /// The script's callback for it (0 for none).
    pub callback: i32,

    /// "system": it follows the system's reduce motion; "always", "never".
    pub reduce: String,

    /// What kind it is (the C# subclass: TimingSpec, SpringSpec...).
    pub spec: SharedSpec,
}

/// The kinds of [`SharedAnimation`] (the C# abstract class's subclasses).
pub(crate) enum SharedSpec {
    Timing(TimingSpec),
    Spring(SpringSpec),
    Decay(DecaySpec),
    Sequence(SequenceSpec),
    Delay(DelaySpec),
    Repeat(RepeatSpec),
    Clamp(ClampSpec),
}

impl SharedAnimation {
    /// Starts it on value `id`, at `from` going at `velocity`; `target` instead of its own target (a repeat going
    /// back).
    pub fn start(this: &Rc<SharedAnimation>, values: &mut SharedValues, id: i32, from: f64, velocity: f64, target: Option<f64>) -> Box<dyn SharedRun> {
        match &this.spec {
            SharedSpec::Timing(spec) => spec.start(this, values, id, from, velocity, target),
            SharedSpec::Spring(spec) => spec.start(this, values, id, from, velocity, target),
            SharedSpec::Decay(spec) => spec.start(this, values, id, from, velocity, target),
            SharedSpec::Sequence(spec) => spec.start(this, values, id, from, velocity, target),
            SharedSpec::Delay(spec) => spec.start(this, values, id, from, velocity, target),
            SharedSpec::Repeat(spec) => spec.start(this, values, id, from, velocity, target),
            SharedSpec::Clamp(spec) => spec.start(this, values, id, from, velocity, target),
        }
    }

    pub fn read(json: &JsonElement) -> Option<Rc<SharedAnimation>> {
        let JsonElement::Object(_) = json else {
            return None;
        };
        let kind = json.get("k")?;
        let clamp_pair = || json.get("clamp").and_then(JsonElement::as_array).filter(|clamp| clamp.len() == 2);
        let spec = match kind.as_str() {
            Some("timing") => SharedSpec::Timing(TimingSpec {
                to: Self::number(json, "to", 0.0),
                duration: Self::number(json, "duration", 300.0) / 1000.0,
                curve: match json.get("easing") {
                    Some(easing) => SharedEasing::read(easing),
                    None => SharedEasing::in_out_quad(),
                },
            }),
            Some("spring") => SharedSpec::Spring(SpringSpec::read(json)),
            Some("decay") => SharedSpec::Decay(DecaySpec {
                velocity: Self::number(json, "velocity", 0.0),
                deceleration: Self::number(json, "deceleration", 0.998),
                velocity_factor: Self::number(json, "velocityFactor", 1.0),
                min: clamp_pair().map_or(f64::NEG_INFINITY, |clamp| clamp[0].as_f64().unwrap_or(0.0)),
                max: clamp_pair().map_or(f64::INFINITY, |clamp| clamp[1].as_f64().unwrap_or(0.0)),
                rubber_band_factor: Self::number(json, "rubberBandFactor", 0.6),
                rubber_band: json.get("rubberBandEffect") == Some(&JsonElement::Bool(true)),
                clamped: clamp_pair().is_some(),
            }),
            Some("sequence") => SharedSpec::Sequence(SequenceSpec { steps: Self::list(json, "animations") }),
            Some("delay") => SharedSpec::Delay(DelaySpec { seconds: Self::number(json, "delay", 0.0) / 1000.0, then: Self::child(json) }),
            Some("repeat") => SharedSpec::Repeat(RepeatSpec {
                then: Self::child(json),
                times: Self::number(json, "numberOfReps", 2.0) as i32,
                reverse: json.get("reverse") == Some(&JsonElement::Bool(true)),
            }),
            Some("clamp") => SharedSpec::Clamp(ClampSpec {
                then: Self::child(json),
                min: Self::number(json, "min", f64::NEG_INFINITY),
                max: Self::number(json, "max", f64::INFINITY),
            }),
            _ => return None,
        };
        let reduce = match json.get("reduceMotion") {
            Some(JsonElement::String(reduce)) => reduce.clone(),
            _ => "system".to_string(),
        };
        Some(Rc::new(SharedAnimation { callback: Self::number(json, "callback", 0.0) as i32, reduce, spec }))
    }

    pub(crate) fn reduced(&self, values: &SharedValues) -> bool {
        self.reduce == "always" || (self.reduce == "system" && values.reduce_motion)
    }

    pub(crate) fn number(json: &JsonElement, name: &str, otherwise: f64) -> f64 {
        match json.get(name) {
            Some(value @ JsonElement::Number(_)) => value.as_f64().unwrap_or(otherwise),
            _ => otherwise,
        }
    }

    fn child(json: &JsonElement) -> Option<Rc<SharedAnimation>> {
        json.get("animation").and_then(Self::read)
    }

    fn list(json: &JsonElement, name: &str) -> Vec<Rc<SharedAnimation>> {
        let Some(JsonElement::Array(list)) = json.get(name) else {
            return Vec::new();
        };
        list.iter().filter_map(Self::read).collect()
    }
}

/// One animation running on a value.
pub(crate) trait SharedRun {
    /// The animation it runs (the C# `Spec`).
    fn spec(&self) -> &Rc<SharedAnimation>;

    /// The value it moves (the C# `Id`).
    fn id(&self) -> i32;

    /// Moves the value on by `seconds`; true once it has finished.
    fn step(&mut self, values: &mut SharedValues, seconds: f64, value: &mut f64, velocity: &mut f64) -> bool;

    /// It finished: its callback hears true.
    fn finished(&self, values: &mut SharedValues) {
        values.due(self.spec().callback, true, self.id());
    }

    /// Stopped before it finished: its callback, and those of what it runs, hear false.
    fn interrupt(&mut self, values: &mut SharedValues) {
        values.due(self.spec().callback, false, self.id());
    }
}

// The base class's Interrupt, for an override that calls it after its own (`base.Interrupt(values)`)
fn base_interrupt(run: &dyn SharedRun, values: &mut SharedValues) {
    values.due(run.spec().callback, false, run.id());
}

// To a target in a time, along a curve
pub(crate) struct TimingSpec {
    pub to: f64,
    pub duration: f64,
    pub curve: Rc<SharedEasing>,
}

impl TimingSpec {
    fn start(&self, this: &Rc<SharedAnimation>, values: &mut SharedValues, id: i32, from: f64, _velocity: f64, target: Option<f64>) -> Box<dyn SharedRun> {
        let duration = if this.reduced(values) { 0.0 } else { self.duration };
        Box::new(TimingSpecRun::new(this.clone(), self.curve.clone(), id, from, target.unwrap_or(self.to), duration))
    }
}

struct TimingSpecRun {
    spec: Rc<SharedAnimation>,
    curve: Rc<SharedEasing>,
    id: i32,
    from: f64,
    to: f64,
    duration: f64,
    _elapsed: f64,
}

impl TimingSpecRun {
    fn new(spec: Rc<SharedAnimation>, curve: Rc<SharedEasing>, id: i32, from: f64, to: f64, duration: f64) -> TimingSpecRun {
        TimingSpecRun { spec, curve, id, from, to, duration, _elapsed: 0.0 }
    }
}

impl SharedRun for TimingSpecRun {
    fn spec(&self) -> &Rc<SharedAnimation> {
        &self.spec
    }

    fn id(&self) -> i32 {
        self.id
    }

    fn step(&mut self, _values: &mut SharedValues, seconds: f64, value: &mut f64, velocity: &mut f64) -> bool {
        if self.duration <= 0.0 {
            *value = self.to;
            return true;
        }

        let before = *value;
        self._elapsed += seconds;
        let t = (self._elapsed / self.duration).min(1.0);
        *value = if t >= 1.0 { self.to } else { self.from + (self.to - self.from) * self.curve.at(t) };
        *velocity = if seconds > 0.0 { (*value - before) / seconds } else { *velocity };
        t >= 1.0
    }
}

// A damped spring, as Reanimated 4 moves one: stiffness, damping and mass, or a duration and a damping ratio (the
// stiffness found that settles it in that time); stepped in closed form from where it is each frame, and stopped once
// its energy is that small a part of what it started with
#[derive(Clone)]
pub(crate) struct SpringSpec {
    pub to: f64,
    pub stiffness: f64,
    pub damping: f64,
    pub mass: f64,
    pub damping_ratio: f64,
    pub duration: f64,
    pub energy_threshold: f64,
    pub velocity: f64,
    pub clamp_min: Option<f64>,
    pub clamp_max: Option<f64>,
    pub overshoot_clamping: bool,
    pub use_duration: bool,
    pub skip: bool,
}

impl SpringSpec {
    pub fn read(json: &JsonElement) -> SpringSpec {
        let number = SharedAnimation::number;
        let mut spec = SpringSpec {
            to: number(json, "to", 0.0),
            stiffness: number(json, "stiffness", 900.0),
            damping: number(json, "damping", 120.0),
            mass: number(json, "mass", 4.0),
            damping_ratio: number(json, "dampingRatio", 1.0),
            duration: number(json, "duration", 550.0),
            energy_threshold: number(json, "energyThreshold", 6e-9),
            velocity: number(json, "velocity", 0.0),
            clamp_min: None,
            clamp_max: None,
            overshoot_clamping: json.get("overshootClamping") == Some(&JsonElement::Bool(true)),
            use_duration: number(json, "duration", 0.0) != 0.0 || number(json, "dampingRatio", 0.0) != 0.0,
            skip: false,
        };
        if let Some(bounds @ JsonElement::Object(_)) = json.get("clamp") {
            if let Some(min @ JsonElement::Number(_)) = bounds.get("min") {
                spec.clamp_min = min.as_f64();
            }
            if let Some(max @ JsonElement::Number(_)) = bounds.get("max") {
                spec.clamp_max = max.as_f64();
            }
        }

        // As Reanimated: a config out of range, or no time at all, is no animation
        spec.skip = spec.stiffness <= 0.0
            || spec.damping <= 0.0
            || spec.damping_ratio <= 0.0
            || spec.mass <= 0.0
            || spec.energy_threshold <= 0.0
            || spec.duration < 0.0
            || matches!(json.get("duration"), Some(d @ JsonElement::Number(_)) if d.as_f64() == Some(0.0));
        spec
    }

    fn start(&self, this: &Rc<SharedAnimation>, values: &mut SharedValues, id: i32, from: f64, velocity: f64, target: Option<f64>) -> Box<dyn SharedRun> {
        let reduced = this.reduced(values);
        Box::new(SpringSpecRun::new(this.clone(), self.clone(), id, from, target.unwrap_or(self.to), velocity + self.velocity, reduced))
    }

    fn energy(displacement: f64, velocity: f64, stiffness: f64, mass: f64) -> f64 {
        0.5 * stiffness * displacement * displacement + 0.5 * mass * velocity * velocity
    }

    // The stiffness that brings a spring of this damping ratio to rest in the duration (1.5 times it, perceptually)
    fn stiffness_for(&self, x0: f64, v0: f64) -> f64 {
        let seconds = self.duration * 1.5 / 1000.0;
        let difference = |stiffness: f64| -> f64 {
            let omega0 = (stiffness / self.mass).sqrt() * self.damping_ratio;
            let decay = (-omega0 * seconds).exp();
            let xt = (x0 + (v0 + x0 * omega0) * seconds) * decay;
            let vt = (x0 + (v0 + x0 * omega0) * seconds) * decay * -omega0 + (v0 + x0 * omega0) * decay;
            Self::energy(xt, vt, stiffness, self.mass) / Self::energy(x0, v0, stiffness, self.mass) - self.energy_threshold
        };

        // Bisection, as Reanimated
        let (mut min, mut max, precision) = (f64::from_bits(1), 8e3, self.energy_threshold * 1e-3);
        let direction = if difference(max) >= difference(min) { 1.0 } else { -1.0 };
        let mut current = (min + max) / 2.0;
        let mut i = 100;
        while difference(current).abs() > precision && i > 0 {
            if difference(current) * direction < 0.0 {
                min = current;
            } else {
                max = current;
            }
            current = (min + max) / 2.0;
            i -= 1;
        }

        current
    }
}

struct SpringSpecRun {
    spec: Rc<SharedAnimation>,
    _spec: SpringSpec,
    id: i32,
    _to: f64,
    _x0: f64,
    _stiffness: f64,
    _zeta: f64,
    _omega0: f64,
    _omega1: f64,
    _initial_energy: f64,
    _start_velocity: f64,
    _skip: bool,
    _started: bool,
}

impl SpringSpecRun {
    fn new(animation: Rc<SharedAnimation>, spec: SpringSpec, id: i32, from: f64, to: f64, velocity: f64, reduced: bool) -> SpringSpecRun {
        let mut run = SpringSpecRun {
            spec: animation,
            _skip: spec.skip || reduced,
            _spec: spec,
            id,
            _to: to,
            _x0: from - to,
            _stiffness: 0.0,
            _zeta: 0.0,
            _omega0: 0.0,
            _omega1: 0.0,
            _initial_energy: 0.0,
            _start_velocity: velocity,
            _started: false,
        };
        if run._skip {
            return run;
        }

        let spec = &run._spec;
        run._stiffness = if spec.use_duration { spec.stiffness_for(run._x0, velocity) } else { spec.stiffness };
        run._omega0 = (run._stiffness / spec.mass).sqrt();
        run._zeta = if spec.use_duration { spec.damping_ratio } else { spec.damping / (2.0 * (run._stiffness * spec.mass).sqrt()) };
        run._omega1 = run._omega0 * (1.0 - run._zeta * run._zeta).sqrt();
        if spec.clamp_min.is_some() || spec.clamp_max.is_some() {
            run._zeta = run.zeta_within(run._spec.clamp_min, run._spec.clamp_max);
        }
        run._omega1 = run._omega0 * (1.0 - run._zeta * run._zeta).sqrt();
        // As Reanimated: the energy it starts with counts the config's velocity, not the one it picked up
        run._initial_energy = SpringSpec::energy(run._x0, run._spec.velocity, run._stiffness, run._spec.mass);
        run
    }

    // Damped enough that its first bounces stay within the bounds
    fn zeta_within(&self, min: Option<f64>, max: Option<f64>) -> f64 {
        if self._x0 == 0.0 {
            return self._zeta;
        }
        let (first, second) = if self._x0 <= 0.0 { (min, max) } else { (max, min) };
        let mut zeta = self._zeta;
        if let Some(s) = second {
            zeta = zeta.max(((s - self._to) / self._x0).abs().ln().abs() / PI);
        }
        if let Some(f) = first {
            zeta = zeta.max(((f - self._to) / self._x0).abs().ln().abs() / (2.0 * PI));
        }
        zeta
    }
}

impl SharedRun for SpringSpecRun {
    fn spec(&self) -> &Rc<SharedAnimation> {
        &self.spec
    }

    fn id(&self) -> i32 {
        self.id
    }

    fn step(&mut self, _values: &mut SharedValues, seconds: f64, value: &mut f64, velocity: &mut f64) -> bool {
        if self._skip {
            *value = self._to;
            return true;
        }

        if !self._started {
            self._started = true;
            *velocity = self._start_velocity;
        }

        // A long frame counts as 64 ms, as Reanimated
        let t = seconds.min(0.064);
        let (x0, v0) = (*value - self._to, *velocity);
        let (zeta, omega0, omega1) = (self._zeta, self._omega0, self._omega1);
        if zeta < 1.0 {
            let (sin, cos) = ((omega1 * t).sin(), (omega1 * t).cos());
            let envelope = (-zeta * omega0 * t).exp();
            let fragment = envelope * (sin * ((v0 + zeta * omega0 * x0) / omega1) + x0 * cos);
            *value = self._to + fragment;
            *velocity = -zeta * omega0 * fragment + envelope * (cos * (v0 + zeta * omega0 * x0) - omega1 * x0 * sin);
        } else {
            let envelope = (-omega0 * t).exp();
            *value = self._to + envelope * (x0 + (v0 + omega0 * x0) * t);
            *velocity = envelope * -omega0 * (x0 + (v0 + omega0 * x0) * t) + envelope * (v0 + omega0 * x0);
        }

        let mut done = false;
        if self._spec.overshoot_clamping {
            let left = if self._x0 >= 0.0 { self._to } else { self._to + self._x0 };
            let right = left + self._x0.abs();
            done = *value < left || *value > right;
        }

        let energy = SpringSpec::energy(self._to - *value, *velocity, self._stiffness, self._spec.mass);
        if done || self._initial_energy == 0.0 || energy / self._initial_energy <= self._spec.energy_threshold {
            *value = self._to;
            *velocity = 0.0;
            return true;
        }

        false
    }
}

// Coasting to a stop from the velocity it is given, as Reanimated 4: held at a bound it reaches, or (with the rubber
// band) pulled back past one
#[derive(Clone)]
pub(crate) struct DecaySpec {
    pub velocity: f64,
    pub deceleration: f64,
    pub velocity_factor: f64,
    pub min: f64,
    pub max: f64,
    pub rubber_band_factor: f64,
    pub rubber_band: bool,
    pub clamped: bool,
}

impl DecaySpec {
    const SLOPE_FACTOR: f64 = 0.1;
    const VELOCITY_EPSILON: f64 = 1.0;
    const DERIVATIVE_EPSILON: f64 = 0.1;

    fn start(&self, this: &Rc<SharedAnimation>, values: &mut SharedValues, id: i32, _from: f64, _velocity: f64, _target: Option<f64>) -> Box<dyn SharedRun> {
        let reduced = this.reduced(values);
        Box::new(DecaySpecRun::new(this.clone(), self.clone(), id, reduced))
    }
}

struct DecaySpecRun {
    animation: Rc<SharedAnimation>,
    spec: DecaySpec,
    id: i32,
    reduced: bool,
    _elapsed_ms: f64,
    _speed: f64,
    _springing: bool,
}

impl DecaySpecRun {
    fn new(animation: Rc<SharedAnimation>, spec: DecaySpec, id: i32, reduced: bool) -> DecaySpecRun {
        let speed = spec.velocity;
        DecaySpecRun { animation, spec, id, reduced, _elapsed_ms: 0.0, _speed: speed, _springing: false }
    }
}

impl SharedRun for DecaySpecRun {
    fn spec(&self) -> &Rc<SharedAnimation> {
        &self.animation
    }

    fn id(&self) -> i32 {
        self.id
    }

    fn step(&mut self, _values: &mut SharedValues, seconds: f64, value: &mut f64, velocity: &mut f64) -> bool {
        let spec = &self.spec;
        if self.reduced {
            // Less motion: no coasting, only held within the bounds
            if spec.clamped {
                *value = clamp(*value, spec.min, spec.max);
            }
            *velocity = 0.0;
            return true;
        }

        let frame_ms = seconds * 1000.0;
        self._elapsed_ms += frame_ms;
        let dt = frame_ms.min(64.0);
        let fading = (-(1.0 - spec.deceleration) * self._elapsed_ms * DecaySpec::SLOPE_FACTOR).exp();
        if spec.rubber_band && spec.clamped {
            let nearer = if (*value - spec.min).abs() < (*value - spec.max).abs() { 0 } else { 1 };
            let bound = if nearer == 0 { spec.min } else { spec.max };
            let derivative = if *value < spec.min || *value > spec.max { *value - bound } else { 0.0 };
            let v = self._speed * fading - derivative * spec.rubber_band_factor;
            if derivative.abs() > DecaySpec::DERIVATIVE_EPSILON {
                self._springing = true;
            } else if self._springing {
                *value = bound;
                *velocity = 0.0;
                return true;
            } else if v.abs() < DecaySpec::VELOCITY_EPSILON {
                *velocity = 0.0;
                return true;
            }

            *value += v * spec.velocity_factor * dt / 1000.0;
            self._speed = v;
            *velocity = v;
            return false;
        }

        let speed = self._speed * fading;
        *value += speed * spec.velocity_factor * dt / 1000.0;
        self._speed = speed;
        *velocity = speed;
        if spec.clamped {
            if spec.velocity < 0.0 && *value <= spec.min {
                *value = spec.min;
                return true;
            }

            if spec.velocity > 0.0 && *value >= spec.max {
                *value = spec.max;
                return true;
            }
        }

        speed.abs() < DecaySpec::VELOCITY_EPSILON
    }
}

// `Math.Clamp(value, min, max)` (min above max is .NET's ArgumentException; here min wins, as Rust's clamp would panic)
fn clamp(value: f64, min: f64, max: f64) -> f64 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

// One after another, each from where the last ended
pub(crate) struct SequenceSpec {
    pub steps: Vec<Rc<SharedAnimation>>,
}

impl SequenceSpec {
    fn start(&self, this: &Rc<SharedAnimation>, values: &mut SharedValues, id: i32, from: f64, velocity: f64, _target: Option<f64>) -> Box<dyn SharedRun> {
        Box::new(SequenceSpecRun::new(this.clone(), self.steps.clone(), values, id, from, velocity))
    }
}

struct SequenceSpecRun {
    spec: Rc<SharedAnimation>,
    _steps: Vec<Rc<SharedAnimation>>,
    id: i32,
    _at: i32,
    _current: Option<Box<dyn SharedRun>>,
}

impl SequenceSpecRun {
    fn new(spec: Rc<SharedAnimation>, steps: Vec<Rc<SharedAnimation>>, values: &mut SharedValues, id: i32, from: f64, velocity: f64) -> SequenceSpecRun {
        let mut run = SequenceSpecRun { spec, _steps: steps, id, _at: -1, _current: None };
        run.next(values, from, velocity);
        run
    }

    fn next(&mut self, values: &mut SharedValues, from: f64, velocity: f64) {
        self._at += 1;
        self._current = if (self._at as usize) < self._steps.len() {
            Some(SharedAnimation::start(&self._steps[self._at as usize], values, self.id, from, velocity, None))
        } else {
            None
        };
    }
}

impl SharedRun for SequenceSpecRun {
    fn spec(&self) -> &Rc<SharedAnimation> {
        &self.spec
    }

    fn id(&self) -> i32 {
        self.id
    }

    fn step(&mut self, values: &mut SharedValues, seconds: f64, value: &mut f64, velocity: &mut f64) -> bool {
        // Several short steps can end in one frame
        let mut seconds = seconds;
        let mut guard = 0;
        while guard < 64 {
            let Some(current) = self._current.as_mut() else {
                break;
            };
            if !current.step(values, seconds, value, velocity) {
                return false;
            }
            current.finished(values);
            self.next(values, *value, *velocity);
            seconds = 0.0;
            guard += 1;
        }

        self._current.is_none()
    }

    fn interrupt(&mut self, values: &mut SharedValues) {
        if let Some(current) = self._current.as_mut() {
            current.interrupt(values);
        }
        base_interrupt(self, values);
    }
}

// Waits, then runs its animation
pub(crate) struct DelaySpec {
    pub seconds: f64,
    pub then: Option<Rc<SharedAnimation>>,
}

impl DelaySpec {
    fn start(&self, this: &Rc<SharedAnimation>, values: &mut SharedValues, id: i32, _from: f64, _velocity: f64, target: Option<f64>) -> Box<dyn SharedRun> {
        let wait = if this.reduced(values) { 0.0 } else { self.seconds };
        Box::new(DelaySpecRun { spec: this.clone(), then_spec: self.then.clone(), id, wait, target, _waited: 0.0, _then: None })
    }
}

struct DelaySpecRun {
    spec: Rc<SharedAnimation>,
    then_spec: Option<Rc<SharedAnimation>>,
    id: i32,
    wait: f64,
    target: Option<f64>,
    _waited: f64,
    _then: Option<Box<dyn SharedRun>>,
}

impl SharedRun for DelaySpecRun {
    fn spec(&self) -> &Rc<SharedAnimation> {
        &self.spec
    }

    fn id(&self) -> i32 {
        self.id
    }

    fn step(&mut self, values: &mut SharedValues, seconds: f64, value: &mut f64, velocity: &mut f64) -> bool {
        let mut seconds = seconds;
        if self._then.is_none() {
            self._waited += seconds;
            if self._waited < self.wait {
                return false;
            }
            let Some(then) = &self.then_spec else {
                return true;
            };
            self._then = Some(SharedAnimation::start(then, values, self.id, *value, *velocity, self.target));
            seconds = self._waited - self.wait;
        }

        let then = self._then.as_mut().unwrap();
        if !then.step(values, seconds, value, velocity) {
            return false;
        }
        then.finished(values);
        true
    }

    fn interrupt(&mut self, values: &mut SharedValues) {
        if let Some(then) = self._then.as_mut() {
            then.interrupt(values);
        }
        base_interrupt(self, values);
    }
}

// Again and again (so many times, or for ever when not above 0), from where it started or there and back
pub(crate) struct RepeatSpec {
    pub then: Option<Rc<SharedAnimation>>,
    pub times: i32,
    pub reverse: bool,
}

impl RepeatSpec {
    fn start(&self, this: &Rc<SharedAnimation>, values: &mut SharedValues, id: i32, from: f64, velocity: f64, _target: Option<f64>) -> Box<dyn SharedRun> {
        let reduced = this.reduced(values);
        Box::new(RepeatSpecRun::new(this.clone(), self.then.clone(), self.times, self.reverse, values, id, from, velocity, reduced))
    }
}

struct RepeatSpecRun {
    spec: Rc<SharedAnimation>,
    then_spec: Option<Rc<SharedAnimation>>,
    reverse: bool,
    id: i32,
    _origin: f64,
    _times: i32,
    _done: i32,
    _back: bool,
    _current: Option<Box<dyn SharedRun>>,
}

impl RepeatSpecRun {
    #[allow(clippy::too_many_arguments)]
    fn new(
        spec: Rc<SharedAnimation>,
        then_spec: Option<Rc<SharedAnimation>>,
        times: i32,
        reverse: bool,
        values: &mut SharedValues,
        id: i32,
        from: f64,
        velocity: f64,
        reduced: bool,
    ) -> RepeatSpecRun {
        // Less motion: once, to its end (a loop for ever would never end)
        let current = then_spec.as_ref().map(|then| SharedAnimation::start(then, values, id, from, velocity, None));
        RepeatSpecRun {
            spec,
            then_spec,
            reverse,
            id,
            _origin: from,
            _times: if reduced { 1 } else { times },
            _done: 0,
            _back: false,
            _current: current,
        }
    }
}

impl SharedRun for RepeatSpecRun {
    fn spec(&self) -> &Rc<SharedAnimation> {
        &self.spec
    }

    fn id(&self) -> i32 {
        self.id
    }

    fn step(&mut self, values: &mut SharedValues, seconds: f64, value: &mut f64, velocity: &mut f64) -> bool {
        let mut seconds = seconds;
        let mut guard = 0;
        while guard < 64 {
            let Some(current) = self._current.as_mut() else {
                break;
            };
            if !current.step(values, seconds, value, velocity) {
                return false;
            }
            current.finished(values);
            self._done += 1;
            if self._times > 0 && self._done >= self._times {
                return true;
            }

            let then = self.then_spec.clone().unwrap();
            if self.reverse {
                // There and back: going back aims at where it began, going on at its own target again
                self._back = !self._back;
                let target = if self._back { Some(self._origin) } else { None };
                self._current = Some(SharedAnimation::start(&then, values, self.id, *value, 0.0, target));
            } else {
                *value = self._origin;
                *velocity = 0.0;
                self._current = Some(SharedAnimation::start(&then, values, self.id, self._origin, 0.0, None));
            }

            seconds = 0.0;
            guard += 1;
        }

        self._current.is_none()
    }

    fn interrupt(&mut self, values: &mut SharedValues) {
        if let Some(current) = self._current.as_mut() {
            current.interrupt(values);
        }
        base_interrupt(self, values);
    }
}

// Its animation, held between two bounds
pub(crate) struct ClampSpec {
    pub then: Option<Rc<SharedAnimation>>,
    pub min: f64,
    pub max: f64,
}

impl ClampSpec {
    fn start(&self, this: &Rc<SharedAnimation>, values: &mut SharedValues, id: i32, from: f64, velocity: f64, target: Option<f64>) -> Box<dyn SharedRun> {
        let then = self.then.as_ref().map(|then| SharedAnimation::start(then, values, id, from, velocity, target));
        Box::new(ClampSpecRun { spec: this.clone(), min: self.min, max: self.max, id, _then: then, _value: 0.0, _velocity: 0.0, _started: false })
    }
}

struct ClampSpecRun {
    spec: Rc<SharedAnimation>,
    min: f64,
    max: f64,
    id: i32,
    _then: Option<Box<dyn SharedRun>>,

    // The animation moves on as it would unclamped; only the value it shows is held within the bounds
    _value: f64,
    _velocity: f64,
    _started: bool,
}

impl SharedRun for ClampSpecRun {
    fn spec(&self) -> &Rc<SharedAnimation> {
        &self.spec
    }

    fn id(&self) -> i32 {
        self.id
    }

    fn step(&mut self, values: &mut SharedValues, seconds: f64, value: &mut f64, velocity: &mut f64) -> bool {
        let Some(then) = self._then.as_mut() else {
            return true;
        };
        if !self._started {
            self._started = true;
            self._value = *value;
            self._velocity = *velocity;
        }

        let finished = then.step(values, seconds, &mut self._value, &mut self._velocity);
        *value = clamp(self._value, self.min, self.max);
        *velocity = if *value == self._value { self._velocity } else { 0.0 };
        if finished {
            then.finished(values);
        }
        finished
    }

    fn interrupt(&mut self, values: &mut SharedValues) {
        if let Some(then) = self._then.as_mut() {
            then.interrupt(values);
        }
        base_interrupt(self, values);
    }
}

// ---- easing --------------------------------------------------------------------------------------------------

/// Reanimated's Easing as data (the script's `Easing.out(Easing.cubic)` is `{"f":"out","e":{"f":"cubic"}}`):
/// the curves of React Native's Easing, evaluated natively.
pub(crate) struct SharedEasing {
    _name: String,
    _a: f64,
    _b: f64,
    _c: f64,
    _d: f64,
    _inner: Option<Rc<SharedEasing>>,
    _samples: Option<Vec<f32>>,
    _points: Option<Vec<f64>>,
}

impl SharedEasing {
    /// `SharedEasing.InOutQuad`.
    pub fn in_out_quad() -> Rc<SharedEasing> {
        Rc::new(SharedEasing { _name: "inOut".to_string(), _inner: Some(Rc::new(SharedEasing::named("quad"))), ..SharedEasing::named("linear") })
    }

    fn named(name: &str) -> SharedEasing {
        SharedEasing { _name: name.to_string(), _a: 0.0, _b: 0.0, _c: 0.0, _d: 0.0, _inner: None, _samples: None, _points: None }
    }

    pub fn read(json: &JsonElement) -> Rc<SharedEasing> {
        if let JsonElement::String(name) = json {
            return Rc::new(SharedEasing::named(name));
        }
        if !json.is_object() {
            return Self::in_out_quad();
        }
        let mut made = SharedEasing::named(json.get("f").and_then(JsonElement::as_str).unwrap_or("linear"));
        if let Some(inner) = json.get("e") {
            made._inner = Some(Self::read(inner));
        }
        if let Some(JsonElement::Array(args)) = json.get("a") {
            let n = args.len();
            let arg = |i: usize| args[i].as_f64().unwrap_or(0.0);
            if n > 0 {
                made._a = arg(0);
            }
            if n > 1 {
                made._b = arg(1);
            }
            if n > 2 {
                made._c = arg(2);
            }
            if n > 3 {
                made._d = arg(3);
            }
        }

        if made._name == "bezier" {
            made._samples = Some(ForgeLibrary::make_bezier_samples(made._a, made._c));
        }
        if made._name == "points" {
            if let Some(JsonElement::Array(all)) = json.get("a") {
                made._points = Some(all.iter().map(|p| p.as_f64().unwrap_or(0.0)).collect());
            }
        }

        Rc::new(made)
    }

    pub fn at(&self, t: f64) -> f64 {
        match self._name.as_str() {
            "linear" => t,
            "ease" => ForgeLibrary::ease_ease(t),
            "quad" => ForgeLibrary::ease_quad(t),
            "cubic" => ForgeLibrary::ease_cubic(t),
            "sin" => ForgeLibrary::ease_sin(t),
            "circle" => ForgeLibrary::ease_circle(t),
            "exp" => ForgeLibrary::ease_exp(t),
            "bounce" => ForgeLibrary::ease_bounce(t),
            "poly" => ForgeLibrary::ease_poly(t, self._a),
            "elastic" => ForgeLibrary::ease_elastic(t, self._a),
            "back" => ForgeLibrary::ease_back(t, self._a),
            "bezier" => ForgeLibrary::bezier_at(t, self._a, self._b, self._c, self._d, self._samples.as_deref().unwrap_or(&[])),
            "steps" => {
                // steps(n, roundToNextStep = true)
                let n = self._a.max(1.0);
                let value = t.max(0.0).min(1.0) * n;
                (if self._b != 0.0 { value.ceil() } else { value.floor() }) / n
            }
            "cssSteps" => {
                // CSS's steps(n, jump-start 0 | jump-end 1 | jump-none 2 | jump-both 3)
                let n = (self._a as i32).max(1) as f64;
                let x = t.max(0.0).min(1.0);
                match self._b as i32 {
                    0 => (((x * n + 1e-9).floor() + 1.0).min(1.0)) / n,
                    2 => {
                        if n <= 1.0 {
                            if x >= 1.0 { 1.0 } else { 0.0 }
                        } else {
                            ((n - 1.0).min((x * n + 1e-9).floor())) / (n - 1.0)
                        }
                    }
                    3 => ((n + 1.0).min((x * n + 1e-9).floor() + 1.0)) / (n + 1.0),
                    _ => {
                        if x >= 1.0 { 1.0 } else { (x * n + 1e-9).floor() / n }
                    }
                }
            }
            "points" => {
                // CSS's linear(): [input, output] pairs, increasing in input
                let p = self._points.as_deref().unwrap_or(&[]);
                if p.len() < 4 {
                    return t;
                }
                if t <= p[0] {
                    return p[1] + if p.len() >= 4 && p[2] != p[0] { (t - p[0]) * (p[3] - p[1]) / (p[2] - p[0]) } else { 0.0 };
                }
                let mut i = 2;
                while i < p.len() {
                    if t > p[i] && i + 2 < p.len() {
                        i += 2;
                        continue;
                    }
                    let (x0, y0, x1, y1) = (p[i - 2], p[i - 1], p[i], p[i + 1]);
                    return if x1 == x0 { y1 } else { y0 + (t - x0) * (y1 - y0) / (x1 - x0) };
                }

                p[p.len() - 1]
            }
            "in" => self._inner.as_ref().map_or(t, |inner| inner.at(t)),
            "out" => 1.0 - self._inner.as_ref().map_or(1.0 - t, |inner| inner.at(1.0 - t)),
            "inOut" => {
                if t < 0.5 {
                    self._inner.as_ref().map_or(t * 2.0, |inner| inner.at(t * 2.0)) / 2.0
                } else {
                    1.0 - self._inner.as_ref().map_or((1.0 - t) * 2.0, |inner| inner.at((1.0 - t) * 2.0)) / 2.0
                }
            }
            _ => t,
        }
    }
}

/// One of Reanimated's animations (the JSON its withTiming, withSpring, withSequence... make), run outside a script's
/// shared values: what a host steps for an entering, exiting or layout animation, so it moves exactly as the same animation
/// on a shared value would.
pub trait IReanimatedRun {
    /// Moves the value on by `seconds`; true once it has finished.
    fn step(&mut self, seconds: f64, value: &mut f64, velocity: &mut f64) -> bool;
}

/// Starts Reanimated's animations for a host ([`IReanimatedRun`]).
pub struct ReanimatedAnimations;

impl ReanimatedAnimations {
    /// Starts the animation `json` describes on a value at `from`, moving at `velocity` (C# default 0); None when it
    /// does not read. Reduced motion (C# default false) ends it at once (unless it says never).
    pub fn start(json: &str, from: f64, velocity: f64, reduce_motion: bool) -> Option<Box<dyn IReanimatedRun>> {
        ForgeLibrary::start_detached(json, from, velocity, reduce_motion)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timing_reaches_its_target() {
        let mut run = ReanimatedAnimations::start(r#"{"k":"timing","to":10,"duration":100}"#, 0.0, 0.0, false).unwrap();
        let (mut value, mut velocity) = (0.0, 0.0);
        let mut frames = 0;
        while !run.step(0.016, &mut value, &mut velocity) {
            frames += 1;
            assert!(frames < 100);
        }
        assert_eq!(value, 10.0);
    }

    #[test]
    fn a_spring_settles() {
        let mut run = ReanimatedAnimations::start(r#"{"k":"spring","to":1}"#, 0.0, 0.0, false).unwrap();
        let (mut value, mut velocity) = (0.0, 0.0);
        let mut frames = 0;
        while !run.step(0.016, &mut value, &mut velocity) {
            frames += 1;
            assert!(frames < 10000);
        }
        assert_eq!(value, 1.0);
    }

    #[test]
    fn a_sequence_runs_its_steps() {
        let json = r#"{"k":"sequence","animations":[{"k":"timing","to":5,"duration":32},{"k":"timing","to":0,"duration":32}]}"#;
        let mut run = ReanimatedAnimations::start(json, 0.0, 0.0, false).unwrap();
        let (mut value, mut velocity) = (0.0, 0.0);
        let mut frames = 0;
        while !run.step(0.016, &mut value, &mut velocity) {
            frames += 1;
            assert!(frames < 100);
        }
        assert_eq!(value, 0.0);
    }
}

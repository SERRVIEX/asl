//! Where a script's time goes, function by function: built only with the `profile` feature, and counting only between
//! [`ForgeProfile::start`] and [`ForgeProfile::report`]. Every call is timed, so the numbers are for comparing
//! functions with each other, not for how long a program takes.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use crate::forge::forge_runtime::ForgeCallee;
use crate::forge::forge_script::ForgeScript;
use crate::scripting::asl_script::ASLScript;

#[derive(Default, Clone)]
struct Spent {
    calls: u64,
    own: u64,
    all: u64,
    // How many of its calls are open (a recursive one's time counted once)
    open: u32,
}

struct Open {
    callee: usize,
    began: Instant,
    below: u64,
}

#[derive(Default)]
struct Timed {
    on: bool,
    functions: HashMap<usize, Spent>,
    stack: Vec<Open>,
}

thread_local! {
    static TIMED: RefCell<Timed> = RefCell::new(Timed::default());
}

/// A function's share: its name, how often it was called, its own microseconds, and with what it called.
pub struct FunctionTime {
    pub name: String,
    pub calls: u64,
    pub own_us: f64,
    pub all_us: f64,
}

pub struct ForgeProfile;

impl ForgeProfile {
    /// Starts counting from nothing.
    pub fn start() {
        TIMED.with(|t| *t.borrow_mut() = Timed { on: true, ..Timed::default() });
    }

    /// Stops, and gives each function that ran, the most time of its own first.
    pub fn report(script: &dyn ASLScript) -> Vec<FunctionTime> {
        let timed = TIMED.with(|t| std::mem::take(&mut *t.borrow_mut()));
        let Some(forge) = script.as_any().downcast_ref::<ForgeScript>() else { return Vec::new() };
        let mut out: Vec<FunctionTime> = forge
            .lowered()
            .lowered()
            .into_iter()
            .filter_map(|(function, callee)| {
                let spent = timed.functions.get(&(callee as usize))?;
                Some(FunctionTime { name: function.borrow().name().to_string(), calls: spent.calls, own_us: spent.own as f64 / 1000.0, all_us: spent.all as f64 / 1000.0 })
            })
            .collect();
        out.sort_by(|a, b| b.own_us.total_cmp(&a.own_us));
        out
    }

    /// A call begins.
    pub(crate) fn enter(callee: *mut ForgeCallee) {
        TIMED.with(|t| {
            let mut t = t.borrow_mut();
            if t.on {
                t.functions.entry(callee as usize).or_default().open += 1;
                t.stack.push(Open { callee: callee as usize, began: Instant::now(), below: 0 });
            }
        });
    }

    /// The call begun last ends.
    pub(crate) fn leave() {
        TIMED.with(|t| {
            let mut t = t.borrow_mut();
            let Some(open) = t.stack.pop() else { return };
            let took = open.began.elapsed().as_nanos() as u64;
            if let Some(above) = t.stack.last_mut() {
                above.below += took;
            }
            let spent = t.functions.entry(open.callee).or_default();
            spent.calls += 1;
            spent.own += took.saturating_sub(open.below);
            spent.open = spent.open.saturating_sub(1);
            if spent.open == 0 {
                spent.all += took;
            }
        });
    }
}
